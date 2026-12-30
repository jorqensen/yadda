//! The color themes. Ours has the brand's colors (`branding/kit/brand-guide.html`). The others are
//! well-known palettes, mapped onto the same roles; where a palette has no tone for a role,
//! it's mixed from its neighbors. The user's own themes come from `themes`.

use std::borrow::Cow;

use gpui::{Hsla, rgb};
use gpui_component::{ThemeConfig, ThemeMode};
use serde_json::{Map, Value, json};

use crate::settings::Accent;

/// The id of our own theme, both light and dark.
pub const DEFAULT: &str = "default";

/// The brand's main color. Too pale for text and lines on light backgrounds; those are amber.
pub const YELLOW: u32 = 0xffc53d;
/// The brand's near-black, for the bird on [`YELLOW`].
pub const INK: u32 = 0x211a14;
const AMBER: u32 = 0x8a5a00;

/// A theme's colors, as 0xRRGGBB.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    /// Stored in the settings, so it can't change.
    pub id: Cow<'static, str>,
    pub name: Cow<'static, str>,
    /// Title bar and the window around the card.
    pub chrome: u32,
    /// The card with the content.
    pub surface: u32,
    /// Spotlight, form, popovers.
    pub raised: u32,
    /// Hover, muted fills.
    pub subtle: u32,
    /// Selected rows.
    pub selected: u32,
    pub border: u32,
    /// Inputs, switches, scrollbars.
    pub strong_border: u32,
    pub muted_text: u32,
    pub text: u32,
    /// Buttons, focus and whatever else is highlighted, unless the user picks an accent.
    pub primary: u32,
    pub red: u32,
    pub yellow: u32,
    pub green: u32,
    pub cyan: u32,
    pub blue: u32,
    pub purple: u32,
}

impl Palette {
    /// Whether the selected search result is filled with the primary color, as the brand has
    /// it, instead of a gray.
    pub fn fills_selection(&self) -> bool {
        self.id == DEFAULT
    }

    /// The color of `accent` in this theme.
    pub fn accent(&self, accent: Accent) -> u32 {
        match accent {
            Accent::Theme => self.primary,
            Accent::Blue => self.blue,
            Accent::Cyan => self.cyan,
            Accent::Green => self.green,
            Accent::Yellow => self.yellow,
            Accent::Red => self.red,
            Accent::Purple => self.purple,
        }
    }
}

