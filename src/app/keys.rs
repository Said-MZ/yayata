//! Keyboard handling: configurable vim-style actions, and the inline text editor keys.
use super::{App, EditKind, SortRow};
use crate::config::Action;
use crate::model::MAX_PRIORITY;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    pub fn on_key(&mut self, key: KeyEvent) {
        self.next_event();
        // any key ends a drag (a lost mouse-up must not leave one stuck) and puts a moved todo back
        if let Some(drag) = self.drag.take().filter(|d| d.moved) {
            self.store.undo();
            self.sel = drag.origin;
            self.clamp();
        }
        self.tab_drag = None; // any key also cancels a tab drag
        if self.confirm.is_some() {
            self.confirm_key(key);
        } else if self.edit.is_some() {
            self.edit_key(key);
        } else if self.show_help {
            self.show_help = false;
        } else if self.row_menu.is_some() {
            self.row_menu_key(key);
        } else if self.sort_menu.is_some() {
            self.sort_menu_key(key);
        } else if self.prio_pick.is_some() {
            self.priority_key(key);
        } else if let Some(action) = self.cfg.keys.action_for(&key) {
            self.run(action);
        } else if key.code == KeyCode::Esc {
            self.msg = None;
        }
        self.autosave();
    }

    /// The prompt is modal: Enter deletes, Esc cancels, ctrl+c still quits, other keys do nothing.
    fn confirm_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.answer(true),
            KeyCode::Esc => self.answer(false),
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.quit_now();
            }
            _ => {}
        }
    }

    /// The priority picker is modal: a digit 0-7 sets the priority, `-` or `n` clears
    /// it, and any other key closes it.
    fn priority_key(&mut self, key: KeyEvent) {
        let Some(i) = self.prio_pick.take() else {
            return;
        };
        self.msg = None;
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let level = match key.code {
            KeyCode::Char('c') if !plain => return self.quit_now(),
            KeyCode::Char(c) if plain => match c {
                '-' | 'n' => Some(None),
                _ => c
                    .to_digit(10)
                    .and_then(|d| u8::try_from(d).ok())
                    .filter(|&l| l <= MAX_PRIORITY)
                    .map(Some),
            },
            _ => None,
        };
        if let Some(level) = level {
            self.set_priority_of(i, level);
        }
    }

    /// Set (or clear) todo `i`'s priority as one undo step, keeping the selection on it.
    pub(super) fn set_priority_of(&mut self, i: usize, level: Option<u8>) {
        let list = self.list;
        self.sel = i;
        self.tracked(|s| s.set_priority(list, i, level));
    }

    /// The sort menu is modal: j/k or arrows move, enter picks, esc or s closes.
    fn sort_menu_key(&mut self, key: KeyEvent) {
        let rows = SortRow::all(self.store.locked(self.list).is_some());
        let at = self.sort_menu.unwrap_or(0).min(rows.len() - 1);
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.sort_menu = Some((at + 1).min(rows.len() - 1));
            }
            KeyCode::Up | KeyCode::Char('k') => self.sort_menu = Some(at.saturating_sub(1)),
            KeyCode::Enter => {
                self.sort_menu = None;
                self.apply_sort(rows[at]);
            }
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => self.quit_now(),
            KeyCode::Esc | KeyCode::Char('s' | 'q') => self.sort_menu = None,
            _ => {}
        }
    }

    pub(super) fn apply_sort(&mut self, row: SortRow) {
        let list = self.list;
        let (changed, said) = match row {
            SortRow::Once(k) if self.store.locked(list).is_some() => (
                self.tracked(|s| s.sort_list(list, k, false)),
                format!("sorted by {} and unlocked", k.label()),
            ),
            SortRow::Once(k) => (
                self.tracked(|s| s.sort_list(list, k, false)),
                format!("sorted by {}", k.label()),
            ),
            SortRow::Keep(k) => (
                self.tracked(|s| s.sort_list(list, k, true)),
                format!("kept sorted by {}", k.label()),
            ),
            SortRow::Unlock => (self.store.unlock(list), "unlocked: manual order".into()),
        };
        self.flash(if changed {
            said
        } else {
            "already in that order".into()
        });
    }

    fn edit_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.edit = None,
            KeyCode::Enter => self.submit_edit(),
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => self.quit_now(),
            _ => {
                if let Some(edit) = &mut self.edit {
                    edit.apply(key);
                }
            }
        }
    }

    pub(super) fn run(&mut self, action: Action) {
        let rows = self.visible();
        let at = rows.iter().position(|&i| i == self.sel).unwrap_or(0);
        let row = |r: Option<&usize>| r.copied().unwrap_or(self.sel);
        let (list, sel) = (self.list, self.sel);
        match action {
            Action::Quit => self.quit_now(),
            Action::Down => self.sel = row(rows.get(at + 1)),
            Action::Up => self.sel = row(rows.get(at.wrapping_sub(1))),
            Action::Top => self.sel = row(rows.first()),
            Action::Bottom => self.sel = row(rows.last()),
            Action::Toggle => {
                self.tracked(|s| s.toggle(list, sel));
            }
            Action::Add => self.start_edit(EditKind::NewTodo),
            Action::Edit => self.start_edit(EditKind::Todo(sel)),
            Action::Delete => self.ask_delete_todo(sel),
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::MoveUp => self.move_sel(true),
            Action::MoveDown => self.move_sel(false),
            Action::Indent | Action::Outdent if self.refuse_if_locked() => {}
            Action::Indent => {
                self.store.indent(list, sel);
            }
            Action::Outdent => {
                if let Some(to) = self.store.outdent(list, sel) {
                    self.sel = to;
                }
            }
            Action::Fold => self.fold_sel(),
            Action::Priority => {
                if self.store.item(list, sel).is_some() {
                    self.prio_pick = Some(sel);
                }
            }
            Action::ClearPriority => {
                self.tracked(|s| s.set_priority(list, sel, None));
            }
            Action::Sort => self.sort_menu = Some(0),
            Action::MoveListLeft => self.move_tab(list.checked_sub(1)),
            Action::MoveListRight => self.move_tab(Some(list + 1)),
            Action::NextList => self.switch_list((list + 1) % self.store.lists.len()),
            Action::PrevList => {
                self.switch_list((list + self.store.lists.len() - 1) % self.store.lists.len());
            }
            Action::NewList => self.start_edit(EditKind::NewList),
            Action::RenameList => self.start_edit(EditKind::RenameList(list)),
            Action::DeleteList => self.ask_delete_list(list),
            Action::DueDate => self.start_edit(EditKind::Due(sel)),
            Action::DueView => self.toggle_due_view(),
            Action::Theme => self.cycle_theme(),
            Action::Help => self.show_help = true,
        }
        if self.edit.is_none() {
            self.view.show_row(self.sel); // an opened editor already scrolled itself into view
        }
    }

    fn move_tab(&mut self, to: Option<usize>) {
        if let Some(to) = to
            && self.store.move_list(self.list, to)
        {
            self.list = to;
        }
    }

    /// Swap the todo with its previous or next sibling.
    fn move_sel(&mut self, up: bool) {
        if self.refuse_if_locked() {
            return;
        }
        if let Some(to) = self.store.move_sibling(self.list, self.sel, up) {
            self.sel = to;
        }
    }

    /// Fold the selected todo's children, or the parent's when it has none.
    fn fold_sel(&mut self) {
        let list = &self.store.lists[self.list];
        let target = if list.has_children(self.sel) {
            Some(self.sel)
        } else {
            list.parent(self.sel)
        };
        if let Some(i) = target {
            self.store.toggle_fold(self.list, i);
            self.clamp();
        }
    }
}
