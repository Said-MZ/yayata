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
    /// Text color of the priority chip, P0 (index 0) to P7. Optional in theme files (`p0`..`p7`).
    pub priority: [Color; 8],
}

/// Whether the terminal shows 24-bit colors (`COLORTERM=truecolor` or `24bit`), read once.
#[must_use]
pub fn truecolor() -> bool {
    static TRUECOLOR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRUECOLOR.get_or_init(|| {
        std::env::var("COLORTERM").is_ok_and(|v| v.contains("truecolor") || v.contains("24bit"))
    })
}

/// Squared distance between two rgb colors.
fn distance(a: (u8, u8, u8), b: (u8, u8, u8)) -> i32 {
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}

/// rgb of an xterm 256-color index from 16 up (the 6x6x6 cube, then the gray ramp).
fn xterm_rgb(index: u8) -> (u8, u8, u8) {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    if index >= 232 {
        let v = 8 + 10 * (index - 232);
        return (v, v, v);
    }
    let i = usize::from(index - 16);
    (LEVELS[i / 36], LEVELS[i / 6 % 6], LEVELS[i % 6])
}

/// The xterm index nearest to `want` that is not `not` (so a faint line never vanishes into
/// the background's own nearest color).
fn nearest_256(want: (u8, u8, u8), not: u8) -> u8 {
    (16..=255)
        .filter(|&i| i != not)
        .min_by_key(|&i| distance(xterm_rgb(i), want))
        .unwrap_or(not)
}

/// Theme-file and `[colors]` names of the priority colors.
const PRIORITY_KEYS: [&str; 8] = ["p0", "p1", "p2", "p3", "p4", "p5", "p6", "p7"];

/// Urgent to calm: red, orange-red, orange, yellow, green, blue. Two sets, so the chip reads on
/// both kinds of background. P6 and P7 use the theme's dim color.
const PRIORITY_ON_DARK: [u32; 6] = [
    0xf4_525c, 0xf2_733f, 0xf0_983a, 0xe6_c84a, 0x7b_c86c, 0x5a_a9f0,
];
const PRIORITY_ON_LIGHT: [u32; 6] = [
    0xc9_252d, 0xc4_491a, 0xa8_5f00, 0x7a_6600, 0x2f_7a2b, 0x1f_64b8,
];

/// Light backgrounds need darker chip text.
fn is_light(bg: Color) -> bool {
    let Color::Rgb(r, g, b) = bg else {
        return false;
    };
    (299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b)) / 1000 > 140
}

