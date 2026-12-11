use ratatui::crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind},
    execute,
};
use std::{io, process::ExitCode, time::Duration};
use yayata::{app::App, config::Config, model::Store, ui};

fn run() -> Result<(), String> {
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!(
            "yayata - mouse-first todo app\n\nconfig: $YAYATA_CONFIG or ~/.config/yayata/config.toml\ndata:   $YAYATA_DATA or ~/.local/share/yayata/todos.json\nkeys:   press ? inside the app"
        );
        return Ok(());
    }
    let cfg = match yayata::config_path() {
        Some(p) => Config::load(&p)?,
        None => Config::default_config(),
    };
    let data = yayata::data_path();
    // A corrupt data file is an error, never silently replaced.
    let store = match &data {
        Some(p) => Store::load(p).map_err(|e| e.to_string())?,
        None => Store::sample(),
    };
    let mut app = App::new(store, cfg, data);

    let mut term = ratatui::init();
    execute!(io::stdout(), EnableMouseCapture).map_err(|e| e.to_string())?;
    let res = (|| -> io::Result<()> {
        while !app.quit {
            term.draw(|f| ui::draw(f, &mut app))?;
            if event::poll(Duration::from_millis(500))? {
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => app.on_key(k),
                    Event::Mouse(m) => app.on_mouse(m),
                    _ => {}
                }
            }
        }
        Ok(())
    })();
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    res.map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("yayata: {e}");
            ExitCode::FAILURE
        }
    }
}
