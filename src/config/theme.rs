//! Color themes, read from TOML files with one named key per color.
use ratatui::style::Color;
use std::{collections::HashMap, ffi::OsStr, io, path::Path};

pub const THEMES: &[&str] = &[
    "tokyonight",
    "catppuccin",
    "gruvbox",
    "nord",
    "dracula",
    "rosepine",
    "material-ocean",
];

pub(super) const DEFAULT_THEME: &str = "tokyonight";

#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    #[error("{file}: {source}")]
    Syntax {
        file: String,
        source: toml::de::Error,
    },
    #[error("{file}: cannot read theme: {source}")]
    Io { file: String, source: io::Error },
    #[error("{file}: missing key '{key}'")]
    MissingKey { file: String, key: &'static str },
    #[error("{file}: key '{key}': '{value}' is not #rrggbb")]
    BadColor {
        file: String,
        key: &'static str,
        value: String,
    },
    #[error("{file}: unknown key '{key}'")]
    UnknownKey { file: String, key: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

const fn rgb(hex: u32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::Rgb(r, g, b)
}

fn builtin_source(name: &str) -> Option<&'static str> {
    Some(match name {
        "tokyonight" => include_str!("../../themes/tokyonight.toml"),
        "catppuccin" => include_str!("../../themes/catppuccin.toml"),
        "gruvbox" => include_str!("../../themes/gruvbox.toml"),
        "nord" => include_str!("../../themes/nord.toml"),
        "dracula" => include_str!("../../themes/dracula.toml"),
        "rosepine" => include_str!("../../themes/rosepine.toml"),
        "material-ocean" => include_str!("../../themes/material-ocean.toml"),
        _ => return None,
    })
}

impl Default for Theme {
    fn default() -> Self {
        Theme::builtin(DEFAULT_THEME).expect("the default theme is built in")
    }
}

impl Theme {
    /// # Panics
    /// Panics when a built-in theme file is invalid; a unit test rules that out.
    #[must_use]
    pub fn builtin(name: &str) -> Option<Theme> {
        let text = builtin_source(name)?;
        let file = format!("themes/{name}.toml");
        Some(Theme::parse(&file, text).unwrap_or_else(|e| panic!("{e}")))
    }

    /// Read `<dir>/<name>.toml`. A missing file gives `None`.
    ///
    /// # Errors
    /// Fails when the file is unreadable or invalid.
    pub fn load_user(dir: &Path, name: &str) -> Result<Option<Theme>, ThemeError> {
        if Path::new(name).file_name() != Some(OsStr::new(name)) {
            return Ok(None);
        }
        let path = dir.join(format!("{name}.toml"));
        let file = path.display().to_string();
        match std::fs::read_to_string(&path) {
            Ok(text) => Theme::parse(&file, &text).map(Some),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(ThemeError::Io { file, source }),
        }
    }

    /// Parse a theme file. `file` only names the source in errors.
    ///
    /// # Errors
    /// Fails on a syntax error, a missing, unknown or non-`#rrggbb` key.
    pub fn parse(file: &str, text: &str) -> Result<Theme, ThemeError> {
        let mut table: HashMap<String, String> =
            toml::from_str(text).map_err(|source| ThemeError::Syntax {
                file: file.into(),
                source,
            })?;
        let mut color = |key: &'static str| {
            let value = table.remove(key).ok_or_else(|| ThemeError::MissingKey {
                file: file.into(),
                key,
            })?;
            parse_color(&value).ok_or_else(|| ThemeError::BadColor {
                file: file.into(),
                key,
                value,
            })
        };
        let theme = Theme {
            bg: color("bg")?,
            fg: color("fg")?,
            dim: color("dim")?,
            accent: color("accent")?,
            accent2: color("accent2")?,
            done: color("done")?,
            select: color("select")?,
            hover: color("hover")?,
            border: color("border")?,
            danger: color("danger")?,
            success: color("success")?,
            bar: color("bar")?,
        };
        match table.into_keys().min() {
            Some(key) => Err(ThemeError::UnknownKey {
                file: file.into(),
                key,
            }),
            None => Ok(theme),
        }
    }

    /// Override one color by its config name. Returns false for an unknown name.
    pub fn set(&mut self, name: &str, color: Color) -> bool {
        let slot = match name {
            "bg" => &mut self.bg,
            "fg" => &mut self.fg,
            "dim" => &mut self.dim,
            "accent" => &mut self.accent,
            "accent2" => &mut self.accent2,
            "done" => &mut self.done,
            "select" => &mut self.select,
            "hover" => &mut self.hover,
            "border" => &mut self.border,
            "danger" => &mut self.danger,
            "success" => &mut self.success,
            "bar" => &mut self.bar,
            _ => return false,
        };
        *slot = color;
        true
    }
}