pub const DARK: &[Palette] = &[
    // The brand's Ink, Cream, Sand and Yellow, with steps between.
    Palette {
        id: Cow::Borrowed(DEFAULT),
        name: Cow::Borrowed("Default"),
        chrome: 0x211a14,
        surface: 0x261e17,
        raised: 0x2a221b,
        subtle: 0x332a21,
        selected: 0x40352a,
        border: 0x4a3d31,
        strong_border: 0x65543f,
        muted_text: 0xb8a896,
        text: 0xfbf6ee,
        primary: YELLOW,
        red: 0xf87171,
        yellow: 0xfacc15,
        green: 0x4ade80,
        cyan: 0x22d3ee,
        blue: 0x60a5fa,
        purple: 0xc084fc,
    },
    Palette {
        id: Cow::Borrowed("catppuccin-mocha"),
        name: Cow::Borrowed("Catppuccin Mocha"),
        chrome: 0x181825,
        surface: 0x1e1e2e,
        raised: 0x232335,
        subtle: 0x2a2b3c,
        selected: 0x363749,
        border: 0x313244,
        strong_border: 0x45475a,
        muted_text: 0xa6adc8,
        text: 0xcdd6f4,
        primary: 0xcba6f7,
        red: 0xf38ba8,
        yellow: 0xf9e2af,
        green: 0xa6e3a1,
        cyan: 0x94e2d5,
        blue: 0x89b4fa,
        purple: 0xcba6f7,
    },
    Palette {
        id: Cow::Borrowed("dracula"),
        name: Cow::Borrowed("Dracula"),
        chrome: 0x21222c,
        surface: 0x282a36,
        raised: 0x2d303e,
        subtle: 0x343746,
        selected: 0x44475a,
        border: 0x3a3d4e,
        strong_border: 0x565a73,
        muted_text: 0xa9b0cf,
        text: 0xf8f8f2,
        primary: 0xbd93f9,
        red: 0xff5555,
        yellow: 0xf1fa8c,
        green: 0x50fa7b,
        cyan: 0x8be9fd,
        blue: 0x8ea6f0,
        purple: 0xbd93f9,
    },
    Palette {
        id: Cow::Borrowed("everforest-dark"),
        name: Cow::Borrowed("Everforest"),
        chrome: 0x272e33,
        surface: 0x2d353b,
        raised: 0x333c43,
        subtle: 0x3a454a,
        selected: 0x475258,
        border: 0x3d484d,
        strong_border: 0x4f585e,
        muted_text: 0x9da9a0,
        text: 0xd3c6aa,
        primary: 0xa7c080,
        red: 0xe67e80,
        yellow: 0xdbbc7f,
        green: 0xa7c080,
        cyan: 0x83c092,
        blue: 0x7fbbb3,
        purple: 0xd699b6,
    },
    Palette {
        id: Cow::Borrowed("gruvbox-dark"),
        name: Cow::Borrowed("Gruvbox"),
        chrome: 0x1d2021,
        surface: 0x282828,
        raised: 0x2c2b2a,
        subtle: 0x353230,
        selected: 0x45403d,
        border: 0x3c3836,
        strong_border: 0x504945,
        muted_text: 0xa89984,
        text: 0xebdbb2,
        primary: 0xfe8019,
        red: 0xfb4934,
        yellow: 0xfabd2f,
        green: 0xb8bb26,
        cyan: 0x8ec07c,
        blue: 0x83a598,
        purple: 0xd3869b,
    },
    Palette {
        id: Cow::Borrowed("nord"),
        name: Cow::Borrowed("Nord"),
        chrome: 0x292e39,
        surface: 0x2e3440,
        raised: 0x343b49,
        subtle: 0x3b4252,
        selected: 0x434c5e,
        border: 0x3b4252,
        strong_border: 0x4c566a,
        muted_text: 0xaab3c5,
        text: 0xeceff4,
        primary: 0x88c0d0,
        red: 0xbf616a,
        yellow: 0xebcb8b,
        green: 0xa3be8c,
        cyan: 0x8fbcbb,
        blue: 0x81a1c1,
        purple: 0xb48ead,
    },
    Palette {
        id: Cow::Borrowed("one-dark"),
        name: Cow::Borrowed("One Dark"),
        chrome: 0x21252b,
        surface: 0x282c34,
        raised: 0x2c313a,
        subtle: 0x323842,
        selected: 0x3e4451,
        border: 0x363c46,
        strong_border: 0x4b5263,
        muted_text: 0x9da5b4,
        text: 0xd7dae0,
        primary: 0x61afef,
        red: 0xe06c75,
        yellow: 0xe5c07b,
        green: 0x98c379,
        cyan: 0x56b6c2,
        blue: 0x61afef,
        purple: 0xc678dd,
    },
    Palette {
        id: Cow::Borrowed("rose-pine"),
        name: Cow::Borrowed("Rosé Pine"),
        chrome: 0x191724,
        surface: 0x1f1d2e,
        raised: 0x24213a,
        subtle: 0x2a273f,
        selected: 0x38344f,
        border: 0x2d2a41,
        strong_border: 0x403d52,
        muted_text: 0x908caa,
        text: 0xe0def4,
        primary: 0xebbcba,
        red: 0xeb6f92,
        yellow: 0xf6c177,
        green: 0x95b1ac,
        cyan: 0x9ccfd8,
        blue: 0x5aa0bd,
        purple: 0xc4a7e7,
    },
    Palette {
        id: Cow::Borrowed("solarized-dark"),
        name: Cow::Borrowed("Solarized"),
        chrome: 0x00252e,
        surface: 0x002b36,
        raised: 0x05323e,
        subtle: 0x0b3b47,
        selected: 0x144653,
        border: 0x0f3f4b,
        strong_border: 0x2a5560,
        muted_text: 0x839496,
        text: 0xbac5c3,
        primary: 0x268bd2,
        red: 0xdc322f,
        yellow: 0xb58900,
        green: 0x859900,
        cyan: 0x2aa198,
        blue: 0x268bd2,
        purple: 0x6c71c4,
    },
    Palette {
        id: Cow::Borrowed("tokyo-night"),
        name: Cow::Borrowed("Tokyo Night"),
        chrome: 0x16161e,
        surface: 0x1a1b26,
        raised: 0x1f2130,
        subtle: 0x24283b,
        selected: 0x2f3549,
        border: 0x292e42,
        strong_border: 0x3b4261,
        muted_text: 0x9098bf,
        text: 0xc0caf5,
        primary: 0x7aa2f7,
        red: 0xf7768e,
        yellow: 0xe0af68,
        green: 0x9ece6a,
        cyan: 0x7dcfff,
        blue: 0x7aa2f7,
        purple: 0xbb9af7,
    },
];