fn default_priority(bg: Color, dim: Color) -> [Color; 8] {
    let set = if is_light(bg) {
        PRIORITY_ON_LIGHT
    } else {
        PRIORITY_ON_DARK
    };
    std::array::from_fn(|level| set.get(level).map_or(dim, |&hex| rgb(hex)))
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
        let mut theme = Theme {
            priority: [Color::Reset; 8],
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
        theme.priority = default_priority(theme.bg, theme.dim);
        for (level, key) in PRIORITY_KEYS.into_iter().enumerate() {
            match color(key) {
                Ok(set) => theme.priority[level] = set,
                Err(ThemeError::MissingKey { .. }) => {} // optional: the default stays
                Err(e) => return Err(e),
            }
        }
        match table.into_keys().min() {
            Some(key) => Err(ThemeError::UnknownKey {
                file: file.into(),
                key,
            }),
            None => Ok(theme),
        }
    }

    /// The separator line color: `bg` blended `opacity` percent of the way toward `fg`. Without
    /// truecolor it is the nearest 256-color index that differs from the background's.
    #[must_use]
    pub fn separator(&self, opacity: u8, truecolor: bool) -> Color {
        let (Color::Rgb(br, bg, bb), Color::Rgb(fr, fg, fb)) = (self.bg, self.fg) else {
            return self.dim;
        };
        if opacity == 0 {
            return self.bg; // fully transparent, even where only the nearest 256-color exists
        }
        let pct = i32::from(opacity.min(100));
        let mix = |from: u8, to: u8| {
            let (from, to) = (i32::from(from), i32::from(to));
            u8::try_from((from + ((to - from) * pct + 50).div_euclid(100)).clamp(0, 255))
                .unwrap_or(0)
        };
        let blend = (mix(br, fr), mix(bg, fg), mix(bb, fb));
        if truecolor {
            return Color::Rgb(blend.0, blend.1, blend.2);
        }
        let bg_index = nearest_256((br, bg, bb), 0);
        Color::Indexed(nearest_256(blend, bg_index))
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
            _ => {
                let Some(level) = PRIORITY_KEYS.iter().position(|&k| k == name) else {
                    return false;
                };
                &mut self.priority[level]
            }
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
    fn separator_blends_bg_toward_fg() {
        let t = Theme::default();
        assert_eq!(t.separator(0, true), t.bg);
        assert_eq!(t.separator(100, true), t.fg);
        assert_eq!(t.separator(250, true), t.fg, "clamped");
        let Color::Rgb(r, ..) = t.separator(50, true) else {
            panic!("not rgb")
        };
        let (Color::Rgb(br, ..), Color::Rgb(fr, ..)) = (t.bg, t.fg) else {
            panic!("not rgb")
        };
        assert!(r > br && r < fr);
    }

    #[test]
    fn every_theme_shows_a_faint_line_at_the_default_opacity() {
        for name in THEMES {
            let t = Theme::builtin(name).unwrap();
            let ratio = contrast(t.separator(4, true), t.bg);
            assert!((1.04..=1.2).contains(&ratio), "{name}: {ratio:.2}");
            assert_ne!(t.separator(4, true), t.select, "{name}");
            assert_ne!(t.separator(4, true), t.hover, "{name}");
        }
    }

    #[test]
    fn xterm_palette_corners() {
        assert_eq!(xterm_rgb(16), (0, 0, 0));
        assert_eq!(xterm_rgb(231), (255, 255, 255));
        assert_eq!(xterm_rgb(232), (8, 8, 8));
        assert_eq!(xterm_rgb(255), (238, 238, 238));
    }

    #[test]
    fn zero_opacity_hides_the_line_and_full_opacity_is_near_fg_without_truecolor() {
        let theme = Theme::default();
        assert_eq!(theme.separator(0, false), theme.bg);
        let Color::Indexed(index) = theme.separator(100, false) else {
            panic!("not indexed")
        };
        let Color::Rgb(red, green, blue) = theme.fg else {
            panic!("not rgb")
        };
        let want = (red, green, blue);
        assert!(
            (16..=255).all(|j| distance(xterm_rgb(index), want) <= distance(xterm_rgb(j), want))
        );
    }

    #[test]
    fn without_truecolor_the_line_is_an_indexed_color_unlike_the_background() {
        for name in THEMES {
            let t = Theme::builtin(name).unwrap();
            for opacity in [2, 4, 40] {
                let Color::Indexed(line) = t.separator(opacity, false) else {
                    panic!("{name}: not indexed")
                };
                let Color::Rgb(r, g, b) = t.bg else { panic!() };
                assert_ne!(line, nearest_256((r, g, b), 0), "{name} at {opacity}");
                assert!(line >= 16);
            }
        }
    }

    #[test]
    fn priority_colors_read_on_dark_and_light_backgrounds_and_ramp_calm() {
        let light = Color::Rgb(0xfd, 0xf6, 0xe3);
        let mut backgrounds: Vec<Color> = THEMES
            .iter()
            .map(|n| Theme::builtin(n).unwrap().bg)
            .collect();
        backgrounds.extend([light, Color::Rgb(255, 255, 255), Color::Rgb(0, 0, 0)]);
        for bg in backgrounds {
            let p = default_priority(bg, Color::Rgb(0x80, 0x80, 0x80));
            for (level, color) in p[..6].iter().enumerate() {
                assert!(contrast(*color, bg) >= MIN_CONTRAST, "P{level} on {bg:?}");
            }
            assert_eq!(
                (p[6], p[7]),
                (Color::Rgb(0x80, 0x80, 0x80), p[6]),
                "P6, P7 are dim"
            );
            assert!(
                p[..6]
                    .iter()
                    .enumerate()
                    .all(|(i, a)| p[..i].iter().all(|b| a != b))
            );
        }
        let theme = Theme::builtin("nord").unwrap();
        assert_eq!(theme.priority[6], theme.dim);
        assert!(is_light(light) && !is_light(theme.bg));
    }

    #[test]
    fn theme_files_and_colors_may_override_priority_colors() {
        let red = Color::Rgb(255, 0, 0);
        let text = format!("{}p0 = \"#ff0000\"\n", theme_text("", "#010203"));
        let theme = Theme::parse("a.toml", &text).unwrap();
        assert_eq!(theme.priority[0], red);
        assert_ne!(theme.priority[1], red, "the others keep their defaults");
        let bad = format!("{}p3 = \"red\"\n", theme_text("", "#010203"));
        let err = Theme::parse("a.toml", &bad).unwrap_err();
        assert_eq!(err.to_string(), "a.toml: key 'p3': 'red' is not #rrggbb");
        let mut theme = Theme::default();
        assert!(theme.set("p7", red) && theme.set("p0", red));
        assert_eq!((theme.priority[0], theme.priority[7]), (red, red));
    }

    #[test]
    fn parse_color_reads_hex() {
        assert_eq!(parse_color(" #1a1b26 "), Some(Color::Rgb(0x1a, 0x1b, 0x26)));
        assert_eq!(parse_color("#12345g"), None);
    }
}
