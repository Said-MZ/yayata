//! The inline "delete?" prompt: one row drawn over the todo it asks about, or over the tab bar for a list.
use super::{Out, fit, width};
use crate::app::{App, Pending, Target, Viewport};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};

const DELETE: &str = " Delete ";
const CANCEL: &str = " Cancel ";

/// `tabs` is the screen area of the tab bar; a list prompt replaces its row.
pub fn draw(buf: &mut Buffer, app: &App, view: &Viewport, tabs: Rect, out: &mut Out) {
    let Some(pending) = app.confirm else { return };
    let theme = app.cfg.theme;
    let rows = view.rows;
    let (question, row) = match pending {
        Pending::Todo(i) => {
            let list = &app.store.lists[app.list];
            let Some(todo) = list.items.get(i) else {
                return;
            };
            let nested = list.subtree_end(i) - i - 1;
            let with = if nested == 0 {
                String::new()
            } else {
                format!(" and {nested} nested")
            };
            let line = u16::try_from(
                app.row_of(i)
                    .map_or(0, |row| row.saturating_sub(view.offset)),
            )
            .unwrap_or(u16::MAX);
            let y = rows.y + line.min(rows.height.saturating_sub(1));
            (
                format!("Delete \"{}\"{with}?", todo.text),
                Rect::new(rows.x, y, rows.width, 1),
            )
        }
        Pending::List(i) => {
            let Some(list) = app.store.lists.get(i) else {
                return;
            };
            let n = list.items.len();
            let todos = if n == 1 { "todo" } else { "todos" };
            (
                format!("Delete list \"{}\" ({n} {todos})?", list.name),
                Rect::new(tabs.x + 1, tabs.y + 1, tabs.width.saturating_sub(2), 1),
            )
        }
    };
    let y = row.y;
    for x in row.left()..row.right() {
        buf[(x, y)].reset();
    }
    buf.set_style(row, Style::new().bg(theme.hover).fg(theme.fg));

    let cancel_x = row.right().saturating_sub(width(CANCEL) + 1);
    let delete_x = cancel_x.saturating_sub(width(DELETE) + 1);
    let room = usize::from(delete_x.saturating_sub(row.x + 2));
    buf.set_string(
        row.x + 1,
        y,
        fit(&question, room),
        Style::new()
            .bg(theme.hover)
            .fg(theme.fg)
            .add_modifier(Modifier::BOLD),
    );
    for (x, label, target, color) in [
        (delete_x, DELETE, Target::ConfirmDelete, theme.danger),
        (cancel_x, CANCEL, Target::ConfirmCancel, theme.accent),
    ] {
        let style = if app.hover == Some(target) {
            Style::new().bg(color).fg(theme.bar)
        } else {
            Style::new().bg(theme.select).fg(color)
        };
        buf.set_string(x, y, label, style.add_modifier(Modifier::BOLD));
        out.hit(Rect::new(x, y, width(label), 1), target);
    }
}
