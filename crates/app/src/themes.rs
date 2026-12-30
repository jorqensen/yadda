//! The user's own color themes: a JSON file each, in `themes` in the data folder.
//!
//! People share these files, so every one that loads now has to keep loading. A theme has a
//! light part, a dark part or both. Each needs three colors; the rest is mixed from those. Unknown fields are ignored, so files
//! made for a newer Yadda load too.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use gpui_component::ThemeMode;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

use crate::ui::palette::{self, Palette};

const FOLDER: &str = "themes";
/// Put in the folder when it's created. Has every color, to show what there is.
const EXAMPLE: &str = include_str!("example_theme.json");
/// Before the file's name in a theme's id, so it's never the same as one of ours.
const ID_PREFIX: &str = "custom:";

/// The themes from the user's files, by name.
#[derive(Debug, Default, PartialEq)]
pub struct Themes {
    dark: Vec<Palette>,
    light: Vec<Palette>,
    /// The files that couldn't be loaded, each with why.
    pub errors: Vec<String>,
}

impl Themes {
    /// Reads all files. One that's broken is left out, and never keeps the others from loading.
    pub fn load(data_dir: &Path) -> Self {
        let mut themes = Self::default();
        let entries = match fs::read_dir(data_dir.join(FOLDER)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return themes,
            Err(e) => {
                themes.errors.push(format!("Can't open the folder: {e}"));
                return themes;
            }
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            let is_json = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"));
            let (true, Some(stem)) = (is_json && path.is_file(), path.file_stem()) else {
                continue;
            };
            let stem = stem.to_string_lossy();
            let theme = fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| parse(&stem, &text).map_err(|e| e.to_string()));
            match theme {
                Ok((light, dark)) => {
                    themes.light.extend(light);
                    themes.dark.extend(dark);
                }
                Err(e) => themes.errors.push(format!("{stem}.json: {e}")),
            }
        }
        for list in [&mut themes.dark, &mut themes.light] {
            list.sort_by_cached_key(|p| (p.name.to_lowercase(), p.id.clone()));
        }
        themes.errors.sort();
        themes
    }

    /// The user's themes for `mode`, without ours.
    pub fn custom(&self, mode: ThemeMode) -> &[Palette] {
        if mode.is_dark() {
            &self.dark
        } else {
            &self.light
        }
    }

    /// The theme `id` for `mode`, ours or the user's, or the default if there's no such theme.
    pub fn find(&self, mode: ThemeMode, id: &str) -> &Palette {
        self.custom(mode)
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| palette::find(palette::built_in(mode), id))
    }
}

/// The folder with the themes. Created with an example in it if it isn't there.
pub fn create_folder(data_dir: &Path) -> io::Result<PathBuf> {
    let dir = data_dir.join(FOLDER);
    if !dir.is_dir() {
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("example.json"), EXAMPLE)?;
    }
    Ok(dir)
}

#[derive(Deserialize)]
struct ThemeFile {
    /// The file's name if it's left out.
    #[serde(default)]
    name: String,
    light: Option<Colors>,
    dark: Option<Colors>,
}

#[derive(Deserialize)]
struct Colors {
    background: Color,
    text: Color,
    primary: Color,
    window: Option<Color>,
    popup: Option<Color>,
    hover: Option<Color>,
    selected: Option<Color>,
    border: Option<Color>,
    input_border: Option<Color>,
    muted_text: Option<Color>,
    red: Option<Color>,
    yellow: Option<Color>,
    green: Option<Color>,
    cyan: Option<Color>,
    blue: Option<Color>,
    purple: Option<Color>,
}

/// Written as `#1a2b3c`.
#[derive(Clone, Copy)]
struct Color(u32);

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.strip_prefix('#')
            .filter(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(Self)
            .ok_or_else(|| D::Error::custom(format!("\"{text}\" isn't a color like \"#1a2b3c\"")))
    }
}

/// The light and the dark theme in a file.
fn parse(stem: &str, text: &str) -> serde_json::Result<(Option<Palette>, Option<Palette>)> {
    // Some editors put a byte order mark first.
    let file: ThemeFile = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    if file.light.is_none() && file.dark.is_none() {
        return Err(serde_json::Error::custom(
            "it needs a \"light\" or a \"dark\" part",
        ));
    }
    let name = match file.name.trim() {
        "" => stem,
        name => name,
    };
    // Windows ignores case in file names.
    let id = format!("{ID_PREFIX}{}", stem.to_lowercase());
    let palette = |mode, colors| to_palette(&id, name, mode, colors);
    Ok((
        file.light.map(|colors| palette(ThemeMode::Light, colors)),
        file.dark.map(|colors| palette(ThemeMode::Dark, colors)),
    ))
}

fn to_palette(id: &str, name: &str, mode: ThemeMode, file: Colors) -> Palette {
    let (background, text) = (file.background.0, file.text.0);
    let or = |color: Option<Color>, other: u32| color.map_or(other, |c| c.0);
    // A step from the background towards the text.
    let step = |percent: u32| mix(background, text, percent);
    let (window, popup) = match mode {
        ThemeMode::Dark => (mix(background, 0x000000, 20), step(3)),
        ThemeMode::Light => (step(5), mix(background, 0xffffff, 40)),
    };
    let default = palette::find(palette::built_in(mode), palette::DEFAULT);
    Palette {
        id: id.to_owned().into(),
        name: name.to_owned().into(),
        chrome: or(file.window, window),
        surface: background,
        raised: or(file.popup, popup),
        subtle: or(file.hover, step(6)),
        selected: or(file.selected, step(13)),
        border: or(file.border, step(12)),
        strong_border: or(file.input_border, step(25)),
        muted_text: or(file.muted_text, step(70)),
        text,
        primary: file.primary.0,
        red: or(file.red, default.red),
        yellow: or(file.yellow, default.yellow),
        green: or(file.green, default.green),
        cyan: or(file.cyan, default.cyan),
        blue: or(file.blue, default.blue),
        purple: or(file.purple, default.purple),
    }
}

