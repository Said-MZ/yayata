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

const MOUSE_HELP: [(&str, &str); 14] = [
    ("click checkbox", "toggle"),
    ("double-click text", "edit"),
    ("click flag / P1", "pick the priority"),
    ("click clock / date", "set the due date, with presets"),
    ("click Sort / lock", "sort menu (click a row)"),
    ("click countdown/date", "switch the due display"),
    (
        "click \u{22ef} / right-click",
        "row menu: indent, move, delete",
    ),
    ("drag handle/text", "reorder, sideways nests"),
    ("click chevron", "fold / unfold"),
    ("drag tab", "reorder lists"),
    ("right-click tab", "delete list (asks first)"),
    ("wheel", "scroll / switch list"),
    ("click the cross", "delete todo (asks first)"),
    ("click pencil", "edit"),
];

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let theme = app.cfg.theme;
    let key_style = Style::new().fg(theme.accent).add_modifier(Modifier::BOLD);
    let mouse_style = Style::new().fg(theme.accent2).add_modifier(Modifier::BOLD);
    let row = |label: String, style: Style, description: &'static str| {
        Line::from(vec![
            Span::styled(format!(" {label:<22}"), style),
            Span::raw(description),
        ])
    };

    // the mouse comes first: it is the main way to use the app, and a short terminal cuts the end
    let mut lines: Vec<Line> = MOUSE_HELP
        .map(|(gesture, what)| row(gesture.to_string(), mouse_style, what))
        .into();
    lines.push(Line::raw(""));
    lines.extend(Action::ALL.into_iter().map(|action| {
        let keys: Vec<&str> = app
            .cfg
            .keys
            .bindings(action)
            .iter()
            .map(|b| b.text.as_str())
            .collect();
        row(keys.join(" "), key_style, action.description())
    }));

    let popup_w = 56.min(area.width);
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
