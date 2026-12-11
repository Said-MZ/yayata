//! Drawing. Every clickable thing registers its rect in `app.hits` as it is drawn.
use crate::{
    app::{App, Button, EditKind, Target},
    config::ACTIONS,
};
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};
use std::time::Duration;

fn w(s: &str) -> u16 {
    Line::from(s).width() as u16
}

/// Truncate to `max` columns (char based; wide glyphs in todo text may overflow slightly).
fn fit(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

/// Window of an edit buffer so the cursor stays visible. Returns (text, cursor column).
fn edit_window(buf: &str, cur: usize, width: usize) -> (String, u16) {
    let start = (cur + 1).saturating_sub(width);
    (
        buf.chars().skip(start).take(width).collect(),
        (cur - start) as u16,
    )
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let t = app.cfg.theme;
    let area = f.area();
    app.hits.clear();
    f.render_widget(Block::default().style(Style::new().bg(t.bg).fg(t.fg)), area);
    if area.width < 30 || area.height < 9 {
        f.render_widget(
            Paragraph::new("terminal too small").style(Style::new().fg(t.dim)),
            area,
        );
        return;
    }

    let footer = if app.cfg.layout.show_buttons { 1 } else { 0 };
    let [tabs, list, status, buttons] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(footer),
    ])
    .areas(area);

    draw_tabs(f, app, tabs);
    draw_list(f, app, list);
    draw_status(f.buffer_mut(), app, status);
    if footer == 1 {
        draw_buttons(f.buffer_mut(), app, buttons);
    }
    if app.show_help {
        draw_help(f, app, area);
    }
}

fn block<'a>(app: &App, active: bool) -> Block<'a> {
    let t = app.cfg.theme;
    Block::bordered()
        .border_type(app.cfg.layout.border)
        .border_style(Style::new().fg(if active { t.accent } else { t.border }))
        .style(Style::new().bg(t.bg))
}

fn draw_tabs(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.cfg.theme;
    let blk = block(app, false).title(Line::from(Span::styled(
        " yayata ",
        Style::new().fg(t.accent2).add_modifier(Modifier::BOLD),
    )));
    let inner = blk.inner(area);
    f.render_widget(blk, area);

    let mut x = inner.x + 1;
    let right = inner.right();
    let editing = app.edit.as_ref().map(|e| (e.kind, e.buf.clone(), e.cur));
    for (i, l) in app.store.lists.clone().iter().enumerate() {
        let renaming = matches!(editing, Some((EditKind::RenameList(j), ..)) if j == i);
        let (done, total) = app.store.counts(i);
        let label = if renaming {
            format!(" {} ", editing.as_ref().unwrap().1)
        } else {
            format!(" {} {} {done}/{total} ", app.cfg.icons.list, l.name)
        };
        let lw = w(&label);
        if x + lw > right {
            break; // shortcut: no tab overflow scrolling; scroll wheel still switches lists
        }
        let hov = app.hover == Some(Target::Tab(i));
        let style = if i == app.list {
            Style::new()
                .bg(t.accent)
                .fg(t.bar)
                .add_modifier(Modifier::BOLD)
        } else if hov {
            Style::new().bg(t.hover).fg(t.fg)
        } else {
            Style::new().fg(t.dim)
        };
        let r = Rect::new(x, inner.y, lw, 1);
        f.render_widget(Paragraph::new(label).style(style), r);
        if renaming {
            f.set_cursor_position((x + 1 + editing.as_ref().unwrap().2 as u16, inner.y));
        }
        app.hits.push((r, Target::Tab(i)));
        x += lw + 1;
    }
    let new_edit = matches!(editing, Some((EditKind::NewList, ..)));
    let label = if new_edit {
        format!(" {} + ", editing.as_ref().unwrap().1)
    } else {
        format!(" {} ", app.cfg.icons.add)
    };
    let lw = w(&label).max(3);
    if x + lw <= right {
        let r = Rect::new(x, inner.y, lw, 1);
        let hov = app.hover == Some(Target::NewTab) || new_edit;
        let style = if hov {
            Style::new().bg(t.hover).fg(t.accent2)
        } else {
            Style::new().fg(t.accent2)
        };
        f.render_widget(Paragraph::new(label).style(style), r);
        if new_edit {
            f.set_cursor_position((x + 1 + editing.unwrap().2 as u16, inner.y));
        }
        app.hits.push((r, Target::NewTab));
    }
}

