use anyhow::{Context, Result};
use ratatui::{
    DefaultTerminal,
    crossterm::{
        event::{
            self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
            EnableMouseCapture,
        },
        execute,
    },
};
use std::{io, process::ExitCode, time::Duration};
use yayata::{app::App, config::Config, model::Store, ui};

#[cfg(debug_assertions)]
macro_rules! data_dir {
    () => {
        "yayata-dev"
    };
}
#[cfg(not(debug_assertions))]
macro_rules! data_dir {
    () => {
        "yayata"
    };
}

const HELP: &str = concat!(
    "yayata - mouse-first todo app

",
    "config: $YAYATA_CONFIG or ~/.config/yayata/config.toml
",
    "data:   $YAYATA_DATA or ~/.local/share/",
    data_dir!(),
    "/todos.json
",
    "keys:   press ? inside the app"
);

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
        ui::render(term, app)?;
        let wait = Duration::from_millis(if app.dragging() { 60 } else { 500 });
        if event::poll(wait)? {
            app.on_event(event::read()?);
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

/// Run the UI. The terminal guard drops when this returns, before the caller prints anything.
fn run_tui(app: &mut App) -> Result<()> {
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
    event_loop(&mut term, app).context("terminal error")
}

fn run() -> Result<()> {
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!("{HELP}");
        #[cfg(debug_assertions)]
        println!(
            "\ndebug build, active data file: {}",
            yayata::data_path()
                .map_or_else(|| "none (sample data)".into(), |p| p.display().to_string())
        );
        return Ok(());
    }
    let mut app = load_app()?;
    run_tui(&mut app)?;
    // Printed on the normal screen: inside the alternate screen it would vanish on restore.
    if let Some(notice) = app.exit_notice() {
        eprintln!("yayata: {notice}");
    }
    Ok(())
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
