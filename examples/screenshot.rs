//! Renders the real UI headlessly to an SVG: `cargo run --example screenshot -- <theme> <out.svg>`
use ratatui::{
    Terminal,
    backend::TestBackend,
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let theme = args.get(1).map_or("tokyonight", String::as_str);
    let out = args.get(2).map_or("screenshot.svg", String::as_str);
    let t = |s: &str, done| Todo {
        text: s.into(),
        done,
    };
    let store = Store::new(vec![
        List {
            name: "Inbox".into(),
            items: vec![
                t("Ship yayata v0.1", false),
                t("Write the README with a screenshot", true),
                t("Try the catppuccin theme (press t)", false),
                t("Drag me to reorder", false),
                t("Buy oat milk", true),
            ],
        },
        List {
            name: "Work".into(),
            items: vec![t("Review PRs", false)],
        },
        List {
            name: "Home".into(),
            items: vec![],
        },
    ]);
    let cfg = Config::from_toml(&format!(
        "theme = \"{theme}\"\n[icons]\npreset = \"unicode\"\n"
    ))
    .unwrap();
    let mut app = App::new(store, cfg, None);
    let mut term = Terminal::new(TestBackend::new(100, 16)).unwrap();
    term.draw(|f| ui::draw(f, &mut app)).unwrap();
    app.sel = 2;
    let (r, _) = *app.hits.iter().find(|(_, t)| *t == Target::Del(3)).unwrap();
    app.on_mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: r.x + 1,
        row: r.y,
        modifiers: KeyModifiers::NONE,
    });
    term.draw(|f| ui::draw(f, &mut app)).unwrap();

    let buf = term.backend().buffer();
    let (cw, ch) = (9.0, 20.0);
    let (w, h) = (buf.area.width as f32 * cw, buf.area.height as f32 * ch);
    let hex = |c: Color, d: &str| match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => d.to_string(),
    };
    let bg0 = app.cfg.theme.bg;
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"100%\" height=\"100%\" fill=\"{}\"/>",
        hex(bg0, "#000")
    );
    s.push_str("<g font-family=\"'JetBrains Mono','DejaVu Sans Mono',Menlo,Consolas,monospace\" font-size=\"15\" xml:space=\"preserve\">");
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let c = &buf[(x, y)];
            if c.bg != Color::Reset && c.bg != bg0 {
                let _ = write!(
                    s,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" shape-rendering=\"crispEdges\" fill=\"{}\"/>",
                    x as f32 * cw,
                    y as f32 * ch,
                    cw + 0.6,
                    ch + 0.6,
                    hex(c.bg, "#000")
                );
            }
        }
    }
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let c = &buf[(x, y)];
            if c.symbol().trim().is_empty() {
                continue;
            }
            let deco = if c.modifier.contains(Modifier::CROSSED_OUT) {
                " text-decoration=\"line-through\""
            } else {
                ""
            };
            let bold = if c.modifier.contains(Modifier::BOLD) {
                " font-weight=\"bold\""
            } else {
                ""
            };
            let sym = c
                .symbol()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let _ = write!(
                s,
                "<text x=\"{}\" y=\"{}\" fill=\"{}\"{deco}{bold}>{sym}</text>",
                x as f32 * cw,
                y as f32 * ch + 15.0,
                hex(c.fg, "#ccc")
            );
        }
    }
    s.push_str("</g></svg>");
    std::fs::write(out, s).unwrap();
}
