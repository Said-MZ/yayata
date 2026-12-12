//! Renders the real UI headlessly to an SVG: `cargo run --example screenshot -- <theme> <out.svg>`
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Buffer,
    crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind},
    style::{Color, Modifier},
};
use std::fmt::Write;
use yayata::{
    app::{App, Target},
    config::Config,
    model::{List, Store, Todo},
    ui,
};

const CELL_W: f32 = 9.0;
const CELL_H: f32 = 20.0;

fn sample_store() -> Store {
    let todo = |text: &str, done| Todo {
        text: text.into(),
        done,
        ..Todo::default()
    };
    let list = |name: &str, items| List {
        name: name.into(),
        items,
        ..List::default()
    };
    Store::new(vec![
        list(
            "Inbox",
            vec![
                todo("Ship yayata v0.1", false),
                todo("Write the README with a screenshot", true),
                todo("Try the catppuccin theme (press t)", false),
                todo("Drag me to reorder", false),
                todo("Buy oat milk", true),
            ],
        ),
        list("Work", vec![todo("Review PRs", false)]),
        list("Home", vec![]),
    ])
}

/// Draws the sample app with the pointer resting on a delete icon.
fn render(theme: &str) -> (Buffer, Color) {
    let config = Config::from_toml(&format!(
        "theme = \"{theme}\"\n[icons]\npreset = \"unicode\"\n"
    ))
    .expect("valid config");
    let mut app = App::new(sample_store(), config, None);
    let mut term = Terminal::new(TestBackend::new(100, 16)).expect("test terminal");
    ui::render(&mut term, &mut app).expect("draw");
    app.sel = 2;
    let (rect, _) = *app
        .hits
        .iter()
        .find(|(_, t)| *t == Target::Del(3))
        .expect("delete icon");
    app.on_mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: rect.x + 1,
        row: rect.y,
        modifiers: KeyModifiers::NONE,
    });
    ui::render(&mut term, &mut app).expect("draw");
    (term.backend().buffer().clone(), app.cfg.theme.bg)
}

fn hex(color: Color, fallback: &str) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => fallback.to_string(),
    }
}

fn escape(symbol: &str) -> String {
    symbol
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn to_svg(buf: &Buffer, page_bg: Color) -> String {
    let (width, height) = (
        f32::from(buf.area.width) * CELL_W,
        f32::from(buf.area.height) * CELL_H,
    );
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" fill=\"{}\"/>",
        hex(page_bg, "#000")
    );
    svg.push_str("<g font-family=\"'JetBrains Mono','DejaVu Sans Mono',Menlo,Consolas,monospace\" font-size=\"15\" xml:space=\"preserve\">");
    let cells = || (0..buf.area.height).flat_map(|y| (0..buf.area.width).map(move |x| (x, y)));
    for (x, y) in cells() {
        let cell = &buf[(x, y)];
        if cell.bg != Color::Reset && cell.bg != page_bg {
            let _ = write!(
                svg,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" shape-rendering=\"crispEdges\" fill=\"{}\"/>",
                f32::from(x) * CELL_W,
                f32::from(y) * CELL_H,
                CELL_W + 0.6,
                CELL_H + 0.6,
                hex(cell.bg, "#000")
            );
        }
    }
    for (x, y) in cells() {
        let cell = &buf[(x, y)];
        if cell.symbol().trim().is_empty() {
            continue;
        }
        let strike = if cell.modifier.contains(Modifier::CROSSED_OUT) {
            " text-decoration=\"line-through\""
        } else {
            ""
        };
        let bold = if cell.modifier.contains(Modifier::BOLD) {
            " font-weight=\"bold\""
        } else {
            ""
        };
        let _ = write!(
            svg,
            "<text x=\"{}\" y=\"{}\" fill=\"{}\"{strike}{bold}>{}</text>",
            f32::from(x) * CELL_W,
            f32::from(y) * CELL_H + 15.0,
            hex(cell.fg, "#ccc"),
            escape(cell.symbol())
        );
    }
    svg.push_str("</g></svg>");
    svg
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let theme = args.get(1).map_or("tokyonight", String::as_str);
    let out = args.get(2).map_or("screenshot.svg", String::as_str);
    let (buf, bg) = render(theme);
    std::fs::write(out, to_svg(&buf, bg)).expect("write svg");
}
