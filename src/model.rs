//! Core todo logic: lists, items, undo/redo and JSON persistence. No UI code here.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    pub name: String,
    pub items: Vec<Todo>,
}

impl List {
    fn named(name: &str) -> Self {
        List {
            name: name.into(),
            items: vec![],
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("cannot access {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{} is not valid todo data (not overwriting it): {source}", path.display())]
    Corrupt {
        path: PathBuf,
        source: serde_json::Error,
    },
}

const UNDO_LIMIT: usize = 200;

/// Snapshot-based undo/redo (snapshots are small; simplicity wins) plus a change counter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct History {
    undo: Vec<Vec<List>>,
    redo: Vec<Vec<List>>,
    rev: u64,
}

impl History {
    fn record(&mut self, current: &[List]) {
        self.rev += 1;
        self.undo.push(current.to_vec());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Swap `current` with the newest snapshot of `from`; the old state goes onto `to`.
    fn step(
        from: &mut Vec<Vec<List>>,
        to: &mut Vec<Vec<List>>,
        current: &mut Vec<List>,
        rev: &mut u64,
    ) -> bool {
        let Some(snapshot) = from.pop() else {
            return false;
        };
        *rev += 1;
        to.push(std::mem::replace(current, snapshot));
        true
    }
}

/// All lists plus their undo history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    pub lists: Vec<List>,
    #[serde(skip)]
    history: History,
}

impl Store {
    #[must_use]
    pub fn new(mut lists: Vec<List>) -> Self {
        if lists.is_empty() {
            lists.push(List::named("Inbox")); // the app always needs one list to show
        }
        Store {
            lists,
            history: History::default(),
        }
    }

    /// First-run content that also teaches the mouse gestures.
    #[must_use]
    pub fn sample() -> Self {
        let todo = |text: &str, done| Todo {
            text: text.into(),
            done,
        };
        Store::new(vec![
            List {
                name: "Inbox".into(),
                items: vec![
                    todo("Click the checkbox to complete a todo", true),
                    todo("Double-click a todo to edit it", false),
                    todo("Drag the handle to reorder", false),
                    todo("Press u (or click Undo) after deleting", false),
                ],
            },
            List::named("Later"),
        ])
    }

