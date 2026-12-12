//! The priority picker: one row drawn over the todo it is for, with a chip per level.
use super::{Out, width};
use crate::{
    app::{App, Target, Viewport},
    model::MAX_PRIORITY,
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};

const LABEL: &str = " Priority: ";

/// Chip text for `level` in the full, then the compact form.
fn chip(level: Option<u8>, full: bool) -> String {
    match (level, full) {
        (Some(l), true) => format!(" P{l} "),
        (Some(l), false) => format!(" {l}"),
        (None, true) => " none ".to_string(),
        (None, false) => " -".to_string(),
    }
}

pub fn draw(buf: &mut Buffer, app: &App, view: &Viewport, out: &mut Out) {
    let Some(i) = app.prio_pick else { return };
    let Some(todo) = app.store.item(app.list, i) else {
        return;
    };
    let theme = app.cfg.theme;
    let rows = view.rows;
    // a row that is folded away or scrolled off has no place to draw the picker
    let Some(line) = app
        .row_of(i)
        .and_then(|row| row.checked_sub(view.offset))
        .filter(|&line| line < usize::from(rows.height))
    else {
        return;
    };
    let y = rows.y + u16::try_from(line).unwrap_or(0);
    let row = Rect::new(rows.x, y, rows.width, 1);
    for x in row.left()..row.right() {
        buf[(x, y)].reset();
    }
    buf.set_style(row, Style::new().bg(theme.hover).fg(theme.fg));

    let levels: Vec<Option<u8>> = std::iter::once(None)
        .chain((0..=MAX_PRIORITY).map(Some))
        .collect();
    // full chips have a space between them; the compact ones sit side by side
    let gap = |full| u16::from(full);
    let chips_w = |full| -> u16 {
        levels
            .iter()
            .map(|&l| width(&chip(l, full)) + gap(full))
            .sum::<u16>()
    };
    // widest layout that fits: label + full chips, full chips, compact chips
    let (label, full) = if row.width >= width(LABEL) + chips_w(true) {
        (true, true)
    } else if row.width >= chips_w(true) {
        (false, true)
    } else {
        (false, false)
    };
    let mut x = row.x;
    if label {
        buf.set_string(
            x,
            y,
            LABEL,
            Style::new()
                .bg(theme.hover)
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        );
        x += width(LABEL);
    }
    for level in levels {
        let text = chip(level, full);
        let w = width(&text);
        if x + w > row.right() {
            break;
        }
        let target = Target::PrioPick(level);
        let color = level.map_or(theme.dim, |l| theme.priority[usize::from(l)]);
        let mut style = Style::new().bg(theme.hover).fg(color);
        if app.hover == Some(target) {
            style = Style::new()
                .bg(theme.accent)
                .fg(theme.bar)
                .add_modifier(Modifier::BOLD);
        } else if level == todo.priority {
            style = Style::new()
                .bg(theme.select)
                .fg(color)
                .add_modifier(Modifier::BOLD);
        }
        buf.set_string(x, y, &text, style);
        out.hit(Rect::new(x, y, w, 1), target);
        x += w + gap(full);
    }
}
