//! Core todo logic: lists, items, undo/redo and JSON persistence. No UI code here.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct List {
    pub name: String,
    pub items: Vec<Todo>,
}

const UNDO_LIMIT: usize = 200;

/// All lists plus snapshot-based undo/redo (snapshots are small; simplicity wins).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Store {
    pub lists: Vec<List>,
    #[serde(skip)]
    undo: Vec<Vec<List>>,
    #[serde(skip)]
    redo: Vec<Vec<List>>,
    /// Bumped on every change so the app knows when to save.
    #[serde(skip)]
    pub rev: u64,
}

impl Store {
    pub fn new(lists: Vec<List>) -> Self {
        Store {
            lists,
            undo: vec![],
            redo: vec![],
            rev: 0,
        }
    }

    /// First-run content that also teaches the mouse gestures.
    pub fn sample() -> Self {
        let t = |s: &str, done| Todo {
            text: s.into(),
            done,
        };
        Store::new(vec![
            List {
                name: "Inbox".into(),
                items: vec![
                    t("Click the checkbox to complete a todo", true),
                    t("Double-click a todo to edit it", false),
                    t("Drag the handle to reorder", false),
                    t("Press u (or click Undo) after deleting", false),
                ],
            },
            List {
                name: "Later".into(),
                items: vec![],
            },
        ])
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(s) => {
                let mut st: Store = serde_json::from_str(&s).map_err(|e| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("{}: {e}", path.display()),
                    )
                })?;
                if st.lists.is_empty() {
                    st.lists.push(List {
                        name: "Inbox".into(),
                        items: vec![],
                    });
                }
                Ok(st)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Store::sample()),
            Err(e) => Err(e),
        }
    }

    /// Write via temp file + rename so a crash never leaves a half-written file.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        fs::rename(tmp, path)
    }

    fn snapshot(&mut self) {
        self.rev += 1;
        self.undo.push(self.lists.clone());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.rev += 1;
        self.redo.push(std::mem::replace(&mut self.lists, prev));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.rev += 1;
        self.undo.push(std::mem::replace(&mut self.lists, next));
        true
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
        let t = &mut self.lists[list].items[i];
        t.done = !t.done;
        true
    }

    /// Blank text is rejected (use delete instead); unchanged text is not an undo step.
    pub fn edit(&mut self, list: usize, i: usize, text: &str) -> bool {
        let text = text.trim();
        match self.item(list, i) {
            Some(t) if !text.is_empty() && t.text != text => {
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

    /// Move item `from` to position `to`. `snap` false lets a drag be one undo step.
    pub fn move_item(&mut self, list: usize, from: usize, to: usize, snap: bool) -> bool {
        let n = self.lists.get(list).map_or(0, |l| l.items.len());
        if from >= n || to >= n || from == to {
            return false;
        }
        if snap {
            self.snapshot();
        }
        self.rev += 1;
        let items = &mut self.lists[list].items;
        let t = items.remove(from);
        items.insert(to, t);
        true
    }

    /// Public so a drag can take one snapshot up front.
    pub fn begin_group(&mut self) {
        self.snapshot();
    }

    pub fn add_list(&mut self, name: &str) -> Option<usize> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        self.snapshot();
        self.lists.push(List {
            name: name.into(),
            items: vec![],
        });
        Some(self.lists.len() - 1)
    }

    pub fn rename_list(&mut self, list: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || list >= self.lists.len() || self.lists[list].name == name {
            return false;
        }
        self.snapshot();
        self.lists[list].name = name.into();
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

    pub fn item(&self, list: usize, i: usize) -> Option<&Todo> {
        self.lists.get(list)?.items.get(i)
    }

    /// (done, total) for one list.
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
        assert!(s.move_item(0, 0, 2, true));
        assert_eq!(texts(&s), ["two", "three", "one"]);
        assert!(!s.move_item(0, 1, 1, true));
        assert!(!s.move_item(0, 0, 7, true));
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
        assert!(s.lists[0].items.is_empty());
    }

    #[test]
    fn drag_is_one_undo_step() {
        let mut s = store();
        let before = s.undo.len();
        s.begin_group();
        s.move_item(0, 0, 1, false);
        s.move_item(0, 1, 2, false);
        assert_eq!(s.undo.len(), before + 1);
        s.undo();
        assert_eq!(texts(&s), ["one", "two", "three"]);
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
            Store::load(&p).is_err(),
            "corrupt file must not be silently replaced"
        );
        assert!(Store::load(&dir.join("missing.json")).is_ok());
        let _ = fs::remove_dir_all(dir);
    }
}
