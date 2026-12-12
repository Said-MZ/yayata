//! The row menu: the todo-level actions that have a key but no icon on the row.
use super::{App, EditKind, RowMenu};
use crate::config::Action;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// One line of the row menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Indent,
    Outdent,
    MoveUp,
    MoveDown,
    /// Opens the list of lists to move the todo to.
    MoveTo,
    Priority,
    Due,
    Delete,
    /// A destination list, in the "move to" step.
    List(usize),
}

impl MenuEntry {
    #[must_use]
    pub fn label(self, app: &App) -> String {
        match self {
            MenuEntry::Indent => "Indent".into(),
            MenuEntry::Outdent => "Outdent".into(),
            MenuEntry::MoveUp => "Move up".into(),
            MenuEntry::MoveDown => "Move down".into(),
            MenuEntry::MoveTo => "Move to list ›".into(),
            MenuEntry::Priority => "Priority…".into(),
            MenuEntry::Due => "Due date…".into(),
            MenuEntry::Delete => "Delete".into(),
            MenuEntry::List(i) => app.store.lists[i].name.clone(),
        }
    }
}

impl App {
    /// The lines of the open menu: the todo actions, or the other lists after "Move to list".
    #[must_use]
    pub fn menu_entries(&self) -> Vec<MenuEntry> {
        let Some(menu) = &self.row_menu else {
            return vec![];
        };
        let lists = self.store.lists.len();
        if menu.lists {
            return (0..lists)
                .filter(|&l| l != self.list)
                .map(MenuEntry::List)
                .collect();
        }
        let mut entries = vec![
            MenuEntry::Indent,
            MenuEntry::Outdent,
            MenuEntry::MoveUp,
            MenuEntry::MoveDown,
        ];
        entries.extend((lists > 1).then_some(MenuEntry::MoveTo));
        entries.extend([MenuEntry::Priority, MenuEntry::Due, MenuEntry::Delete]);
        entries
    }

    /// Open the menu for todo `i`, next to where the pointer is.
    pub(super) fn open_row_menu(&mut self, i: usize) {
        if i < self.items_len() {
            self.drag = None; // a held drag must not reorder todos behind the menu
            self.row_menu = Some(RowMenu {
                todo: i,
                at: 0,
                lists: false,
                pos: self.pointer,
            });
        }
    }

    /// Do what a menu line says. The menu closes, except for "Move to list", which swaps
    /// its lines for the lists.
    pub(super) fn pick_menu(&mut self, entry: MenuEntry) {
        let Some(menu) = self.row_menu.take() else {
            return;
        };
        let (i, list) = (menu.todo, self.list);
        match entry {
            MenuEntry::MoveTo => {
                self.row_menu = Some(RowMenu {
                    lists: true,
                    at: 0,
                    ..menu
                });
            }
            MenuEntry::List(to) => {
                if self.store.move_to_list(list, i, to) {
                    let name = self.store.lists[to].name.clone();
                    self.clamp();
                    self.flash(format!("moved to {name}"));
                }
            }
            MenuEntry::Priority => {
                self.sel = i;
                self.prio_pick = Some(i);
            }
            MenuEntry::Due => {
                self.sel = i;
                self.start_edit(EditKind::Due(i));
            }
            MenuEntry::Delete => self.ask_delete_todo(i),
            MenuEntry::Indent | MenuEntry::Outdent | MenuEntry::MoveUp | MenuEntry::MoveDown => {
                self.sel = i; // `run` acts on the selection
                self.run(match entry {
                    MenuEntry::Indent => Action::Indent,
                    MenuEntry::Outdent => Action::Outdent,
                    MenuEntry::MoveUp => Action::MoveUp,
                    _ => Action::MoveDown,
                });
            }
        }
    }

    /// The menu is modal: j/k or arrows move, Enter picks, Esc or q closes.
    pub(super) fn row_menu_key(&mut self, key: KeyEvent) {
        let entries = self.menu_entries();
        let Some(menu) = self.row_menu.as_mut() else {
            return;
        };
        let at = menu.at.min(entries.len().saturating_sub(1));
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => menu.at = (at + 1).min(entries.len() - 1),
            KeyCode::Up | KeyCode::Char('k') => menu.at = at.saturating_sub(1),
            KeyCode::Enter => self.pick_menu(entries[at]),
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => self.quit_now(),
            KeyCode::Esc | KeyCode::Char('q') => self.row_menu = None,
            _ => {}
        }
    }
}
