//! Keyboard handling: configurable vim-style actions, and the inline text editor keys.
use super::{App, EditKind};
use crate::config::Action;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    pub fn on_key(&mut self, key: KeyEvent) {
        self.next_event();
        self.drag = None; // a lost mouse-up must not leave a drag stuck
        self.tab_drag = None; // any key also cancels a tab drag
        if self.confirm.is_some() {
            self.confirm_key(key);
        } else if self.edit.is_some() {
            self.edit_key(key);
        } else if self.show_help {
            self.show_help = false;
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

    fn run(&mut self, action: Action) {
        let end = self.items_len().saturating_sub(1);
        let (list, sel) = (self.list, self.sel);
        match action {
            Action::Quit => self.quit_now(),
            Action::Down => self.sel = (sel + 1).min(end),
            Action::Up => self.sel = sel.saturating_sub(1),
            Action::Top => self.sel = 0,
            Action::Bottom => self.sel = end,
            Action::Toggle => {
                self.store.toggle(list, sel);
            }
            Action::Add => self.start_edit(EditKind::NewTodo),
            Action::Edit => self.start_edit(EditKind::Todo(sel)),
            Action::Delete => self.ask_delete_todo(sel),
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::MoveUp => self.move_sel(sel.checked_sub(1)),
            Action::MoveDown => self.move_sel(Some(sel + 1)),
            Action::MoveListLeft => self.move_tab(list.checked_sub(1)),
            Action::MoveListRight => self.move_tab(Some(list + 1)),
            Action::NextList => self.switch_list((list + 1) % self.store.lists.len()),
            Action::PrevList => {
                self.switch_list((list + self.store.lists.len() - 1) % self.store.lists.len());
            }
            Action::NewList => self.start_edit(EditKind::NewList),
            Action::RenameList => self.start_edit(EditKind::RenameList(list)),
            Action::DeleteList => self.ask_delete_list(list),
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

    fn move_sel(&mut self, to: Option<usize>) {
        if let Some(to) = to
            && self.store.move_item(self.list, self.sel, to)
        {
            self.sel = to;
        }
    }
}
