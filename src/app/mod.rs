//! App state. Input handling lives in `mouse` and `keys`; drawing lives in `ui`.
mod edit;
mod hit;
mod keys;
mod mouse;

pub use edit::{Edit, EditKind, Window};
pub use hit::{Button, HitMap, Target};

use crate::{
    config::{Config, THEMES},
    model::{Store, StoreError},
};
use ratatui::layout::Rect;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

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
#[derive(Clone, Copy, Debug, Default)]
pub struct Viewport {
    /// Screen rect of the rows (set by `ui` every frame).
    pub rows: Rect,
    /// First visible row (todos, then the "add" row).
    pub offset: usize,
}

impl Viewport {
    fn height(&self) -> usize {
        usize::from(self.rows.height).max(1)
    }

    /// Scroll just enough to show `row`.
    fn show_row(&mut self, row: usize) {
        if row < self.offset {
            self.offset = row;
        } else if row >= self.offset + self.height() {
            self.offset = row + 1 - self.height();
        }
    }

    /// Keep the offset valid for `total` rows (after a resize or delete).
    pub fn clamp_offset(&mut self, total: usize) {
        self.offset = self
            .offset
            .min(total.saturating_sub(usize::from(self.rows.height)));
    }

    fn scroll(&mut self, up: bool, step: usize, total: usize) {
        self.offset = if up {
            self.offset.saturating_sub(step)
        } else {
            self.offset + step
        };
        self.clamp_offset(total);
    }

    /// Dragging past the top or bottom edge scrolls one row.
    fn autoscroll(&mut self, y: u16, todos: usize) {
        if y < self.rows.y {
            self.offset = self.offset.saturating_sub(1);
        } else if y >= self.rows.bottom() && self.offset + usize::from(self.rows.height) <= todos {
            self.offset += 1;
        }
    }

    /// Row index under screen line `y`, clamped into the viewport.
    fn row_at(&self, y: u16) -> usize {
        let line = y
            .saturating_sub(self.rows.y)
            .min(self.rows.height.saturating_sub(1));
        self.offset + usize::from(line)
    }

    fn is_outside(&self, y: u16) -> bool {
        y < self.rows.y || y >= self.rows.bottom()
    }
}

/// An active mouse drag that reorders a todo.
#[derive(Clone, Copy, Debug)]
struct Drag {
    moved: bool,
    y: u16,
}

/// Saves the store, remembering the last revision that reached the disk.
#[derive(Debug)]
struct Saver {
    path: Option<PathBuf>,
    saved_rev: u64,
}