pub const LIGHT: &[Palette] = &[
    // The brand's Cream, Ink and Yellow, with steps between. Nothing is pure white, which glares.
    Palette {
        id: Cow::Borrowed(DEFAULT),
        name: Cow::Borrowed("Default"),
        chrome: 0xf3eadc,
        surface: 0xfbf6ee,
        raised: 0xfffcf7,
        subtle: 0xf1e7d8,
        selected: 0xe9ddca,
        border: 0xe2d6c3,
        strong_border: 0xcebfa8,
        muted_text: 0x6e6153,
        text: 0x211a14,
        primary: YELLOW,
        red: 0xdc2626,
        yellow: 0xca8a04,
        green: 0x16a34a,
        cyan: 0x0891b2,
        blue: 0x2563eb,
        purple: 0x9333ea,
    },
    Palette {
        id: Cow::Borrowed("catppuccin-latte"),
        name: Cow::Borrowed("Catppuccin Latte"),
        chrome: 0xe6e9ef,
        surface: 0xeff1f5,
        raised: 0xf3f5f8,
        subtle: 0xe3e6ed,
        selected: 0xd3d7e0,
        border: 0xd9dce4,
        strong_border: 0xbcc0cc,
        muted_text: 0x6c6f85,
        text: 0x4c4f69,
        primary: 0x8839ef,
        red: 0xd20f39,
        yellow: 0xdf8e1d,
        green: 0x40a02b,
        cyan: 0x179299,
        blue: 0x1e66f5,
        purple: 0x8839ef,
    },
    Palette {
        id: Cow::Borrowed("everforest-light"),
        name: Cow::Borrowed("Everforest"),
        chrome: 0xefebd4,
        surface: 0xfdf6e3,
        raised: 0xfef9ea,
        subtle: 0xf4f0d9,
        selected: 0xe6e2cc,
        border: 0xe6e2cc,
        strong_border: 0xbdc3af,
        muted_text: 0x6f7d78,
        text: 0x5c6a72,
        primary: 0x8da101,
        red: 0xf85552,
        yellow: 0xdfa000,
        green: 0x8da101,
        cyan: 0x35a77c,
        blue: 0x3a94c5,
        purple: 0xdf69ba,
    },
    Palette {
        id: Cow::Borrowed("gruvbox-light"),
        name: Cow::Borrowed("Gruvbox"),
        chrome: 0xf2e5bc,
        surface: 0xfbf1c7,
        raised: 0xfcf4d2,
        subtle: 0xf2e5bc,
        selected: 0xe6d6ab,
        border: 0xebdbb2,
        strong_border: 0xd5c4a1,
        muted_text: 0x7c6f64,
        text: 0x3c3836,
        primary: 0xaf3a03,
        red: 0x9d0006,
        yellow: 0xb57614,
        green: 0x79740e,
        cyan: 0x427b58,
        blue: 0x076678,
        purple: 0x8f3f71,
    },
    Palette {
        id: Cow::Borrowed("one-light"),
        name: Cow::Borrowed("One Light"),
        chrome: 0xeaeaeb,
        surface: 0xfafafa,
        raised: 0xffffff,
        subtle: 0xf0f0f1,
        selected: 0xe5e5e6,
        border: 0xe5e5e6,
        strong_border: 0xd0d0d3,
        muted_text: 0x696c77,
        text: 0x383a42,
        primary: 0x4078f2,
        red: 0xe45649,
        yellow: 0xc18401,
        green: 0x50a14f,
        cyan: 0x0184bc,
        blue: 0x4078f2,
        purple: 0xa626a4,
    },
    Palette {
        id: Cow::Borrowed("rose-pine-dawn"),
        name: Cow::Borrowed("Rosé Pine Dawn"),
        chrome: 0xf2e9e1,
        surface: 0xfffaf3,
        raised: 0xfffcf8,
        subtle: 0xf4ede8,
        selected: 0xe8e0db,
        border: 0xdfdad9,
        strong_border: 0xcecacd,
        muted_text: 0x797593,
        text: 0x464261,
        primary: 0xd7827e,
        red: 0xb4637a,
        yellow: 0xea9d34,
        green: 0x6d8f89,
        cyan: 0x56949f,
        blue: 0x286983,
        purple: 0x907aa9,
    },
    Palette {
        id: Cow::Borrowed("solarized-light"),
        name: Cow::Borrowed("Solarized"),
        chrome: 0xeee8d5,
        surface: 0xfdf6e3,
        raised: 0xfef9ec,
        subtle: 0xf3ecd9,
        selected: 0xe6dfca,
        border: 0xe6dfca,
        strong_border: 0xd3cbb7,
        muted_text: 0x657b83,
        text: 0x3f5259,
        primary: 0x268bd2,
        red: 0xdc322f,
        yellow: 0xb58900,
        green: 0x859900,
        cyan: 0x2aa198,
        blue: 0x268bd2,
        purple: 0x6c71c4,
    },
    Palette {
        id: Cow::Borrowed("tokyo-night-day"),
        name: Cow::Borrowed("Tokyo Night Day"),
        chrome: 0xd4d6e0,
        surface: 0xe1e2e7,
        raised: 0xe9e9ed,
        subtle: 0xd7d9e2,
        selected: 0xc8cbda,
        border: 0xcbceda,
        strong_border: 0xb4b8cc,
        muted_text: 0x5a638c,
        text: 0x343b58,
        primary: 0x2e7de9,
        red: 0xf52a65,
        yellow: 0x8c6c3e,
        green: 0x587539,
        cyan: 0x007197,
        blue: 0x2e7de9,
        purple: 0x9854f1,
    },
];