    /// Load the store; a missing file gives the sample data.
    ///
    /// # Errors
    /// Fails on unreadable files and on corrupt JSON (which is never silently replaced).
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Store::sample()),
            Err(source) => {
                return Err(StoreError::Io {
                    path: path.into(),
                    source,
                });
            }
        };
        let mut store: Store =
            serde_json::from_str(&text).map_err(|source| StoreError::Corrupt {
                path: path.into(),
                source,
            })?;
        if store.lists.is_empty() {
            store.lists.push(List::named("Inbox"));
        }
        Ok(store)
    }

    /// Write via temp file + rename so a crash never leaves a half-written file.
    ///
    /// # Errors
    /// Fails when the directory or file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let io_err = |source| StoreError::Io {
            path: path.into(),
            source,
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(io_err)?;
        }
        // Per-process temp name: two running instances never share a half-written file.
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        let json = serde_json::to_string_pretty(self).map_err(|e| io_err(e.into()))?;
        let write = || -> io::Result<()> {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?; // data must be on disk before the rename makes it visible
            fs::rename(&tmp, path)
        };
        write().map_err(|source| {
            let _ = fs::remove_file(&tmp);
            io_err(source)
        })
    }

    /// Counter that changes on every mutation, so callers know when to save.
    #[must_use]
    pub fn rev(&self) -> u64 {
        self.history.rev
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let h = &mut self.history;
        History::step(&mut h.undo, &mut h.redo, &mut self.lists, &mut h.rev)
    }

    pub fn redo(&mut self) -> bool {
        let h = &mut self.history;
        History::step(&mut h.redo, &mut h.undo, &mut self.lists, &mut h.rev)
    }

    fn snapshot(&mut self) {
        self.history.record(&self.lists);
    }

    /// Start an undo step that several unrecorded changes (a drag) then share.
    pub fn begin_group(&mut self) {
        self.snapshot();
    }

    /// Returns the new item index, or None for blank text / bad list.
    pub fn add(&mut self, list: usize, text: &str) -> Option<usize> {
        let text = text.trim();
        if text.is_empty() || list >= self.lists.len() {
            return None;
        }
        self.snapshot();
        let items = &mut self.lists[list].items;
        items.push(Todo {
            text: text.into(),
            done: false,
        });
        Some(items.len() - 1)
    }

    pub fn toggle(&mut self, list: usize, i: usize) -> bool {
        if self.item(list, i).is_none() {
            return false;
        }
        self.snapshot();
        let todo = &mut self.lists[list].items[i];
        todo.done = !todo.done;
        true
    }

    /// Blank text is rejected (use delete instead); unchanged text is not an undo step.
    pub fn edit(&mut self, list: usize, i: usize, text: &str) -> bool {
        let text = text.trim();
        match self.item(list, i) {
            Some(todo) if !text.is_empty() && todo.text != text => {
                self.snapshot();
                self.lists[list].items[i].text = text.into();
                true
            }
            _ => false,
        }
    }

    pub fn delete(&mut self, list: usize, i: usize) -> Option<Todo> {
        self.item(list, i)?;
        self.snapshot();
        Some(self.lists[list].items.remove(i))
    }

    /// Move item `from` to position `to` as its own undo step.
    pub fn move_item(&mut self, list: usize, from: usize, to: usize) -> bool {
        if !self.can_move(list, from, to) {
            return false;
        }
        self.snapshot();
        self.reorder(list, from, to);
        true
    }

    /// Like `move_item`, but joins the undo step opened by `begin_group`.
    pub fn move_item_in_group(&mut self, list: usize, from: usize, to: usize) -> bool {
        if !self.can_move(list, from, to) {
            return false;
        }
        self.history.rev += 1;
        self.reorder(list, from, to);
        true
    }

    fn can_move(&self, list: usize, from: usize, to: usize) -> bool {
        let n = self.lists.get(list).map_or(0, |l| l.items.len());
        from < n && to < n && from != to
    }

    fn reorder(&mut self, list: usize, from: usize, to: usize) {
        let items = &mut self.lists[list].items;
        let todo = items.remove(from);
        items.insert(to, todo);
    }

    pub fn add_list(&mut self, name: &str) -> Option<usize> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        self.snapshot();
        self.lists.push(List::named(name));
        Some(self.lists.len() - 1)
    }

    pub fn rename_list(&mut self, list: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.lists.get(list).is_none_or(|l| l.name == name) {
            return false;
        }
        self.snapshot();
        self.lists[list].name = name.into();
        true
    }

    /// Move list `from` to index `to` as one undo step.
    pub fn move_list(&mut self, from: usize, to: usize) -> bool {
        let n = self.lists.len();
        if from >= n || to >= n || from == to {
            return false;
        }
        self.snapshot();
        let list = self.lists.remove(from);
        self.lists.insert(to, list);
        true
    }

    /// The last list cannot be deleted.
    pub fn delete_list(&mut self, list: usize) -> bool {
        if self.lists.len() <= 1 || list >= self.lists.len() {
            return false;
        }
        self.snapshot();
        self.lists.remove(list);
        true
    }

    #[must_use]
    pub fn item(&self, list: usize, i: usize) -> Option<&Todo> {
        self.lists.get(list)?.items.get(i)
    }

    /// (done, total) for one list.
    #[must_use]
    pub fn counts(&self, list: usize) -> (usize, usize) {
        self.lists.get(list).map_or((0, 0), |l| {
            (l.items.iter().filter(|t| t.done).count(), l.items.len())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let mut s = Store::new(vec![List {
            name: "A".into(),
            items: vec![],
        }]);
        for t in ["one", "two", "three"] {
            s.add(0, t);
        }
        s
    }
    fn texts(s: &Store) -> Vec<&str> {
        s.lists[0].items.iter().map(|t| t.text.as_str()).collect()
    }

    #[test]
    fn add_trims_and_rejects_blank() {
        let mut s = store();
        assert_eq!(s.add(0, "  four "), Some(3));
        assert_eq!(s.add(0, "   "), None);
        assert_eq!(s.add(9, "x"), None);
        assert_eq!(texts(&s)[3], "four");
    }

    #[test]
    fn toggle_edit_delete() {
        let mut s = store();
        assert!(s.toggle(0, 1));
        assert!(s.lists[0].items[1].done);
        assert!(!s.toggle(0, 9));
        assert!(s.edit(0, 0, " uno "));
        assert!(!s.edit(0, 0, "uno"), "unchanged text is a no-op");
        assert!(!s.edit(0, 0, " "), "blank edit rejected");
        assert_eq!(s.delete(0, 2).unwrap().text, "three");
        assert_eq!(texts(&s), ["uno", "two"]);
    }

    #[test]
    fn move_item_reorders() {
        let mut s = store();
        assert!(s.move_item(0, 0, 2));
        assert_eq!(texts(&s), ["two", "three", "one"]);
        assert!(!s.move_item(0, 1, 1));
        assert!(!s.move_item(0, 0, 7));
    }

    #[test]
    fn undo_redo_roundtrip() {
        let mut s = store();
        let base = s.lists.clone();
        s.delete(0, 0);
        s.toggle(0, 0);
        assert!(s.undo() && s.undo());
        assert_eq!(s.lists[0].items.len(), 3);
        assert!(s.redo());
        assert_eq!(s.lists[0].items.len(), 2);
        s.add(0, "new"); // new edit clears redo
        assert!(!s.can_redo());
        while s.undo() {}
        assert_ne!(s.lists, base); // `store()` adds were snapshots too: fully undone to empty
        assert_eq!(s.lists[0].items, vec![]);
    }

    #[test]
    fn drag_is_one_undo_step() {
        let mut s = store();
        let before = s.history.undo.len();
        s.begin_group();
        s.move_item_in_group(0, 0, 1);
        s.move_item_in_group(0, 1, 2);
        assert_eq!(s.history.undo.len(), before + 1);
        s.undo();
        assert_eq!(texts(&s), ["one", "two", "three"]);
    }

    #[test]
    fn move_list_reorders_and_undoes() {
        let mut s = store();
        s.add_list("B");
        s.add_list("C");
        let names = |s: &Store| s.lists.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
        assert!(s.move_list(0, 2));
        assert_eq!(names(&s), ["B", "C", "A"]);
        assert!(!s.move_list(1, 1) && !s.move_list(3, 0) && !s.move_list(0, 3));
        assert!(s.undo());
        assert_eq!(names(&s), ["A", "B", "C"]);
    }

    #[test]
    fn lists_keep_at_least_one() {
        let mut s = store();
        assert!(!s.delete_list(0));
        let i = s.add_list("B").unwrap();
        assert!(s.rename_list(i, "C"));
        assert!(s.delete_list(i));
        assert_eq!(s.lists.len(), 1);
    }

    #[test]
    fn save_load_roundtrip_and_corrupt() {
        let dir = std::env::temp_dir().join(format!("yayata-test-{}", std::process::id()));
        let p = dir.join("todos.json");
        let mut s = store();
        s.toggle(0, 0);
        s.save(&p).unwrap();
        let l = Store::load(&p).unwrap();
        assert_eq!(l.lists, s.lists);
        assert!(!l.can_undo(), "undo history is not persisted");
        fs::write(&p, "{ nope").unwrap();
        assert!(
            matches!(Store::load(&p), Err(StoreError::Corrupt { .. })),
            "corrupt file must not be silently replaced"
        );
        assert!(Store::load(&dir.join("missing.json")).is_ok());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_stores_get_an_inbox_and_empty_file_lists_too() {
        assert_eq!(Store::new(vec![]).lists.len(), 1);
        let dir = std::env::temp_dir().join(format!("yayata-empty-{}", std::process::id()));
        let p = dir.join("t.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&p, r#"{"lists":[]}"#).unwrap();
        assert_eq!(Store::load(&p).unwrap().lists[0].name, "Inbox");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn io_errors_are_typed_and_leave_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("yayata-ioerr-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let blocker = dir.join("sub");
        fs::write(&blocker, "x").unwrap();
        let s = store();
        assert!(matches!(
            s.save(&blocker.join("t.json")),
            Err(StoreError::Io { .. })
        ));
        // reading a directory as a file is an Io error, not "missing"
        assert!(matches!(Store::load(&dir), Err(StoreError::Io { .. })));
        // rename onto a directory fails after the temp file was written: it is cleaned up
        let target = dir.join("is_a_dir");
        fs::create_dir_all(&target).unwrap();
        assert!(s.save(&target).is_err());
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_operations_change_nothing() {
        let mut s = store();
        let before = s.lists.clone();
        assert_eq!(s.add_list("  "), None);
        assert!(!s.rename_list(0, " "));
        assert!(!s.rename_list(0, "A"), "same name is not a change");
        assert!(!s.rename_list(9, "Z"));
        assert!(!s.delete_list(9));
        assert_eq!(s.delete(0, 9), None);
        assert!(!s.move_item_in_group(0, 0, 0));
        assert_eq!(s.counts(9), (0, 0));
        assert_eq!(s.item(9, 0), None);
        assert_eq!(s.lists, before);
    }

    #[test]
    fn history_is_capped() {
        let mut s = Store::new(vec![List {
            name: "A".into(),
            items: vec![],
        }]);
        for i in 0..(UNDO_LIMIT + 20) {
            s.add(0, &format!("t{i}"));
        }
        let mut undone = 0;
        while s.undo() {
            undone += 1;
        }
        assert_eq!(undone, UNDO_LIMIT);
        assert_eq!(s.lists[0].items.len(), 20, "older changes cannot be undone");
    }

    #[test]
    fn sample_has_two_lists_and_rev_tracks_changes() {
        let mut s = Store::sample();
        assert_eq!(s.lists.len(), 2);
        let r = s.rev();
        s.toggle(0, 0);
        assert!(s.rev() > r);
    }
}
