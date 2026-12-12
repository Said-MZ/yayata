//! Core todo logic: lists, items, undo/redo and JSON persistence. No UI code here.
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, SystemTime},
};

/// One todo. Todos are stored as a flat outline: a todo's children follow it with a
/// greater `depth`. Files from before nesting have no `depth` and load as top-level todos.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    pub done: bool,
    /// Nesting level; 0 is top level.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: usize,
    /// Children are hidden. Only meaningful when the todo has children.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// Unique in the store and never reused while the todo exists. The command line addresses
    /// todos by it, since positions shift while the app is open. Older files get ids on load.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub id: u64,
    /// 0 (highest) to `MAX_PRIORITY`; None when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    /// Optional due date and time, in unix seconds (UTC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<i64>,
}

/// Lowest priority level (P7).
pub const MAX_PRIORITY: u8 = 7;

/// `items` is one group of siblings with their descendants (the first todo is a sibling).
fn sorted_siblings(items: Vec<Todo>, key: SortKey) -> Vec<Todo> {
    let base = items.first().map_or(0, |t| t.depth);
    let mut groups: Vec<Vec<Todo>> = vec![];
    for todo in items {
        match groups.last_mut() {
            Some(group) if todo.depth > base => group.push(todo),
            _ => groups.push(vec![todo]),
        }
    }
    groups.sort_by(|a, b| key.compare(&a[0], &b[0]));
    let mut out = vec![];
    for mut group in groups {
        let rest = group.split_off(1);
        out.append(&mut group);
        out.append(&mut sorted_siblings(rest, key));
    }
    out
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde's skip_serializing_if needs
fn is_zero<T: Default + PartialEq>(n: &T) -> bool {
    *n == T::default()
}

/// Declares the sort keys. A new key is one line: variant, label, and a comparison of two
/// todos. Equal todos keep their current order (the sort is stable).
macro_rules! sort_keys {
    ($($name:ident, $label:literal, $cmp:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum SortKey { $($name,)* }

        impl SortKey {
            pub const ALL: &'static [SortKey] = &[$(SortKey::$name,)*];

            #[must_use]
            pub fn label(self) -> &'static str {
                match self { $(SortKey::$name => $label,)* }
            }

            fn compare(self, a: &Todo, b: &Todo) -> Ordering {
                match self { $(SortKey::$name => ($cmp)(a, b),)* }
            }
        }
    };
}

sort_keys! {
    // P0 first, todos without a priority last
    Priority, "Priority", |a: &Todo, b: &Todo| {
        let rank = |t: &Todo| t.priority.map_or((true, 0), |p| (false, p));
        rank(a).cmp(&rank(b))
    };
    Name, "Name", |a: &Todo, b: &Todo| a.text.to_lowercase().cmp(&b.text.to_lowercase());
    // earliest due first, todos without a due date last
    Due, "Due date", |a: &Todo, b: &Todo| {
        let rank = |t: &Todo| t.due.map_or((true, 0), |d| (false, d));
        rank(a).cmp(&rank(b))
    };
    // open before done
    Status, "Status", |a: &Todo, b: &Todo| a.done.cmp(&b.done);
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    pub name: String,
    pub items: Vec<Todo>,
    /// "Keep sorted": the key the order is enforced by. None when the list is in manual order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<SortKey>,
}

impl List {
    fn named(name: &str) -> Self {
        List {
            name: name.into(),
            ..List::default()
        }
    }

    /// Sort every group of siblings by `key`; a todo's children always stay with it, under it.
    pub fn sort_by(&mut self, key: SortKey) {
        self.items = sorted_siblings(std::mem::take(&mut self.items), key);
    }

    /// Repair depths so no todo is nested deeper than one below the todo before it, and
    /// drop the fold flag from todos with no children (nothing could clear it later).
    fn normalize(&mut self) {
        let mut max = 0;
        for todo in &mut self.items {
            todo.priority = todo.priority.filter(|&p| p <= MAX_PRIORITY);
            todo.depth = todo.depth.min(max);
            max = todo.depth + 1;
        }
        for i in 0..self.items.len() {
            if !self.has_children(i) {
                self.items[i].collapsed = false;
            }
        }
    }

    /// Index one past the last descendant of todo `i`.
    #[must_use]
    pub fn subtree_end(&self, i: usize) -> usize {
        let depth = self.items[i].depth;
        let below = self.items[i + 1..].iter().take_while(|t| t.depth > depth);
        i + 1 + below.count()
    }

    #[must_use]
    pub fn has_children(&self, i: usize) -> bool {
        self.items
            .get(i + 1)
            .is_some_and(|next| next.depth > self.items[i].depth)
    }

    /// The todo `i` is nested under.
    #[must_use]
    pub fn parent(&self, i: usize) -> Option<usize> {
        let depth = self.items.get(i)?.depth;
        self.items[..i].iter().rposition(|t| t.depth < depth)
    }

    /// Todos shown on screen: those with no collapsed ancestor. `lifted` (a todo being
    /// dragged) shows as one row without its children.
    #[must_use]
    pub fn visible(&self, lifted: Option<usize>) -> Vec<usize> {
        let mut rows = vec![];
        let mut i = 0;
        while i < self.items.len() {
            rows.push(i);
            i = if self.items[i].collapsed || lifted == Some(i) {
                self.subtree_end(i)
            } else {
                i + 1
            };
        }
        rows
    }

    /// Where the subtree at `from` goes to sit next to the visible todo `to`: before it when
    /// `to` is above, after it (and after its children if they are shown) when below.
    /// The result is an index in the list without the subtree. None when `to` is inside it.
    #[must_use]
    pub fn gap_near(&self, from: usize, to: usize) -> Option<usize> {
        let end = self.subtree_end(from);
        if (from..end).contains(&to) {
            None
        } else if to < from {
            Some(to)
        } else {
            let after = if self.items[to].collapsed {
                self.subtree_end(to)
            } else {
                to + 1
            };
            Some(after - (end - from))
        }
    }

    /// Slide `gap` (a position in the list without the subtree at `from`) past todos nested
    /// deeper than `depth`, so a todo dragged across an open parent passes by at its own
    /// level instead of being pushed in. Slides back when moving `up`, forward otherwise.
    #[must_use]
    pub fn pass_by(&self, from: usize, mut gap: usize, depth: usize, up: bool) -> usize {
        let len = self.subtree_end(from) - from;
        let rest = self.items.len() - len;
        let original = |k: usize| if k < from { k } else { k + len };
        let deeper = |k: usize| self.items[original(k)].depth > depth;
        if up {
            while gap < rest && gap > 0 && deeper(gap) {
                gap -= 1;
            }
        } else {
            while gap < rest && deeper(gap) {
                gap += 1;
            }
        }
        gap
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("cannot access {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("file changed on disk, not overwritten")]
    Changed { path: PathBuf },
    #[error("{} is not valid todo data (not overwriting it): {source}", path.display())]
    Corrupt {
        path: PathBuf,
        source: serde_json::Error,
    },
}

/// Whether a move starts a new undo step or joins the one a drag already opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Undo {
    New,
    Join,
}

const UNDO_LIMIT: usize = 200;
const LOCK_WAIT: Duration = Duration::from_secs(5);

/// Exclusive lock on the data file's neighbour `<file>.lock`; released when dropped.
/// Everything that writes the data file takes it.
#[derive(Debug)]
pub struct Lock {
    _file: fs::File,
}

/// # Errors
/// Fails when the lock file cannot be created, or another process holds the lock for 5 s.
pub fn lock(path: &Path) -> Result<Lock, StoreError> {
    lock_for(path, LOCK_WAIT)
}

/// Like `lock`, with your own wait.
///
/// # Errors
/// Fails when the lock file cannot be created, or the lock stays taken for `wait`.
pub fn lock_for(path: &Path, wait: Duration) -> Result<Lock, StoreError> {
    let io_err = |source| StoreError::Io {
        path: path.into(),
        source,
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io_err)?;
    }
    let open = |suffix: &str| {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_file_name(name))
            .map_err(io_err)
    };
    let (turnstile, file) = (open(".lock.turn")?, open(".lock")?);
    // A blocked flock is not fair either: a back-to-back writer retakes the lock before a
    // waiter wakes. So everyone passes a turnstile first and holds it only until it owns the
    // lock; a waiter at the turnstile stops new writers, and the one writer inside finishes.
    // std has no lock timeout, so the blocking calls run on a thread and we wait for `wait`.
    // shortcut: a timed-out waiter thread stays parked until the lock frees, one per failed hold; cap them if a stuck holder shows up.
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let got = turnstile.lock().and_then(|()| file.lock()).map(|()| file);
        drop(turnstile);
        // After a timeout nobody listens: the failed send drops the file and frees the late lock.
        let _ = tx.send(got);
    });
    match rx.recv_timeout(wait) {
        Ok(Ok(file)) => Ok(Lock { _file: file }),
        Ok(Err(e)) => Err(io_err(e)),
        Err(_) => Err(io_err(io::Error::new(
            io::ErrorKind::TimedOut,
            "another yayata holds the lock",
        ))),
    }
}