/// `#rrggbb` to a color.
#[must_use]
pub fn parse_color(text: &str) -> Option<Color> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok().map(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Smallest contrast ratio for dim text (WCAG large text and UI components).
    const MIN_CONTRAST: f64 = 3.0;
    const MAX_CHANNEL: f64 = 255.0;
    // sRGB to linear light, per WCAG 2.x.
    const LINEAR_KNEE: f64 = 0.03928;
    const LINEAR_SLOPE: f64 = 12.92;
    const GAMMA_OFFSET: f64 = 0.055;
    const GAMMA: f64 = 2.4;
    const RED_WEIGHT: f64 = 0.2126;
    const GREEN_WEIGHT: f64 = 0.7152;
    const BLUE_WEIGHT: f64 = 0.0722;
    const FLARE: f64 = 0.05;

    const KEYS: [&str; 12] = [
        "bg", "fg", "dim", "accent", "accent2", "done", "select", "hover", "border", "danger",
        "success", "bar",
    ];

    fn theme_text(skip: &str, color: &str) -> String {
        KEYS.iter()
            .filter(|key| **key != skip)
            .flat_map(|key| [*key, " = \"", color, "\"\n"])
            .collect()
    }

    #[test]
    fn builtin_themes_are_distinct_and_default_is_tokyonight() {
        let all: Vec<Theme> = THEMES.iter().map(|n| Theme::builtin(n).unwrap()).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(
                all[i + 1..].iter().all(|b| a.bg != b.bg),
                "themes share a background"
            );
        }
        assert_eq!(Theme::default(), all[0]);
        assert_eq!(Theme::builtin("nope"), None);
    }

    #[test]
    fn every_builtin_file_sets_every_key_and_names_its_source() {
        for name in THEMES {
            let text = builtin_source(name).unwrap();
            assert!(text.starts_with("# "), "{name} has no source header");
            for key in KEYS {
                assert!(
                    text.lines().any(|l| l.starts_with(&format!("{key} = "))),
                    "{name} lacks {key}"
                );
            }
            Theme::parse(name, text).unwrap();
        }
    }

    /// WCAG 2.x relative luminance of an sRGB color.
    fn luminance(color: Color) -> f64 {
        let Color::Rgb(r, g, b) = color else {
            panic!("not an rgb color");
        };
        let linear = |channel: u8| {
            let c = f64::from(channel) / MAX_CHANNEL;
            if c <= LINEAR_KNEE {
                c / LINEAR_SLOPE
            } else {
                ((c + GAMMA_OFFSET) / (1.0 + GAMMA_OFFSET)).powf(GAMMA)
            }
        };
        RED_WEIGHT * linear(r) + GREEN_WEIGHT * linear(g) + BLUE_WEIGHT * linear(b)
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (a, b) = (luminance(a) + FLARE, luminance(b) + FLARE);
        a.max(b) / a.min(b)
    }

    #[test]
    fn material_ocean_dim_text_is_readable() {
        let t = Theme::builtin("material-ocean").unwrap();
        assert!(contrast(t.dim, t.bg) >= MIN_CONTRAST);
        assert!(contrast(t.dim, t.select) >= MIN_CONTRAST);
    }

    #[test]
    fn parse_errors_name_the_file_and_key() {
        let missing = Theme::parse("a.toml", &theme_text("fg", "#000000")).unwrap_err();
        assert_eq!(missing.to_string(), "a.toml: missing key 'fg'");
        let bad = Theme::parse("a.toml", &theme_text("", "red")).unwrap_err();
        assert_eq!(bad.to_string(), "a.toml: key 'bg': 'red' is not #rrggbb");
        let extra = format!("{}nope = \"#000000\"\n", theme_text("", "#000000"));
        let unknown = Theme::parse("a.toml", &extra).unwrap_err();
        assert_eq!(unknown.to_string(), "a.toml: unknown key 'nope'");
        let syntax = Theme::parse("a.toml", "bg = ").unwrap_err();
        assert!(syntax.to_string().starts_with("a.toml: "), "{syntax}");
    }

    #[test]
    fn user_themes_load_from_a_directory() {
        let dir = std::env::temp_dir().join(format!("yayata-themes-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("dir.toml")).unwrap();
        std::fs::write(dir.join("mine.toml"), theme_text("", "#010203")).unwrap();
        std::fs::write(dir.join("broken.toml"), theme_text("bar", "#010203")).unwrap();
        let mine = Theme::load_user(&dir, "mine").unwrap().unwrap();
        assert_eq!(mine.bar, Color::Rgb(1, 2, 3));
        assert!(Theme::load_user(&dir, "absent").unwrap().is_none());
        assert!(Theme::load_user(&dir, "../mine").unwrap().is_none());
        let broken = Theme::load_user(&dir, "broken").unwrap_err();
        assert!(
            broken.to_string().ends_with("missing key 'bar'"),
            "{broken}"
        );
        let unreadable = Theme::load_user(&dir, "dir").unwrap_err();
        assert!(matches!(unreadable, ThemeError::Io { .. }));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn set_overrides_each_named_color_and_rejects_unknown() {
        let mut theme = Theme::default();
        let red = Color::Rgb(255, 0, 0);
        for name in [
            "bg", "fg", "dim", "accent", "accent2", "done", "select", "hover", "border", "danger",
            "success", "bar",
        ] {
            assert!(theme.set(name, red), "{name}");
        }
        assert_eq!((theme.bg, theme.bar, theme.danger), (red, red, red));
        assert!(!theme.set("nope", red));
    }

    #[test]
    fn parse_color_reads_hex() {
        assert_eq!(parse_color(" #1a1b26 "), Some(Color::Rgb(0x1a, 0x1b, 0x26)));
        assert_eq!(parse_color("#12345g"), None);
    }
}
