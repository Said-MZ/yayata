//! App state. Input handling lives in `mouse` and `keys`; drawing lives in `ui`.
mod edit;
mod hit;
mod keys;
mod menu;
mod mouse;

pub use edit::{Edit, EditKind, Window};
pub use hit::{Button, HitMap, Target};
pub use menu::MenuEntry;

use crate::{
    config::{Config, DueView, THEMES},
    model::{self, SortKey, Stamp, Store, StoreError},
};
use ratatui::{
    crossterm::event::{Event, KeyEventKind, MouseEventKind},
    layout::Rect,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// A delete that waits for the user to confirm it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    Todo(usize),
    List(usize),
}

/// A row of the sort menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortRow {
    /// Reorder now; manual order stays free afterwards.
    Once(SortKey),
    /// Reorder now and keep the order enforced.
    Keep(SortKey),
    Unlock,
}

impl SortRow {
    /// The menu for a list: every key once, every key kept, and Unlock when the list is locked.
    #[must_use]
    pub fn all(locked: bool) -> Vec<SortRow> {
        let keys = SortKey::ALL.iter().copied();
        let once = keys.clone().map(SortRow::Once);
        let keep = keys.map(SortRow::Keep);
        once.chain(keep)
            .chain(locked.then_some(SortRow::Unlock))
            .collect()
    }

    #[must_use]
    pub fn label(self) -> String {
        match self {
            SortRow::Once(k) => format!("Sort once by {}", k.label()),
            SortRow::Keep(k) => format!("Keep sorted by {}", k.label()),
            SortRow::Unlock => "Unlock (manual order)".into(),
        }
    }
}

/// An open row menu: which todo, the highlighted line, and where the pointer was.
#[derive(Clone, Debug)]
pub struct RowMenu {
    pub todo: usize,
    pub at: usize,
    /// Showing the lists to move the todo to.
    pub lists: bool,
    pub pos: (u16, u16),
}

/// What an open delete prompt is about, by identity, to survive a reload.
enum Ask {
    Todo(u64),
    List(String),
}

/// What the user is on, by identity, so a reload can find it again.
struct Anchor {
    sel: Option<u64>,
    list: String,
    asked: Option<Ask>,
}

/// What an open inline edit is about, by identity.
enum EditTarget {
    Todo(u64),
    List(String),
    Nothing,
}

/// How long an event waits for a busy writer before it goes on without the lock.
const HOLD_WAIT: Duration = Duration::from_secs(2);

const FLASH_TIME: Duration = Duration::from_secs(5);

/// A short feedback message for the status line.
#[derive(Clone, Debug)]
pub struct Flash {
    pub text: String,
    at: Instant,
}

impl Flash {
    #[must_use]
    pub fn is_fresh(&self) -> bool {
        self.at.elapsed() < FLASH_TIME
    }
}

/// Which part of the todo list is on screen.
#[derive(Clone, Debug, Default)]
pub struct Viewport {
    /// Screen rect of the rows (set by `ui` every frame).
    pub rows: Rect,
    /// First visible row (todos, then the "add" row).
    pub offset: usize,
    /// Blank screen lines before each row (todos, then the "add" row); a missing entry is 0.
    pub gaps: Vec<u16>,
}

impl Viewport {
    fn height(&self) -> usize {
        usize::from(self.rows.height).max(1)
    }

    /// Blank lines drawn before `row`.
    #[must_use]
    pub fn gap(&self, row: usize) -> usize {
        self.gaps.get(row).map_or(0, |&g| usize::from(g))
    }

    /// Screen lines from the top of row `from` to the bottom of row `to`.
    fn span(&self, from: usize, to: usize) -> usize {
        (from..=to)
            .map(|r| 1 + if r > from { self.gap(r) } else { 0 })
            .sum()
    }

    /// Smallest offset that still fits row `last` at the bottom of the viewport.
    fn first_fitting(&self, last: usize) -> usize {
        let (mut top, mut lines) = (last, 1);
        while top > 0 && lines + self.gap(top) < self.height() {
            lines += self.gap(top) + 1;
            top -= 1;
        }
        top
    }

    /// Scroll just enough to show `row`.
    fn show_row(&mut self, row: usize) {
        self.offset = if row < self.offset {
            row
        } else {
            self.offset.max(self.first_fitting(row))
        };
    }

