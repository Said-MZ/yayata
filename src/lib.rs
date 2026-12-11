pub mod app;
pub mod config;
pub mod model;
pub mod ui;

use std::{ffi::OsString, path::PathBuf};

const APP_DIR: &str = "yayata";
const DEV_APP_DIR: &str = "yayata-dev";

/// Dev builds use their own data dir so `cargo run` never touches release data.
/// Keyed on `debug_assertions`, not the cargo profile name: a release profile that enables them also gets the dev dir.
const DEBUG_BUILD: bool = cfg!(debug_assertions);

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
        APP_DIR,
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
    data_path_with(DEBUG_BUILD, |key| std::env::var_os(key))
}

/// `data_path` with the build kind and environment injected, so both builds can be tested in one run.
fn data_path_with(debug: bool, get: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let app = if debug { DEV_APP_DIR } else { APP_DIR };
    resolve_path(
        get,
        app,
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
            resolve_path(get, APP_DIR, NAMES),
            Some(PathBuf::from("/x/y.toml"))
        );
    }

    #[test]
    fn xdg_then_home_then_none() {
        let get = env(&[("XDG", "/xdg"), ("HOME", "/h")]);
        assert_eq!(
            resolve_path(get, APP_DIR, NAMES),
            Some(PathBuf::from("/xdg/yayata/c.toml"))
        );
        let get = env(&[("HOME", "/h")]);
        assert_eq!(
            resolve_path(get, APP_DIR, NAMES),
            Some(PathBuf::from("/h/.config/yayata/c.toml"))
        );
        assert_eq!(resolve_path(env(&[]), APP_DIR, NAMES), None);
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
    fn data_default_path_per_build() {
        let get = env(&[("XDG_DATA_HOME", "/xdg"), ("HOME", "/h")]);
        assert_eq!(
            data_path_with(true, &get),
            Some(PathBuf::from("/xdg/yayata-dev/todos.json"))
        );
        assert_eq!(
            data_path_with(false, &get),
            Some(PathBuf::from("/xdg/yayata/todos.json"))
        );
        let get = env(&[("HOME", "/h")]);
        assert_eq!(
            data_path_with(true, &get),
            Some(PathBuf::from("/h/.local/share/yayata-dev/todos.json"))
        );
        assert_eq!(
            data_path_with(false, &get),
            Some(PathBuf::from("/h/.local/share/yayata/todos.json"))
        );
    }

    #[test]
    fn data_override_wins_in_both_builds() {
        let get = env(&[("YAYATA_DATA", "/x/t.json"), ("XDG_DATA_HOME", "/xdg")]);
        for debug in [true, false] {
            assert_eq!(
                data_path_with(debug, &get),
                Some(PathBuf::from("/x/t.json"))
            );
        }
    }

    #[test]
    fn build_kind_matches_this_binary() {
        let path = data_path_with(DEBUG_BUILD, env(&[("HOME", "/h")])).unwrap();
        assert_eq!(
            path.ends_with("yayata-dev/todos.json"),
            cfg!(debug_assertions)
        );
    }
}