/// When and how big the data file is; changes when another process writes it.
pub type Stamp = (SystemTime, u64);

#[must_use]
pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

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
    /// Highest id ever handed out, so a deleted todo's id is never given to a new one.
    #[serde(default, skip_serializing_if = "is_zero")]
    next_id: u64,
    #[serde(skip)]
    history: History,
    /// The file's stamp from before it was read (None: not loaded from a file, or no file yet).
    #[serde(skip)]
    loaded: Option<Stamp>,
}

impl Store {
    #[must_use]
    pub fn new(mut lists: Vec<List>) -> Self {
        if lists.is_empty() {
            lists.push(List::named("Inbox")); // the app always needs one list to show
        }
        let mut store = Store {
            lists,
            next_id: 0,
            history: History::default(),
            loaded: None,
        };
        store.tidy();
        store
    }

    /// Repair depths and give todos without an id one (ids are never reused within a store).
    fn tidy(&mut self) {
        self.lists.iter_mut().for_each(List::normalize);
        (0..self.lists.len()).for_each(|l| self.resort(l)); // a file edited by hand or by an older yayata
        let mut next = self.next_id.max(self.top_id());
        let todos = self.lists.iter_mut().flat_map(|l| &mut l.items);
        for todo in todos.filter(|t| t.id == 0) {
            next += 1;
            todo.id = next;
        }
        self.next_id = next;
    }

    fn top_id(&self) -> u64 {
        let todos = self.lists.iter().flat_map(|l| &l.items);
        todos.map(|t| t.id).max().unwrap_or(0)
    }

    /// A new id: above every id in use and every id handed out before.
    fn fresh_id(&mut self) -> u64 {
        self.next_id = self.next_id.max(self.top_id()) + 1;
        self.next_id
    }

    /// (list, index) of the todo with this id.
    #[must_use]
    pub fn locate(&self, id: u64) -> Option<(usize, usize)> {
        self.lists.iter().enumerate().find_map(|(l, list)| {
            let i = list.items.iter().position(|t| t.id == id)?;
            Some((l, i))
        })
    }

