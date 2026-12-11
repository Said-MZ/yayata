//! TOML config: theme + color overrides, icons, layout, keybindings.
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{style::Color, widgets::BorderType};
use serde::Deserialize;
use std::{collections::HashMap, path::Path};

pub const THEMES: &[&str] = &[
    "tokyonight",
    "catppuccin",
    "gruvbox",
    "nord",
    "dracula",
    "rosepine",
];

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub bg: Color,
    pub fg: Color,
    pub dim: Color,
    pub accent: Color,
    pub accent2: Color,
    pub done: Color,
    pub select: Color,
    pub hover: Color,
    pub border: Color,
    pub danger: Color,
    pub success: Color,
    pub bar: Color,
}

const fn c(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Theme {
    pub fn builtin(name: &str) -> Option<Theme> {
        Some(match name {
            "tokyonight" => Theme {
                bg: c(0x1a1b26),
                fg: c(0xc0caf5),
                dim: c(0x565f89),
                accent: c(0x7aa2f7),
                accent2: c(0xbb9af7),
                done: c(0x9ece6a),
                select: c(0x292e42),
                hover: c(0x3b4261),
                border: c(0x3b4261),
                danger: c(0xf7768e),
                success: c(0x9ece6a),
                bar: c(0x16161e),
            },
            "catppuccin" => Theme {
                bg: c(0x1e1e2e),
                fg: c(0xcdd6f4),
                dim: c(0x6c7086),
                accent: c(0x89b4fa),
                accent2: c(0xcba6f7),
                done: c(0xa6e3a1),
                select: c(0x313244),
                hover: c(0x45475a),
                border: c(0x45475a),
                danger: c(0xf38ba8),
                success: c(0xa6e3a1),
                bar: c(0x181825),
            },
            "gruvbox" => Theme {
                bg: c(0x282828),
                fg: c(0xebdbb2),
                dim: c(0x928374),
                accent: c(0xfabd2f),
                accent2: c(0xd3869b),
                done: c(0xb8bb26),
                select: c(0x3c3836),
                hover: c(0x504945),
                border: c(0x504945),
                danger: c(0xfb4934),
                success: c(0xb8bb26),
                bar: c(0x1d2021),
            },
            "nord" => Theme {
                bg: c(0x2e3440),
                fg: c(0xd8dee9),
                dim: c(0x616e88),
                accent: c(0x88c0d0),
                accent2: c(0xb48ead),
                done: c(0xa3be8c),
                select: c(0x3b4252),
                hover: c(0x434c5e),
                border: c(0x4c566a),
                danger: c(0xbf616a),
                success: c(0xa3be8c),
                bar: c(0x242933),
            },
            "dracula" => Theme {
                bg: c(0x282a36),
                fg: c(0xf8f8f2),
                dim: c(0x6272a4),
                accent: c(0xbd93f9),
                accent2: c(0xff79c6),
                done: c(0x50fa7b),
                select: c(0x343746),
                hover: c(0x44475a),
                border: c(0x44475a),
                danger: c(0xff5555),
                success: c(0x50fa7b),
                bar: c(0x21222c),
            },
            "rosepine" => Theme {
                bg: c(0x191724),
                fg: c(0xe0def4),
                dim: c(0x6e6a86),
                accent: c(0xc4a7e7),
                accent2: c(0xebbcba),
                done: c(0x9ccfd8),
                select: c(0x26233a),
                hover: c(0x403d52),
                border: c(0x403d52),
                danger: c(0xeb6f92),
                success: c(0x9ccfd8),
                bar: c(0x1f1d2e),
            },
            _ => return None,
        })
    }
}

/// "#rrggbb" -> Color.
pub fn parse_color(s: &str) -> Option<Color> {
    let h = s.trim().strip_prefix('#')?;
    (h.len() == 6)
        .then(|| u32::from_str_radix(h, 16).ok())
        .flatten()
        .map(c)
}

#[derive(Clone, Debug)]
pub struct Icons {
    pub checked: String,
    pub unchecked: String,
    pub add: String,
    pub delete: String,
    pub edit: String,
    pub handle: String,
    pub list: String,
    pub sep_left: String,
    pub sep_right: String,
}

impl Icons {
    pub fn preset(name: &str) -> Icons {
        let s = |x: &str| x.to_string();
        match name {
            "ascii" => Icons {
                checked: s("[x]"),
                unchecked: s("[ ]"),
                add: s("+"),
                delete: s("x"),
                edit: s("e"),
                handle: s("::"),
                list: s("#"),
                sep_left: s("|"),
                sep_right: s("|"),
            },
            "unicode" => Icons {
                checked: s("☑"),
                unchecked: s("☐"),
                add: s("+"),
                delete: s("×"),
                edit: s("✎"),
                handle: s("⋮⋮"),
                list: s("≡"),
                sep_left: s("▌"),
                sep_right: s("▐"),
            },
            _ => Icons {
                checked: s("\u{f046}"),
                unchecked: s("\u{f096}"),
                add: s("\u{f067}"),
                delete: s("\u{f00d}"),
                edit: s("\u{f040}"),
                handle: s("\u{f142}"),
                list: s("\u{f0ca}"),
                sep_left: s("\u{e0b0}"),
                sep_right: s("\u{e0b2}"),
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub border: BorderType,
    pub show_buttons: bool,
    pub show_help_hint: bool,
    pub padding: u16,
}

pub const ACTIONS: &[(&str, &[&str], &str)] = &[
    ("quit", &["q", "ctrl+c"], "quit"),
    ("down", &["j", "down"], "move down"),
    ("up", &["k", "up"], "move up"),
    ("top", &["g", "home"], "first todo"),
    ("bottom", &["G", "end"], "last todo"),
    ("toggle", &["space", "x"], "check / uncheck"),
    ("add", &["a", "o"], "add todo"),
    ("edit", &["e", "enter"], "edit todo"),
    ("delete", &["d", "delete"], "delete todo"),
    ("undo", &["u"], "undo"),
    ("redo", &["ctrl+r"], "redo"),
    ("move_up", &["K", "alt+up"], "move todo up"),
    ("move_down", &["J", "alt+down"], "move todo down"),
    ("next_list", &["tab", "l"], "next list"),
    ("prev_list", &["backtab", "h"], "previous list"),
    ("new_list", &["n"], "new list"),
    ("rename_list", &["r"], "rename list"),
    ("delete_list", &["D"], "delete list"),
    ("theme", &["t"], "cycle theme"),
    ("help", &["?"], "toggle help"),
];

#[derive(Clone, Debug)]
pub struct Config {
    pub theme_name: String,
    pub theme: Theme,
    pub icons: Icons,
    pub layout: Layout,
    /// action -> parsed keys (kept with their source text for the help screen)
    pub keys: HashMap<String, Vec<(String, KeyCode, KeyModifiers)>>,
    pub warnings: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Raw {
    theme: Option<String>,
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
}

/// "ctrl+r", "G", "space", "alt+up" ...
pub fn parse_key(s: &str) -> Option<(KeyCode, KeyModifiers)> {
    let mut mods = KeyModifiers::NONE;
    let mut parts: Vec<&str> = s.split('+').collect();
    let last = parts.pop().filter(|l| !l.is_empty()).unwrap_or("+");
    for p in parts {
        mods |= match p.to_lowercase().as_str() {
            "ctrl" | "c" => KeyModifiers::CONTROL,
            "alt" | "a" => KeyModifiers::ALT,
            "shift" | "s" => KeyModifiers::SHIFT,
            _ => return None,
        };
    }
    let code = match last.to_lowercase().as_str() {
        "space" => KeyCode::Char(' '),
        "enter" | "return" => KeyCode::Enter,
        "esc" | "escape" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "backtab" => KeyCode::BackTab,
        "backspace" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        _ if last.chars().count() == 1 => {
            let ch = last.chars().next()?;
            // shift+j means J
            if mods.contains(KeyModifiers::SHIFT) {
                mods.remove(KeyModifiers::SHIFT);
                KeyCode::Char(ch.to_ascii_uppercase())
            } else {
                KeyCode::Char(ch)
            }
        }
        _ => return None,
    };
    Some((code, mods))
}

impl Config {
    pub fn default_config() -> Config {
        Config::from_toml("").expect("empty config is valid")
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        match std::fs::read_to_string(path) {
            Ok(s) => Config::from_toml(&s).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default_config()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Syntax errors are fatal; unknown names/colors/keys become warnings with defaults kept.
    pub fn from_toml(src: &str) -> Result<Config, String> {
        let raw: Raw = toml::from_str(src).map_err(|e| e.to_string())?;
        let mut warnings = vec![];

        let mut theme_name = raw.theme.unwrap_or_else(|| "tokyonight".into());
        let mut theme = Theme::builtin(&theme_name).unwrap_or_else(|| {
            warnings.push(format!("unknown theme '{theme_name}', using tokyonight"));
            theme_name = "tokyonight".into();
            Theme::builtin("tokyonight").unwrap()
        });
        for (k, v) in &raw.colors {
            let Some(col) = parse_color(v) else {
                warnings.push(format!("colors.{k}: '{v}' is not #rrggbb"));
                continue;
            };
            match k.as_str() {
                "bg" => theme.bg = col,
                "fg" => theme.fg = col,
                "dim" => theme.dim = col,
                "accent" => theme.accent = col,
                "accent2" => theme.accent2 = col,
                "done" => theme.done = col,
                "select" => theme.select = col,
                "hover" => theme.hover = col,
                "border" => theme.border = col,
                "danger" => theme.danger = col,
                "success" => theme.success = col,
                "bar" => theme.bar = col,
                _ => warnings.push(format!("unknown color '{k}'")),
            }
        }

        let preset = raw
            .icons
            .get("preset")
            .map(String::as_str)
            .unwrap_or("nerd");
        if !["nerd", "unicode", "ascii"].contains(&preset) {
            warnings.push(format!("icons.preset '{preset}' unknown, using nerd"));
        }
        let mut icons = Icons::preset(preset);
        for (k, v) in &raw.icons {
            match k.as_str() {
                "preset" => {}
                "checked" => icons.checked = v.clone(),
                "unchecked" => icons.unchecked = v.clone(),
                "add" => icons.add = v.clone(),
                "delete" => icons.delete = v.clone(),
                "edit" => icons.edit = v.clone(),
                "handle" => icons.handle = v.clone(),
                "list" => icons.list = v.clone(),
                "sep_left" => icons.sep_left = v.clone(),
                "sep_right" => icons.sep_right = v.clone(),
                _ => warnings.push(format!("unknown icon '{k}'")),
            }
        }

        let border = match raw.layout.border.as_deref().unwrap_or("rounded") {
            "rounded" => BorderType::Rounded,
            "plain" => BorderType::Plain,
            "double" => BorderType::Double,
            "thick" => BorderType::Thick,
            other => {
                warnings.push(format!("layout.border '{other}' unknown, using rounded"));
                BorderType::Rounded
            }
        };
        let layout = Layout {
            border,
            show_buttons: raw.layout.show_buttons.unwrap_or(true),
            show_help_hint: raw.layout.show_help_hint.unwrap_or(true),
            padding: raw.layout.padding.unwrap_or(1).min(4),
        };

        // A user entry replaces that action's default keys; others keep defaults.
        let mut keys = HashMap::new();
        for (action, defaults, _) in ACTIONS {
            let srcs: Vec<String> = raw
                .keys
                .get(*action)
                .cloned()
                .unwrap_or_else(|| defaults.iter().map(|s| s.to_string()).collect());
            let mut parsed = vec![];
            for s in srcs {
                match parse_key(&s) {
                    Some((code, mods)) => parsed.push((s, code, mods)),
                    None => warnings.push(format!("keys.{action}: cannot parse '{s}'")),
                }
            }
            keys.insert(action.to_string(), parsed);
        }
        for k in raw.keys.keys() {
            if !ACTIONS.iter().any(|(a, _, _)| a == k) {
                warnings.push(format!("unknown action '{k}' in [keys]"));
            }
        }

        Ok(Config {
            theme_name,
            theme,
            icons,
            layout,
            keys,
            warnings,
        })
    }

    /// Which action (if any) does this key press trigger?
    pub fn action_for(&self, ev: &KeyEvent) -> Option<&'static str> {
        // Terminals send `G` as Char('G')+SHIFT and BackTab with SHIFT: ignore SHIFT there.
        let mods = match ev.code {
            KeyCode::Char(_) | KeyCode::BackTab => ev.modifiers - KeyModifiers::SHIFT,
            _ => ev.modifiers,
        };
        ACTIONS.iter().map(|(a, _, _)| *a).find(|a| {
            self.keys[*a]
                .iter()
                .any(|(_, code, m)| *code == ev.code && *m == mods)
        })
    }

    pub fn set_theme(&mut self, name: &str) {
        if let Some(t) = Theme::builtin(name) {
            self.theme = t;
            self.theme_name = name.into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEvent;

    fn key(code: KeyCode, m: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, m)
    }

    #[test]
    fn defaults_load_with_no_warnings() {
        let c = Config::default_config();
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        assert_eq!(c.theme_name, "tokyonight");
    }

    #[test]
    fn every_builtin_theme_exists() {
        for t in THEMES {
            assert!(Theme::builtin(t).is_some(), "{t}");
        }
    }

    #[test]
    fn parse_keys() {
        assert_eq!(
            parse_key("ctrl+r"),
            Some((KeyCode::Char('r'), KeyModifiers::CONTROL))
        );
        assert_eq!(
            parse_key("shift+j"),
            Some((KeyCode::Char('J'), KeyModifiers::NONE))
        );
        assert_eq!(
            parse_key("G"),
            Some((KeyCode::Char('G'), KeyModifiers::NONE))
        );
        assert_eq!(
            parse_key("space"),
            Some((KeyCode::Char(' '), KeyModifiers::NONE))
        );
        assert_eq!(parse_key("alt+up"), Some((KeyCode::Up, KeyModifiers::ALT)));
        assert_eq!(
            parse_key("?"),
            Some((KeyCode::Char('?'), KeyModifiers::NONE))
        );
        assert_eq!(parse_key("bogus+x"), None);
        assert_eq!(parse_key("nokey"), None);
    }

    #[test]
    fn user_keys_replace_defaults() {
        let c = Config::from_toml("[keys]\nquit = [\"Q\"]\ndown = [\"n\", \"bad+\"]").unwrap();
        assert_eq!(
            c.action_for(&key(KeyCode::Char('Q'), KeyModifiers::SHIFT)),
            Some("quit")
        );
        assert_eq!(
            c.action_for(&key(KeyCode::Char('q'), KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            c.action_for(&key(KeyCode::Char('n'), KeyModifiers::NONE)),
            Some("down")
        );
        assert_eq!(
            c.action_for(&key(KeyCode::Char('k'), KeyModifiers::NONE)),
            Some("up")
        );
        assert_eq!(c.warnings.len(), 1);
    }

    #[test]
    fn shifted_and_ctrl_keys_match() {
        let c = Config::default_config();
        assert_eq!(
            c.action_for(&key(KeyCode::Char('G'), KeyModifiers::SHIFT)),
            Some("bottom")
        );
        assert_eq!(
            c.action_for(&key(KeyCode::Char('r'), KeyModifiers::CONTROL)),
            Some("redo")
        );
        assert_eq!(
            c.action_for(&key(KeyCode::BackTab, KeyModifiers::SHIFT)),
            Some("prev_list")
        );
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
        assert!(Config::from_toml("theme = ").is_err());
        assert_eq!(
            Config::from_toml("theme='zzz'").unwrap().theme_name,
            "tokyonight"
        );
    }
}
