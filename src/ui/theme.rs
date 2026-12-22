use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    System,
    Light,
    #[default]
    Dark,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Font {
    #[default]
    System,
    Serif,
    Mono,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Palette {
    background: String,
    surface: String,
    surface_soft: String,
    border: String,
    text: String,
    muted: String,
    accent: String,
    accent_text: String,
}

impl Palette {
    fn from_colors(colors: [&str; 8]) -> Self {
        let [
            background,
            surface,
            surface_soft,
            border,
            text,
            muted,
            accent,
            accent_text,
        ] = colors.map(str::to_owned);
        Self {
            background,
            surface,
            surface_soft,
            border,
            text,
            muted,
            accent,
            accent_text,
        }
    }

    fn colors(&self) -> [(&'static str, &str); 8] {
        [
            ("background", &self.background),
            ("surface", &self.surface),
            ("surface-soft", &self.surface_soft),
            ("border", &self.border),
            ("text", &self.text),
            ("muted", &self.muted),
            ("accent", &self.accent),
            ("accent-text", &self.accent_text),
        ]
    }

    fn write_css(&self, css: &mut String) {
        for (name, color) in self.colors() {
            let _ = write!(css, "--{name}:{color};");
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    mode: Mode,
    light: Palette,
    dark: Palette,
    font: Font,
    text_size: u8,
    radius: u8,
    width: u8,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            light: Palette::from_colors([
                "#f8f8fa", "#ffffff", "#eeeef4", "#dbdce6", "#20212a", "#595b6e", "#3e4bb4",
                "#ffffff",
            ]),
            dark: Palette::from_colors([
                "#19191f", "#23242d", "#2c2d38", "#414252", "#eeeef5", "#b5b6c7", "#b8beff",
                "#222550",
            ]),
            font: Font::default(),
            text_size: 16,
            radius: 12,
            width: 48,
        }
    }
}

impl Theme {
    pub fn valid(&self) -> bool {
        (14..=22).contains(&self.text_size)
            && self.radius <= 32
            && (36..=80).contains(&self.width)
            && [&self.light, &self.dark]
                .into_iter()
                .flat_map(Palette::colors)
                .all(|(_, color)| {
                    color.len() == 7
                        && color
                            .strip_prefix('#')
                            .is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
                })
    }

    pub fn write_css(&self, css: &mut String) {
        if !self.valid() {
            return;
        }
        let font = match self.font {
            Font::System => "system-ui, sans-serif",
            Font::Serif => "ui-serif, Georgia, serif",
            Font::Mono => "ui-monospace, Consolas, monospace",
        };
        let (palette, scheme) = match self.mode {
            Mode::System => (&self.light, "light dark"),
            Mode::Light => (&self.light, "light"),
            Mode::Dark => (&self.dark, "dark"),
        };
        let _ = write!(
            css,
            ":root{{color-scheme:{scheme};font-size:{}px;--font:{font};--radius:{}px;--content-width:{}rem;",
            self.text_size, self.radius, self.width
        );
        palette.write_css(css);
        css.push('}');
        if matches!(self.mode, Mode::System) {
            css.push_str("@media (prefers-color-scheme: dark){:root{");
            self.dark.write_css(css);
            css.push_str("}}");
        }
    }
}

#[cfg(all(test, prism_local_tests))]
mod tests {
    include!("../../tests/rust/theme.rs");
}
