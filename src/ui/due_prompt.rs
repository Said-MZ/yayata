//! The due-date prompt: one row drawn over the todo it is for, with a live preview of the date.
use super::{Out, fit, width};
use crate::{
    app::{App, EditKind, Viewport},
    due,
};
use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect},
    style::{Modifier, Style},
};

const LABEL: &str = " Due: ";

pub fn draw(buf: &mut Buffer, app: &App, view: &Viewport, out: &mut Out) {
    let Some(edit) = app.edit.as_ref() else {
        return;
    };
    let EditKind::Due(i) = edit.kind else { return };
    let theme = app.cfg.theme;
    let rows = view.rows;
    let line = u16::try_from(
        app.row_of(i)
            .map_or(0, |row| row.saturating_sub(view.offset)),
    )
    .unwrap_or(u16::MAX);
    let y = rows.y + line.min(rows.height.saturating_sub(1));
    let row = Rect::new(rows.x, y, rows.width, 1);
    for x in row.left()..row.right() {
        buf[(x, y)].reset();
    }
    buf.set_style(row, Style::new().bg(theme.hover).fg(theme.fg));

    let (preview, color) = match due::parse(edit.text(), chrono::Local::now()) {
        Ok(Some(secs)) => (
            due::local(secs).map_or(String::new(), |t| {
                format!("→ {}", t.format("%a %b %d %H:%M"))
            }),
            theme.accent2,
        ),
        Ok(None) => ("→ no due date".to_string(), theme.dim),
        Err(_) => ("? not understood".to_string(), theme.danger),
    };
    let preview_w = width(&preview) + 2;
    buf.set_string(
        row.x,
        y,
        LABEL,
        Style::new()
            .bg(theme.hover)
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
    );
    let text_x = row.x + width(LABEL);
    // the preview only shows when the typed text keeps at least 8 columns
    let text_room = row.width.saturating_sub(width(LABEL));
    let room = if text_room >= preview_w + 8 {
        text_room - preview_w
    } else {
        text_room.max(1)
    };
    let window = edit.window(usize::from(room));
    buf.set_string(
        text_x,
        y,
        &window.text,
        Style::new().bg(theme.hover).fg(theme.fg),
    );
    let preview_x = row.right().saturating_sub(preview_w);
    if preview_x >= text_x + room {
        buf.set_string(
            preview_x,
            y,
            fit(&preview, usize::from(preview_w - 1)),
            Style::new().bg(theme.hover).fg(color),
        );
    }
    out.cursor = Some(Position::new(text_x + window.col, y));
}