fn draw_list(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.cfg.theme;
    let (done, total) = app.store.counts(app.list);
    let name = app.store.lists[app.list].name.clone();
    let blk = block(app, app.edit.is_some())
        .title(Line::from(Span::styled(
            format!(" {name} "),
            Style::new().fg(t.fg).add_modifier(Modifier::BOLD),
        )))
        .title(
            Line::from(Span::styled(
                format!(" {done}/{total} done "),
                Style::new().fg(t.dim),
            ))
            .right_aligned(),
        );
    let inner = blk.inner(area);
    f.render_widget(blk, area);
    let pad = app.cfg.layout.padding.min(inner.width / 4);
    let rows = Rect::new(
        inner.x + pad,
        inner.y,
        inner.width.saturating_sub(pad * 2),
        inner.height,
    );
    app.rows = rows;
    // keep the offset valid after a resize/delete, but never fight the scroll wheel
    app.offset = app
        .offset
        .min((app.items_len() + 1).saturating_sub(rows.height as usize));

    let ic = app.cfg.icons.clone();
    let (hw, cw, ew, dw) = (
        w(&ic.handle) + 2,
        w(&ic.checked).max(w(&ic.unchecked)) + 2,
        w(&ic.edit) + 2,
        w(&ic.delete) + 2,
    );
    let n = app.items_len();
    let items = app.store.lists[app.list].items.clone();
    let edit = app.edit.clone();
    let hover = app.hover;
    let mut hits = vec![];
    let mut cursor = None;
    let mut edit_pos = None;
    let buf = f.buffer_mut();

    for r in 0..rows.height {
        let idx = app.offset + r as usize;
        if idx > n {
            break;
        }
        let y = rows.y + r;
        let row = Rect::new(rows.x, y, rows.width, 1);
        let hovered =
            hover.and_then(Target::row) == Some(idx) || (idx == n && hover == Some(Target::AddRow));
        let selected = idx == app.sel && idx < n;
        let bg = if hovered {
            t.hover
        } else if selected {
            t.select
        } else {
            t.bg
        };
        buf.set_style(row, Style::new().bg(bg).fg(t.fg));
        let icon_style = |target: Target, base: Color, hot: Color| {
            Style::new()
                .bg(bg)
                .fg(if hover == Some(target) { hot } else { base })
                .add_modifier(if hover == Some(target) {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                })
        };

        let text_x = rows.x + 1 + hw + cw;
        let right = rows.right();
        let text_end = right.saturating_sub(ew + dw + 1).max(text_x);
        let text_w = (text_end - text_x) as usize;

        if idx == n {
            // the "add" row
            let adding = matches!(edit, Some(ref e) if e.kind == EditKind::NewTodo);
            buf.set_string(
                rows.x + 1 + hw,
                y,
                format!(" {}", ic.add),
                icon_style(Target::AddRow, t.accent2, t.accent),
            );
            if adding {
                let e = edit.as_ref().unwrap();
                let (s, c) = edit_window(&e.buf, e.cur, text_w.max(1));
                edit_pos = Some((text_x, e.cur - c as usize));
                buf.set_style(row, Style::new().bg(t.select));
                buf.set_string(text_x, y, &s, Style::new().bg(t.select).fg(t.fg));
                if e.buf.is_empty() {
                    buf.set_string(
                        text_x,
                        y,
                        fit("new todo - Enter adds, Esc stops", text_w),
                        Style::new().bg(t.select).fg(t.dim),
                    );
                }
                cursor = Some((text_x + c, y));
            } else {
                buf.set_string(
                    text_x,
                    y,
                    fit("Add todo", text_w),
                    Style::new()
                        .bg(bg)
                        .fg(if hovered { t.accent } else { t.dim }),
                );
            }
            hits.push((row, Target::AddRow));
            continue;
        }

        let it = &items[idx];
        if selected {
            buf.set_string(rows.x, y, "▎", Style::new().bg(bg).fg(t.accent));
        }
        buf.set_string(
            rows.x + 1,
            y,
            format!(" {} ", ic.handle),
            icon_style(Target::Handle(idx), t.dim, t.accent),
        );
        let (chk, col) = if it.done {
            (&ic.checked, t.done)
        } else {
            (&ic.unchecked, t.accent)
        };
        buf.set_string(
            rows.x + 1 + hw,
            y,
            format!(" {chk} "),
            icon_style(Target::Check(idx), col, t.success),
        );
        let editing_this = matches!(edit, Some(ref e) if e.kind == EditKind::Todo(idx));
        if editing_this {
            let e = edit.as_ref().unwrap();
            let (s, c) = edit_window(&e.buf, e.cur, text_w.max(1));
            edit_pos = Some((text_x, e.cur - c as usize));
            buf.set_style(
                Rect::new(text_x, y, text_w as u16, 1),
                Style::new().bg(t.hover),
            );
            buf.set_string(text_x, y, &s, Style::new().bg(t.hover).fg(t.fg));
            cursor = Some((text_x + c, y));
        } else {
            let style = if it.done {
                Style::new()
                    .bg(bg)
                    .fg(t.dim)
                    .add_modifier(Modifier::CROSSED_OUT)
            } else {
                Style::new().bg(bg).fg(t.fg)
            };
            buf.set_string(text_x, y, fit(&it.text, text_w), style);
        }
        buf.set_string(
            right - ew - dw,
            y,
            format!(" {} ", ic.edit),
            icon_style(Target::EditBtn(idx), t.dim, t.accent),
        );
        buf.set_string(
            right - dw,
            y,
            format!(" {} ", ic.delete),
            icon_style(Target::Del(idx), t.dim, t.danger),
        );

        let at = |x: u16, wd: u16, tg| (Rect::new(x, y, wd, 1), tg);
        hits.push(at(rows.x + 1, hw, Target::Handle(idx)));
        hits.push(at(rows.x + 1 + hw, cw, Target::Check(idx)));
        hits.push(at(text_x, text_end - text_x + 1, Target::Text(idx)));
        hits.push(at(right - ew - dw, ew, Target::EditBtn(idx)));
        hits.push(at(right - dw, dw, Target::Del(idx)));
    }
    app.hits.extend(hits);
    app.edit_pos = edit_pos;
    if let Some(c) = cursor {
        f.set_cursor_position(c);
    }

    if n + 1 > rows.height as usize {
        let mut st = ScrollbarState::new(n + 1 - rows.height as usize + 1).position(app.offset);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .style(Style::new().fg(t.border)),
            area,
            &mut st,
        );
    }
}

