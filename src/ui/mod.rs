//! Drawing. Every clickable thing registers its rect while it is drawn; `draw` then
//! stores them in the app. Drawing only reads the app, apart from that final hand-off.
mod buttons;
mod help;
mod list;
mod status;
mod tabs;

use crate::app::{App, HitMap, Target};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Position, Rect},
    style::Style,
    text::Line,
    widgets::{Block, Paragraph},
};

/// What drawing learned that the app needs for the next input event.
#[derive(Default)]
struct Out {
    hits: Vec<(Rect, Target)>,
    cursor: Option<Position>,
    edit_pos: Option<(u16, usize)>,
}

impl Out {
    fn hit(&mut self, rect: Rect, target: Target) {
        self.hits.push((rect, target));
    }
}

/// Display width in terminal columns.
fn width(text: &str) -> u16 {
    cols(Line::from(text).width())
}

fn cols(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// Truncate to `max` columns (char based; wide glyphs in todo text may overflow slightly).
fn fit(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        text.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

fn block(app: &App, active: bool) -> Block<'static> {
    let theme = app.cfg.theme;
    Block::bordered()
        .border_type(app.cfg.layout.border)
        .border_style(Style::new().fg(if active { theme.accent } else { theme.border }))
        .style(Style::new().bg(theme.bg))
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let theme = app.cfg.theme;
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::new().bg(theme.bg).fg(theme.fg)),
        area,
    );
    if area.width < 30 || area.height < 9 {
        frame.render_widget(
            Paragraph::new("terminal too small").style(Style::new().fg(theme.dim)),
            area,
        );
        return;
    }

    let footer = u16::from(app.cfg.layout.show_buttons);
    let [tabs_area, list_area, status_area, buttons_area] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(footer),
    ])
    .areas(area);

    // The viewport must be known before rows are drawn; this is the only pre-draw mutation.
    app.view.rows = list::rows_area(app, list_area);
    app.view.clamp_offset(app.items_len() + 1);

    let mut out = Out::default();
    tabs::draw(frame, app, tabs_area, &mut out);
    list::draw(frame, app, list_area, &mut out);
    status::draw(frame.buffer_mut(), app, status_area);
    if footer == 1 {
        buttons::draw(frame.buffer_mut(), app, buttons_area, &mut out);
    }
    if app.show_help {
        help::draw(frame, app, area);
    }

    app.hits = HitMap::from_vec(out.hits);
    app.edit_pos = out.edit_pos;
    if let Some(cursor) = out.cursor {
        frame.set_cursor_position(cursor);
    }
}
