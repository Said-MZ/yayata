//! The due-date prompt: one row drawn over the todo it is for, with a live preview of the date.
use super::{Out, fit, width};
use crate::{
    app::{App, EditKind, Target, Viewport},
    due::{self, Preset},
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
    let line = app.row_of(i).map_or(0, |row| {
        view.line_of(row)
            .unwrap_or(if row < view.offset { 0 } else { u16::MAX })
    });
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
    out.edit_pos = Some((text_x, window.start));
    out.hit(row, Target::DuePrompt);
    draw_presets(buf, app, rows, row, text_x, out);
}

/// One click sets the date: chips on the line below the prompt (above it on the last line),
/// lined up under the typed text. They cover the neighbouring todo while the prompt is open.
fn draw_presets(buf: &mut Buffer, app: &App, rows: Rect, prompt: Rect, text_x: u16, out: &mut Out) {
    let theme = app.cfg.theme;
    let y = if prompt.y + 1 < rows.bottom() {
        prompt.y + 1
    } else {
        prompt.y - 1 // the list has at least two lines: the terminal-too-small screen sees to it
    };
    let line = Rect::new(prompt.x, y, prompt.width, 1);
    for x in line.left()..line.right() {
        buf[(x, y)].reset();
    }
    buf.set_style(line, Style::new().bg(theme.hover).fg(theme.fg));
    out.hit(line, Target::DuePrompt); // the covered todo's targets must not leak through
    let mut x = text_x.min(line.right());
    for preset in Preset::ALL {
        let label = format!(" {} ", preset.label());
        let w = width(&label);
        if x + w > line.right() {
            break;
        }
        let target = Target::DuePreset(preset);
        let color = if preset == Preset::Clear {
            theme.danger
        } else {
            theme.accent2
        };
        let style = if app.hover == Some(target) {
            Style::new().bg(color).fg(theme.bar)
        } else {
            Style::new().bg(theme.select).fg(color)
        };
        buf.set_string(x, y, &label, style.add_modifier(Modifier::BOLD));
        out.hit(Rect::new(x, y, w, 1), target);
        x += w + 1;
    }
}