    /// Largest offset that still fills the viewport with the last of `total` rows at the bottom.
    #[must_use]
    pub fn max_offset(&self, total: usize) -> usize {
        self.first_fitting(total.saturating_sub(1))
    }

    /// Keep the offset valid for `total` rows (after a resize or delete).
    pub fn clamp_offset(&mut self, total: usize) {
        self.offset = self.offset.min(self.max_offset(total));
    }

    /// Screen line (from the top of the rows) of row `row`, if it is fully on screen.
    #[must_use]
    pub fn line_of(&self, row: usize) -> Option<u16> {
        let line = self.span(self.offset, row).checked_sub(1)?;
        (row >= self.offset && line < self.height()).then(|| u16::try_from(line).unwrap_or(0))
    }

    /// Rows of `total` visible from the offset, with the screen line each one starts on.
    pub fn visible_rows(&self, total: usize) -> impl Iterator<Item = (usize, u16)> {
        let mut line = 0;
        (self.offset..total)
            .map(move |row| {
                line += if row > self.offset {
                    self.gap(row) + 1
                } else {
                    1
                };
                (row, line - 1)
            })
            .take_while(|&(_, line)| line < self.height())
            .map(|(row, line)| (row, u16::try_from(line).unwrap_or(0)))
    }

    fn scroll_up(&mut self, step: usize, total: usize) {
        self.offset = self.offset.saturating_sub(step);
        self.clamp_offset(total);
    }

    fn scroll_down(&mut self, step: usize, total: usize) {
        self.offset += step;
        self.clamp_offset(total);
    }

    /// Dragging past the top or bottom edge scrolls one row.
    fn autoscroll(&mut self, y: u16, todos: usize) {
        if y < self.rows.y {
            self.offset = self.offset.saturating_sub(1);
        } else if y >= self.rows.bottom() && self.span(self.offset, todos) > self.height() {
            self.offset += 1;
        }
    }

    /// Row index under screen line `y`, clamped into the viewport; a blank line belongs to the
    /// row above it.
    fn row_at(&self, y: u16) -> usize {
        let line = usize::from(
            y.saturating_sub(self.rows.y)
                .min(self.rows.height.saturating_sub(1)),
        );
        let last = self.gaps.len().saturating_sub(1).max(self.offset);
        let mut row = self.offset;
        while row < last && self.span(self.offset, row + 1) - 1 <= line {
            row += 1;
        }
        row
    }

    fn is_outside(&self, y: u16) -> bool {
        y < self.rows.y || y >= self.rows.bottom()
    }
}

/// What the last frame learned about the screen; `App::apply` stores it for input handling.
#[derive(Debug)]
pub struct Feedback {
    pub view: Viewport,
    pub hits: HitMap,
    pub edit_pos: Option<(u16, usize)>,
}

/// Screen columns per nesting level; dragging sideways by this much nests or outdents.
pub const INDENT: u16 = 2;

/// Columns of sideways travel before the depth changes at all, so a wobble never re-nests.
const DEAD_ZONE: u16 = 2;

/// An active mouse drag that moves a todo (and its children) up, down, in or out.
#[derive(Clone, Copy, Debug)]
struct Drag {
    moved: bool,
    /// Last pointer row from a real drag event; None until the pointer has moved.
    y: Option<u16>,
    /// Last pointer column, and the column and depth where the drag started.
    col: u16,
    start_col: u16,
    start_depth: usize,
    /// Where the todo was when picked up, so a cancel can put the selection back.
    origin: usize,
}

/// A tab being dragged. The list moves only on release, so the user can still cancel.
#[derive(Clone, Copy, Debug)]
pub struct TabDrag {
    pub from: usize,
    /// Gap (0..=tabs) the pointer is over; None until the pointer has moved.
    pub gap: Option<usize>,
}

impl TabDrag {
    /// Index the tab ends at when dropped now, or None when that changes nothing.
    #[must_use]
    pub fn target(self) -> Option<usize> {
        let gap = self.gap?;
        let to = if gap > self.from { gap - 1 } else { gap };
        (to != self.from).then_some(to)
    }
}

/// Saves the store, remembering the last revision that reached the disk and what the file
/// looked like then, so a change made by another process is noticed, never overwritten.
#[derive(Debug)]
struct Saver {
    path: Option<PathBuf>,
    saved_rev: u64,
    seen: Option<Stamp>,
    /// The file lock, held for the length of one event so no other process can write
    /// between the reload that starts the event and the save that ends it.
    held: Option<model::Lock>,
}

