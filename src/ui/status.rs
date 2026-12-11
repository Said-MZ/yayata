//! Neovim/lualine-style status line with powerline separators.
use super::{fit, width};
use crate::app::App;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};

/// One status segment: text, foreground, background.
type Segment = (String, Color, Color);

pub fn draw(buf: &mut Buffer, app: &App, area: Rect) {
    let theme = app.cfg.theme;
    let icons = &app.cfg.icons;
    buf.set_style(area, Style::new().bg(theme.bar).fg(theme.fg));

    let (mode, mode_color) = if app.show_help {
        ("HELP", theme.accent2)
    } else if app.confirm.is_some() {
        ("CONFIRM", theme.danger)
    } else if app.edit.is_some() {
        ("INSERT", theme.done)
    } else {
        ("NORMAL", theme.accent)
    };
    let name = &app.store.lists[app.list].name;
    let left: [Segment; 2] = [
        (format!(" {mode} "), theme.bar, mode_color),
        (format!(" {} {name} ", icons.list), theme.fg, theme.select),
    ];
    let mut x = area.x;
    for (k, (text, fg, bg)) in left.iter().enumerate() {
        buf.set_string(
            x,
            area.y,
            text,
            Style::new().fg(*fg).bg(*bg).add_modifier(Modifier::BOLD),
        );
        x += width(text);
        let next_bg = left.get(k + 1).map_or(theme.bar, |next| next.2);
        buf.set_string(x, area.y, &icons.sep_left, Style::new().fg(*bg).bg(next_bg));
        x += width(&icons.sep_left);
    }

    let (done, total) = app.store.counts(app.list);
    let percent = (done * 100).checked_div(total).unwrap_or(0);
    let position = if total == 0 {
        "0:0".to_string()
    } else {
        format!("{}:{total}", app.sel + 1)
    };
    let right: [Segment; 3] = [
        (format!(" {done}/{total} "), theme.fg, theme.select),
        (format!(" {percent}% "), theme.bar, theme.accent2),
        (format!(" {position} "), theme.bar, theme.accent),
    ];
    let right_width: u16 = right
        .iter()
        .map(|(text, ..)| width(text) + width(&icons.sep_right))
        .sum();
    let mut rx = area.right().saturating_sub(right_width);
    let mut previous_bg = theme.bar;
    for (text, fg, bg) in &right {
        buf.set_string(
            rx,
            area.y,
            &icons.sep_right,
            Style::new().fg(*bg).bg(previous_bg),
        );
        rx += width(&icons.sep_right);
        buf.set_string(
            rx,
            area.y,
            text,
            Style::new().fg(*fg).bg(*bg).add_modifier(Modifier::BOLD),
        );
        rx += width(text);
        previous_bg = *bg;
    }

    // feedback message between the two halves
    let drop_hint = app.drop_hint();
    let flash = app.msg.as_ref().filter(|f| f.is_fresh());
    if let Some(text) = drop_hint.as_deref().or(flash.map(|f| f.text.as_str())) {
        let room = area
            .right()
            .saturating_sub(right_width)
            .saturating_sub(x + 2);
        buf.set_string(
            x + 1,
            area.y,
            fit(text, usize::from(room)),
            Style::new().bg(theme.bar).fg(theme.accent2),
        );
    }
}
