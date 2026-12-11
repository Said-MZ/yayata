//! App state and input handling (mouse first, keyboard second). No drawing here.
use crate::{
    config::{Config, THEMES},
    model::Store,
};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    layout::Rect,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Add,
    Undo,
    Redo,
    Theme,
    Help,
    Quit,
}

/// Something clickable. `ui::draw` records the screen rect of each one every frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Tab(usize),
    NewTab,
    Handle(usize),
    Check(usize),
    Text(usize),
    EditBtn(usize),
    Del(usize),
    AddRow,
    Btn(Button),
}

impl Target {
    /// Todo row this target belongs to (for row hover highlight).
    pub fn row(self) -> Option<usize> {
        match self {
            Target::Handle(i)
            | Target::Check(i)
            | Target::Text(i)
            | Target::EditBtn(i)
            | Target::Del(i) => Some(i),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditKind {
    NewTodo,
    Todo(usize),
    NewList,
    RenameList(usize),
}

#[derive(Clone, Debug)]
pub struct Edit {
    pub kind: EditKind,
    pub buf: String,
    /// cursor as a char index
    pub cur: usize,
}

pub struct App {
    pub store: Store,
    pub cfg: Config,
    pub list: usize,
    pub sel: usize,
    pub offset: usize,
    pub edit: Option<Edit>,
    pub hover: Option<Target>,
    pub hits: Vec<(Rect, Target)>,
    /// Rows area of the todo list (set by ui), used for drag + scroll math.
    pub rows: Rect,
    /// Screen x of the editing text and the first visible char (set by ui), for click-to-place-cursor.
    pub edit_pos: Option<(u16, usize)>,
    pub show_help: bool,
    pub quit: bool,
    pub msg: Option<(String, Instant)>,
    drag: Option<bool>, // Some(moved?)
    last_click: Option<(Instant, Target)>,
    saved_rev: u64,
    drag_y: u16,
    undo_focus: Option<usize>,
    data_path: Option<PathBuf>,
}

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const SCROLL_STEP: usize = 3;

impl App {
    pub fn new(store: Store, cfg: Config, data_path: Option<PathBuf>) -> App {
        let msg = (!cfg.warnings.is_empty()).then(|| {
            (
                format!("config: {}", cfg.warnings.join("; ")),
                Instant::now(),
            )
        });
        App {
            saved_rev: store.rev,
            drag_y: 0,
            undo_focus: None,
            edit_pos: None,
            store,
            cfg,
            list: 0,
            sel: 0,
            offset: 0,
            edit: None,
            hover: None,
            hits: vec![],
            rows: Rect::default(),
            show_help: false,
            quit: false,
            msg,
            drag: None,
            last_click: None,
            data_path,
        }
    }

    pub fn flash(&mut self, s: impl Into<String>) {
        self.msg = Some((s.into(), Instant::now()));
    }

    pub fn items_len(&self) -> usize {
        self.store.lists[self.list].items.len()
    }

    pub fn target_at(&self, x: u16, y: u16) -> Option<Target> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
            .map(|(_, t)| *t)
    }

    fn clamp(&mut self) {
        self.list = self.list.min(self.store.lists.len() - 1);
        self.sel = self.sel.min(self.items_len().saturating_sub(1));
        self.ensure_visible();
    }

    pub fn ensure_visible(&mut self) {
        let h = (self.rows.height as usize).max(1);
        if self.sel < self.offset {
            self.offset = self.sel;
        } else if self.sel >= self.offset + h {
            self.offset = self.sel + 1 - h;
        }
    }

    /// Save when the store changed, but not mid-drag (the drop saves once).
    fn persist(&mut self) {
        if self.store.rev == self.saved_rev {
            return;
        }
        let Some(p) = self.data_path.clone() else {
            self.saved_rev = self.store.rev;
            return;
        };
        // Only mark saved on success, so the next event retries a failed save.
        match self.store.save(&p) {
            Ok(()) => self.saved_rev = self.store.rev,
            Err(e) => self.flash(format!("save failed (will retry): {e}")),
        }
    }

    /// Quit keeps an open inline edit (same rule as blur-to-commit) and flushes the save.
    fn quit_now(&mut self) {
        self.commit_edit(false);
        self.drag = None;
        self.quit = true;
        self.persist();
    }

    fn switch_list(&mut self, i: usize) {
        if i < self.store.lists.len() && i != self.list {
            self.list = i;
            self.sel = 0;
            self.offset = 0;
        }
    }

    fn start_edit(&mut self, kind: EditKind) {
        let buf = match kind {
            EditKind::Todo(i) => self.store.item(self.list, i).map(|t| t.text.clone()),
            EditKind::RenameList(i) => self.store.lists.get(i).map(|l| l.name.clone()),
            _ => Some(String::new()),
        };
        if let Some(buf) = buf {
            self.edit = Some(Edit {
                kind,
                cur: buf.chars().count(),
                buf,
            });
        }
    }

    /// Apply the edit buffer; `keep_adding` reopens an empty add box (Enter on a new todo).
    fn commit_edit(&mut self, keep_adding: bool) {
        let Some(e) = self.edit.take() else { return };
        let l = self.list;
        match e.kind {
            EditKind::NewTodo => {
                if let Some(i) = self.store.add(l, &e.buf) {
                    self.sel = i;
                    self.ensure_visible_row(i + 1);
                    if keep_adding {
                        self.start_edit(EditKind::NewTodo);
                    }
                }
            }
            EditKind::Todo(i) => {
                if self.store.item(l, i).is_some() && e.buf.trim().is_empty() {
                    self.flash("empty text ignored (d deletes)");
                } else {
                    self.store.edit(l, i, &e.buf);
                }
            }
            EditKind::NewList => {
                if let Some(i) = self.store.add_list(&e.buf) {
                    self.switch_list(i);
                }
            }
            EditKind::RenameList(i) => {
                self.store.rename_list(i, &e.buf);
            }
        }
    }

    /// Scroll so row index `r` (items + add row) is in view.
    fn ensure_visible_row(&mut self, r: usize) {
        let h = (self.rows.height as usize).max(1);
        if r >= self.offset + h {
            self.offset = r + 1 - h;
        }
    }

    fn delete_sel(&mut self) {
        if let Some(t) = self.store.delete(self.list, self.sel) {
            self.flash(format!("deleted \"{}\" - press u or click Undo", t.text));
            self.clamp();
        }
    }

    fn is_double(&mut self, t: Target) -> bool {
        let dbl = self
            .last_click
            .is_some_and(|(at, lt)| lt == t && at.elapsed() < DOUBLE_CLICK);
        self.last_click = if dbl { None } else { Some((Instant::now(), t)) };
        dbl
    }

    fn undo(&mut self, redo: bool) {
        let before = self.store.lists.len();
        let ok = if redo {
            self.store.redo()
        } else {
            self.store.undo()
        };
        let what = if redo { "redo" } else { "undo" };
        // undoing a list delete brings that list (and the user's view of it) back
        if ok
            && !redo
            && self.store.lists.len() > before
            && let Some(i) = self.undo_focus.take()
        {
            self.switch_list(i.min(self.store.lists.len() - 1));
        }
        self.flash(if ok {
            what.to_string()
        } else {
            format!("nothing to {what}")
        });
        self.clamp();
    }

    fn cycle_theme(&mut self) {
        let i = THEMES
            .iter()
            .position(|t| *t == self.cfg.theme_name)
            .unwrap_or(0);
        let next = THEMES[(i + 1) % THEMES.len()];
        self.cfg.set_theme(next);
        self.flash(format!("theme: {next}"));
    }

    fn press(&mut self, b: Button) {
        match b {
            Button::Add => self.start_edit(EditKind::NewTodo),
            Button::Undo => self.undo(false),
            Button::Redo => self.undo(true),
            Button::Theme => self.cycle_theme(),
            Button::Help => self.show_help = true,
            Button::Quit => self.quit_now(),
        }
    }

    // ---------- mouse ----------

    pub fn on_mouse(&mut self, m: MouseEvent) {
        let t = self.target_at(m.column, m.row);
        match m.kind {
            MouseEventKind::Moved => self.hover = t,
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if self.show_help => {}
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = m.kind == MouseEventKind::ScrollUp;
                if matches!(t, Some(Target::Tab(_) | Target::NewTab)) {
                    // finish any inline edit before the list changes under it
                    self.commit_edit(false);
                    let n = self.store.lists.len();
                    self.switch_list(if up {
                        self.list.saturating_sub(1)
                    } else {
                        (self.list + 1).min(n - 1)
                    });
                } else {
                    let max = (self.items_len() + 1).saturating_sub(self.rows.height as usize);
                    self.offset = if up {
                        self.offset.saturating_sub(SCROLL_STEP)
                    } else {
                        (self.offset + SCROLL_STEP).min(max)
                    };
                }
                self.hover = t;
            }
            MouseEventKind::Down(MouseButton::Left) => self.click(t, m.column),
            MouseEventKind::Down(MouseButton::Right) => {
                if self.show_help {
                    self.show_help = false;
                } else if let Some(Target::Tab(i)) = t {
                    self.commit_edit(false);
                    if self.store.delete_list(i) {
                        self.undo_focus = Some(i);
                        self.flash("list deleted - press u or click Undo");
                        self.clamp();
                    } else {
                        self.flash("cannot delete the last list");
                    }
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                self.drag_y = m.row;
                self.drag_to(m.row);
            }
            MouseEventKind::Up(MouseButton::Left) => self.drag = None,
            _ => {}
        }
        self.persist();
    }

    fn click(&mut self, t: Option<Target>, x: u16) {
        if self.show_help {
            self.show_help = false;
            return;
        }
        // A click inside the text being edited moves the cursor; anywhere else it finishes the edit (blur).
        if let (Some(e), Some((x0, start)), Some(t)) = (self.edit.as_mut(), self.edit_pos, t) {
            let inside = match (e.kind, t) {
                (EditKind::Todo(i), Target::Text(j)) => i == j,
                (EditKind::NewTodo, Target::AddRow) => true,
                _ => false,
            };
            if inside {
                let col = x.saturating_sub(x0) as usize;
                e.cur = (start + col).min(e.buf.chars().count());
                return;
            }
        }
        self.commit_edit(false);
        let Some(t) = t else { return };
        match t {
            Target::Tab(i) => {
                if self.is_double(t) {
                    self.start_edit(EditKind::RenameList(i));
                } else {
                    self.switch_list(i);
                }
            }
            Target::NewTab => self.start_edit(EditKind::NewList),
            Target::Check(i) => {
                self.sel = i;
                self.store.toggle(self.list, i);
            }
            Target::Handle(i) => {
                self.sel = i;
                self.drag = Some(false);
            }
            Target::Text(i) => {
                self.sel = i;
                if self.is_double(t) {
                    self.start_edit(EditKind::Todo(i));
                } else {
                    self.drag = Some(false);
                }
            }
            Target::EditBtn(i) => {
                self.sel = i;
                self.start_edit(EditKind::Todo(i));
            }
            Target::Del(i) => {
                self.sel = i;
                self.delete_sel();
            }
            Target::AddRow => self.start_edit(EditKind::NewTodo),
            Target::Btn(b) => self.press(b),
        }
    }

    /// True while a drag is active, so the main loop polls fast enough to auto-scroll.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Timer tick: keep scrolling while the pointer rests above/below the list during a drag.
    pub fn tick(&mut self) {
        if self.drag.is_some() && (self.drag_y < self.rows.y || self.drag_y >= self.rows.bottom()) {
            self.drag_to(self.drag_y);
            self.persist();
        }
    }

    /// Bracketed paste: insert into the open edit, newlines become spaces.
    pub fn on_paste(&mut self, text: &str) {
        for c in text.chars() {
            self.edit_key(KeyEvent::new(
                KeyCode::Char(if c.is_control() { ' ' } else { c }),
                KeyModifiers::NONE,
            ));
        }
    }

    fn drag_to(&mut self, y: u16) {
        let Some(moved) = self.drag else { return };
        let n = self.items_len();
        if n == 0 {
            return;
        }
        // Dragging past the top/bottom edge scrolls.
        if y < self.rows.y && self.offset > 0 {
            self.offset -= 1;
        } else if y >= self.rows.bottom() && self.offset + (self.rows.height as usize) <= n {
            self.offset += 1;
        }
        let row = (y.saturating_sub(self.rows.y) as usize)
            .min(self.rows.height.saturating_sub(1) as usize);
        let to = (self.offset + row).min(n - 1);
        if to != self.sel {
            if !moved {
                self.store.begin_group(); // the whole drag is one undo step
            }
            self.store.move_item(self.list, self.sel, to, false);
            self.sel = to;
            self.drag = Some(true);
        }
    }

    // ---------- keyboard ----------

    pub fn on_key(&mut self, k: KeyEvent) {
        self.drag = None; // a lost mouse-up must not leave a drag stuck
        if self.edit.is_some() {
            self.edit_key(k);
        } else if self.show_help {
            self.show_help = false;
        } else if let Some(a) = self.cfg.action_for(&k) {
            self.action(a);
        } else if k.code == KeyCode::Esc {
            self.msg = None;
        }
        self.persist();
    }

    fn edit_key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Esc => self.edit = None,
            KeyCode::Char('c') if ctrl => self.quit_now(),
            KeyCode::Enter => self.commit_edit(true),
            _ => {
                let e = self.edit.as_mut().unwrap();
                let n = e.buf.chars().count();
                let byte = |s: &str, c: usize| s.char_indices().nth(c).map_or(s.len(), |(b, _)| b);
                match k.code {
                    KeyCode::Char('u') if ctrl => {
                        e.buf.clear();
                        e.cur = 0;
                    }
                    KeyCode::Char(c) if !ctrl => {
                        e.buf.insert(byte(&e.buf, e.cur), c);
                        e.cur += 1;
                    }
                    KeyCode::Backspace if e.cur > 0 => {
                        e.cur -= 1;
                        e.buf.remove(byte(&e.buf, e.cur));
                    }
                    KeyCode::Delete if e.cur < n => {
                        e.buf.remove(byte(&e.buf, e.cur));
                    }
                    KeyCode::Left => e.cur = e.cur.saturating_sub(1),
                    KeyCode::Right => e.cur = (e.cur + 1).min(n),
                    KeyCode::Home => e.cur = 0,
                    KeyCode::End => e.cur = n,
                    _ => {}
                }
            }
        }
    }

