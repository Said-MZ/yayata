//! The todo rows, the "add" row and the scrollbar.
use super::{Out, block, cols, fit, width};
use crate::{
    app::{App, EditKind, INDENT, Target, Viewport},
    config::{DueView, Separator},
    due,
    model::Todo,
};
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState},
};

/// The buttons of the list header, left to right: the due view toggle (only while the list has a
/// due date, so a plain list stays quiet) and the Sort pill.
fn header_pills(app: &App) -> Vec<(Span<'static>, Target)> {
    let mut pills = vec![];
    if app.store.lists[app.list]
        .items
        .iter()
        .any(|t| t.due.is_some())
    {
        pills.push((due_view_pill(app), Target::DueViewBtn));
    }
    pills.push((sort_pill(app), Target::SortBtn));
    pills
}

/// ` ◷ countdown ` or ` ◷ date `: what the due labels show now; a click switches.
fn due_view_pill(app: &App) -> Span<'static> {
    let (theme, icons) = (app.cfg.theme, &app.cfg.icons);
    let view = match app.cfg.due_view {
        DueView::Countdown => "countdown",
        DueView::Date => "date",
    };
    let style = if app.hover == Some(Target::DueViewBtn) {
        Style::new().fg(theme.accent).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(theme.dim)
    };
    Span::styled(format!(" {} {view} ", icons.due), style)
}

/// The Sort pill in the list header: a dim `Sort` button, or while the list is kept sorted the
/// lock and the key it is kept by. Either opens the sort menu.
fn sort_pill(app: &App) -> Span<'static> {
    let (theme, icons) = (app.cfg.theme, &app.cfg.icons);
    let (text, base) = match app.store.locked(app.list) {
        Some(key) => (format!(" {} {} ", icons.lock, key.label()), theme.accent2),
        None => (format!(" {} Sort ", icons.sort), theme.dim),
    };
    let style = if app.hover == Some(Target::SortBtn) || app.sort_menu.is_some() {
        Style::new().fg(theme.accent).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(base)
    };
    Span::styled(text, style)
}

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
    let pills = header_pills(app);
    let outer = block(app, app.edit.is_some())
        .title(Line::from(title))
        .title(
            Line::from(
                pills
                    .iter()
                    .map(|(pill, _)| pill.clone())
                    .chain([progress.clone()])
                    .collect::<Vec<_>>(),
            )
            .right_aligned(),
        );
    frame.render_widget(outer, area);
    // The right-aligned title ends one column before the corner; one too wide for the border
    // starts at the left corner instead and is cut off on the right.
    let total = pills
        .iter()
        .map(|(pill, _)| cols(pill.width()))
        .sum::<u16>()
        + cols(progress.width());
    let inner = area.width.saturating_sub(2);
    let mut x = if total > inner {
        area.x + 1
    } else {
        area.right() - 1 - total
    };
    for (pill, target) in &pills {
        let w = cols(pill.width());
        if x + w < area.right() {
            out.hit(Rect::new(x, area.y, w, 1), *target);
        }
        x += w;
    }

    let rows = view.rows;
    let shown = app.visible();
    let mut painter = Painter {
        buf: frame.buffer_mut(),
        app,
        shown: &shown,
        geom: Geometry::new(app, rows),
        out,
    };
    for (row, line) in view.visible_rows(shown.len() + 1) {
        painter.row(row, rows.y + line);
        // The line between top-level todos goes in the middle blank row. It is only painted,
        // never registered as a hit, so a click on it selects nothing.
        let gap = u16::try_from(view.gap(row)).unwrap_or(0);
        let sep = theme.separator(app.cfg.layout.separator_opacity, crate::config::truecolor());
        if app.cfg.layout.separator == Separator::Line
            && row > view.offset
            && gap > 0
            && shown.get(row).is_some_and(|&i| app.spacing_depth(i) == 0)
        {
            let y = rows.y + line - gap + (gap - 1) / 2;
            let x = rows.x + 2;
            let width = usize::from(rows.width.saturating_sub(4));
            let style = Style::new().fg(sep).bg(theme.bg);
            painter.buf.set_string(x, y, "─".repeat(width), style);
        }
    }

    let hidden = view.max_offset(shown.len() + 1);
    if hidden > 0 {
        let mut state = ScrollbarState::new(hidden + 1).position(view.offset);
        let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .style(Style::new().fg(theme.border));
        frame.render_stateful_widget(bar, area, &mut state);
    }
}

/// Columns the todo text keeps before a due date is dropped from its row.
const DUE_MIN_TEXT: usize = 8;

