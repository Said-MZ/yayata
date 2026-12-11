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
use yayata::{
    app::App,
    cli::{self, Cli},
    config::Config,
    model::Store,
    ui,
};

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

/// Run the terminal UI. The terminal guard drops when this returns, before the caller prints anything.
fn run_tui_app(app: &mut App) -> Result<()> {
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

fn run_tui() -> Result<()> {
    let mut app = load_app()?;
    run_tui_app(&mut app)?;
    // Printed on the normal screen: inside the alternate screen it would vanish on restore.
    if let Some(notice) = app.exit_notice() {
        eprintln!("yayata: {notice}");
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::from_env(yayata::data_path().as_deref());
    let result = match &cli.command {
        None => run_tui(),
        Some(command) => run_command(command, cli.json),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if cli.json => {
            eprintln!("{}", serde_json::json!({ "error": format!("{e:#}") }));
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("yayata: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run_command(command: &cli::Command, json: bool) -> Result<()> {
    let data = yayata::data_path().context("no data file: set $YAYATA_DATA or $HOME")?;
    let env = cli::Env {
        data: &data,
        home: std::env::var_os("HOME").map(Into::into),
        json,
    };
    cli::run(command, &env, &mut io::stdout().lock())
}