    fn action(&mut self, a: &str) {
        let n = self.items_len();
        let (l, s) = (self.list, self.sel);
        match a {
            "quit" => self.quit_now(),
            "down" => self.sel = (s + 1).min(n.saturating_sub(1)),
            "up" => self.sel = s.saturating_sub(1),
            "top" => self.sel = 0,
            "bottom" => self.sel = n.saturating_sub(1),
            "toggle" => {
                self.store.toggle(l, s);
            }
            "add" => self.start_edit(EditKind::NewTodo),
            "edit" => self.start_edit(EditKind::Todo(s)),
            "delete" => self.delete_sel(),
            "undo" => self.undo(false),
            "redo" => self.undo(true),
            "move_up" if s > 0 => {
                if self.store.move_item(l, s, s - 1, true) {
                    self.sel = s - 1;
                }
            }
            "move_down" => {
                if self.store.move_item(l, s, s + 1, true) {
                    self.sel = s + 1;
                }
            }
            "next_list" => self.switch_list((l + 1) % self.store.lists.len()),
            "prev_list" => {
                self.switch_list((l + self.store.lists.len() - 1) % self.store.lists.len())
            }
            "new_list" => self.start_edit(EditKind::NewList),
            "rename_list" => self.start_edit(EditKind::RenameList(l)),
            "delete_list" => {
                if self.store.delete_list(l) {
                    self.undo_focus = Some(l);
                    self.flash("list deleted - press u or click Undo");
                    self.clamp();
                } else {
                    self.flash("cannot delete the last list");
                }
            }
            "theme" => self.cycle_theme(),
            "help" => self.show_help = true,
            _ => {}
        }
        self.ensure_visible();
    }
}
