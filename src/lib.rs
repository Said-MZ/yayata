pub mod app;
pub mod config;
pub mod model;
pub mod ui;

use std::path::PathBuf;

fn env_path(var: &str, xdg: &str, home_rel: &str, file: &str) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(var) {
        return Some(p.into());
    }
    let base = std::env::var_os(xdg)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(home_rel)))?;
    Some(base.join("yayata").join(file))
}

#[must_use]
/// `$YAYATA_CONFIG` or `~/.config/yayata/config.toml`
pub fn config_path() -> Option<PathBuf> {
    env_path("YAYATA_CONFIG", "XDG_CONFIG_HOME", ".config", "config.toml")
}

#[must_use]
/// `$YAYATA_DATA` or `~/.local/share/yayata/todos.json`
pub fn data_path() -> Option<PathBuf> {
    env_path("YAYATA_DATA", "XDG_DATA_HOME", ".local/share", "todos.json")
}