    /// First-run content that also teaches the mouse gestures.
    #[must_use]
    pub fn sample() -> Self {
        let todo = |text: &str, done| Todo {
            text: text.into(),
            done,
            ..Todo::default()
        };
        Store::new(vec![
            List {
                name: "Inbox".into(),
                items: vec![
                    todo("Click the checkbox to complete a todo", true),
                    todo("Double-click a todo to edit it", false),
                    todo("Drag the handle to reorder; drag it right to nest", false),
                    todo("Press u (or click Undo) after deleting", false),
                ],
                ..List::default()
            },
            List::named("Later"),
        ])
    }

    /// Load the store; a missing file gives the sample data.
    ///
    /// # Errors
    /// Fails on unreadable files and on corrupt JSON (which is never silently replaced).
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        Ok(Store::read(path)?.unwrap_or_else(Store::sample))
    }

    /// The store in the file, or None when there is no file.
    fn read(path: &Path) -> Result<Option<Self>, StoreError> {
        let seen = stamp(path); // before the read: a write after it is then noticed, not skipped
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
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
        store.tidy();
        store.loaded = seen;
        Ok(Some(store))
    }

    /// The file's stamp from just before this store was read from it.
    #[must_use]
    pub fn loaded_stamp(&self) -> Option<Stamp> {
        self.loaded
    }

    /// Like `load`, but a missing file gives an empty store (for the command line, which
    /// should not invent sample todos).
    ///
    /// # Errors
    /// Same as `load`.
    pub fn load_or_empty(path: &Path) -> Result<Self, StoreError> {
        Ok(Store::read(path)?.unwrap_or_else(|| Store::new(vec![])))
    }

    /// Read, change and write the file while holding its lock, so a change made by another
    /// process (the app, or another command) between the read and the write cannot be lost.
    /// Nothing is written when `change` fails.
    ///
    /// # Errors
    /// Fails when the file cannot be locked, read or written, or when `change` fails.
    pub fn update<T, E: From<StoreError>>(
        path: &Path,
        change: impl FnOnce(&mut Store) -> Result<T, E>,
    ) -> Result<T, E> {
        let _lock = lock(path)?;
        let mut store = Store::load_or_empty(path)?;
        let out = change(&mut store)?;
        store.write(path)?;
        Ok(out)
    }

    /// Save under the file lock.
    ///
    /// # Errors
    /// Fails when the lock or the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let _lock = lock(path)?;
        self.write(path)
    }

    /// Write via temp file + rename so a crash never leaves a half-written file. The caller
    /// holds the lock.
    ///
    /// # Errors
    /// Fails when the directory or file cannot be written.
    pub fn write(&self, path: &Path) -> Result<(), StoreError> {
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

    /// Put a keep-sorted list back in order. Every `Store` change calls it; only a caller of
    /// `move_subtree_free` needs to.
    pub fn resort(&mut self, list: usize) {
        if let Some(key) = self.lists[list].sort {
            self.lists[list].sort_by(key);
        }
    }

    /// The key a list is kept sorted by, if it is locked.
    #[must_use]
    pub fn locked(&self, list: usize) -> Option<SortKey> {
        self.lists.get(list)?.sort
    }

    /// Sort the list by `key` now. With `keep`, the order stays enforced afterwards and manual
    /// moves are refused. False (and no undo step) when nothing changes.
    pub fn sort_list(&mut self, list: usize, key: SortKey, keep: bool) -> bool {
        let Some(current) = self.lists.get(list) else {
            return false;
        };
        let mut sorted = current.clone();
        sorted.sort_by(key);
        sorted.sort = keep.then_some(key);
        if sorted == *current {
            return false;
        }
        self.snapshot();
        self.lists[list] = sorted;
        true
    }

    /// Go back to manual order, keeping the order as it is.
    pub fn unlock(&mut self, list: usize) -> bool {
        if self.locked(list).is_none() {
            return false;
        }
        self.snapshot();
        self.lists[list].sort = None;
        true
    }

    /// Returns the new item index, or None for blank text / bad list.
    pub fn add(&mut self, list: usize, text: &str) -> Option<usize> {
        let text = text.trim();
        if text.is_empty() || list >= self.lists.len() {
            return None;
        }
        self.snapshot();
        let id = self.fresh_id();
        let items = &mut self.lists[list].items;
        items.push(Todo {
            text: text.into(),
            id,
            ..Todo::default()
        });
        self.resort(list);
        self.lists[list].items.iter().position(|t| t.id == id)
    }

    pub fn toggle(&mut self, list: usize, i: usize) -> bool {
        if self.item(list, i).is_none() {
            return false;
        }
        self.snapshot();
        let todo = &mut self.lists[list].items[i];
        todo.done = !todo.done;
        self.resort(list);
        true
    }

    /// Check or uncheck; false when there is no such todo. Not a change when already so.
    pub fn set_done(&mut self, list: usize, i: usize, done: bool) -> bool {
        match self.item(list, i) {
            Some(todo) if todo.done != done => self.toggle(list, i),
            Some(_) => true,
            None => false,
        }
    }

    /// Move the todo and its children to the end of another list, at top level.
    pub fn move_to_list(&mut self, from: usize, i: usize, to: usize) -> bool {
        if from == to || to >= self.lists.len() || self.item(from, i).is_none() {
            return false;
        }
        self.snapshot();
        let source = &mut self.lists[from];
        let end = source.subtree_end(i);
        let base = source.items[i].depth;
        let mut block: Vec<Todo> = source.items.drain(i..end).collect();
        for todo in &mut block {
            todo.depth -= base;
        }
        self.lists[to].items.append(&mut block);
        self.resort(to);
        true
    }

    /// Set or clear a priority (levels above `MAX_PRIORITY` are refused); unchanged is not an
    /// undo step.
    pub fn set_priority(&mut self, list: usize, i: usize, priority: Option<u8>) -> bool {
        if priority.is_some_and(|p| p > MAX_PRIORITY) {
            return false;
        }
        match self.item(list, i) {
            Some(todo) if todo.priority != priority => {
                self.snapshot();
                self.lists[list].items[i].priority = priority;
                self.resort(list);
                true
            }
            Some(_) => true,
            None => false,
        }
    }

    /// Blank text is rejected (use delete instead); unchanged text is not an undo step.
    pub fn edit(&mut self, list: usize, i: usize, text: &str) -> bool {
        let text = text.trim();
        match self.item(list, i) {
            Some(todo) if !text.is_empty() && todo.text != text => {
                self.snapshot();
                self.lists[list].items[i].text = text.into();
                self.resort(list);
                true
            }
            _ => false,
        }
    }

    /// Set or clear the due date; unchanged is not an undo step.
    pub fn set_due(&mut self, list: usize, i: usize, due: Option<i64>) -> bool {
        match self.item(list, i) {
            Some(todo) if todo.due != due => {
                self.snapshot();
                self.lists[list].items[i].due = due;
                true
            }
            _ => false,
        }
    }

    /// Deletes the todo and its children; returns the todo itself.
    pub fn delete(&mut self, list: usize, i: usize) -> Option<Todo> {
        self.item(list, i)?;
        self.snapshot();
        let list = &mut self.lists[list];
        let end = list.subtree_end(i);
        let removed = list.items.drain(i..end).next();
        list.normalize(); // the parent may have lost its last child
        removed
    }

    /// Manual move; None when the list is kept sorted (see `move_subtree_free`).
    pub fn move_subtree(
        &mut self,
        list: usize,
        from: usize,
        gap: usize,
        depth: usize,
        undo: Undo,
    ) -> Option<usize> {
        if self.locked(list).is_some() {
            return None;
        }
        self.move_subtree_free(list, from, gap, depth, undo)
    }

    /// Move the todo at `from` with its children so it starts at index `gap` of the list
    /// without them, nested at `depth` (clamped to what its new neighbours allow). Opens
    /// the new parent. Returns the new index, or None when nothing changes. Ignores a
    /// keep-sorted lock, so the caller must `resort` (only `add --under` needs this).
    pub fn move_subtree_free(
        &mut self,
        list: usize,
        from: usize,
        gap: usize,
        depth: usize,
        undo: Undo,
    ) -> Option<usize> {
        let (end, depth) = self.plan_move(list, from, gap, depth)?;
        match undo {
            Undo::New => self.snapshot(),
            Undo::Join => self.history.rev += 1,
        }
        Some(self.relocate(list, (from, end), gap, depth))
    }

    #[must_use]
    pub fn can_move_subtree(&self, list: usize, from: usize, gap: usize, depth: usize) -> bool {
        self.plan_move(list, from, gap, depth).is_some()
    }

    /// (end of the subtree, depth after clamping), or None when the move is invalid or a no-op.
    fn plan_move(
        &self,
        list: usize,
        from: usize,
        gap: usize,
        depth: usize,
    ) -> Option<(usize, usize)> {
        let list = self.lists.get(list)?;
        let todos = &list.items;
        if from >= todos.len() {
            return None;
        }
        let end = list.subtree_end(from);
        let len = end - from;
        let rest = todos.len() - len;
        if gap > rest {
            return None;
        }
        let original = |k: usize| if k < from { k } else { k + len };
        let lowest = if gap < rest {
            todos[original(gap)].depth
        } else {
            0
        };
        let highest = if gap == 0 {
            0
        } else {
            todos[original(gap - 1)].depth + 1
        };
        let depth = depth.min(highest).max(lowest);
        (gap != from || depth != todos[from].depth).then_some((end, depth))
    }

    fn relocate(
        &mut self,
        list: usize,
        (from, end): (usize, usize),
        gap: usize,
        depth: usize,
    ) -> usize {
        let todos = &mut self.lists[list].items;
        let old = todos[from].depth;
        let mut block: Vec<Todo> = todos.drain(from..end).collect();
        for todo in &mut block {
            todo.depth = todo.depth - old + depth;
        }
        todos.splice(gap..gap, block);
        if let Some(parent) = todos[..gap].iter_mut().rev().find(|t| t.depth < depth) {
            parent.collapsed = false; // the todo must not vanish into a folded parent
        }
        self.lists[list].normalize(); // the old parent may have lost its last child
        gap
    }

    /// Nest the todo (with its children) under the todo before it, if that is a sibling.
    pub fn indent(&mut self, list: usize, i: usize) -> bool {
        let depth = self.item(list, i).map_or(0, |t| t.depth);
        self.move_subtree(list, i, i, depth + 1, Undo::New)
            .is_some()
    }

    /// Move the todo out of its parent, to just after the parent's subtree.
    pub fn outdent(&mut self, list: usize, i: usize) -> Option<usize> {
        let todos = self.lists.get(list)?;
        let depth = todos.items.get(i)?.depth;
        let parent = todos.parent(i)?;
        let gap = todos.subtree_end(parent) - (todos.subtree_end(i) - i);
        self.move_subtree(list, i, gap, depth - 1, Undo::New)
    }

    /// Swap the todo with its previous (`up`) or next sibling, keeping its level.
    pub fn move_sibling(&mut self, list: usize, i: usize, up: bool) -> Option<usize> {
        let todos = self.lists.get(list)?;
        let depth = todos.items.get(i)?.depth;
        let end = todos.subtree_end(i);
        let gap = if up {
            let before = todos.items[..i].iter().rposition(|t| t.depth <= depth)?;
            (todos.items[before].depth == depth).then_some(before)?
        } else {
            todos.items.get(end).filter(|t| t.depth == depth)?;
            todos.subtree_end(end) - (end - i)
        };
        self.move_subtree(list, i, gap, depth, Undo::New)
    }

    /// Fold or unfold the children of todo `i`. An undo step, so undo never mixes fold states.
    pub fn toggle_fold(&mut self, list: usize, i: usize) -> bool {
        if !self
            .lists
            .get(list)
            .is_some_and(|l| i < l.items.len() && l.has_children(i))
        {
            return false;
        }
        self.snapshot();
        let todo = &mut self.lists[list].items[i];
        todo.collapsed = !todo.collapsed;
        true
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
            ..List::default()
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
    fn priority_sets_clears_and_is_only_saved_when_set() {
        let mut s = store();
        assert!(s.lists[0].items[0].priority.is_none());
        assert!(
            !serde_json::to_string(&s.lists[0].items[0])
                .unwrap()
                .contains("priority")
        );
        for p in 0..=MAX_PRIORITY {
            assert!(s.set_priority(0, 0, Some(p)));
            assert_eq!(s.lists[0].items[0].priority, Some(p));
        }
        assert!(s.set_priority(0, 0, None));
        assert_eq!(s.lists[0].items[0].priority, None);
        assert!(!s.set_priority(0, 0, Some(8)), "above P7 is refused");
        s.set_priority(0, 0, Some(2));
        let json = serde_json::to_string(&s.lists[0].items[0]).unwrap();
        assert!(json.contains("\"priority\":2"));
        s.undo();
        assert_eq!(s.lists[0].items[0].priority, None);
        let mut bad: Todo =
            serde_json::from_str(r#"{"text":"x","done":false,"priority":9}"#).unwrap();
        let mut l = List::named("l");
        l.items.push(std::mem::take(&mut bad));
        l.normalize();
        assert_eq!(
            l.items[0].priority, None,
            "a hand-edited level above P7 is dropped"
        );
    }

    fn stree(spec: &[&str]) -> Store {
        let items = spec
            .iter()
            .map(|s| {
                let mut p = s.split(':');
                let text = p.next().unwrap().into();
                let depth = p.next().unwrap().parse().unwrap();
                let priority = p.next().map(|p| p.parse().unwrap());
                let done = p.next().is_some();
                Todo {
                    text,
                    done,
                    depth,
                    priority,
                    ..Todo::default()
                }
            })
            .collect();
        Store::new(vec![List {
            name: "T".into(),
            items,
            ..List::default()
        }])
    }

    #[test]
    fn sort_keys_order_and_ties_keep_the_current_order() {
        // text:depth:priority[:done]
        let mut s = stree(&["c:0:2", "a:0", "b:0:0", "d:0:2", "e:0"]);
        assert!(s.sort_list(0, SortKey::Priority, false));
        assert_eq!(
            sshape(&s),
            ["b:0", "c:0", "d:0", "a:0", "e:0"],
            "P0 first, none last, ties stable"
        );
        let mut s = stree(&["b:0", "A:0", "c:0"]);
        s.sort_list(0, SortKey::Name, false);
        assert_eq!(sshape(&s), ["A:0", "b:0", "c:0"], "case-insensitive");
        let mut s = stree(&["x:0:5:d", "y:0", "z:0:5:d", "w:0"]);
        s.sort_list(0, SortKey::Status, false);
        assert_eq!(
            sshape(&s),
            ["y:0", "w:0", "x:0", "z:0"],
            "open first, ties stable"
        );
        assert!(
            !s.sort_list(0, SortKey::Status, false),
            "already sorted is not a change"
        );
        assert_eq!(s.locked(0), None, "sort once does not lock");
    }

    #[test]
    fn due_sort_puts_earliest_first_and_undated_last() {
        let mut s = stree(&["late:0", "none:0", "soon:0", "none2:0", "kid:1"]);
        for (i, due) in [(0, Some(200)), (2, Some(100)), (4, Some(1))] {
            s.lists[0].items[i].due = due;
        }
        assert!(s.sort_list(0, SortKey::Due, false));
        assert_eq!(
            sshape(&s),
            ["soon:0", "late:0", "none:0", "none2:0", "kid:1"],
            "earliest first, none last in order, the child stays under its parent none2"
        );
    }

    #[test]
    fn nested_todos_sort_per_sibling_group_and_children_stay_under_their_parent() {
        let mut s = stree(&["b:0", "z:1", "y:1", "a:0", "q:1", "p:2", "o:2"]);
        s.sort_list(0, SortKey::Name, false);
        assert_eq!(
            sshape(&s),
            ["a:0", "q:1", "o:2", "p:2", "b:0", "y:1", "z:1"]
        );
    }

    #[test]
    fn keep_sorted_orders_new_edited_and_checked_todos_and_refuses_manual_moves() {
        let mut s = stree(&["b:0", "d:0"]);
        s.sort_list(0, SortKey::Name, true);
        assert_eq!(s.locked(0), Some(SortKey::Name));
        let i = s.add(0, "c").unwrap();
        assert_eq!(
            (i, sshape(&s)),
            (1, ["b:0", "c:0", "d:0"].map(String::from).to_vec())
        );
        s.edit(0, 0, "e");
        assert_eq!(sshape(&s), ["c:0", "d:0", "e:0"]);
        assert!(s.move_sibling(0, 0, false).is_none());
        assert!(!s.indent(0, 1));
        assert!(s.outdent(0, 1).is_none());
        assert!(s.move_subtree(0, 0, 2, 0, Undo::New).is_none());
        assert_eq!(sshape(&s), ["c:0", "d:0", "e:0"]);
        s.sort_list(0, SortKey::Status, true);
        s.toggle(0, 0);
        assert_eq!(
            sshape(&s),
            ["d:0", "e:0", "c:0"],
            "a checked todo drops below the open ones"
        );
        s.sort_list(0, SortKey::Priority, true);
        s.set_priority(0, 2, Some(1));
        assert_eq!(
            s.lists[0].items[0].text, "c",
            "the new P1 jumps to the front"
        );
        let json = serde_json::to_string(&s.lists[0]).unwrap();
        assert!(json.contains("\"sort\":\"priority\""), "{json}");
        assert!(s.unlock(0));
        assert!(s.move_sibling(0, 0, false).is_some(), "manual again");
        assert!(!serde_json::to_string(&s.lists[0]).unwrap().contains("sort"));
    }

    #[test]
    fn undo_restores_order_and_lock_together_and_a_moved_todo_lands_sorted() {
        let mut s = stree(&["b:0", "a:0"]);
        s.sort_list(0, SortKey::Name, true);
        s.undo();
        assert_eq!(
            (sshape(&s), s.locked(0)),
            (["b:0", "a:0"].map(String::from).to_vec(), None)
        );
        s.sort_list(0, SortKey::Name, true);
        s.add_list("Other");
        s.add(1, "zed");
        s.add(1, "aaa");
        s.move_to_list(1, 1, 0);
        assert_eq!(sshape(&s)[0], "a:0");
        assert_eq!(s.lists[0].items[0].text, "a");
        assert_eq!(
            s.lists[0].items[1].text, "aaa",
            "joined the locked list in sorted place"
        );
    }

    #[test]
    fn a_file_with_a_locked_list_out_of_order_is_sorted_on_load() {
        let json = r#"{"lists":[{"name":"L","sort":"name","items":[{"text":"b","done":false},{"text":"a","done":false}]}]}"#;
        let mut store: Store = serde_json::from_str(json).unwrap();
        store.tidy();
        assert_eq!(sshape(&store), ["a:0", "b:0"]);
    }

    fn sshape(s: &Store) -> Vec<String> {
        s.lists[0]
            .items
            .iter()
            .map(|t| format!("{}:{}", t.text, t.depth))
            .collect()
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
    fn set_due_is_undoable_and_skipped_in_json_when_none() {
        let mut s = store();
        assert!(s.set_due(0, 1, Some(1_800_000_000)));
        assert!(
            !s.set_due(0, 1, Some(1_800_000_000)),
            "unchanged is a no-op"
        );
        assert!(!s.set_due(0, 9, None));
        let json = serde_json::to_string(&s.lists[0].items[1]).unwrap();
        assert!(json.contains("\"due\":1800000000"));
        assert!(
            !serde_json::to_string(&s.lists[0].items[0])
                .unwrap()
                .contains("due")
        );
        assert!(s.set_due(0, 1, None), "clearing is a change");
        assert!(s.undo());
        assert_eq!(s.lists[0].items[1].due, Some(1_800_000_000));
    }

    #[test]
    fn move_subtree_reorders_flat_todos() {
        let mut s = store();
        assert_eq!(s.move_subtree(0, 0, 2, 0, Undo::New), Some(2));
        assert_eq!(texts(&s), ["two", "three", "one"]);
        assert_eq!(
            s.move_subtree(0, 1, 1, 0, Undo::New),
            None,
            "same place is no change"
        );
        assert_eq!(s.move_subtree(0, 0, 7, 0, Undo::New), None);
        assert_eq!(s.move_subtree(0, 7, 0, 0, Undo::New), None);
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
        s.move_subtree(0, 0, 1, 0, Undo::New);
        s.move_subtree(0, 1, 2, 0, Undo::Join);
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
        assert_eq!(s.move_subtree(0, 0, 0, 0, Undo::Join), None);
        assert_eq!(s.counts(9), (0, 0));
        assert_eq!(s.item(9, 0), None);
        assert_eq!(s.lists, before);
    }

    #[test]
    fn history_is_capped() {
        let mut s = Store::new(vec![List {
            name: "A".into(),
            items: vec![],
            ..List::default()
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

    /// A tree from "name:depth" pairs, e.g. `tree(&["a:0", "b:1"])`.
    fn tree(spec: &[&str]) -> Store {
        let items = spec
            .iter()
            .map(|s| {
                let (text, depth) = s.split_once(':').unwrap();
                Todo {
                    text: text.into(),
                    depth: depth.parse().unwrap(),
                    ..Todo::default()
                }
            })
            .collect();
        Store::new(vec![List {
            name: "T".into(),
            items,
            ..List::default()
        }])
    }
    fn shape(s: &Store) -> Vec<String> {
        s.lists[0]
            .items
            .iter()
            .map(|t| format!("{}:{}", t.text, t.depth))
            .collect()
    }

    #[test]
    fn indent_nests_under_the_previous_sibling_with_its_children() {
        let mut s = tree(&["a:0", "b:0", "c:1", "d:0"]);
        assert!(s.indent(0, 1));
        assert_eq!(shape(&s), ["a:0", "b:1", "c:2", "d:0"]);
        assert!(!s.indent(0, 1), "already the first child of a");
        assert!(!s.indent(0, 0), "nothing above to nest under");
        assert!(s.undo());
        assert_eq!(shape(&s), ["a:0", "b:0", "c:1", "d:0"]);
    }

    #[test]
    fn outdent_moves_after_the_parents_subtree() {
        let mut s = tree(&["a:0", "b:1", "c:1", "d:2", "e:0"]);
        assert_eq!(
            s.outdent(0, 1),
            Some(3),
            "b leaves a, after a's other children"
        );
        assert_eq!(shape(&s), ["a:0", "c:1", "d:2", "b:0", "e:0"]);
        assert_eq!(
            s.outdent(0, 1),
            Some(1),
            "last child: c stays put and takes d"
        );
        assert_eq!(shape(&s), ["a:0", "c:0", "d:1", "b:0", "e:0"]);
        assert_eq!(s.outdent(0, 0), None, "top level stays");
    }

    #[test]
    fn moving_a_parent_takes_its_children_and_drops_clamp_the_depth() {
        let mut s = tree(&["a:0", "b:1", "c:0", "d:0"]);
        // a (with b) goes after d; depth 3 is clamped to what d allows (1 at most)
        assert_eq!(s.move_subtree(0, 0, 2, 3, Undo::New), Some(2));
        assert_eq!(shape(&s), ["c:0", "d:0", "a:1", "b:2"]);
        // a cannot sit at the top under nothing
        assert_eq!(s.move_subtree(0, 2, 0, 5, Undo::New), Some(0));
        assert_eq!(shape(&s), ["a:0", "b:1", "c:0", "d:0"]);
    }

    #[test]
    fn moving_into_a_folded_parent_unfolds_it() {
        let mut s = tree(&["a:0", "b:1", "c:0"]);
        assert!(s.toggle_fold(0, 0));
        assert!(s.lists[0].items[0].collapsed);
        assert_eq!(s.move_subtree(0, 2, 2, 1, Undo::New), Some(2));
        assert!(!s.lists[0].items[0].collapsed);
        assert_eq!(shape(&s), ["a:0", "b:1", "c:1"]);
    }

    #[test]
    fn siblings_swap_with_their_subtrees() {
        let mut s = tree(&["a:0", "b:1", "c:0", "d:1", "e:1"]);
        assert_eq!(s.move_sibling(0, 2, true), Some(0));
        assert_eq!(shape(&s), ["c:0", "d:1", "e:1", "a:0", "b:1"]);
        assert_eq!(s.move_sibling(0, 0, false), Some(2));
        assert_eq!(shape(&s), ["a:0", "b:1", "c:0", "d:1", "e:1"]);
        assert_eq!(
            s.move_sibling(0, 3, true),
            None,
            "d is the first child of c"
        );
        assert_eq!(
            s.move_sibling(0, 4, false),
            None,
            "e is the last child of c"
        );
        assert_eq!(s.move_sibling(0, 2, false), None);
    }

    #[test]
    fn delete_removes_children_and_fold_needs_children() {
        let mut s = tree(&["a:0", "b:1", "c:2", "d:0"]);
        assert!(!s.toggle_fold(0, 3) && !s.toggle_fold(0, 9) && !s.toggle_fold(5, 0));
        assert_eq!(s.delete(0, 1).unwrap().text, "b");
        assert_eq!(shape(&s), ["a:0", "d:0"]);
        assert!(s.undo());
        assert_eq!(s.lists[0].items.len(), 4);
    }

    #[test]
    fn visible_hides_folded_and_lifted_children() {
        let mut s = tree(&["a:0", "b:1", "c:0", "d:1"]);
        assert_eq!(s.lists[0].visible(None), [0, 1, 2, 3]);
        assert_eq!(s.lists[0].visible(Some(2)), [0, 1, 2]);
        s.toggle_fold(0, 0);
        assert_eq!(s.lists[0].visible(None), [0, 2, 3]);
    }

    #[test]
    fn gap_near_puts_the_subtree_before_or_after_the_target() {
        let s = tree(&["a:0", "b:1", "c:0", "d:0"]);
        let l = &s.lists[0];
        assert_eq!(l.gap_near(2, 0), Some(0));
        assert_eq!(l.gap_near(0, 3), Some(2), "after d, once a and b are gone");
        assert_eq!(l.gap_near(0, 1), None, "inside its own subtree");
        assert_eq!(l.parent(1), Some(0));
        assert_eq!(l.parent(0), None);
    }

    #[test]
    fn flat_files_load_as_top_level_and_bad_depths_are_repaired() {
        let dir = std::env::temp_dir().join(format!("yayata-nest-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.json");
        let old = r#"{"lists":[{"name":"A","items":[{"text":"x","done":true},{"text":"y","done":false}]}]}"#;
        fs::write(&p, old).unwrap();
        let s = Store::load(&p).unwrap();
        assert!(
            s.lists[0]
                .items
                .iter()
                .all(|t| t.depth == 0 && !t.collapsed)
        );
        let kept: Vec<_> = s.lists[0]
            .items
            .iter()
            .map(|t| (&*t.text, t.done))
            .collect();
        assert_eq!(kept, [("x", true), ("y", false)]);
        s.save(&p).unwrap();
        let again: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(
            again,
            // the old file gains only ids; nothing else changes
            serde_json::from_str::<serde_json::Value>(
                &old.replace(r#"{"lists""#, r#"{"next_id":2,"lists""#)
                    .replace(r#""done":true"#, r#""done":true,"id":1"#)
                    .replace(r#""done":false"#, r#""done":false,"id":2"#)
            )
            .unwrap()
        );
        let skewed = r#"{"lists":[{"name":"A","items":[{"text":"x","done":false,"depth":3},{"text":"y","done":false,"depth":9}]}]}"#;
        fs::write(&p, skewed).unwrap();
        assert_eq!(shape(&Store::load(&p).unwrap()), ["x:0", "y:1"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn fold_is_an_undo_step_and_clears_redo() {
        let mut s = tree(&["a:0", "b:1"]);
        s.toggle(0, 1);
        s.undo();
        assert!(s.can_redo());
        assert!(s.toggle_fold(0, 0));
        assert!(s.lists[0].items[0].collapsed);
        assert!(!s.can_redo(), "a fold is a new edit");
        s.toggle(0, 1); // a later edit...
        s.undo(); // ...undone
        assert!(s.lists[0].items[0].collapsed, "keeps the fold");
        s.undo();
        assert!(!s.lists[0].items[0].collapsed, "undoes the fold");
        assert!(!s.toggle_fold(0, 1), "a todo with no children cannot fold");
    }

    #[test]
    fn a_parent_that_loses_its_last_child_unfolds() {
        let mut s = tree(&["a:0", "b:1"]);
        s.toggle_fold(0, 0);
        s.delete(0, 1);
        assert!(!s.lists[0].items[0].collapsed, "after delete");

        let mut s = tree(&["a:0", "b:1", "c:0"]);
        s.toggle_fold(0, 0);
        s.move_subtree(0, 1, 2, 0, Undo::New); // b leaves a for the end
        assert!(!s.lists[0].items[0].collapsed, "after move");

        let mut s = tree(&["a:0", "b:1"]);
        s.lists[0].items[0].collapsed = true;
        s.lists[0].items.remove(1); // a stale flag from a file edited by hand
        let s = Store::new(s.lists);
        assert!(!s.lists[0].items[0].collapsed, "after load");
    }

    #[test]
    fn pass_by_slides_the_gap_over_an_open_parent() {
        let s = tree(&["x:0", "a:0", "b:1", "c:1", "d:0"]);
        let l = &s.lists[0];
        // x dragged down onto a: first-child slot (1) slides after a's children (3)
        assert_eq!(l.pass_by(0, 1, 0, false), 3);
        assert_eq!(
            l.pass_by(0, 1, 1, false),
            1,
            "nesting asked for: stays inside"
        );
        // d dragged up onto c: gap before c (2) slides back to before a (1)
        assert_eq!(l.pass_by(4, 3, 0, true), 1);
        assert_eq!(l.pass_by(4, 0, 0, true), 0);
    }

    #[test]
    fn ids_are_assigned_kept_and_never_reused_while_todos_exist() {
        let mut s = tree(&["a:0", "b:0"]);
        assert_eq!(s.locate(2), Some((0, 1)));
        s.move_subtree(0, 1, 0, 0, Undo::New);
        assert_eq!(s.locate(2), Some((0, 0)), "ids follow the todo");
        let i = s.add(0, "c").unwrap();
        assert_eq!(s.lists[0].items[i].id, 3);
        assert_eq!(s.locate(9), None);
    }

    #[test]
    fn set_done_is_idempotent_and_move_to_list_flattens_the_subtree() {
        let mut s = tree(&["a:0", "b:1", "c:2", "d:0"]);
        s.add_list("Other");
        assert!(s.set_done(0, 0, true) && s.set_done(0, 0, true));
        assert!(s.lists[0].items[0].done);
        assert!(!s.set_done(0, 9, true));
        assert!(s.move_to_list(0, 1, 1));
        assert_eq!(shape(&s), ["a:0", "d:0"]);
        let moved: Vec<_> = s.lists[1]
            .items
            .iter()
            .map(|t| (t.text.as_str(), t.depth))
            .collect();
        assert_eq!(moved, [("b", 0), ("c", 1)]);
        assert!(!s.move_to_list(0, 0, 0) && !s.move_to_list(0, 0, 5) && !s.move_to_list(0, 9, 1));
    }

    #[test]
    fn update_is_locked_atomic_and_skips_the_write_on_error() {
        let dir = std::env::temp_dir().join(format!("yayata-upd-{}", std::process::id()));
        let p = dir.join("t.json");
        assert_eq!(Store::load_or_empty(&p).unwrap().lists[0].name, "Inbox");
        let id = Store::update(&p, |s| {
            Ok::<_, StoreError>(s.add(0, "x").map(|i| s.lists[0].items[i].id))
        })
        .unwrap();
        assert_eq!(id, Some(1));
        let failed = Store::update(&p, |s| {
            s.add(0, "y");
            Err::<(), _>(StoreError::Changed { path: p.clone() })
        });
        assert!(failed.is_err());
        assert_eq!(
            Store::load(&p).unwrap().lists[0].items.len(),
            1,
            "failed change is not written"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_held_lock_blocks_others_until_released() {
        let dir = std::env::temp_dir().join(format!("yayata-lock-{}", std::process::id()));
        let p = dir.join("t.json");
        let held = lock(&p).unwrap();
        let err = lock_for(&p, Duration::from_millis(60)).unwrap_err();
        assert!(
            matches!(&err, StoreError::Io { source, .. } if source.kind() == io::ErrorKind::TimedOut),
            "{err}"
        );
        drop(held);
        assert!(lock_for(&p, Duration::from_millis(60)).is_ok());
        let blocked = dir.join("file");
        fs::write(&blocked, "x").unwrap();
        assert!(
            lock(&blocked.join("t.json")).is_err(),
            "no directory to hold the lock file"
        );
        assert!(
            StoreError::Changed { path: p }
                .to_string()
                .contains("changed on disk")
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_waiter_gets_the_lock_from_a_back_to_back_writer() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::Instant;
        let dir = std::env::temp_dir().join(format!("yayata-stress-{}", std::process::id()));
        let p = dir.join("t.json");
        fs::create_dir_all(&dir).unwrap();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let writer = {
            let (p, stop) = (p.clone(), stop.clone());
            std::thread::spawn(move || {
                // A CLI that keeps its lock files open: same protocol as `lock_for`, no reopen gap.
                let open = |n: &str| {
                    fs::File::options()
                        .create(true)
                        .write(true)
                        .truncate(false)
                        .open(p.with_file_name(n))
                        .unwrap()
                };
                let (turn, main) = (open("t.json.lock.turn"), open("t.json.lock"));
                while !stop.load(Ordering::Relaxed) {
                    turn.lock().unwrap();
                    main.lock().unwrap();
                    turn.unlock().unwrap();
                    let t = Instant::now();
                    while t.elapsed() < Duration::from_micros(200) {} // a CLI write
                    main.unlock().unwrap();
                }
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        let starved = (0..20).find_map(|n| {
            let got = lock_for(&p, Duration::from_millis(50));
            got.err().map(|e| format!("waiter {n} starved: {e}"))
        });
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();
        let _ = fs::remove_dir_all(dir);
        assert_eq!(starved, None);
    }
}