impl Saver {
    /// `loaded` is the stamp taken before the store was read (see `Store::loaded_stamp`).
    fn new(path: Option<PathBuf>, rev: u64, loaded: Option<Stamp>) -> Self {
        let seen = loaded.or_else(|| path.as_deref().and_then(model::stamp));
        Saver {
            path,
            saved_rev: rev,
            seen,
            held: None,
        }
    }

    /// Take the file lock for this event. Best effort: after a short wait the event goes on
    /// without it, and `flush` then refuses to overwrite a changed file.
    fn hold(&mut self) {
        if self.held.is_none()
            && let Some(path) = &self.path
        {
            self.held = model::lock_for(path, HOLD_WAIT).ok();
        }
    }

    fn is_dirty(&self, store: &Store) -> bool {
        store.rev() != self.saved_rev
    }

    /// Writes only when the store changed. A failed save is retried on the next call.
    fn flush(&mut self, store: &Store) -> Result<(), StoreError> {
        if self.is_dirty(store) {
            if let Some(path) = &self.path {
                let own = if self.held.is_some() {
                    None
                } else {
                    Some(model::lock(path)?)
                };
                if model::stamp(path) != self.seen {
                    return Err(StoreError::Changed { path: path.clone() });
                }
                store.write(path)?;
                self.seen = model::stamp(path);
                drop(own);
            }
            self.saved_rev = store.rev();
        }
        Ok(())
    }
}

pub struct App {
    pub store: Store,
    pub cfg: Config,
    /// Active list and selected todo in it.
    pub list: usize,
    pub sel: usize,
    pub view: Viewport,
    pub edit: Option<Edit>,
    pub confirm: Option<Pending>,
    pub hover: Option<Target>,
    pub hits: HitMap,
    /// Screen x of the editing text and its first visible char (set by `ui`), for click-to-place-cursor.
    pub edit_pos: Option<(u16, usize)>,
    pub show_help: bool,
    /// The todo whose priority picker is open.
    pub prio_pick: Option<usize>,
    /// When and at which column a click opened the picker, so a double-click on the flag
    /// does not also pick the chip that was drawn under it.
    prio_opened: Option<(Instant, u16)>,
    /// The open sort menu and its highlighted row.
    pub sort_menu: Option<usize>,
    /// The open row menu.
    pub row_menu: Option<RowMenu>,
    /// Where the pointer last was (column, row), for placing popups.
    pointer: (u16, u16),
    pub quit: bool,
    pub msg: Option<Flash>,
    drag: Option<Drag>,
    tab_drag: Option<TabDrag>,
    last_click: Option<(Instant, Target)>,
    undo_focus: Option<usize>,
    /// Counts input events; lets a quit warning apply to the very next event only.
    events: u64,
    quit_warned_at: Option<u64>,
    saver: Saver,
}

impl App {
    #[must_use]
    pub fn new(store: Store, cfg: Config, data_path: Option<PathBuf>) -> Self {
        let mut app = App {
            saver: Saver::new(data_path, store.rev(), store.loaded_stamp()),
            store,
            list: 0,
            sel: 0,
            view: Viewport::default(),
            edit: None,
            confirm: None,
            hover: None,
            hits: HitMap::default(),
            edit_pos: None,
            show_help: false,
            prio_pick: None,
            prio_opened: None,
            sort_menu: None,
            row_menu: None,
            pointer: (0, 0),
            quit: false,
            msg: None,
            drag: None,
            tab_drag: None,
            last_click: None,
            undo_focus: None,
            events: 0,
            quit_warned_at: None,
            cfg,
        };
        if !app.cfg.warnings.is_empty() {
            app.flash(format!("config: {}", app.cfg.warnings.join("; ")));
        }
        app
    }

