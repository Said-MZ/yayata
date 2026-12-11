//! The todo rows, the "add" row and the scrollbar.
use super::{Out, block, fit, width};
use crate::app::{App, EditKind, Target, Viewport};
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState},
};

/// Screen area of the rows, inside the border and horizontal padding.
pub fn rows_area(app: &App, area: Rect) -> Rect {
    let inner = block(app, false).inner(area);
    let pad = app.cfg.layout.padding.min(inner.width / 4);
    Rect::new(
        inner.x + pad,
        inner.y,
        inner.width.saturating_sub(pad * 2),
        inner.height,
    )
}

pub fn draw(frame: &mut Frame, app: &App, view: &Viewport, area: Rect, out: &mut Out) {
    let theme = app.cfg.theme;
    let (done, total) = app.store.counts(app.list);
    let name = &app.store.lists[app.list].name;
    let title = Span::styled(
        format!(" {name} "),
        Style::new().fg(theme.fg).add_modifier(Modifier::BOLD),
    );
    let progress = Span::styled(format!(" {done}/{total} done "), Style::new().fg(theme.dim));
    let outer = block(app, app.edit.is_some())
        .title(Line::from(title))
        .title(Line::from(progress).right_aligned());
    frame.render_widget(outer, area);

    let rows = view.rows;
    let mut painter = Painter {
        buf: frame.buffer_mut(),
        app,
        geom: Geometry::new(app, rows),
        out,
    };
    for line in 0..rows.height {
        let idx = view.offset + usize::from(line);
        if idx > total {
            break;
        }
        painter.row(idx, rows.y + line);
    }

    let hidden = (total + 1).saturating_sub(usize::from(rows.height));
    if hidden > 0 {
        let mut state = ScrollbarState::new(hidden + 1).position(view.offset);
        let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .style(Style::new().fg(theme.border));
        frame.render_stateful_widget(bar, area, &mut state);
    }
}

/// Widest icon slot; longer config overrides are clipped so layout math cannot underflow.
const MAX_SLOT: u16 = 8;

/// Slot width for an icon: its width plus one space of click padding on both sides.
fn slot(icon: &str) -> u16 {
    (width(icon) + 2).min(MAX_SLOT)
}

/// Column layout of one row: marker, handle, checkbox, text, edit icon, delete icon.
struct Geometry {
    rows: Rect,
    handle_w: u16,
    check_w: u16,
    edit_w: u16,
    delete_w: u16,
}

impl Geometry {
    fn new(app: &App, rows: Rect) -> Geometry {
        let icons = &app.cfg.icons;
        // each icon sits in a slot with one space of click padding on both sides
        Geometry {
            rows,
            handle_w: slot(&icons.handle),
            check_w: slot(&icons.checked).max(slot(&icons.unchecked)),
            edit_w: slot(&icons.edit),
            delete_w: slot(&icons.delete),
        }
    }

    fn handle_x(&self) -> u16 {
        self.rows.x + 1
    }
    fn check_x(&self) -> u16 {
        self.handle_x() + self.handle_w
    }
    fn text_x(&self) -> u16 {
        self.check_x() + self.check_w
    }
    fn edit_x(&self) -> u16 {
        self.delete_x().saturating_sub(self.edit_w)
    }
    fn delete_x(&self) -> u16 {
        self.rows.right().saturating_sub(self.delete_w)
    }
    fn text_end(&self) -> u16 {
        self.edit_x().saturating_sub(1).max(self.text_x())
    }
    fn text_width(&self) -> usize {
        usize::from(self.text_end().saturating_sub(self.text_x()))
    }
}

struct Painter<'a> {
    buf: &'a mut Buffer,
    app: &'a App,
    geom: Geometry,
    out: &'a mut Out,
}

