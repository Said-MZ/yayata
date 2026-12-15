//! Mouse handling: click, double-click, drag-to-reorder (todos and tabs), wheel.
use super::{App, DEAD_ZONE, Drag, EditKind, INDENT, SortRow, TabDrag, Target};
use crate::model::Undo;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use std::time::{Duration, Instant};

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const SCROLL_STEP: usize = 3;

#[derive(Clone, Copy)]
enum Wheel {
    Up,
    Down,
}

impl App {
    pub fn on_mouse(&mut self, event: MouseEvent) {
        self.next_event();
        self.pointer = (event.column, event.row);
        let target = self.hits.at(event.column, event.row);
        if matches!(
            event.kind,
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
        ) {
            self.prio_pick = None; // the picker sits on a row that is about to move
            self.row_menu = None;
        }
        if matches!(event.kind, MouseEventKind::Down(_)) {
            // a new press starts afresh: a drag left over from a lost release must not survive it
            self.drag = None;
            self.tab_drag = None;
        }
        match event.kind {
            MouseEventKind::Moved => {
                self.hover = target;
                if let (Some(_), Some(Target::SortRow(i))) = (self.sort_menu, target) {
                    self.sort_menu = Some(i); // the highlight follows the pointer
                }
                if let (Some(menu), Some(Target::MenuItem(i))) = (self.row_menu.as_mut(), target) {
                    menu.at = i;
                }
            }
            // The wheel must not scroll the list behind the help overlay.
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                if self.show_help || self.confirm.is_some() => {}
            MouseEventKind::ScrollUp => self.scroll(Wheel::Up, target),
            MouseEventKind::ScrollDown => self.scroll(Wheel::Down, target),
            MouseEventKind::Down(MouseButton::Left) => self.click(target, event.column),
            MouseEventKind::Down(MouseButton::Right) => self.right_click(target),
            MouseEventKind::Drag(MouseButton::Left) if self.tab_drag.is_some() => {
                self.tab_drag_to(event.column, event.row);
            }
            MouseEventKind::Drag(MouseButton::Left) => self.drag_to(event.column, event.row),
            MouseEventKind::Up(MouseButton::Left) => self.release(event.row),
            _ => {}
        }
        self.autosave();
    }

    /// Wheel over the tabs switches list; anywhere else it scrolls the todos.
    fn scroll(&mut self, wheel: Wheel, target: Option<Target>) {
        if self.sort_menu.is_some() {
            return; // the menu is modal
        }
        if matches!(target, Some(Target::Tab(_) | Target::NewTab)) {
            // finish any inline edit before the list changes under it
            self.commit_edit();
            let last = self.store.lists.len() - 1;
            self.switch_list(match wheel {
                Wheel::Up => self.list.saturating_sub(1),
                Wheel::Down => (self.list + 1).min(last),
            });
        } else {
            let total = self.visible().len() + 1;
            self.view.gaps = self.row_gaps();
            match wheel {
                Wheel::Up => self.view.scroll_up(SCROLL_STEP, total),
                Wheel::Down => self.view.scroll_down(SCROLL_STEP, total),
            }
        }
        self.hover = target;
    }

    fn right_click(&mut self, target: Option<Target>) {
        if self.sort_menu.take().is_some()
            || self.prio_pick.take().is_some()
            || self.row_menu.take().is_some()
        {
            return;
        }
        if self.show_help {
            self.show_help = false;
        } else if self.confirm.is_some() {
            self.answer(false);
        } else if let Some(Target::Tab(i)) = target {
            self.commit_edit();
            self.ask_delete_list(i);
        } else if let Some(i) = target.and_then(Target::row) {
            let (list, sel, offset) = (self.list, self.sel, self.view.offset);
            self.commit_edit();
            if self.list != list {
                // naming a new list switched to it, but the click was on the old list's row
                (self.list, self.sel, self.view.offset) = (list, sel, offset);
            }
            self.open_row_menu(i);
        }
    }

    fn is_double_click(&mut self, target: Target) -> bool {
        let double = self
            .last_click
            .is_some_and(|(at, last)| last == target && at.elapsed() < DOUBLE_CLICK);
        self.last_click = if double {
            None
        } else {
            Some((Instant::now(), target))
        };
        double
    }

