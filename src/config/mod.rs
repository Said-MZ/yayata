//! TOML config: theme + color overrides, icons, layout, keybindings.
mod icons;
mod keys;
mod theme;

pub use icons::Icons;
pub use keys::{Action, Binding, KeyMap, parse_key};
use theme::DEFAULT_THEME;
pub use theme::{THEMES, Theme, ThemeError, parse_color, truecolor};

use ratatui::widgets::BorderType;
use serde::Deserialize;
use std::{collections::HashMap, io, path::Path};

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read config: {0}")]
    Io(#[from] io::Error),
    #[error("config syntax error: {0}")]
    Syntax(#[from] toml::de::Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub border: BorderType,
    pub show_buttons: bool,
    pub show_help_hint: bool,
    pub padding: u16,
    /// Blank rows before a top-level todo (between top-level todos and after a nested block).
    pub sibling_gap: u16,
    /// Blank rows before a nested todo (around and inside a nested block).
    pub nest_gap: u16,
    /// Line drawn in the blank rows between top-level todos.
    pub separator: Separator,
    /// How strongly the separator line shows, as a percent: its color is `bg` blended this far
    /// toward `fg`. 0 hides it.
    pub separator_opacity: u8,
}

/// What fills the blank rows between top-level todos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Separator {
    /// A thin solid line, in `bg` blended toward `fg` by `separator_opacity`.
    #[default]
    Line,
    /// Blank rows only.
    None,
}

/// Most blank rows `sibling_gap` and `nest_gap` take; larger values are clamped.
pub const MAX_GAP: u16 = 20;

impl Default for Layout {
    fn default() -> Self {
        Layout {
            border: BorderType::Rounded,
            show_buttons: true,
            show_help_hint: true,
            padding: 1,
            sibling_gap: 1,
            nest_gap: 0,
            separator: Separator::Line,
            separator_opacity: 8,
        }
    }
}

/// How a due date is shown on its row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DueView {
    /// Time left as one unit: "3d".
    #[default]
    Countdown,
    /// The date, formatted by `due_format`.
    Date,
}

const DEFAULT_DUE_FORMAT: &str = "%b %d %H:%M";

