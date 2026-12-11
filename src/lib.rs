pub mod app;
pub mod config;
pub mod model;
pub mod ui;

use std::{ffi::OsString, path::PathBuf};

/// Data directory name: debug builds use their own so `cargo run` never touches release data.
const DATA_APP_DIR: &str = if cfg!(debug_assertions) {
    "yayata-dev"
} else {
    "yayata"
};

/// Explicit override, else `$XDG_*/<app>`, else `$HOME/<home_rel>/<app>`. `get` reads the environment.
fn resolve_path(
    get: impl Fn(&str) -> Option<OsString>,
    app: &str,
    [var, xdg, home_rel, file]: [&str; 4],
) -> Option<PathBuf> {
    if let Some(path) = get(var) {
        return Some(path.into());
    }
    let base = get(xdg)
        .map(PathBuf::from)
        .or_else(|| get("HOME").map(|home| PathBuf::from(home).join(home_rel)))?;
    Some(base.join(app).join(file))
}

/// `$YAYATA_CONFIG` or `~/.config/yayata/config.toml`
#[must_use]
pub fn config_path() -> Option<PathBuf> {
    resolve_path(
        |key| std::env::var_os(key),
        "yayata",
        ["YAYATA_CONFIG", "XDG_CONFIG_HOME", ".config", "config.toml"],
    )
}

/// `$YAYATA_THEMES` or `~/.config/yayata/themes`
#[must_use]
pub fn themes_dir() -> Option<PathBuf> {
    resolve_path(
        |key| std::env::var_os(key),
        "yayata",
        ["YAYATA_THEMES", "XDG_CONFIG_HOME", ".config", "themes"],
    )
}

/// `$YAYATA_DATA` or `~/.local/share/yayata/todos.json` (`yayata-dev` in debug builds).
/// Config stays shared: a dev build should test the user's real theme and keys, and config is never written.
#[must_use]
pub fn data_path() -> Option<PathBuf> {
    resolve_path(
        |key| std::env::var_os(key),
        DATA_APP_DIR,
        ["YAYATA_DATA", "XDG_DATA_HOME", ".local/share", "todos.json"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| OsString::from(v))
        }
    }

    const NAMES: [&str; 4] = ["APP_FILE", "XDG", ".config", "c.toml"];

    #[test]
    fn explicit_variable_wins() {
        let get = env(&[("APP_FILE", "/x/y.toml"), ("XDG", "/xdg"), ("HOME", "/h")]);
        assert_eq!(
            resolve_path(get, "yayata", NAMES),
            Some(PathBuf::from("/x/y.toml"))
        );
    }

    #[test]
    fn xdg_then_home_then_none() {
        let get = env(&[("XDG", "/xdg"), ("HOME", "/h")]);
        assert_eq!(
            resolve_path(get, "yayata", NAMES),
            Some(PathBuf::from("/xdg/yayata/c.toml"))
        );
        let get = env(&[("HOME", "/h")]);
        assert_eq!(
            resolve_path(get, "yayata", NAMES),
            Some(PathBuf::from("/h/.config/yayata/c.toml"))
        );
        assert_eq!(resolve_path(env(&[]), "yayata", NAMES), None);
    }

    #[test]
    fn app_dir_is_a_parameter() {
        let get = env(&[("HOME", "/h")]);
        assert_eq!(
            resolve_path(get, "yayata-dev", NAMES),
            Some(PathBuf::from("/h/.config/yayata-dev/c.toml"))
        );
    }

    #[test]
    fn data_dir_matches_build_profile() {
        let want = if cfg!(debug_assertions) {
            "yayata-dev"
        } else {
            "yayata"
        };
        assert_eq!(DATA_APP_DIR, want);
    }
}