/// The themes that come with Yadda.
pub fn built_in(mode: ThemeMode) -> &'static [Palette] {
    if mode.is_dark() { DARK } else { LIGHT }
}

/// The theme `id` among `themes`, or the default (the first) if there's no such theme.
pub fn find(themes: &'static [Palette], id: &str) -> &'static Palette {
    themes.iter().find(|p| p.id == id).unwrap_or(&themes[0])
}

pub fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// `palette` with `accent` as a gpui-component theme, which derives the colors that aren't
/// set. `stock` is its own theme for the same mode.
pub fn config(
    palette: &Palette,
    accent: Accent,
    stock: &ThemeConfig,
) -> serde_json::Result<ThemeConfig> {
    let mut config = serde_json::to_value(stock)?;
    let mut colors = Map::new();
    add_grays(&mut colors, palette);
    add_colors(&mut colors, palette);
    add_primary(&mut colors, palette, palette.accent(accent));
    config["name"] = palette.name.as_ref().into();
    // Follows the theme's surface instead.
    if let Some(highlight) = config["highlight"].as_object_mut() {
        highlight.remove("editor.background");
    }
    config["colors"] = Value::Object(colors);
    serde_json::from_value(config)
}

fn set(colors: &mut Map<String, Value>, keys: &[&str], hex: u32) {
    for key in keys {
        colors.insert((*key).to_owned(), json!(format!("#{hex:06x}")));
    }
}

fn add_grays(colors: &mut Map<String, Value>, p: &Palette) {
    set(
        colors,
        &[
            "background",
            "list.background",
            "list.even.background",
            "list.head.background",
        ],
        p.surface,
    );
    set(
        colors,
        &[
            "title_bar.background",
            "title_bar.border",
            "sidebar.background",
            "sidebar.border",
        ],
        p.chrome,
    );
    set(colors, &["popover.background"], p.raised);
    set(
        colors,
        &[
            "muted.background",
            "secondary.background",
            "sidebar.accent.background",
            "list.hover.background",
        ],
        p.subtle,
    );
    set(
        colors,
        &[
            "accent.background",
            "secondary.hover.background",
            "list.active.background",
        ],
        p.selected,
    );
    set(colors, &["border", "window.border"], p.border);
    set(
        colors,
        &[
            "input.border",
            "secondary.active.background",
            "list.active.border",
            "switch.background",
            "scrollbar.thumb.background",
            "scrollbar.thumb.hover.background",
        ],
        p.strong_border,
    );
    colors.insert("scrollbar.background".to_owned(), json!("#00000000"));
    set(colors, &["muted.foreground"], p.muted_text);
    set(
        colors,
        &[
            "foreground",
            "popover.foreground",
            "accent.foreground",
            "secondary.foreground",
            "sidebar.foreground",
            "sidebar.accent.foreground",
        ],
        p.text,
    );
}

fn add_colors(colors: &mut Map<String, Value>, p: &Palette) {
    set(colors, &["base.red"], p.red);
    set(colors, &["base.yellow"], p.yellow);
    set(colors, &["base.green"], p.green);
    set(colors, &["base.cyan"], p.cyan);
    set(colors, &["base.blue"], p.blue);
    set(colors, &["base.magenta"], p.purple);
    set(colors, &["danger.foreground"], readable_on(p.red, p));
    colors.insert(
        "selection.background".to_owned(),
        json!(format!("#{:06x}4d", p.primary)),
    );
}

fn add_primary(colors: &mut Map<String, Value>, p: &Palette, primary: u32) {
    set(colors, &["primary.background"], primary);
    set(colors, &["primary.foreground"], readable_on(primary, p));
    let line = line_color(primary, p);
    set(colors, &["ring", "list.highlight.foreground"], line);
    if line != primary {
        // These follow the primary color unless they're set.
        set(
            colors,
            &["caret", "drag.border", "link", "link.active", "link.hover"],
            line,
        );
    }
}

/// `primary` for text and thin lines.
fn line_color(primary: u32, p: &Palette) -> u32 {
    if primary == YELLOW && contrast(primary, p.surface) < 3. {
        AMBER
    } else {
        primary
    }
}

/// The theme's own lightest or darkest tone for text on `fill`, or black or white if neither
/// stands out enough.
fn readable_on(fill: u32, p: &Palette) -> u32 {
    let best = |a: u32, b: u32| {
        if contrast(a, fill) >= contrast(b, fill) {
            a
        } else {
            b
        }
    };
    let own = best(p.chrome, p.text);
    if contrast(own, fill) >= 4.5 {
        own
    } else {
        best(0x000000, 0xffffff)
    }
}

/// The WCAG contrast ratio, from 1 to 21.
fn contrast(a: u32, b: u32) -> f32 {
    let luminance = |hex: u32| {
        let channel = |shift: u32| {
            let c = ((hex >> shift) & 0xff) as f32 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_component::Theme;
    use std::rc::Rc;

    fn stock(mode: ThemeMode) -> ThemeConfig {
        let mut config = ThemeConfig::default();
        config.mode = mode;
        config
    }

    #[test]
    fn text_is_readable() {
        for p in DARK.iter().chain(LIGHT) {
            for (role, fill) in [
                ("surface", p.surface),
                ("chrome", p.chrome),
                ("raised", p.raised),
                ("selected", p.selected),
            ] {
                let c = contrast(p.text, fill);
                assert!(c >= 4., "{}: text on {role} is {c:.1}", p.id);
            }
            let c = contrast(p.muted_text, p.surface);
            assert!(c >= 3.5, "{}: muted text is {c:.1}", p.id);
            for accent in Accent::ALL {
                let fill = p.accent(accent);
                let c = contrast(readable_on(fill, p), fill);
                assert!(c >= 4.5, "{}: text on {accent:?} is {c:.1}", p.id);
            }
        }
    }

    #[test]
    fn ids_are_unique_and_unknown_ones_fall_back() {
        for themes in [DARK, LIGHT] {
            for (i, p) in themes.iter().enumerate() {
                assert!(themes[..i].iter().all(|other| other.id != p.id), "{}", p.id);
            }
            assert_eq!(find(themes, "gone").id, DEFAULT);
        }
        assert_eq!(find(DARK, "nord").name, "Nord");
    }

    #[test]
    fn colors_reach_the_theme() {
        for (themes, mode) in [(DARK, ThemeMode::Dark), (LIGHT, ThemeMode::Light)] {
            for p in themes {
                for accent in Accent::ALL {
                    let config = config(p, accent, &stock(mode)).unwrap();
                    let mut theme = Theme::default();
                    theme.apply_config(&Rc::new(config));
                    assert_eq!(theme.mode, mode);
                    assert_eq!(theme.background, color(p.surface), "{}", p.id);
                    assert_eq!(theme.blue, color(p.blue), "{}", p.id);
                    assert_eq!(theme.primary, color(p.accent(accent)), "{}", p.id);
                }
            }
        }
    }

    #[test]
    fn brand_yellow_turns_amber_for_lines_on_light() {
        assert_eq!(line_color(YELLOW, &DARK[0]), YELLOW);
        assert_eq!(line_color(YELLOW, &LIGHT[0]), AMBER);
        let config = config(&LIGHT[0], Accent::Theme, &stock(ThemeMode::Light)).unwrap();
        let mut theme = Theme::default();
        theme.apply_config(&Rc::new(config));
        assert_eq!(theme.primary, color(YELLOW));
        assert_eq!(theme.primary_foreground, color(LIGHT[0].text));
        for line in [theme.ring, theme.link, theme.caret] {
            assert_eq!(line, color(AMBER));
        }
    }
}
