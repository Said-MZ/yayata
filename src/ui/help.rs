//! The centered key/mouse cheat sheet, built from the live key map.
use super::block;
use crate::{app::App, config::Action};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
};

const MOUSE_HELP: [(&str, &str); 8] = [
    ("click checkbox", "toggle"),
    ("double-click text", "edit"),
    ("drag handle/text", "reorder, drag sideways to nest"),
    ("click chevron", "fold / unfold"),
    ("drag tab", "reorder lists"),
    ("right-click tab", "delete list (asks first)"),
    (
        "right-click todo",
        "row menu: indent, move, priority, due, delete",
    ),
    ("wheel", "scroll / switch list"),
];

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let theme = app.cfg.theme;
    let key_style = Style::new().fg(theme.accent).add_modifier(Modifier::BOLD);
    let mouse_style = Style::new().fg(theme.accent2).add_modifier(Modifier::BOLD);
    let row = |label: String, style: Style, description: &'static str| {
        Line::from(vec![
            Span::styled(format!(" {label:<18}"), style),
            Span::raw(description),
        ])
    };

    let mut lines: Vec<Line> = Action::ALL
        .into_iter()
        .map(|action| {
            let keys: Vec<&str> = app
                .cfg
                .keys
                .bindings(action)
                .iter()
                .map(|b| b.text.as_str())
                .collect();
            row(keys.join(" "), key_style, action.description())
        })
        .collect();
    lines.push(Line::raw(""));
    lines.extend(MOUSE_HELP.map(|(gesture, what)| row(gesture.to_string(), mouse_style, what)));

    let popup_w = 46.min(area.width);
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
        .title(" Keys & mouse (any key closes) ")
        .style(Style::new().bg(theme.bar).fg(theme.fg));
    frame.render_widget(Paragraph::new(lines).block(outer), popup);
}
