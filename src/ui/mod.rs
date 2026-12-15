//! Drawing. Every clickable thing registers its rect while it is drawn; `draw` then
//! stores them in the app. Drawing only reads the app, apart from that final hand-off.
mod buttons;
mod confirm;
mod due_prompt;
mod help;
mod list;
mod prio_picker;
mod row_menu;
mod sort;
mod status;
mod tabs;

use crate::app::{App, Feedback, HitMap, Target};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use ratatui::{
    Frame, Terminal,
    backend::Backend,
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

/// Truncate to `max` terminal columns (wide characters count as 2), adding "…" when cut.
fn fit(text: &str, max: usize) -> String {
    if UnicodeWidthStr::width(text) <= max {
        return text.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w + 1 > max {
            break; // keep one column for the ellipsis
        }
        out.push(c);
        used += w;
    }
    if max > 0 {
        out.push('…');
    }
    out
}

fn block(app: &App, active: bool) -> Block<'static> {
    let theme = app.cfg.theme;
    Block::bordered()
        .border_type(app.cfg.layout.border)
        .border_style(Style::new().fg(if active { theme.accent } else { theme.border }))
        .style(Style::new().bg(theme.bg))
}

/// Draw one frame and apply what it measured (hit rects, viewport) to the app.
///
/// # Errors
/// Fails when the terminal backend cannot be written to.
pub fn render<B: Backend>(term: &mut Terminal<B>, app: &mut App) -> Result<(), B::Error> {
    let mut feedback = None;
    term.draw(|frame| feedback = Some(draw(frame, app)))?;
    if let Some(feedback) = feedback {
        app.apply(feedback);
    }
    Ok(())
}

/// Draw the whole UI. Reads the app; returns the geometry the next input event needs.
pub fn draw(frame: &mut Frame, app: &App) -> Feedback {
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
        return Feedback {
            view: app.view.clone(),
            hits: HitMap::default(),
            edit_pos: None,
        };
    }

    let footer = u16::from(app.cfg.layout.show_buttons);
    let [tabs_area, list_area, status_area, buttons_area] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(footer),
    ])
    .areas(area);

    // The viewport is measured first because the rows are drawn from it.
    let mut view = app.view.clone();
    view.gaps = app.row_gaps();
    view.rows = list::rows_area(app, list_area);
    view.clamp_offset(app.visible().len() + 1);

    let mut out = Out::default();
    tabs::draw(frame, app, tabs_area, &mut out);
    list::draw(frame, app, &view, list_area, &mut out);
    confirm::draw(frame.buffer_mut(), app, &view, tabs_area, &mut out);
    due_prompt::draw(frame.buffer_mut(), app, &view, &mut out);
    prio_picker::draw(frame.buffer_mut(), app, &view, &mut out);
    status::draw(frame.buffer_mut(), app, status_area);
    if footer == 1 {
        buttons::draw(frame.buffer_mut(), app, buttons_area, &mut out);
    }
    if app.show_help {
        help::draw(frame, app, area);
    }
    sort::draw(frame, app, area, &mut out);
    row_menu::draw(frame, app, area, &mut out);
    if let Some(cursor) = out.cursor {
        frame.set_cursor_position(cursor);
    }
    Feedback {
        view,
        hits: out.hits.into(),
        edit_pos: out.edit_pos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_cuts_by_display_width() {
        assert_eq!(fit("hello", 10), "hello");
        assert_eq!(fit("hello world", 6), "hello…");
        assert_eq!(
            fit("界界", 2),
            "…",
            "a wide char does not fit next to the ellipsis"
        );
        assert_eq!(UnicodeWidthStr::width(fit("界界界界", 5).as_str()), 5);
        assert_eq!(fit("anything", 0), "");
    }

    #[test]
    fn width_counts_columns() {
        assert_eq!(width("abc"), 3);
        assert_eq!(width("界"), 2);
        assert_eq!(cols(usize::MAX), u16::MAX);
    }
}