/// A due date as drawn on a row.
struct DueLabel {
    text: String,
    overdue: bool,
    /// Columns, including the "! " mark of an overdue todo.
    width: u16,
}

fn due_label(app: &App, todo: &Todo) -> Option<DueLabel> {
    let due = todo.due?;
    let (text, overdue) = match app.cfg.due_view {
        DueView::Countdown => due::countdown(due, chrono::Utc::now().timestamp()),
        DueView::Date => (
            due::absolute(due, &app.cfg.due_format),
            due < chrono::Utc::now().timestamp(),
        ),
    };
    let overdue = overdue && !todo.done;
    let width = width(&text) + if overdue { 2 } else { 0 };
    Some(DueLabel {
        text,
        overdue,
        width,
    })
}

/// Widest icon slot; longer config overrides are clipped so layout math cannot underflow.
const MAX_SLOT: u16 = 8;

/// Slot width for an icon: its width plus one space of click padding on both sides.
fn slot(icon: &str) -> u16 {
    (width(icon) + 2).min(MAX_SLOT)
}

/// Columns of a priority chip with its padding (" P7 ").
const PRIO_W: u16 = 4;

/// Columns the todo text keeps before the priority slot is dropped from a narrow row.
const PRIO_MIN_TEXT: u16 = 8;

/// Width of the fold chevron slot that precedes the checkbox.
const FOLD_W: u16 = 2;

/// Column layout of one row: marker, handle, indent, fold chevron, checkbox, text, edit icon,
/// delete icon.
#[derive(Clone, Copy)]
struct Geometry {
    rows: Rect,
    handle_w: u16,
    check_w: u16,
    edit_w: u16,
    delete_w: u16,
    prio_w: u16,
    more_w: u16,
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
            more_w: slot(&icons.more),
            // wide enough for the chip "P7" as well as the idle flag, so the slot never shifts
            prio_w: slot(&icons.priority).max(PRIO_W),
        }
    }

    fn handle_x(&self) -> u16 {
        self.rows.x + 1
    }
    /// Deep nesting stops shifting right once it takes half the row, so text stays readable.
    fn fold_x(&self, depth: usize) -> u16 {
        let steps = u16::try_from(depth).unwrap_or(u16::MAX);
        let indent = steps.saturating_mul(INDENT).min(self.rows.width / 2);
        self.handle_x() + self.handle_w + indent
    }
    fn check_x(&self, depth: usize) -> u16 {
        self.fold_x(depth) + FOLD_W
    }
    fn text_x(&self, depth: usize) -> u16 {
        self.check_x(depth) + self.check_w
    }
    fn edit_x(&self) -> u16 {
        self.delete_x().saturating_sub(self.edit_w)
    }
    fn more_x(&self) -> u16 {
        self.rows.right().saturating_sub(self.more_w)
    }
    fn delete_x(&self) -> u16 {
        self.more_x().saturating_sub(self.delete_w)
    }
    fn prio_x(&self) -> u16 {
        self.edit_x().saturating_sub(self.prio_w)
    }
    /// The priority slot goes when the todo text would keep fewer than `PRIO_MIN_TEXT` columns.
    fn show_prio(&self, depth: usize) -> bool {
        self.prio_x().saturating_sub(1) >= self.text_x(depth) + PRIO_MIN_TEXT
    }
    fn text_end(&self, depth: usize) -> u16 {
        let right = if self.show_prio(depth) {
            self.prio_x()
        } else {
            self.edit_x()
        };
        right.saturating_sub(1).max(self.text_x(depth))
    }
    fn text_width(&self, depth: usize) -> usize {
        usize::from(self.text_end(depth).saturating_sub(self.text_x(depth)))
    }
}

struct Painter<'a> {
    buf: &'a mut Buffer,
    app: &'a App,
    /// Todos on screen, in row order.
    shown: &'a [usize],
    geom: Geometry,
    out: &'a mut Out,
}