    /// A click inside the text being edited moves the cursor instead of ending the edit.
    fn place_edit_cursor(&mut self, target: Option<Target>, column: u16) -> bool {
        let (Some(edit), Some((text_x, first)), Some(target)) =
            (self.edit.as_mut(), self.edit_pos, target)
        else {
            return false;
        };
        let inside = matches!(
            (edit.kind, target),
            (EditKind::Todo(i), Target::Text(j)) if i == j
        ) || matches!((edit.kind, target), (EditKind::NewTodo, Target::AddRow))
            || matches!((edit.kind, target), (EditKind::Due(_), Target::DuePrompt));
        if inside {
            edit.set_cursor_at_column(first, usize::from(column.saturating_sub(text_x)));
        }
        inside
    }

    /// A click while the sort menu or the priority picker is open. True when it was theirs.
    fn click_in_menu(&mut self, target: Option<Target>, column: u16) -> bool {
        if self.row_menu.is_some() {
            // modal: a line does its action, the popup itself keeps the menu, outside closes it
            match target {
                Some(Target::MenuItem(i)) => {
                    if let Some(&entry) = self.menu_entries().get(i) {
                        self.pick_menu(entry);
                    }
                }
                Some(Target::MenuPopup) => {}
                _ => self.row_menu = None,
            }
            return true;
        }
        if let Some(at) = self.sort_menu {
            // the menu is modal: a row applies, a click inside it elsewhere does nothing,
            // any click outside closes it
            match target {
                Some(Target::SortRow(i)) => {
                    let rows = SortRow::all(self.store.locked(self.list).is_some());
                    self.sort_menu = None;
                    if let Some(&row) = rows.get(i) {
                        self.apply_sort(row);
                    }
                }
                Some(Target::SortMenu) => self.sort_menu = Some(at),
                _ => self.sort_menu = None,
            }
            return true;
        }
        if self.prio_pick.is_some()
            && self
                .prio_opened
                .is_some_and(|(at, col)| col == column && at.elapsed() < DOUBLE_CLICK)
        {
            return true; // the second click of a double-click on the flag, not a choice or a close
        }
        if let Some(i) = self.prio_pick.take() {
            // the picker is modal: a chip sets the priority, any other click closes it
            if let Some(Target::PrioPick(level)) = target {
                self.set_priority_of(i, level);
            }
            return true;
        }
        false
    }

    fn click(&mut self, target: Option<Target>, column: u16) {
        if self.show_help {
            self.show_help = false;
            return;
        }
        if self.click_in_menu(target, column) {
            return;
        }
        if self.confirm.is_some() {
            // the prompt is modal: only its Delete button deletes, any other click cancels
            self.answer(target == Some(Target::ConfirmDelete));
            return;
        }
        if self.place_edit_cursor(target, column) {
            return;
        }
        if let Some(Target::DuePreset(preset)) = target {
            return self.pick_due_preset(preset);
        }
        if target == Some(Target::DuePrompt) {
            return; // the prompt row is not "elsewhere", even where it has no text
        }
        // Clicking anywhere else finishes an inline edit (like blur in a GUI).
        self.commit_edit();
        let Some(target) = target else { return };
        let double = self.is_double_click(target);
        match target {
            Target::Tab(i) if double => {
                self.start_edit(EditKind::RenameList(i));
            }
            Target::Tab(i) => {
                self.switch_list(i);
                self.tab_drag = Some(TabDrag { from: i, gap: None });
            }
            Target::NewTab => self.start_edit(EditKind::NewList),
            Target::Check(i) => {
                self.sel = i;
                let list = self.list;
                self.tracked(|s| s.toggle(list, i));
            }
            Target::Text(i) if double => {
                self.sel = i;
                self.start_edit(EditKind::Todo(i));
            }
            Target::Fold(i) => {
                self.store.toggle_fold(self.list, i);
                self.clamp();
            }
            Target::Handle(i) | Target::Text(i) => {
                self.sel = i;
                self.drag = Some(Drag {
                    moved: false,
                    y: None,
                    col: column,
                    start_col: column,
                    start_depth: self.store.item(self.list, i).map_or(0, |t| t.depth),
                    origin: i,
                });
            }
            Target::EditBtn(i) => {
                self.sel = i;
                self.start_edit(EditKind::Todo(i));
            }
            Target::PrioBtn(i) => {
                self.sel = i;
                self.prio_pick = Some(i);
                self.prio_opened = Some((Instant::now(), column));
            }
            Target::DueBtn(i) => {
                self.sel = i;
                self.start_edit(EditKind::Due(i));
            }
            Target::SortBtn => self.sort_menu = Some(0),
            Target::MoreBtn(i) => self.open_row_menu(i),
            Target::DueViewBtn => self.toggle_due_view(),
            Target::Del(i) => {
                self.ask_delete_todo(i);
            }
            Target::AddRow => self.start_edit(EditKind::NewTodo),
            Target::Btn(button) => self.press(button),
            Target::ConfirmDelete
            | Target::ConfirmCancel
            | Target::PrioPick(_)
            | Target::DuePrompt
            | Target::SortMenu
            | Target::MenuPopup
            | Target::MenuItem(_)
            | Target::SortRow(_)
            | Target::DuePreset(_) => {} // only exist while the prompt is open
        }
    }