#[derive(Clone, Debug)]
pub struct Config {
    pub theme_name: String,
    pub theme: Theme,
    pub icons: Icons,
    pub layout: Layout,
    pub keys: KeyMap,
    pub due_view: DueView,
    /// strftime string for [`DueView::Date`].
    pub due_format: String,
    /// Non-fatal problems found while reading the config (shown in the status line).
    pub warnings: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Raw {
    theme: Option<String>,
    due_view: Option<String>,
    due_format: Option<String>,
    colors: HashMap<String, String>,
    icons: HashMap<String, String>,
    layout: RawLayout,
    keys: HashMap<String, Vec<String>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawLayout {
    border: Option<String>,
    show_buttons: Option<bool>,
    show_help_hint: Option<bool>,
    padding: Option<u16>,
    sibling_gap: Option<toml::Value>,
    nest_gap: Option<toml::Value>,
    separator: Option<String>,
    separator_opacity: Option<toml::Value>,
}

impl Default for Config {
    fn default() -> Self {
        Config::from_raw(&Raw::default(), None)
    }
}

impl Config {
    /// Read the config file; a missing file gives the defaults.
    ///
    /// # Errors
    /// Fails on an unreadable file or invalid TOML syntax.
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(text) => Config::from_toml_in(&text, crate::themes_dir().as_deref()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Syntax errors are fatal; unknown names/colors/keys become warnings with defaults kept.
    ///
    /// # Errors
    /// Fails when `text` is not valid TOML.
    pub fn from_toml(text: &str) -> Result<Config, ConfigError> {
        Config::from_toml_in(text, None)
    }

    /// Like [`Config::from_toml`], with user theme files looked up in `themes_dir`.
    ///
    /// # Errors
    /// Fails when `text` is not valid TOML.
    pub fn from_toml_in(text: &str, themes_dir: Option<&Path>) -> Result<Config, ConfigError> {
        Ok(Config::from_raw(&toml::from_str(text)?, themes_dir))
    }

    fn from_raw(raw: &Raw, themes_dir: Option<&Path>) -> Config {
        let mut warnings = vec![];
        let (theme_name, theme) = pick_theme(raw, themes_dir, &mut warnings);
        let layout = build_layout(&raw.layout, &mut warnings);
        let due_view = match raw.due_view.as_deref() {
            None | Some("countdown") => DueView::Countdown,
            Some("date") => DueView::Date,
            Some(other) => {
                warnings.push(format!("due_view '{other}' unknown, using countdown"));
                DueView::Countdown
            }
        };
        let due_format = match raw.due_format.as_deref() {
            Some(f) if crate::due::valid_format(f) => f.to_string(),
            Some(f) => {
                warnings.push(format!(
                    "due_format '{f}' is not a strftime string, using default"
                ));
                DEFAULT_DUE_FORMAT.to_string()
            }
            None => DEFAULT_DUE_FORMAT.to_string(),
        };
        Config {
            due_view,
            due_format,
            theme_name,
            theme,
            icons: build_icons(&raw.icons, &mut warnings),
            layout,
            keys: KeyMap::new(&raw.keys, &mut warnings),
            warnings,
        }
    }

    pub fn set_theme(&mut self, name: &str) {
        if let Some(theme) = Theme::builtin(name) {
            self.theme = theme;
            self.theme_name = name.into();
        }
    }
}

fn find_theme(name: &str, themes_dir: Option<&Path>) -> Result<Theme, String> {
    if let Some(theme) = Theme::builtin(name) {
        return Ok(theme);
    }
    let user = themes_dir.map_or(Ok(None), |dir| Theme::load_user(dir, name));
    match user {
        Ok(Some(theme)) => Ok(theme),
        Ok(None) => Err(format!("unknown theme '{name}'")),
        Err(e) => Err(e.to_string()),
    }
}

fn pick_theme(raw: &Raw, themes_dir: Option<&Path>, warnings: &mut Vec<String>) -> (String, Theme) {
    let wanted = raw.theme.as_deref().unwrap_or(DEFAULT_THEME);
    let (name, mut theme) = match find_theme(wanted, themes_dir) {
        Ok(theme) => (wanted, theme),
        Err(problem) => {
            warnings.push(format!("{problem}, using {DEFAULT_THEME}"));
            (DEFAULT_THEME, Theme::default())
        }
    };
    apply_colors(&mut theme, &raw.colors, warnings);
    (name.to_string(), theme)
}

fn apply_colors(theme: &mut Theme, colors: &HashMap<String, String>, warnings: &mut Vec<String>) {
    for (key, value) in colors {
        match parse_color(value) {
            None => warnings.push(format!("colors.{key}: '{value}' is not #rrggbb")),
            Some(color) if !theme.set(key, color) => {
                warnings.push(format!("unknown color '{key}'"));
            }
            Some(_) => {}
        }
    }
}

fn build_icons(raw: &HashMap<String, String>, warnings: &mut Vec<String>) -> Icons {
    let preset = raw.get("preset").map_or("nerd", String::as_str);
    let mut icons = Icons::preset(preset).unwrap_or_else(|| {
        warnings.push(format!("icons.preset '{preset}' unknown, using nerd"));
        Icons::default()
    });
    for (key, value) in raw.iter().filter(|(k, _)| *k != "preset") {
        if !icons.set(key, value) {
            warnings.push(format!("unknown icon '{key}'"));
        }
    }
    icons
}

fn build_layout(raw: &RawLayout, warnings: &mut Vec<String>) -> Layout {
    let defaults = Layout::default();
    let border = match raw.border.as_deref() {
        None | Some("rounded") => BorderType::Rounded,
        Some("plain") => BorderType::Plain,
        Some("double") => BorderType::Double,
        Some("thick") => BorderType::Thick,
        Some(other) => {
            warnings.push(format!("layout.border '{other}' unknown, using rounded"));
            BorderType::Rounded
        }
    };
    let separator = match raw.separator.as_deref() {
        None | Some("line") => Separator::Line,
        Some("none") => Separator::None,
        Some(other) => {
            warnings.push(format!("layout.separator '{other}' unknown, using line"));
            Separator::Line
        }
    };
    Layout {
        border,
        separator,
        show_buttons: raw.show_buttons.unwrap_or(defaults.show_buttons),
        show_help_hint: raw.show_help_hint.unwrap_or(defaults.show_help_hint),
        padding: raw.padding.unwrap_or(defaults.padding).min(4),
        sibling_gap: bounded(
            "sibling_gap",
            raw.sibling_gap.as_ref(),
            (defaults.sibling_gap, MAX_GAP),
            warnings,
        ),
        nest_gap: bounded(
            "nest_gap",
            raw.nest_gap.as_ref(),
            (defaults.nest_gap, MAX_GAP),
            warnings,
        ),
        separator_opacity: u8::try_from(bounded(
            "separator_opacity",
            raw.separator_opacity.as_ref(),
            (u16::from(defaults.separator_opacity), 100),
            warnings,
        ))
        .unwrap_or(defaults.separator_opacity),
    }
}

/// A whole number in `0..=max`: a non-integer keeps the default, a number out of range is clamped.
fn bounded(
    key: &str,
    value: Option<&toml::Value>,
    (default, max): (u16, u16),
    warnings: &mut Vec<String>,
) -> u16 {
    let Some(value) = value else { return default };
    let Some(n) = value.as_integer() else {
        warnings.push(format!(
            "layout.{key} must be a whole number, using {default}"
        ));
        return default;
    };
    let clamped = n.clamp(0, i64::from(max));
    if clamped != n {
        warnings.push(format!("layout.{key} {n} is out of range, using {clamped}"));
    }
    u16::try_from(clamped).unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    #[test]
    fn defaults_load_with_no_warnings() {
        let c = Config::default();
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        assert_eq!(c.theme_name, "tokyonight");
        assert_eq!(c.layout, Layout::default());
    }

    #[test]
    fn gaps_default_clamp_and_reject() {
        let c = Config::from_toml("").unwrap();
        assert_eq!((c.layout.sibling_gap, c.layout.nest_gap), (1, 0));
        let c = Config::from_toml("[layout]\nsibling_gap=2\nnest_gap=3").unwrap();
        assert_eq!((c.layout.sibling_gap, c.layout.nest_gap), (2, 3));
        assert_eq!(c.warnings.len(), 0);
        let c = Config::from_toml("[layout]\nsibling_gap=99\nnest_gap=-4").unwrap();
        assert_eq!((c.layout.sibling_gap, c.layout.nest_gap), (MAX_GAP, 0));
        assert_eq!(c.warnings.len(), 2, "{:?}", c.warnings);
        let c = Config::from_toml("[layout]\nsibling_gap=20\nnest_gap=21").unwrap();
        assert_eq!((c.layout.sibling_gap, c.layout.nest_gap), (20, 20));
        assert_eq!(c.warnings.len(), 1, "{:?}", c.warnings);
        let c = Config::from_toml("[layout]\nsibling_gap='lots'\nnest_gap=1.5").unwrap();
        assert_eq!((c.layout.sibling_gap, c.layout.nest_gap), (1, 0));
        assert_eq!(c.warnings.len(), 2, "{:?}", c.warnings);
    }

    #[test]
    fn separator_opacity_defaults_clamps_and_rejects() {
        assert_eq!(Config::default().layout.separator_opacity, 8);
        let c = Config::from_toml("[layout]\nseparator_opacity=40").unwrap();
        assert_eq!((c.layout.separator_opacity, c.warnings.len()), (40, 0));
        let c = Config::from_toml("[layout]\nseparator_opacity=250").unwrap();
        assert_eq!((c.layout.separator_opacity, c.warnings.len()), (100, 1));
        let c = Config::from_toml("[layout]\nseparator_opacity=-5").unwrap();
        assert_eq!((c.layout.separator_opacity, c.warnings.len()), (0, 1));
        let c = Config::from_toml("[layout]\nseparator_opacity='faint'").unwrap();
        assert_eq!((c.layout.separator_opacity, c.warnings.len()), (8, 1));
    }

    #[test]
    fn separator_key_defaults_to_line_and_rejects_unknown() {
        assert_eq!(Config::default().layout.separator, Separator::Line);
        let c = Config::from_toml("[layout]\nseparator='none'").unwrap();
        assert_eq!(c.layout.separator, Separator::None);
        let c = Config::from_toml("[layout]\nseparator='dots'").unwrap();
        assert_eq!(c.layout.separator, Separator::Line);
        assert_eq!(c.warnings.len(), 1, "{:?}", c.warnings);
    }

    #[test]
    fn every_builtin_theme_exists() {
        for t in THEMES {
            assert!(Theme::builtin(t).is_some(), "{t}");
        }
    }

    #[test]
    fn overrides_and_bad_values_warn() {
        let c = Config::from_toml(
            "theme='gruvbox'\n[colors]\naccent='#ff0000'\nbg='red'\nnope='#000000'\n[icons]\npreset='ascii'\ndelete='X'\n[layout]\nborder='thick'\npadding=99",
        )
        .unwrap();
        assert_eq!(c.theme.accent, Color::Rgb(255, 0, 0));
        assert_eq!(c.theme.bg, Theme::builtin("gruvbox").unwrap().bg);
        assert_eq!(c.icons.checked, "[x]");
        assert_eq!(c.icons.delete, "X");
        assert_eq!(c.layout.border, BorderType::Thick);
        assert_eq!(c.layout.padding, 4);
        assert_eq!(c.warnings.len(), 2);
    }

    #[test]
    fn syntax_errors_are_errors_and_unknown_theme_falls_back() {
        assert!(matches!(
            Config::from_toml("theme = "),
            Err(ConfigError::Syntax(_))
        ));
        let c = Config::from_toml("theme='zzz'").unwrap();
        assert_eq!(c.theme_name, "tokyonight");
        assert_eq!(c.warnings.len(), 1);
    }

    #[test]
    fn parse_color_requires_hash_and_six_digits() {
        assert_eq!(parse_color("#00ff7f"), Some(Color::Rgb(0, 255, 127)));
        assert_eq!(parse_color("00ff7f"), None);
        assert_eq!(parse_color("#fff"), None);
    }

    #[test]
    fn user_key_overrides_flow_into_the_keymap() {
        let c = Config::from_toml("[keys]\nquit = [\"Q\"]").unwrap();
        assert_eq!(c.keys.bindings(Action::Quit)[0].text, "Q");
    }

    #[test]
    fn missing_file_gives_defaults_and_unreadable_path_errors() {
        let dir = std::env::temp_dir().join(format!("yayata-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = Config::load(&dir.join("none.toml")).unwrap();
        assert_eq!(missing.theme_name, "tokyonight");
        let file = dir.join("c.toml");
        std::fs::write(&file, "theme='nord'").unwrap();
        assert_eq!(Config::load(&file).unwrap().theme_name, "nord");
        // a directory cannot be read as a file
        assert!(matches!(Config::load(&dir), Err(ConfigError::Io(_))));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_icon_preset_icon_and_border_warn() {
        let c = Config::from_toml("[icons]\npreset='emoji'\nnope='x'\n[layout]\nborder='wavy'")
            .unwrap();
        assert_eq!(c.warnings.len(), 3, "{:?}", c.warnings);
        assert_eq!(c.icons, Icons::default());
        assert_eq!(c.layout.border, BorderType::Rounded);
    }

    #[test]
    fn every_border_name_maps() {
        for (name, border) in [
            ("plain", BorderType::Plain),
            ("double", BorderType::Double),
            ("thick", BorderType::Thick),
            ("rounded", BorderType::Rounded),
        ] {
            let c = Config::from_toml(&format!("[layout]\nborder='{name}'")).unwrap();
            assert_eq!(c.layout.border, border);
        }
    }

    #[test]
    fn user_theme_files_load_and_bad_ones_warn_with_the_file_name() {
        let dir = std::env::temp_dir().join(format!("yayata-user-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mine = include_str!("../../themes/nord.toml").replace("#2e3440", "#000001");
        std::fs::write(dir.join("mine.toml"), mine).unwrap();
        std::fs::write(dir.join("bad.toml"), "bg = \"#000000\"").unwrap();
        let c = Config::from_toml_in("theme='mine'", Some(&dir)).unwrap();
        assert_eq!(
            (c.theme_name.as_str(), c.theme.bg),
            ("mine", Color::Rgb(0, 0, 1))
        );
        let c = Config::from_toml_in("theme='bad'", Some(&dir)).unwrap();
        assert_eq!(c.theme_name, "tokyonight");
        assert!(
            c.warnings[0].contains("bad.toml: missing key 'fg'"),
            "{:?}",
            c.warnings
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn due_view_and_format_read_with_warnings_on_bad_values() {
        let c = Config::from_toml("due_view='date'\ndue_format='%d/%m'").unwrap();
        assert_eq!(
            (c.due_view, c.due_format.as_str()),
            (DueView::Date, "%d/%m")
        );
        let c = Config::default();
        assert_eq!(
            (c.due_view, c.due_format.as_str()),
            (DueView::Countdown, "%b %d %H:%M")
        );
        let c = Config::from_toml("due_view='soon'\ndue_format='%Q'").unwrap();
        assert_eq!(c.warnings.len(), 2);
        assert_eq!(c.due_view, DueView::Countdown);
    }

    #[test]
    fn set_theme_switches_known_themes_only() {
        let mut c = Config::default();
        c.set_theme("gruvbox");
        assert_eq!(c.theme_name, "gruvbox");
        c.set_theme("nope");
        assert_eq!(c.theme_name, "gruvbox");
    }

    #[test]
    fn all_invalid_keys_fall_back_to_defaults_but_empty_list_unbinds() {
        let c = Config::from_toml("[keys]\nquit=['nokey']\nundo=[]").unwrap();
        assert_eq!(
            c.keys.bindings(Action::Quit)[0].text,
            "q",
            "defaults restored"
        );
        assert!(
            c.keys.bindings(Action::Undo).is_empty(),
            "explicit empty list unbinds"
        );
        assert!(c.warnings.iter().any(|w| w.contains("using defaults")));
    }
}