    /// Route one terminal event to the right handler. Key releases and unknown events are ignored.
    ///
    /// An event that can change data holds the file lock from the reload to the save, so a
    /// busy command-line writer cannot slip in between and make the app drop the change.
    pub fn on_event(&mut self, event: Event) {
        let hover = matches!(&event, Event::Mouse(m) if m.kind == MouseEventKind::Moved);
        if !hover {
            self.saver.hold();
        }
        self.sync_external();
        if matches!(event, Event::Paste(_)) {
            self.prio_pick = None;
            self.row_menu = None;
        }
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.on_key(key),
            Event::Mouse(mouse) => self.on_mouse(mouse),
            Event::Paste(text) => self.on_paste(&text),
            _ => {}
        }
        self.saver.held = None;
    }

    /// Take over the screen geometry measured while drawing.
    pub fn apply(&mut self, feedback: Feedback) {
        self.view = feedback.view;
        self.hits = feedback.hits;
        self.edit_pos = feedback.edit_pos;
    }

    pub fn flash(&mut self, text: impl Into<String>) {
        self.msg = Some(Flash {
            text: text.into(),
            at: Instant::now(),
        });
    }

    /// Run a store change that may re-sort a kept-sorted list, and keep the selection on the
    /// same todo.
    pub(super) fn tracked<T>(&mut self, change: impl FnOnce(&mut Store) -> T) -> T {
        let id = self.store.item(self.list, self.sel).map(|t| t.id);
        let result = change(&mut self.store);
        if let Some((l, i)) = id.and_then(|id| self.store.locate(id))
            && l == self.list
            && i != self.sel
        {
            self.sel = i;
            if let Some(row) = self.row_of(i) {
                self.show_row(row); // the todo may have moved off screen
            }
        }
        result
    }

    /// True (with a hint in the status line) when the list is kept sorted, so manual moves
    /// are refused.
    pub(super) fn refuse_if_locked(&mut self) -> bool {
        let Some(key) = self.store.locked(self.list) else {
            return false;
        };
        self.flash(format!("kept sorted by {}: press s to unlock", key.label()));
        true
    }

    #[must_use]
    pub fn items_len(&self) -> usize {
        self.store.lists[self.list].items.len()
    }

    #[must_use]
    pub fn tab_drag(&self) -> Option<TabDrag> {
        self.tab_drag
    }

    /// True while a drag is active, so the main loop polls fast enough to auto-scroll.
    #[must_use]
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Timer tick: keep scrolling while the pointer rests above/below the list during a drag.
    pub fn tick(&mut self) {
        self.sync_external();
        if let Some(Drag {
            y: Some(y), col, ..
        }) = self.drag
            && self.view.is_outside(y)
        {
            self.drag_to(col, y);
            self.autosave();
        }
    }

    /// Pick up a change another process made to the data file (the command line, an agent).
    /// Waits while an edit or drag is open. A change not yet saved here is dropped, since
    /// the file is never overwritten blindly. Undo history does not survive a reload.
    fn sync_external(&mut self) {
        let Some(path) = self.saver.path.clone() else {
            return;
        };
        let now = model::stamp(&path);
        if now == self.saver.seen
            || self.edit.is_some()
            || self.drag.is_some()
            || self.tab_drag.is_some()
        {
            return;
        }
        if now.is_none() {
            self.saver.seen = None; // deleted: the next save writes it afresh
            return;
        }
        self.reload(&path, now);
    }

    /// Replace the store with the file's content, keeping what the user is on (see `Anchor`).
    fn reload(&mut self, path: &Path, now: Option<Stamp>) {
        let store = match Store::load(path) {
            Ok(store) => store,
            // keep `seen` as it was: saves stay refused instead of overwriting the bad file
            Err(e) => return self.flash(format!("cannot reload: {e}")),
        };
        let anchor = self.anchor();
        self.sort_menu = None; // its rows and list may not exist any more
        self.prio_pick = None;
        self.row_menu = None;
        let dropped = self.saver.is_dirty(&self.store);
        self.store = store;
        self.saver.saved_rev = self.store.rev();
        self.saver.seen = now;
        let cancelled = self.restore(anchor);
        self.flash(match (dropped, cancelled) {
            (_, true) => "reloaded: that todo changed, nothing deleted",
            (true, _) => "reloaded (your unsaved change was dropped)",
            _ => "reloaded: file changed elsewhere",
        });
    }

    fn anchor(&self) -> Anchor {
        let id_at = |i| self.store.item(self.list, i).map(|t| t.id);
        Anchor {
            sel: id_at(self.sel),
            list: self.store.lists[self.list].name.clone(),
            asked: match self.confirm {
                Some(Pending::Todo(i)) => id_at(i).map(Ask::Todo),
                Some(Pending::List(i)) => {
                    self.store.lists.get(i).map(|l| Ask::List(l.name.clone()))
                }
                None => None,
            },
        }
    }

    /// Find the anchor again in the reloaded store. True when an open delete prompt lost
    /// its target and was cancelled.
    fn restore(&mut self, anchor: Anchor) -> bool {
        if let Some(i) = self.store.lists.iter().position(|l| l.name == anchor.list) {
            self.list = i;
        }
        let here = |app: &App, id| app.store.locate(id).filter(|&(l, _)| l == app.list);
        if let Some((_, i)) = anchor.sel.and_then(|id| here(self, id)) {
            self.sel = i;
        }
        let asked = self.confirm.is_some();
        self.confirm = match anchor.asked {
            Some(Ask::Todo(id)) => here(self, id).map(|(_, i)| Pending::Todo(i)),
            Some(Ask::List(name)) => {
                let at = self.store.lists.iter().position(|l| l.name == name);
                at.map(Pending::List)
            }
            None => None,
        };
        self.clamp();
        asked && self.confirm.is_none()
    }

    /// Bracketed paste: insert into the open edit, newlines become spaces.
    pub fn on_paste(&mut self, text: &str) {
        if let Some(edit) = &mut self.edit {
            let line: String = text
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            edit.insert_str(&line);
        }
    }

    /// The todo being dragged, once it has moved.
    #[must_use]
    pub fn lifted(&self) -> Option<usize> {
        self.drag.filter(|d| d.moved).map(|_| self.sel)
    }

    /// Todos on screen, in order (see `List::visible`). Screen rows count these, not all todos.
    #[must_use]
    pub fn visible(&self) -> Vec<usize> {
        self.store.lists[self.list].visible(self.lifted())
    }

    /// Depth that decides the blank rows before todo `i`. A dragged todo keeps the spacing of
    /// its start depth, so it does not jump under the pointer when the drag changes its depth.
    #[must_use]
    pub fn spacing_depth(&self, i: usize) -> usize {
        match self.drag {
            Some(d) if self.lifted() == Some(i) => d.start_depth,
            _ => self.store.lists[self.list].items[i].depth,
        }
    }

    /// Blank lines before each row: `sibling_gap` before a top-level row (and the add row),
    /// `nest_gap` before a nested one, none before the first.
    #[must_use]
    pub fn row_gaps(&self) -> Vec<u16> {
        let layout = &self.cfg.layout;
        let shown = self.visible();
        (0..=shown.len())
            .map(|row| match shown.get(row).map(|&i| self.spacing_depth(i)) {
                _ if row == 0 => 0,
                Some(depth) if depth > 0 => layout.nest_gap,
                _ => layout.sibling_gap,
            })
            .collect()
    }

    /// Scroll just enough to show `row`.
    fn show_row(&mut self, row: usize) {
        self.view.gaps = self.row_gaps();
        self.view.show_row(row);
    }

    /// Screen row of a todo (rows count only the todos on screen).
    #[must_use]
    pub fn row_of(&self, todo: usize) -> Option<usize> {
        self.visible().iter().position(|&i| i == todo)
    }

    /// What dropping the dragged todo now would do, for the status line.
    #[must_use]
    pub fn drop_hint(&self) -> Option<String> {
        let todo = self.lifted()?;
        let list = &self.store.lists[self.list];
        let place = match list.parent(todo) {
            Some(parent) => format!("inside \"{}\"", list.items[parent].text),
            None => "at top level".to_string(),
        };
        let next = list.items.get(list.subtree_end(todo));
        Some(match next.filter(|t| t.depth == list.items[todo].depth) {
            Some(next) => format!("drop {place}, above \"{}\"", next.text),
            None => format!("drop {place}, last"),
        })
    }

    fn clamp(&mut self) {
        self.list = self.list.min(self.store.lists.len() - 1);
        self.sel = self.sel.min(self.items_len().saturating_sub(1));
        // a todo hidden by a folded parent selects that parent instead
        if let Some(&shown) = self.visible().iter().rev().find(|&&i| i <= self.sel) {
            self.sel = shown;
        }
        if let Some(row) = self.row_of(self.sel) {
            self.show_row(row);
        }
    }

    /// Save after a change. A failure stays flagged and is retried on the next event.
    fn persist(&mut self) -> Result<(), StoreError> {
        self.saver.flush(&self.store)
    }

    /// Event-handler save. A failure is shown, except right after a quit warning (which has its own text).
    fn autosave(&mut self) {
        if let Err(e) = self.persist()
            && self.quit_warned_at != Some(self.events)
        {
            self.flash(format!("save failed (will retry): {e}"));
        }
    }

    /// Count one input event (see `quit_now`).
    fn next_event(&mut self) {
        self.events += 1;
    }

    /// Text to print after the terminal is restored when changes could not be saved.
    #[must_use]
    pub fn exit_notice(&self) -> Option<&'static str> {
        self.saver
            .is_dirty(&self.store)
            .then_some("unsaved changes were discarded")
    }

    fn switch_list(&mut self, i: usize) {
        if i < self.store.lists.len() && i != self.list {
            self.list = i;
            self.sel = 0;
            self.view.offset = 0;
        }
    }

    fn start_edit(&mut self, kind: EditKind) {
        let text = match kind {
            EditKind::NewTodo | EditKind::NewList => Some(""),
            EditKind::Due(i) => self.store.item(self.list, i).map(|_| ""),
            EditKind::Todo(i) => self.store.item(self.list, i).map(|t| t.text.as_str()),
            EditKind::RenameList(i) => self.store.lists.get(i).map(|l| l.name.as_str()),
        };
        if let Some(text) = text {
            self.edit = Some(Edit::new(kind, text));
            if kind == EditKind::NewTodo {
                self.show_row(self.visible().len()); // the add row is where typing happens
            } else if let EditKind::Due(i) = kind
                && let Some(row) = self.row_of(i)
            {
                self.show_row(row); // the prompt is drawn over the todo's row
            }
        }
    }

    /// Apply and close the open edit. Returns its kind when it changed something.
    fn commit_edit(&mut self) -> Option<EditKind> {
        self.commit_edit_as(false)
    }

    /// `clear_blank`: a blank due prompt clears the date (Enter). Without it a blank prompt is
    /// just dropped (blur, quit, wheel), so opening the prompt and leaving never loses a date.
    fn commit_edit_as(&mut self, clear_blank: bool) -> Option<EditKind> {
        let mut edit = self.edit.take()?;
        if !self.rebase_edit(&mut edit) {
            return None;
        }
        let (list, text) = (self.list, edit.text());
        let applied = match edit.kind {
            EditKind::NewTodo => self
                .store
                .add(list, text)
                .inspect(|&i| {
                    self.sel = i;
                    if let Some(row) = self.row_of(i) {
                        self.show_row(row + 1); // keep the add row visible below it
                    }
                })
                .is_some(),
            EditKind::Todo(_) if text.trim().is_empty() => {
                self.flash("empty text ignored (d deletes)");
                false
            }
            EditKind::Todo(i) => self.tracked(|s| s.edit(list, i, text)),
            EditKind::NewList => self
                .store
                .add_list(text)
                .inspect(|&i| self.switch_list(i))
                .is_some(),
            EditKind::RenameList(i) => self.store.rename_list(i, text),
            EditKind::Due(_) if text.trim().is_empty() && !clear_blank => false,
            EditKind::Due(i) => {
                if let Ok(due) = crate::due::parse(text, chrono::Local::now()) {
                    self.store.set_due(list, i, due)
                } else {
                    self.flash("due date not understood, nothing changed");
                    false
                }
            }
        };
        applied.then_some(edit.kind)
    }

    /// The file changed elsewhere while the edit was open: reload it and point the edit at
    /// its todo or list by identity, so the typed text is applied, not lost. False (with the
    /// text in the status line) when the target is gone.
    fn rebase_edit(&mut self, edit: &mut Edit) -> bool {
        let Some(path) = self.saver.path.clone() else {
            return true;
        };
        let now = model::stamp(&path);
        if now == self.saver.seen || now.is_none() {
            return true;
        }
        let target = self.edit_target(edit.kind);
        self.reload(&path, now);
        let kind = target.and_then(|t| self.follow(edit.kind, &t));
        match kind {
            Some(kind) => edit.kind = kind,
            None => self.flash(format!(
                "changed elsewhere, edit not applied: {}",
                edit.text()
            )),
        }
        kind.is_some()
    }

    /// What an edit is about, by identity. None when its todo or list is already gone.
    fn edit_target(&self, kind: EditKind) -> Option<EditTarget> {
        match kind {
            EditKind::Todo(i) | EditKind::Due(i) => self
                .store
                .item(self.list, i)
                .map(|t| EditTarget::Todo(t.id)),
            EditKind::RenameList(i) => self
                .store
                .lists
                .get(i)
                .map(|l| EditTarget::List(l.name.clone())),
            EditKind::NewTodo | EditKind::NewList => Some(EditTarget::Nothing),
        }
    }

    /// The edit's kind pointing at its target in the reloaded store, or None when it is gone.
    fn follow(&mut self, kind: EditKind, target: &EditTarget) -> Option<EditKind> {
        match target {
            EditTarget::Todo(id) => self.store.locate(*id).map(|(l, i)| {
                self.list = l;
                match kind {
                    EditKind::Due(_) => EditKind::Due(i),
                    _ => EditKind::Todo(i),
                }
            }),
            EditTarget::List(name) => {
                let at = self.store.lists.iter().position(|l| &l.name == name);
                at.map(EditKind::RenameList)
            }
            EditTarget::Nothing => Some(kind),
        }
    }

    /// A preset chip of the due prompt: set (or clear) the date of the todo it is open for.
    fn pick_due_preset(&mut self, preset: crate::due::Preset) {
        let Some(mut edit) = self.edit.take() else {
            return;
        };
        if !self.rebase_edit(&mut edit) {
            return;
        }
        let EditKind::Due(i) = edit.kind else {
            return;
        };
        let (list, now) = (self.list, chrono::Local::now());
        let due = preset.at(now);
        if due.is_none() && preset != crate::due::Preset::Clear {
            return self.flash("could not set that due date");
        }
        self.sel = i;
        self.tracked(|s| s.set_due(list, i, due));
        self.flash(match due.and_then(crate::due::local) {
            Some(t) => format!("due: {}", t.format("%a %b %d %H:%M")),
            None => "due date cleared".to_string(),
        });
    }

    /// Enter: commit, and after a new todo reopen the box for fast entry.
    fn submit_edit(&mut self) {
        // an unreadable due date keeps the prompt open so it can be corrected
        if let Some(edit) = &self.edit
            && matches!(edit.kind, EditKind::Due(_))
            && crate::due::parse(edit.text(), chrono::Local::now()).is_err()
        {
            self.flash("due date not understood, try \"3d\" or \"fri 18:00\"");
            return;
        }
        if self.commit_edit_as(true) == Some(EditKind::NewTodo) {
            self.start_edit(EditKind::NewTodo);
        }
    }

    /// Quit keeps an open inline edit (same rule as blur-to-commit) and flushes the save.
    /// If the save fails, the first quit stays open and says why. Only an immediately
    /// following quit discards; any other event in between brings the warning back.
    fn quit_now(&mut self) {
        self.commit_edit();
        self.drag = None;
        self.tab_drag = None;
        if let Err(e) = self.persist()
            && self.quit_warned_at != self.events.checked_sub(1)
        {
            self.quit_warned_at = Some(self.events);
            self.flash(format!("not saved: {e} - quit again to discard"));
            return;
        }
        self.quit = true;
    }

    /// Ask before deleting todo `i`; the prompt opens next to it.
    fn ask_delete_todo(&mut self, i: usize) {
        if i < self.items_len() {
            self.drag = None; // a held drag must not reorder todos behind the prompt
            self.confirm = Some(Pending::Todo(i));
        }
    }

    /// Ask before deleting list `i` (the last list cannot go, so it is refused up front).
    fn ask_delete_list(&mut self, i: usize) {
        if self.store.lists.len() < 2 {
            self.flash("cannot delete the last list");
        } else if i < self.store.lists.len() {
            self.drag = None;
            self.confirm = Some(Pending::List(i));
        }
    }

    /// Close the prompt; delete only on yes. The delete is one undo step as before.
    fn answer(&mut self, yes: bool) {
        match self.confirm.take() {
            Some(Pending::Todo(i)) if yes => {
                self.sel = i;
                self.delete_sel();
            }
            Some(Pending::List(i)) if yes => self.delete_list(i),
            _ => {}
        }
    }

    fn delete_sel(&mut self) {
        let list = &self.store.lists[self.list];
        let nested = list
            .items
            .get(self.sel)
            .map_or(0, |_| list.subtree_end(self.sel) - self.sel - 1);
        if let Some(todo) = self.store.delete(self.list, self.sel) {
            let with = match nested {
                0 => String::new(),
                n => format!(" and {n} nested"),
            };
            self.flash(format!(
                "deleted \"{}\"{with} - press u or click Undo",
                todo.text
            ));
            self.clamp();
        }
    }

    fn delete_list(&mut self, i: usize) {
        if self.store.delete_list(i) {
            self.undo_focus = Some(i);
            if i < self.list {
                self.list -= 1; // lists after `i` shifted down; stay on the same list
            }
            self.flash("list deleted - press u or click Undo");
            self.clamp();
        } else {
            self.flash("cannot delete the last list");
        }
    }

    fn undo(&mut self) {
        let lists_before = self.store.lists.len();
        let done = self.tracked(Store::undo);
        self.report_history(done, "undo");
        // undoing a list delete brings that list (and the user's view of it) back
        if done
            && self.store.lists.len() > lists_before
            && let Some(i) = self.undo_focus.take()
        {
            self.switch_list(i.min(self.store.lists.len() - 1));
        }
        self.clamp();
    }

    fn redo(&mut self) {
        let done = self.tracked(Store::redo);
        self.report_history(done, "redo");
        self.clamp();
    }

    fn report_history(&mut self, done: bool, what: &str) {
        self.flash(if done {
            what.to_string()
        } else {
            format!("nothing to {what}")
        });
    }

    /// Switch between countdown and date for this session; the config file is not touched.
    fn toggle_due_view(&mut self) {
        self.cfg.due_view = match self.cfg.due_view {
            DueView::Countdown => DueView::Date,
            DueView::Date => DueView::Countdown,
        };
        self.flash(match self.cfg.due_view {
            DueView::Countdown => "due dates: countdown",
            DueView::Date => "due dates: date",
        });
    }

    fn cycle_theme(&mut self) {
        let current = THEMES
            .iter()
            .position(|t| *t == self.cfg.theme_name)
            // A user theme is not in THEMES: step on from the end so the cycle restarts at the first.
            .unwrap_or(THEMES.len() - 1);
        let next = THEMES[(current + 1) % THEMES.len()];
        self.cfg.set_theme(next);
        self.flash(format!("theme: {next}"));
    }

    fn press(&mut self, button: Button) {
        match button {
            Button::Add => self.start_edit(EditKind::NewTodo),
            Button::Undo => self.undo(),
            Button::Redo => self.redo(),
            Button::Theme => self.cycle_theme(),
            Button::Help => self.show_help = true,
            Button::Quit => self.quit_now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saver_refuses_to_overwrite_a_file_another_process_changed() {
        let dir = std::env::temp_dir().join(format!("yayata-saver-{}", std::process::id()));
        let path = dir.join("t.json");
        let mut store = Store::sample();
        store.save(&path).unwrap();
        let mut saver = Saver::new(Some(path.clone()), store.rev(), None);
        store.toggle(0, 0);
        Store::update(&path, |other| {
            Ok::<_, StoreError>(other.add(0, "from the cli"))
        })
        .unwrap();
        assert!(matches!(
            saver.flush(&store),
            Err(StoreError::Changed { .. })
        ));
        assert!(saver.is_dirty(&store), "still unsaved, so quit warns");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod viewport_tests {
    use super::*;

    fn view(height: u16, gaps: &[u16]) -> Viewport {
        Viewport {
            rows: Rect::new(0, 5, 20, height),
            offset: 0,
            gaps: gaps.to_vec(),
        }
    }

    #[test]
    fn rows_start_after_their_gaps() {
        let v = view(10, &[0, 1, 0, 2]);
        let lines: Vec<_> = v.visible_rows(4).collect();
        assert_eq!(lines, [(0, 0), (1, 2), (2, 3), (3, 6)]);
        assert_eq!(v.line_of(3), Some(6));
    }

    #[test]
    fn rows_that_do_not_fit_are_dropped() {
        let v = view(4, &[0, 1, 1, 1]);
        assert_eq!(v.visible_rows(4).count(), 2);
        assert_eq!(v.line_of(2), None);
    }

    #[test]
    fn row_at_gives_blank_lines_to_the_row_above() {
        let v = view(10, &[0, 2, 0]);
        let rows: Vec<_> = (5..9).map(|y| v.row_at(y)).collect();
        assert_eq!(rows, [0, 0, 0, 1]);
        assert_eq!(v.row_at(500), 2, "clamped to the last row");
    }

    #[test]
    fn show_row_and_clamp_use_screen_lines() {
        let mut v = view(5, &[0, 1, 1, 1, 1]);
        v.show_row(4); // rows 2..=4 need 5 lines
        assert_eq!(v.offset, 2);
        v.show_row(0);
        assert_eq!(v.offset, 0);
        v.offset = 4;
        v.clamp_offset(5);
        assert_eq!(v.offset, 2, "last page ends on the last row");
    }
}