/// `a` with `percent` of `b` in it.
fn mix(a: u32, b: u32, percent: u32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |mixed, shift| {
        let (a, b) = ((a >> shift) & 0xff, (b >> shift) & 0xff);
        let channel = (a * (100 - percent) + b * percent + 50) / 100;
        mixed | (channel << shift)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALLEST: &str =
        r##"{ "light": { "background": "#FFFFFF", "text": "#000000", "primary": "#7aa2f7" } }"##;

    #[test]
    fn three_colors_are_enough() {
        let (light, dark) = parse("Mine", SMALLEST).unwrap();
        assert_eq!(dark, None);
        let p = light.unwrap();
        assert_eq!((&*p.id, &*p.name), ("custom:mine", "Mine"));
        assert_eq!((p.surface, p.text, p.primary), (0xffffff, 0, 0x7aa2f7));
        assert_eq!(p.muted_text, 0x4d4d4d);
        assert_eq!(p.red, palette::LIGHT[0].red);
    }

    /// Every field by its name in the file: renaming one would break people's themes.
    #[test]
    fn example_sets_every_color() {
        let (light, dark) = parse("example", EXAMPLE).unwrap();
        let expected_light = Palette {
            id: "custom:example".into(),
            name: "My theme".into(),
            chrome: 0xe9ebf2,
            surface: 0xf5f6fa,
            raised: 0xfafbfd,
            subtle: 0xe8eaf1,
            selected: 0xd9ddea,
            border: 0xd8dbe6,
            strong_border: 0xbcc1d1,
            muted_text: 0x5f6579,
            text: 0x1c2030,
            primary: 0x3d63c9,
            red: 0xc9314f,
            yellow: 0xa86f10,
            green: 0x4c7f2a,
            cyan: 0x1b7f9c,
            blue: 0x3d63c9,
            purple: 0x7c4fc4,
        };
        let expected_dark = Palette {
            id: "custom:example".into(),
            name: "My theme".into(),
            chrome: 0x0d0f15,
            surface: 0x12141c,
            raised: 0x181b25,
            subtle: 0x1e212d,
            selected: 0x2b3040,
            border: 0x262a38,
            strong_border: 0x3d4358,
            muted_text: 0x9aa0b5,
            text: 0xe6e8f0,
            primary: 0x7aa2f7,
            red: 0xf7768e,
            yellow: 0xe0af68,
            green: 0x9ece6a,
            cyan: 0x7dcfff,
            blue: 0x7aa2f7,
            purple: 0xbb9af7,
        };
        assert_eq!(light, Some(expected_light));
        assert_eq!(dark, Some(expected_dark));
    }

    #[test]
    fn unknown_fields_and_byte_order_marks_are_fine() {
        let text = SMALLEST.replacen('{', "\u{feff}{ \"later\": [1], ", 1);
        assert!(parse("a", &text).is_ok());
    }

    #[test]
    fn mistakes_are_explained() {
        for (from, to, expected) in [
            ("#FFFFFF", "white", "\"white\" isn't a color"),
            ("#FFFFFF", "#+12345", "isn't a color"),
            ("text", "txt", "missing field `text`"),
            ("light", "lihgt", "needs a \"light\" or a \"dark\" part"),
        ] {
            let error = parse("a", &SMALLEST.replace(from, to)).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    #[test]
    fn broken_files_dont_stop_the_others() {
        let data = std::env::temp_dir().join(format!("yadda-themes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        assert_eq!(Themes::load(&data), Themes::default());

        let dir = create_folder(&data).unwrap();
        fs::write(dir.join("Nord.json"), SMALLEST).unwrap();
        fs::write(dir.join("broken.json"), "{").unwrap();
        fs::write(dir.join("notes.txt"), "not a theme").unwrap();
        let themes = Themes::load(&data);
        // An example the user deleted doesn't come back.
        fs::remove_file(dir.join("example.json")).unwrap();
        create_folder(&data).unwrap();
        let without_example = Themes::load(&data);
        fs::remove_dir_all(&data).unwrap();

        assert_eq!(themes.custom(ThemeMode::Dark).len(), 1);
        assert_eq!(themes.custom(ThemeMode::Light).len(), 2);
        assert_eq!(themes.errors.len(), 1);
        assert!(themes.errors[0].starts_with("broken.json: "));
        assert!(without_example.custom(ThemeMode::Dark).is_empty());

        // Ours and the user's are apart, even with the same name.
        let find = |mode, id| &*themes.find(mode, id).name;
        assert_eq!(find(ThemeMode::Dark, "nord"), "Nord");
        assert_eq!(find(ThemeMode::Dark, "custom:example"), "My theme");
        assert_eq!(find(ThemeMode::Light, "custom:example"), "My theme");
        assert_eq!(themes.find(ThemeMode::Light, "custom:nord").text, 0);
        assert_eq!(find(ThemeMode::Dark, "custom:gone"), "Default");
    }
}