impl Painter<'_> {
    fn row(&mut self, idx: usize, y: u16) {
        let theme = self.app.cfg.theme;
        let add_row = idx == self.app.items_len();
        let hovered = self.app.hover.and_then(Target::row) == Some(idx)
            || (add_row && self.app.hover == Some(Target::AddRow));
        let selected = idx == self.app.sel && !add_row;
        let bg = if hovered {
            theme.hover
        } else if selected {
            theme.select
        } else {
            theme.bg
        };
        let row = Rect::new(self.geom.rows.x, y, self.geom.rows.width, 1);
        self.buf.set_style(row, Style::new().bg(bg).fg(theme.fg));
        if add_row {
            self.add_row(y, bg, hovered);
            self.out.hit(row, Target::AddRow);
        } else {
            self.todo_row(idx, y, bg, selected);
        }
    }

    /// Icon color: `base`, or `hot` (bold) while the pointer is on `target`.
    fn icon_style(&self, bg: Color, target: Target, base: Color, hot: Color) -> Style {
        if self.app.hover == Some(target) {
            Style::new().bg(bg).fg(hot).add_modifier(Modifier::BOLD)
        } else {
            Style::new().bg(bg).fg(base)
        }
    }

    fn todo_row(&mut self, idx: usize, y: u16, bg: Color, selected: bool) {
        let (app, geom) = (self.app, &self.geom);
        let (theme, icons) = (app.cfg.theme, &app.cfg.icons);
        let todo = &app.store.lists[app.list].items[idx];
        if selected {
            self.buf
                .set_string(geom.rows.x, y, "▎", Style::new().bg(bg).fg(theme.accent));
        }
        let handle = self.icon_style(bg, Target::Handle(idx), theme.dim, theme.accent);
        self.buf
            .set_string(geom.handle_x(), y, format!(" {} ", icons.handle), handle);
        let (check, color) = if todo.done {
            (&icons.checked, theme.done)
        } else {
            (&icons.unchecked, theme.accent)
        };
        let check_style = self.icon_style(bg, Target::Check(idx), color, theme.success);
        self.buf
            .set_string(geom.check_x(), y, format!(" {check} "), check_style);

        if let Some(edit) = app.edit.as_ref().filter(|e| e.kind == EditKind::Todo(idx)) {
            let window = edit.window(geom.text_width().max(1));
            let box_rect = Rect::new(
                geom.text_x(),
                y,
                geom.text_end().saturating_sub(geom.text_x()),
                1,
            );
            self.buf.set_style(box_rect, Style::new().bg(theme.hover));
            self.buf.set_string(
                geom.text_x(),
                y,
                &window.text,
                Style::new().bg(theme.hover).fg(theme.fg),
            );
            self.out.cursor = Some(Position::new(geom.text_x() + window.col, y));
            self.out.edit_pos = Some((geom.text_x(), window.start));
        } else {
            let mut style = Style::new().bg(bg).fg(theme.fg);
            if todo.done {
                style = style.fg(theme.dim).add_modifier(Modifier::CROSSED_OUT);
            }
            self.buf
                .set_string(geom.text_x(), y, fit(&todo.text, geom.text_width()), style);
        }
        let edit_style = self.icon_style(bg, Target::EditBtn(idx), theme.dim, theme.accent);
        self.buf
            .set_string(geom.edit_x(), y, format!(" {} ", icons.edit), edit_style);
        let delete_style = self.icon_style(bg, Target::Del(idx), theme.dim, theme.danger);
        self.buf.set_string(
            geom.delete_x(),
            y,
            format!(" {} ", icons.delete),
            delete_style,
        );

        let at = |x, w| Rect::new(x, y, w, 1);
        self.out
            .hit(at(geom.handle_x(), geom.handle_w), Target::Handle(idx));
        self.out
            .hit(at(geom.check_x(), geom.check_w), Target::Check(idx));
        self.out.hit(
            at(
                geom.text_x(),
                geom.text_end().saturating_sub(geom.text_x()) + 1,
            ),
            Target::Text(idx),
        );
        self.out
            .hit(at(geom.edit_x(), geom.edit_w), Target::EditBtn(idx));
        self.out
            .hit(at(geom.delete_x(), geom.delete_w), Target::Del(idx));
    }

    fn add_row(&mut self, y: u16, bg: Color, hovered: bool) {
        let (app, geom) = (self.app, &self.geom);
        let theme = app.cfg.theme;
        let icon = self.icon_style(bg, Target::AddRow, theme.accent2, theme.accent);
        self.buf
            .set_string(geom.handle_x(), y, format!(" {}", app.cfg.icons.add), icon);
        if let Some(edit) = app.edit.as_ref().filter(|e| e.kind == EditKind::NewTodo) {
            let window = edit.window(geom.text_width().max(1));
            let rect = Rect::new(geom.rows.x, y, geom.rows.width, 1);
            self.buf.set_style(rect, Style::new().bg(theme.select));
            self.buf.set_string(
                geom.text_x(),
                y,
                &window.text,
                Style::new().bg(theme.select).fg(theme.fg),
            );
            if edit.text().is_empty() {
                let hint = fit("new todo - Enter adds, Esc stops", geom.text_width());
                self.buf.set_string(
                    geom.text_x(),
                    y,
                    hint,
                    Style::new().bg(theme.select).fg(theme.dim),
                );
            }
            self.out.cursor = Some(Position::new(geom.text_x() + window.col, y));
            self.out.edit_pos = Some((geom.text_x(), window.start));
        } else {
            let color = if hovered { theme.accent } else { theme.dim };
            self.buf.set_string(
                geom.text_x(),
                y,
                fit("Add todo", geom.text_width()),
                Style::new().bg(bg).fg(color),
            );
        }
    }
}
