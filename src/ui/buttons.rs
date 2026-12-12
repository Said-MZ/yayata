//! The clickable button bar and the mouse hint line.
use super::{Out, fit, width};
use crate::app::{App, Button, Target};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};

pub fn draw(buf: &mut Buffer, app: &App, area: Rect, out: &mut Out) {
    let theme = app.cfg.theme;
    buf.set_style(area, Style::new().bg(theme.bg).fg(theme.dim));
    let buttons = [
        (Button::Add, format!(" {} Add ", app.cfg.icons.add), true),
        (Button::Undo, " Undo ".to_string(), app.store.can_undo()),
        (Button::Redo, " Redo ".to_string(), app.store.can_redo()),
        (Button::Theme, " Theme ".to_string(), true),
        (Button::Help, " Help ".to_string(), true),
        (Button::Quit, " Quit ".to_string(), true),
    ];
    let mut x = area.x + 1;
    for (button, label, enabled) in buttons {
        let label_width = width(&label);
        if x + label_width > area.right() {
            break;
        }
        let style = if !enabled {
            Style::new().bg(theme.bg).fg(theme.dim)
        } else if app.hover == Some(Target::Btn(button)) {
            Style::new()
                .bg(theme.accent)
                .fg(theme.bar)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().bg(theme.select).fg(theme.fg)
        };
        buf.set_string(x, area.y, &label, style);
        out.hit(Rect::new(x, area.y, label_width, 1), Target::Btn(button));
        x += label_width + 1;
    }
    if app.cfg.layout.show_help_hint {
        draw_hint(buf, app, area, x);
    }
}

fn draw_hint(buf: &mut Buffer, app: &App, area: Rect, buttons_end: u16) {
    let icons = &app.cfg.icons;
    let hint = format!(
        "click {} toggle · {} priority · {} due · {} menu · drag {} reorder",
        icons.unchecked, icons.priority, icons.due, icons.more, icons.handle
    );
    let room = area.right().saturating_sub(buttons_end + 1);
    if room > 20 {
        let hint = fit(&hint, usize::from(room));
        let x = area.right().saturating_sub(width(&hint) + 1);
        buf.set_string(
            x,
            area.y,
            hint,
            Style::new().bg(app.cfg.theme.bg).fg(app.cfg.theme.dim),
        );
    }
}