impl Saver {
    /// Writes only when the store changed. A failed save is retried on the next call.
    fn flush(&mut self, store: &Store) -> Result<(), StoreError> {
        if store.rev() != self.saved_rev {
            if let Some(path) = &self.path {
                store.save(path)?;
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
    pub hover: Option<Target>,
    pub hits: HitMap,
    /// Screen x of the editing text and its first visible char (set by `ui`), for click-to-place-cursor.
    pub edit_pos: Option<(u16, usize)>,
    pub show_help: bool,
    pub quit: bool,
    pub msg: Option<Flash>,
    drag: Option<Drag>,
    last_click: Option<(Instant, Target)>,
    undo_focus: Option<usize>,
    saver: Saver,
}

impl App {
    #[must_use]
    pub fn new(store: Store, cfg: Config, data_path: Option<PathBuf>) -> App {
        let mut app = App {
            saver: Saver {
                path: data_path,
                saved_rev: store.rev(),
            },
            store,
            list: 0,
            sel: 0,
            view: Viewport::default(),
            edit: None,
            hover: None,
            hits: HitMap::default(),
            edit_pos: None,
            show_help: false,
            quit: false,
            msg: None,
            drag: None,
            last_click: None,
            undo_focus: None,
            cfg,
        };
        if !app.cfg.warnings.is_empty() {
            app.flash(format!("config: {}", app.cfg.warnings.join("; ")));
        }
        app
    }

    pub fn flash(&mut self, text: impl Into<String>) {
        self.msg = Some(Flash {
            text: text.into(),
            at: Instant::now(),
        });
    }

    #[must_use]
    pub fn items_len(&self) -> usize {
        self.store.lists[self.list].items.len()
    }

    /// True while a drag is active, so the main loop polls fast enough to auto-scroll.
    #[must_use]
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Timer tick: keep scrolling while the pointer rests above/below the list during a drag.
    pub fn tick(&mut self) {
        if let Some(drag) = self.drag
            && self.view.is_outside(drag.y)
        {
            self.drag_to(drag.y);
            self.persist();
        }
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

    fn clamp(&mut self) {
        self.list = self.list.min(self.store.lists.len() - 1);
        self.sel = self.sel.min(self.items_len().saturating_sub(1));
        self.view.show_row(self.sel);
    }

    /// Save after a change. A failure stays flagged and is retried on the next event.
    fn persist(&mut self) {
        if let Err(e) = self.saver.flush(&self.store) {
            self.flash(format!("save failed (will retry): {e}"));
        }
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
            EditKind::Todo(i) => self.store.item(self.list, i).map(|t| t.text.as_str()),
            EditKind::RenameList(i) => self.store.lists.get(i).map(|l| l.name.as_str()),
        };
        if let Some(text) = text {
            self.edit = Some(Edit::new(kind, text));
        }
    }

    /// Apply and close the open edit. Returns its kind when it changed something.
    fn commit_edit(&mut self) -> Option<EditKind> {
        let edit = self.edit.take()?;
        let (list, text) = (self.list, edit.text());
        let applied = match edit.kind {
            EditKind::NewTodo => self
                .store
                .add(list, text)
                .inspect(|&i| {
                    self.sel = i;
                    self.view.show_row(i + 1); // keep the add row visible below it
                })
                .is_some(),
            EditKind::Todo(_) if text.trim().is_empty() => {
                self.flash("empty text ignored (d deletes)");
                false
            }
            EditKind::Todo(i) => self.store.edit(list, i, text),
            EditKind::NewList => self
                .store
                .add_list(text)
                .inspect(|&i| self.switch_list(i))
                .is_some(),
            EditKind::RenameList(i) => self.store.rename_list(i, text),
        };
        applied.then_some(edit.kind)
    }

    /// Enter: commit, and after a new todo reopen the box for fast entry.
    fn submit_edit(&mut self) {
        if self.commit_edit() == Some(EditKind::NewTodo) {
            self.start_edit(EditKind::NewTodo);
        }
    }

    /// Quit keeps an open inline edit (same rule as blur-to-commit) and flushes the save.
    fn quit_now(&mut self) {
        self.commit_edit();
        self.drag = None;
        self.quit = true;
        self.persist();
    }

    fn delete_sel(&mut self) {
        if let Some(todo) = self.store.delete(self.list, self.sel) {
            self.flash(format!("deleted \"{}\" - press u or click Undo", todo.text));
            self.clamp();
        }
    }

    fn delete_list(&mut self, i: usize) {
        if self.store.delete_list(i) {
            self.undo_focus = Some(i);
            self.flash("list deleted - press u or click Undo");
            self.clamp();
        } else {
            self.flash("cannot delete the last list");
        }
    }

    fn undo(&mut self, redo: bool) {
        let lists_before = self.store.lists.len();
        let (done, what) = if redo {
            (self.store.redo(), "redo")
        } else {
            (self.store.undo(), "undo")
        };
        self.flash(if done {
            what.to_string()
        } else {
            format!("nothing to {what}")
        });
        // undoing a list delete brings that list (and the user's view of it) back
        if done
            && !redo
            && self.store.lists.len() > lists_before
            && let Some(i) = self.undo_focus.take()
        {
            self.switch_list(i.min(self.store.lists.len() - 1));
        }
        self.clamp();
    }

    fn cycle_theme(&mut self) {
        let current = THEMES
            .iter()
            .position(|t| *t == self.cfg.theme_name)
            .unwrap_or(0);
        let next = THEMES[(current + 1) % THEMES.len()];
        self.cfg.set_theme(next);
        self.flash(format!("theme: {next}"));
    }

    fn press(&mut self, button: Button) {
        match button {
            Button::Add => self.start_edit(EditKind::NewTodo),
            Button::Undo => self.undo(false),
            Button::Redo => self.undo(true),
            Button::Theme => self.cycle_theme(),
            Button::Help => self.show_help = true,
            Button::Quit => self.quit_now(),
        }
    }
}