/// Neovim/lualine-style status line with powerline separators.
fn draw_status(buf: &mut Buffer, app: &App, area: Rect) {
    let t = app.cfg.theme;
    let ic = &app.cfg.icons;
    buf.set_style(area, Style::new().bg(t.bar).fg(t.fg));
    let mode = if app.show_help {
        ("HELP", t.accent2)
    } else if app.edit.is_some() {
        ("INSERT", t.done)
    } else {
        ("NORMAL", t.accent)
    };
    let name = &app.store.lists[app.list].name;
    let left = [
        (format!(" {} ", mode.0), t.bar, mode.1),
        (format!(" {} {name} ", ic.list), t.fg, t.select),
    ];
    let mut x = area.x;
    for (k, (s, fg, bg)) in left.iter().enumerate() {
        buf.set_string(
            x,
            area.y,
            s,
            Style::new().fg(*fg).bg(*bg).add_modifier(Modifier::BOLD),
        );
        x += w(s);
        let next = left.get(k + 1).map_or(t.bar, |n| n.2);
        buf.set_string(x, area.y, &ic.sep_left, Style::new().fg(*bg).bg(next));
        x += w(&ic.sep_left);
    }

    let (done, total) = app.store.counts(app.list);
    let pct = (done * 100).checked_div(total).unwrap_or(0);
    let pos = if total == 0 {
        "0:0".to_string()
    } else {
        format!("{}:{}", app.sel + 1, total)
    };
    let right = [
        (format!(" {done}/{total} "), t.fg, t.select),
        (format!(" {pct}% "), t.bar, t.accent2),
        (format!(" {pos} "), t.bar, t.accent),
    ];
    let rw: u16 = right.iter().map(|(s, ..)| w(s) + w(&ic.sep_right)).sum();
    let mut rx = area.right().saturating_sub(rw);
    let mut prev = t.bar;
    for (s, fg, bg) in &right {
        buf.set_string(rx, area.y, &ic.sep_right, Style::new().fg(*bg).bg(prev));
        rx += w(&ic.sep_right);
        buf.set_string(
            rx,
            area.y,
            s,
            Style::new().fg(*fg).bg(*bg).add_modifier(Modifier::BOLD),
        );
        rx += w(s);
        prev = *bg;
    }

    // feedback message between the two halves
    if let Some((m, at)) = &app.msg
        && at.elapsed() < Duration::from_secs(5)
    {
        let room = area.right().saturating_sub(rw).saturating_sub(x + 2) as usize;
        buf.set_string(
            x + 1,
            area.y,
            fit(m, room),
            Style::new().bg(t.bar).fg(t.accent2),
        );
    }
}

