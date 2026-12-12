//! The row menu: a small popup next to the pointer with the todo-level actions.
use super::{Out, block, width};
use crate::app::{App, MenuEntry, Target};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Clear, Paragraph},
};

pub fn draw(frame: &mut Frame, app: &App, area: Rect, out: &mut Out) {
    let Some(menu) = &app.row_menu else { return };
    let theme = app.cfg.theme;
    let entries = app.menu_entries();
    if entries.is_empty() {
        return;
    }
    let labels: Vec<String> = entries.iter().map(|e| e.label(app)).collect();
    let inner_w = labels.iter().map(|l| width(l)).max().unwrap_or(0).max(16) + 2;
    let popup_w = (inner_w + 2).min(area.width);
    let popup_h = u16::try_from(entries.len() + 2)
        .unwrap_or(u16::MAX)
        .min(area.height);
    // below the pointer, or above it when the bottom edge is too close; kept on screen
    let (px, py) = menu.pos;
    let x = px.min(area.right().saturating_sub(popup_w)).max(area.x);
    let y = if py + 1 + popup_h <= area.bottom() {
        py + 1
    } else {
        py.saturating_sub(popup_h).max(area.y)
    };
    let popup = Rect::new(x, y, popup_w, popup_h);
    let at = menu.at.min(entries.len() - 1);
    let lines: Vec<Line> = entries
        .iter()
        .zip(&labels)
        .enumerate()
        .map(|(i, (entry, label))| {
            let mut style = if *entry == MenuEntry::Delete {
                Style::new().fg(theme.danger)
            } else {
                Style::new()
            };
            if i == at {
                style = style
                    .bg(theme.select)
                    .fg(if *entry == MenuEntry::Delete {
                        theme.danger
                    } else {
                        theme.accent
                    })
                    .add_modifier(Modifier::BOLD);
            }
            Line::styled(format!(" {label:<w$}", w = usize::from(inner_w) - 1), style)
        })
        .collect();
    frame.render_widget(Clear, popup);
    let title = if menu.lists { " Move to " } else { " Todo " };
    let outer = block(app, true)
        .title(title)
        .style(Style::new().bg(theme.bar).fg(theme.fg));
    frame.render_widget(Paragraph::new(lines).block(outer), popup);
    out.hit(popup, Target::MenuPopup);
    let shown = usize::from(popup_h.saturating_sub(2));
    for i in 0..entries.len().min(shown) {
        let row_y = popup.y + 1 + u16::try_from(i).unwrap_or(0);
        out.hit(
            Rect::new(popup.x + 1, row_y, popup.width.saturating_sub(2), 1),
            Target::MenuItem(i),
        );
    }
}
