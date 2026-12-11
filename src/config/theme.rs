//! Color themes.
// Colors are written as 0xRRGGBB, which is how every theme publishes them.
#![allow(clippy::unreadable_literal)]
use ratatui::style::Color;

pub const THEMES: &[&str] = &[
    "tokyonight",
    "catppuccin",
    "gruvbox",
    "nord",
    "dracula",
    "rosepine",
];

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

/// Palette order: bg fg dim accent accent2 done select hover border danger success bar.
fn palette(p: [u32; 12]) -> Theme {
    Theme {
        bg: rgb(p[0]),
        fg: rgb(p[1]),
        dim: rgb(p[2]),
        accent: rgb(p[3]),
        accent2: rgb(p[4]),
        done: rgb(p[5]),
        select: rgb(p[6]),
        hover: rgb(p[7]),
        border: rgb(p[8]),
        danger: rgb(p[9]),
        success: rgb(p[10]),
        bar: rgb(p[11]),
    }
}

const TOKYONIGHT: [u32; 12] = [
    0x1a1b26, 0xc0caf5, 0x565f89, 0x7aa2f7, 0xbb9af7, 0x9ece6a, 0x292e42, 0x3b4261, 0x3b4261,
    0xf7768e, 0x9ece6a, 0x16161e,
];
const CATPPUCCIN: [u32; 12] = [
    0x1e1e2e, 0xcdd6f4, 0x6c7086, 0x89b4fa, 0xcba6f7, 0xa6e3a1, 0x313244, 0x45475a, 0x45475a,
    0xf38ba8, 0xa6e3a1, 0x181825,
];
const GRUVBOX: [u32; 12] = [
    0x282828, 0xebdbb2, 0x928374, 0xfabd2f, 0xd3869b, 0xb8bb26, 0x3c3836, 0x504945, 0x504945,
    0xfb4934, 0xb8bb26, 0x1d2021,
];
const NORD: [u32; 12] = [
    0x2e3440, 0xd8dee9, 0x616e88, 0x88c0d0, 0xb48ead, 0xa3be8c, 0x3b4252, 0x434c5e, 0x4c566a,
    0xbf616a, 0xa3be8c, 0x242933,
];
const DRACULA: [u32; 12] = [
    0x282a36, 0xf8f8f2, 0x6272a4, 0xbd93f9, 0xff79c6, 0x50fa7b, 0x343746, 0x44475a, 0x44475a,
    0xff5555, 0x50fa7b, 0x21222c,
];
const ROSEPINE: [u32; 12] = [
    0x191724, 0xe0def4, 0x6e6a86, 0xc4a7e7, 0xebbcba, 0x9ccfd8, 0x26233a, 0x403d52, 0x403d52,
    0xeb6f92, 0x9ccfd8, 0x1f1d2e,
];

impl Default for Theme {
    fn default() -> Self {
        palette(TOKYONIGHT)
    }
}

impl Theme {
    #[must_use]
    pub fn builtin(name: &str) -> Option<Theme> {
        Some(match name {
            "tokyonight" => palette(TOKYONIGHT),
            "catppuccin" => palette(CATPPUCCIN),
            "gruvbox" => palette(GRUVBOX),
            "nord" => palette(NORD),
            "dracula" => palette(DRACULA),
            "rosepine" => palette(ROSEPINE),
            _ => return None,
        })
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