fn draw_buttons(buf: &mut Buffer, app: &mut App, area: Rect) {
    let t = app.cfg.theme;
    buf.set_style(area, Style::new().bg(t.bg).fg(t.dim));
    let plus = format!(" {} Add ", app.cfg.icons.add);
    let btns = [
        (Button::Add, plus, true),
        (Button::Undo, " Undo ".to_string(), app.store.can_undo()),
        (Button::Redo, " Redo ".to_string(), app.store.can_redo()),
        (Button::Theme, " Theme ".to_string(), true),
        (Button::Help, " Help ".to_string(), true),
        (Button::Quit, " Quit ".to_string(), true),
    ];
    let mut x = area.x + 1;
    for (b, label, enabled) in btns {
        let lw = w(&label);
        if x + lw > area.right() {
            break;
        }
        let r = Rect::new(x, area.y, lw, 1);
        let style = if !enabled {
            Style::new().bg(t.bg).fg(t.dim)
        } else if app.hover == Some(Target::Btn(b)) {
            Style::new()
                .bg(t.accent)
                .fg(t.bar)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().bg(t.select).fg(t.fg)
        };
        buf.set_string(x, area.y, &label, style);
        app.hits.push((r, Target::Btn(b)));
        x += lw + 1;
    }
    if app.cfg.layout.show_help_hint {
        let hint = format!(
            "click {} toggle · double-click edit · drag {} reorder",
            app.cfg.icons.unchecked, app.cfg.icons.handle
        );
        let room = area.right().saturating_sub(x + 1) as usize;
        if room > 20 {
            let hint = fit(&hint, room);
            buf.set_string(
                area.right().saturating_sub(w(&hint) + 1),
                area.y,
                hint,
                Style::new().bg(t.bg).fg(t.dim),
            );
        }
    }
}

fn draw_help(f: &mut Frame, app: &App, area: Rect) {
    let t = app.cfg.theme;
    let mut lines: Vec<Line> = ACTIONS
        .iter()
        .map(|(a, _, desc)| {
            let keys = app.cfg.keys[*a]
                .iter()
                .map(|(s, ..)| s.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            Line::from(vec![
                Span::styled(
                    format!(" {keys:<18}"),
                    Style::new().fg(t.accent).add_modifier(Modifier::BOLD),
                ),
                Span::raw(*desc),
            ])
        })
        .collect();
    lines.push(Line::raw(""));
    for m in [
        "click checkbox  toggle",
        "double-click text  edit",
        "drag handle/text  reorder",
        "right-click tab  delete list",
        "wheel  scroll / switch list",
    ] {
        let (k, d) = m.split_once("  ").unwrap();
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {k:<18}"),
                Style::new().fg(t.accent2).add_modifier(Modifier::BOLD),
            ),
            Span::raw(d),
        ]));
    }
    let (ww, hh) = (
        46.min(area.width),
        (lines.len() as u16 + 2).min(area.height),
    );
    let r = Rect::new(
        area.x + (area.width - ww) / 2,
        area.y + (area.height - hh) / 2,
        ww,
        hh,
    );
    f.render_widget(Clear, r);
    let blk = block(app, true)
        .title(" Keys & mouse (any key closes) ")
        .style(Style::new().bg(t.bar).fg(t.fg));
    f.render_widget(Paragraph::new(lines).block(blk), r);
}
