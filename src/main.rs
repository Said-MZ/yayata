use anyhow::{Context, Result};
use ratatui::{
    DefaultTerminal,
    crossterm::{
        event::{
            self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
            EnableMouseCapture, Event, KeyEventKind,
        },
        execute,
    },
};
use std::{io, process::ExitCode, time::Duration};
use yayata::{app::App, config::Config, model::Store, ui};

const HELP: &str = "yayata - mouse-first todo app

config: $YAYATA_CONFIG or ~/.config/yayata/config.toml
data:   $YAYATA_DATA or ~/.local/share/yayata/todos.json
keys:   press ? inside the app";

/// Load config and data. A corrupt data file is an error, never silently replaced.
fn load_app() -> Result<App> {
    let cfg = match yayata::config_path() {
        Some(path) => Config::load(&path)?,
        None => Config::default(),
    };
    let data = yayata::data_path();
    let store = match &data {
        Some(path) => Store::load(path)?,
        None => Store::sample(),
    };
    Ok(App::new(store, cfg, data))
}

fn event_loop(term: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    while !app.quit {
        term.draw(|frame| ui::draw(frame, app))?;
        let wait = Duration::from_millis(if app.dragging() { 60 } else { 500 });
        if event::poll(wait)? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => app.on_key(key),
                Event::Mouse(mouse) => app.on_mouse(mouse),
                Event::Paste(text) => app.on_paste(&text),
                _ => {}
            }
        } else {
            app.tick();
        }
    }
    Ok(())
}

fn restore_modes() {
    let _ = execute!(io::stdout(), DisableBracketedPaste, DisableMouseCapture);
}

/// Restores the terminal on every exit path: normal return, `?` and unwinding panics.
struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_modes();
        ratatui::restore();
    }
}

fn run() -> Result<()> {
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!("{HELP}");
        return Ok(());
    }
    let mut app = load_app()?;

    let mut term = ratatui::init();
    let _guard = TerminalGuard;
    // A panic hook also turns off mouse capture; ratatui's own hook only resets the screen.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_modes();
        previous(info);
    }));
    execute!(io::stdout(), EnableMouseCapture, EnableBracketedPaste)
        .context("cannot enable mouse support")?;
    event_loop(&mut term, &mut app).context("terminal error")
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("yayata: {e:#}");
            ExitCode::FAILURE
        }
    }
}
