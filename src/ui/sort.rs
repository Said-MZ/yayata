//! The centered sort menu.
use super::{Out, block};
use crate::app::{App, SortRow, Target};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Clear, Paragraph},
};

pub fn draw(frame: &mut Frame, app: &App, area: Rect, out: &mut Out) {
    let Some(at) = app.sort_menu else { return };
    let theme = app.cfg.theme;
    let rows = SortRow::all(app.store.locked(app.list).is_some());
    let lines: Vec<Line> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let style = if i == at.min(rows.len() - 1) {
                Style::new()
                    .bg(theme.select)
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            Line::styled(format!(" {:<28}", row.label()), style)
        })
        .collect();
    let popup_w = 32.min(area.width);
    let popup_h = u16::try_from(lines.len() + 2)
        .unwrap_or(u16::MAX)
        .min(area.height);
    let popup = Rect::new(
        area.x + (area.width - popup_w) / 2,
        area.y + (area.height - popup_h) / 2,
        popup_w,
        popup_h,
    );
    frame.render_widget(Clear, popup);
    let outer = block(app, true)
        .title(" Sort (esc closes) ")
        .style(Style::new().bg(theme.bar).fg(theme.fg));
    frame.render_widget(Paragraph::new(lines).block(outer), popup);
    out.hit(popup, Target::SortMenu);
    // one target per row that is not cut off by a short terminal
    let shown = usize::from(popup_h.saturating_sub(2));
    for i in 0..rows.len().min(shown) {
        let y = popup.y + 1 + u16::try_from(i).unwrap_or(0);
        out.hit(
            Rect::new(popup.x + 1, y, popup.width.saturating_sub(2), 1),
            Target::SortRow(i),
        );
    }
}