    /// Is screen row `y` the tab row?
    fn over_tabs(&self, y: u16) -> bool {
        let mut tabs = self
            .hits
            .iter()
            .filter(|(_, t)| matches!(t, Target::Tab(_)));
        tabs.any(|(rect, _)| rect.y == y)
    }

    /// The pointer is over the gap after as many tabs as lie left of it. Off the tab row
    /// there is no gap: the bar disappears, and releasing there cancels the drag. Tabs that
    /// overflow the bar have no hit rect, so a drag past the last visible tab lands before them.
    fn tab_drag_to(&mut self, column: u16, row: u16) {
        self.last_click = None; // moving the pointer ends any double-click in progress
        let gap = self
            .hits
            .iter()
            .filter(|(rect, target)| {
                matches!(target, Target::Tab(_)) && rect.x + rect.width / 2 <= column
            })
            .count();
        let over = self.over_tabs(row);
        if let Some(drag) = self.tab_drag.as_mut() {
            drag.gap = over.then_some(gap);
        }
    }

    /// Button released: end any drag. A dragged tab drops where the bar was, unless the
    /// pointer is off the tab row.
    fn release(&mut self, row: u16) {
        self.drag = None;
        let on_tabs = self.over_tabs(row);
        if let Some(drag) = self.tab_drag.take()
            && on_tabs
            && let Some(to) = drag.target()
            && self.store.move_list(drag.from, to)
        {
            self.list = to;
        }
    }

    /// Live move: the todo follows the pointer row, and its depth follows the pointer's
    /// sideways travel since the drag began (clamped to what its neighbours allow).
    pub(super) fn drag_to(&mut self, col: u16, y: u16) {
        if self.drag.is_some() && self.refuse_if_locked() {
            return;
        }
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.y = Some(y);
        drag.col = col;
        let (start_col, start_depth) = (drag.start_col, drag.start_depth);
        let rows = self.visible();
        if rows.is_empty() {
            return;
        }
        self.view.gaps = self.row_gaps();
        self.view.autoscroll(y, rows.len());
        let over = rows[self.view.row_at(y).min(rows.len() - 1)];
        let list = &self.store.lists[self.list];
        let gap = list.gap_near(self.sel, over).unwrap_or(self.sel);
        // sideways travel inside the dead zone is a wobble, not a request to re-nest
        let steps = usize::from(col.abs_diff(start_col).saturating_sub(DEAD_ZONE) / INDENT);
        let depth = if col >= start_col {
            start_depth + steps
        } else {
            start_depth.saturating_sub(steps)
        };
        let gap = list.pass_by(self.sel, gap, depth, over < self.sel);
        let undo = match self.drag {
            Some(Drag { moved: true, .. }) => Undo::Join, // the whole drag is one undo step
            _ => Undo::New,
        };
        if let Some(to) = self
            .store
            .move_subtree(self.list, self.sel, gap, depth, undo)
        {
            self.sel = to;
            if let Some(drag) = self.drag.as_mut() {
                drag.moved = true;
            }
        }
    }
}
