use super::{Out, block, cols, width};
use crate::app::{App, EditKind, Target};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

pub fn draw(frame: &mut Frame, app: &App, area: Rect, out: &mut Out) {
    let theme = app.cfg.theme;
    let title = Span::styled(
        " yayata ",
        Style::new().fg(theme.accent2).add_modifier(Modifier::BOLD),
    );
    let outer = block(app, false).title(Line::from(title));
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let drag = app.tab_drag().filter(|d| d.gap.is_some());
    let mut gaps = vec![]; // screen x of the gap before each tab, then after the last one
    let mut x = inner.x + 1;
    for (i, list) in app.store.lists.iter().enumerate() {
        let renaming = app
            .edit
            .as_ref()
            .filter(|e| e.kind == EditKind::RenameList(i));
        let label = if let Some(edit) = renaming {
            format!(" {} ", edit.text())
        } else {
            let (done, total) = app.store.counts(i);
            format!(" {} {} {done}/{total} ", app.cfg.icons.list, list.name)
        };
        let label_width = width(&label);
        if x + label_width > inner.right() {
            break; // shortcut: no tab overflow scrolling; the wheel over the tabs still switches lists
        }
        gaps.push(x - 1);
        let style = if drag.is_some_and(|d| d.from == i) {
            // the lifted tab: select colors and an underline, so it reads as picked up
            Style::new()
                .bg(theme.select)
                .fg(theme.accent)
                .add_modifier(Modifier::UNDERLINED)
        } else if i == app.list {
            Style::new()
                .bg(theme.accent)
                .fg(theme.bar)
                .add_modifier(Modifier::BOLD)
        } else if app.hover == Some(Target::Tab(i)) {
            Style::new().bg(theme.hover).fg(theme.fg)
        } else {
            Style::new().fg(theme.dim)
        };
        let rect = Rect::new(x, inner.y, label_width, 1);
        frame.render_widget(Paragraph::new(label).style(style), rect);
        if let Some(edit) = renaming {
            out.cursor = Some(Position::new(x + 1 + cols(edit.cursor()), inner.y));
        }
        out.hit(rect, Target::Tab(i));
        x += label_width + 1;
    }
    gaps.push(x - 1);
    draw_drop_bar(frame, app, &gaps, inner.y);
    draw_new_tab(frame, app, x, inner, out);
}

/// A bold bar in the gap where the dragged tab would land.
fn draw_drop_bar(frame: &mut Frame, app: &App, gaps: &[u16], y: u16) {
    let theme = app.cfg.theme;
    if let Some(drag) = app.tab_drag()
        && drag.target().is_some()
        && let Some(&x) = drag.gap.and_then(|gap| gaps.get(gap))
    {
        let style = Style::new()
            .bg(theme.bg)
            .fg(theme.accent2)
            .add_modifier(Modifier::BOLD);
        frame.buffer_mut().set_string(x, y, "┃", style);
    }
}

/// The "+" tab; while a new list is being named it becomes the input box.
fn draw_new_tab(frame: &mut Frame, app: &App, x: u16, inner: Rect, out: &mut Out) {
    let theme = app.cfg.theme;
    let naming = app.edit.as_ref().filter(|e| e.kind == EditKind::NewList);
    let label = match naming {
        Some(edit) => format!(" {} + ", edit.text()),
        None => format!(" {} ", app.cfg.icons.add),
    };
    let label_width = width(&label).max(3);
    // While naming a list the box must stay visible, so it shifts left over the overflowing tabs.
    let x = if naming.is_some() {
        x.min(inner.right().saturating_sub(label_width))
    } else {
        x
    };
    if x + label_width > inner.right() {
        return;
    }
    let rect = Rect::new(x, inner.y, label_width, 1);
    let hot = naming.is_some() || app.hover == Some(Target::NewTab);
    let style = if hot {
        Style::new().bg(theme.hover).fg(theme.accent2)
    } else {
        Style::new().fg(theme.accent2)
    };
    frame.render_widget(Paragraph::new(label).style(style), rect);
    if let Some(edit) = naming {
        out.cursor = Some(Position::new(x + 1 + cols(edit.cursor()), inner.y));
    }
    out.hit(rect, Target::NewTab);
}