impl Painter<'_> {
    fn row(&mut self, row: usize, y: u16) {
        let theme = self.app.cfg.theme;
        let add_row = row == self.shown.len();
        let idx = self.shown.get(row).copied().unwrap_or(row);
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

    /// Draw the due date right-aligned before the priority slot, dim, with a red "!" when
    /// overdue; an unset date is a dim clock icon in its place. Registers the click target.
    /// Returns where the todo text must end, and the click rect. It is dropped when the text would be left with
    /// less than `DUE_MIN_TEXT` columns.
    fn paint_due(
        &mut self,
        idx: usize,
        todo: &Todo,
        y: u16,
        bg: Color,
        text_x: u16,
    ) -> (u16, Option<Rect>) {
        let (app, theme) = (self.app, self.app.cfg.theme);
        let full_end = self.geom.text_end(todo.depth);
        let label = due_label(app, todo);
        let icon = fit(&format!(" {} ", app.cfg.icons.due), usize::from(MAX_SLOT));
        let w = label
            .as_ref()
            .map_or_else(|| slot(&app.cfg.icons.due), |l| l.width);
        if usize::from(full_end.saturating_sub(text_x)) < usize::from(w) + 1 + DUE_MIN_TEXT {
            return (full_end, None);
        }
        let x = full_end - w;
        let style = self.icon_style(bg, Target::DueBtn(idx), theme.dim, theme.accent);
        match label {
            Some(due) => {
                let mut at = x;
                if due.overdue {
                    self.buf
                        .set_string(x, y, "!", Style::new().bg(bg).fg(theme.danger));
                    at += 2;
                }
                self.buf.set_string(at, y, &due.text, style);
            }
            None => self.buf.set_string(x, y, icon, style),
        }
        (x - 1, Some(Rect::new(x, y, full_end - x, 1)))
    }

    /// The priority chip "P1" in its level's color, or the dim flag while unset.
    fn paint_priority(&mut self, idx: usize, priority: Option<u8>, y: u16, bg: Color) {
        let (app, theme) = (self.app, self.app.cfg.theme);
        let (label, color) = match priority {
            Some(level) => (
                format!(" P{level} "),
                theme.priority[usize::from(level).min(theme.priority.len() - 1)],
            ),
            None => (format!(" {} ", app.cfg.icons.priority), theme.dim),
        };
        let style = self.icon_style(bg, Target::PrioBtn(idx), color, theme.accent);
        let label = format!("{label:<w$}", w = usize::from(self.geom.prio_w));
        self.buf.set_string(self.geom.prio_x(), y, label, style);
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
        let (app, geom) = (self.app, self.geom);
        let (theme, icons) = (app.cfg.theme, &app.cfg.icons);
        let list = &app.store.lists[app.list];
        let todo = &list.items[idx];
        let depth = todo.depth;
        if selected {
            self.buf
                .set_string(geom.rows.x, y, "▎", Style::new().bg(bg).fg(theme.accent));
        }
        let handle = self.icon_style(bg, Target::Handle(idx), theme.dim, theme.accent);
        self.buf
            .set_string(geom.handle_x(), y, format!(" {} ", icons.handle), handle);
        let has_children = list.has_children(idx);
        if has_children {
            let chevron = if todo.collapsed {
                &icons.collapsed
            } else {
                &icons.expanded
            };
            let style = self.icon_style(bg, Target::Fold(idx), theme.dim, theme.accent);
            self.buf.set_string(geom.fold_x(depth), y, chevron, style);
        }
        let (check, color) = if todo.done {
            (&icons.checked, theme.done)
        } else {
            (&icons.unchecked, theme.accent)
        };
        let check_style = self.icon_style(bg, Target::Check(idx), color, theme.success);
        self.buf
            .set_string(geom.check_x(depth), y, format!(" {check} "), check_style);

        let text_x = geom.text_x(depth);
        let (text_end, due_hit) = self.paint_due(idx, todo, y, bg, text_x);
        let text_width = usize::from(text_end.saturating_sub(text_x)).max(1);
        if let Some(edit) = app.edit.as_ref().filter(|e| e.kind == EditKind::Todo(idx)) {
            let window = edit.window(text_width);
            let box_rect = Rect::new(text_x, y, text_end.saturating_sub(text_x), 1);
            self.buf.set_style(box_rect, Style::new().bg(theme.hover));
            self.buf.set_string(
                text_x,
                y,
                &window.text,
                Style::new().bg(theme.hover).fg(theme.fg),
            );
            self.out.cursor = Some(Position::new(text_x + window.col, y));
            self.out.edit_pos = Some((text_x, window.start));
        } else {
            let mut style = Style::new().bg(bg).fg(theme.fg);
            if todo.done {
                style = style.fg(theme.dim).add_modifier(Modifier::CROSSED_OUT);
            }
            // a folded todo says how many todos it hides
            let hidden = if todo.collapsed && has_children {
                format!(" +{}", list.subtree_end(idx) - idx - 1)
            } else {
                String::new()
            };
            let room = text_width.saturating_sub(hidden.len());
            let text = fit(&todo.text, room);
            self.buf.set_string(text_x, y, &text, style);
            self.buf.set_string(
                text_x + width(&text),
                y,
                &hidden,
                Style::new().bg(bg).fg(theme.accent2),
            );
        }
        if geom.show_prio(depth) {
            self.paint_priority(idx, todo.priority, y, bg);
        }
        let edit_style = self.icon_style(bg, Target::EditBtn(idx), theme.dim, theme.accent);
        self.buf
            .set_string(geom.edit_x(), y, format!(" {} ", icons.edit), edit_style);
        let more_style = self.icon_style(bg, Target::MoreBtn(idx), theme.dim, theme.accent);
        self.buf.set_string(
            geom.more_x(),
            y,
            fit(&format!(" {} ", icons.more), usize::from(geom.more_w)),
            more_style,
        );
        let delete_style = self.icon_style(bg, Target::Del(idx), theme.dim, theme.danger);
        self.buf.set_string(
            geom.delete_x(),
            y,
            format!(" {} ", icons.delete),
            delete_style,
        );

        self.register_hits(idx, y, due_hit);
        self.drag_cues(idx, y);
    }

    /// The row's click targets. Later entries win, so the narrow ones follow the wide `Text`.
    fn register_hits(&mut self, idx: usize, y: u16, due_hit: Option<Rect>) {
        let geom = self.geom;
        let todo = &self.app.store.lists[self.app.list];
        let depth = todo.items[idx].depth;
        let text_x = geom.text_x(depth);
        let at = |x, w| Rect::new(x, y, w, 1);
        self.out
            .hit(at(geom.handle_x(), geom.handle_w), Target::Handle(idx));
        if todo.has_children(idx) {
            self.out
                .hit(at(geom.fold_x(depth), FOLD_W), Target::Fold(idx));
        }
        self.out
            .hit(at(geom.check_x(depth), geom.check_w), Target::Check(idx));
        self.out.hit(
            at(text_x, geom.text_end(depth).saturating_sub(text_x) + 1), // the due button overrides its end
            Target::Text(idx),
        );
        if let Some(rect) = due_hit {
            self.out.hit(rect, Target::DueBtn(idx));
        }
        if geom.show_prio(depth) {
            self.out
                .hit(at(geom.prio_x(), geom.prio_w), Target::PrioBtn(idx));
        }
        self.out
            .hit(at(geom.edit_x(), geom.edit_w), Target::EditBtn(idx));
        self.out
            .hit(at(geom.delete_x(), geom.delete_w), Target::Del(idx));
        self.out
            .hit(at(geom.more_x(), geom.more_w), Target::MoreBtn(idx));
    }

    /// While a todo is dragged: the todo itself is lifted (solid accent row) and the todo it
    /// will be nested inside is outlined, so "inside" reads at a glance.
    fn drag_cues(&mut self, idx: usize, y: u16) {
        let (app, theme) = (self.app, self.app.cfg.theme);
        let Some(lifted) = app.lifted() else { return };
        let row = Rect::new(self.geom.rows.x, y, self.geom.rows.width, 1);
        if idx == lifted {
            let style = Style::new()
                .bg(theme.accent)
                .fg(theme.bar)
                .add_modifier(Modifier::BOLD);
            self.buf.set_style(row, style);
        } else if app.store.lists[app.list].parent(lifted) == Some(idx) {
            let style = Style::new()
                .bg(theme.select)
                .fg(theme.accent2)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
            self.buf.set_style(row, style);
        }
    }

    fn add_row(&mut self, y: u16, bg: Color, hovered: bool) {
        let (app, geom) = (self.app, &self.geom);
        let theme = app.cfg.theme;
        let icon = self.icon_style(bg, Target::AddRow, theme.accent2, theme.accent);
        self.buf
            .set_string(geom.handle_x(), y, format!(" {}", app.cfg.icons.add), icon);
        if let Some(edit) = app.edit.as_ref().filter(|e| e.kind == EditKind::NewTodo) {
            let window = edit.window(geom.text_width(0).max(1));
            let rect = Rect::new(geom.rows.x, y, geom.rows.width, 1);
            self.buf.set_style(rect, Style::new().bg(theme.select));
            self.buf.set_string(
                geom.text_x(0),
                y,
                &window.text,
                Style::new().bg(theme.select).fg(theme.fg),
            );
            if edit.text().is_empty() {
                let hint = fit("new todo - Enter adds, Esc stops", geom.text_width(0));
                self.buf.set_string(
                    geom.text_x(0),
                    y,
                    hint,
                    Style::new().bg(theme.select).fg(theme.dim),
                );
            }
            self.out.cursor = Some(Position::new(geom.text_x(0) + window.col, y));
            self.out.edit_pos = Some((geom.text_x(0), window.start));
        } else {
            let color = if hovered { theme.accent } else { theme.dim };
            self.buf.set_string(
                geom.text_x(0),
                y,
                fit("Add todo", geom.text_width(0)),
                Style::new().bg(bg).fg(color),
            );
        }
    }
}
