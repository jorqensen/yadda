//! Checks that files from every released version still load in full, and that their snippets still
//! insert the same text.
//!
//! The files are in `fixtures`, one folder per version that changed a format. **Never change
//! those of a released version, or what's expected here, to make a test pass**: a failure means that
//! users would lose something when they update. Convert the old format when loading instead.

use std::path::PathBuf;
use std::{env, fs};

use gpui_component::ThemeMode;
use yadda_core::{Context, Date, DateTime, Value, Values, parse, with_options};

use crate::backup::{Backup, Place};
use crate::mcp;
use crate::settings::{
    Accent, Animations, FormPosition, HotkeyMode, InsertMethod, LibraryView, SearchPosition,
    Settings, TabEdge, TabLook, TextSize, ThemePref,
};
use crate::store::{SnippetRecord, Store, share};
use crate::themes::Themes;
use crate::ui::palette::{self, DARK, LIGHT, Palette};

const SNIPPETS_0_1_0: &str = include_str!("../fixtures/0.1.0/snippets.json");
const SETTINGS_0_1_0: &str = include_str!("../fixtures/0.1.0/settings.json");
const EXPORT_0_1_0: &str = include_str!("../fixtures/0.1.0/export.yadda");
const THEME_0_2_0: &str = include_str!("../fixtures/0.2.0/theme.json");

/// Starts Yadda's store with these files in the data folder.
fn load(version: &str, snippets: &str, settings: &str) -> Store {
    let dir: PathBuf =
        env::temp_dir().join(format!("yadda-compat-{version}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("snippets.json"), snippets).unwrap();
    fs::write(dir.join("settings.json"), settings).unwrap();
    let store = Store::load(&dir).unwrap();
    // Nothing was set aside or skipped.
    assert!(!dir.join("backups").exists());
    fs::remove_dir_all(&dir).unwrap();
    store
}

fn snippet<'a>(snippets: &'a [SnippetRecord], name: &str) -> &'a SnippetRecord {
    snippets.iter().find(|s| s.name == name).unwrap()
}

/// What each language of a snippet inserts, with the cursor as `‸`.
fn inserted(snippet: &SnippetRecord, values: &[(&str, Value)]) -> Vec<String> {
    let now = DateTime::new(Date::new(2026, 12, 31).unwrap(), 15, 4, 5).unwrap();
    let context = Context {
        now,
        clipboard: Some(" copied ".into()),
    };
    let values: Values = values
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    let insert = |v: crate::store::Version| {
        let template = parse(&with_options(&v.options, &v.body)).unwrap();
        let mut rendered = template.render(&values, &context);
        assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
        if let Some(at) = rendered.cursor {
            rendered.text.insert(at, '‸');
        }
        rendered.text
    };
    snippet.versions().into_iter().map(insert).collect()
}

fn text(s: &str) -> Value {
    Value::Text(s.into())
}

#[test]
fn library_from_0_1_0() {
    let store = load("library-0.1.0", SNIPPETS_0_1_0, SETTINGS_0_1_0);
    let folders: Vec<_> = store
        .folders()
        .iter()
        .map(|f| (&*f.name, f.edited))
        .collect();
    assert_eq!(
        folders,
        [("Work", Some(1_798_500_000_002)), ("Privat æøå", None)]
    );
    let snippets: Vec<_> = store
        .snippets()
        .iter()
        .map(|s| {
            let folder = s.folder.map(|id| &*store.folder(id).unwrap().name);
            (&*s.name, folder, s.edited)
        })
        .collect();
    assert_eq!(
        snippets,
        [
            ("Plain", None, Some(1_798_500_000_000)),
            ("Fields", Some("Work"), Some(1_798_500_000_001)),
            ("Changed on the way in", Some("Work"), None),
            ("Built in", Some("Work"), None),
            ("Conditions", Some("Privat æøå"), None),
            ("Languages", Some("Privat æøå"), None),
        ]
    );
    let first = &store.snippets()[0];
    let id = serde_json::to_value(first.id).unwrap();
    assert_eq!(id, "00000000-0000-4000-8000-000000000010");
}

#[test]
fn texts_from_0_1_0() {
    let store = load("texts-0.1.0", SNIPPETS_0_1_0, SETTINGS_0_1_0);
    let all = store.snippets();
    let day = Value::Date(Date::new(2027, 1, 5).unwrap());

    assert_eq!(
        inserted(snippet(all, "Plain"), &[]),
        ["Line 1\n\nÆøå 😀 {{not a field}} C:\\temp\\"]
    );
    let answers = [
        ("first_name", text("Anna")),
        ("city", text("Odense")),
        ("notes", text("x\ny")),
        ("when", day.clone()),
        ("size", Value::Choice(0)),
        ("extras", Value::Choices(vec![0, 1])),
    ];
    assert_eq!(
        inserted(snippet(all, "Fields"), &answers),
        ["Anna Odense\nx\ny\nTuesday  5 January 2027\nSmall\nA + B\nAnna"]
    );
    // Without answers, as the form starts.
    assert_eq!(
        inserted(snippet(all, "Fields"), &[]),
        [" Aarhus\na\nb\nThursday 31 December 2026\nLarge\nA + C"]
    );
    let answers = [
        ("name", text(" anna berg ")),
        ("notes", text("one\ntwo")),
        ("day", day),
    ];
    assert_eq!(
        inserted(snippet(all, "Changed on the way in"), &answers),
        [" ANNA BERG  an  Anna Berg \n- one\n- two\nOne two\n05/01/2027 2027-01-12\nCOPIED"]
    );
    assert_eq!(
        inserted(snippet(all, "Built in"), &[]),
        ["2026-12-31 31/12/26 2027-01-04 15:04 03:04 PM  copied ‸!"]
    );
    let answers = |vip, size, extras: &[usize]| {
        [
            ("name", text("Bo")),
            ("vip", Value::Toggle(vip)),
            ("size", Value::Choice(size)),
            ("extras", Value::Choices(extras.to_vec())),
        ]
    };
    let conditions = snippet(all, "Conditions");
    assert_eq!(
        inserted(conditions, &answers(true, 2, &[1])),
        ["Hi Bo, thanks for being a VIP!\n\nBig\n\nWith B\n\nNamed"]
    );
    assert_eq!(
        inserted(conditions, &answers(false, 1, &[0])),
        ["Hi Bo!\n\nMiddle\n\nNamed"]
    );
    assert_eq!(
        inserted(conditions, &answers(false, 0, &[])),
        ["Hi Bo!\n\nLittle\n\nNamed"]
    );
    let answers = [
        ("name", text("Bo")),
        ("navn", text("Bo")),
        ("ps", Value::Toggle(true)),
    ];
    assert_eq!(
        inserted(snippet(all, "Languages"), &answers),
        ["Hello Bo", "Hej Bo PS", "Hallo"]
    );
}

#[test]
fn settings_from_0_1_0() {
    let store = load("settings-0.1.0", SNIPPETS_0_1_0, SETTINGS_0_1_0);
    // Every setting that 0.1.0 has, none with its default.
    let expected = Settings {
        hotkey: "Ctrl+Alt+F9".into(),
        hotkey_mode: HotkeyMode::Except,
        hotkey_only_in: vec!["chrome.exe".into()],
        hotkey_except_in: vec!["code.exe".into(), "outlook.exe".into()],
        edge_tab: true,
        edge_tab_look: TabLook::Button,
        edge_tab_edge: TabEdge::Left,
        edge_tab_along: 250,
        edge_tab_screen: Some("screen-2".into()),
        theme: ThemePref::Dark,
        light_theme: "rose-pine-dawn".into(),
        dark_theme: "nord".into(),
        accent: Accent::Green,
        font: Some("Arial".into()),
        text_size: TextSize::Large,
        animations: Animations::Off,
        library_view: LibraryView::List,
        search_position: SearchPosition::Caret,
        search_results: 8,
        form_position: FormPosition::Caret,
        form_always_on_top: true,
        insert_method: InsertMethod::Auto,
        start_with_windows: true,
        check_for_updates: false,
        notified_update: Some("0.2.0".into()),
        preferred_language: Some("Dansk".into()),
        backup_places: vec![Place::Folder {
            path: r"D:\Backups\yadda-backups".into(),
        }],
        ai: true,
        ai_tools: vec!["search_snippets".into(), "create_snippet".into()],
    };
    assert_eq!(*store.settings(), expected);
    assert_eq!(store.settings().hotkey().to_string(), "Ctrl+Alt+F9");
}

#[test]
fn export_from_0_1_0() {
    let mut store = load(
        "export-0.1.0",
        r#"{"version":1,"folders":[],"snippets":[]}"#,
        "{}",
    );
    let file = share::parse(EXPORT_0_1_0.as_bytes()).unwrap();
    let imported = store.add_copies(file);
    assert_eq!(
        (imported.folders, imported.snippets, imported.skipped),
        (1, 2, 0)
    );
    assert_eq!(store.folders()[0].name, "Privat æøå");
    let original = load("original-0.1.0", SNIPPETS_0_1_0, SETTINGS_0_1_0);
    for ours in store.snippets() {
        assert_eq!(ours.folder, Some(store.folders()[0].id));
        assert_eq!(
            ours.versions(),
            snippet(original.snippets(), &ours.name).versions()
        );
    }
}

/// Every color of the light part is in the file. The dark part only has the three it needs.
#[test]
fn theme_from_0_2_0() {
    let dir = env::temp_dir().join(format!("yadda-compat-theme-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("themes")).unwrap();
    fs::write(dir.join("themes").join("Fjord.json"), THEME_0_2_0).unwrap();
    let themes = Themes::load(&dir);
    fs::remove_dir_all(&dir).unwrap();

    let light = Palette {
        id: "custom:fjord".into(),
        name: "Fjord æøå".into(),
        chrome: 0xe4ecef,
        surface: 0xf4f7f8,
        raised: 0xfbfdfd,
        subtle: 0xe9eff1,
        selected: 0xd3e0e5,
        border: 0xcddadf,
        strong_border: 0xa9bcc4,
        muted_text: 0x576a74,
        text: 0x1d2b33,
        primary: 0x2f6f8f,
        red: 0xb83a3a,
        yellow: 0x93690a,
        green: 0x3c7a45,
        cyan: 0x1f7d85,
        blue: 0x2f6fae,
        purple: 0x7552a8,
    };
    let dark = Palette {
        id: "custom:fjord".into(),
        name: "Fjord æøå".into(),
        chrome: 0x101a22,
        surface: 0x14202a,
        raised: 0x1a2630,
        subtle: 0x202c36,
        selected: 0x2e3a43,
        border: 0x2c3842,
        strong_border: 0x47525b,
        muted_text: 0xa2adb3,
        text: 0xdfe9ee,
        primary: 0x6fb7d6,
        red: 0xf87171,
        yellow: 0xfacc15,
        green: 0x4ade80,
        cyan: 0x22d3ee,
        blue: 0x60a5fa,
        purple: 0xc084fc,
    };
    assert!(themes.errors.is_empty(), "{:?}", themes.errors);
    assert_eq!(*themes.find(ThemeMode::Light, "custom:fjord"), light);
    assert_eq!(*themes.find(ThemeMode::Dark, "custom:fjord"), dark);
}

/// What users' files and other apps refer to by name.
#[test]
fn names_from_0_1_0() {
    for id in [
        "default",
        "catppuccin-mocha",
        "dracula",
        "everforest-dark",
        "gruvbox-dark",
        "nord",
        "one-dark",
        "rose-pine",
        "solarized-dark",
        "tokyo-night",
    ] {
        assert_eq!(palette::find(DARK, id).id, id);
    }
    for id in [
        "default",
        "catppuccin-latte",
        "everforest-light",
        "gruvbox-light",
        "one-light",
        "rose-pine-dawn",
        "solarized-light",
        "tokyo-night-day",
    ] {
        assert_eq!(palette::find(LIGHT, id).id, id);
    }
    for (id, changes) in [
        ("search_snippets", false),
        ("get_snippet", false),
        ("list_folders", false),
        ("create_snippet", true),
        ("update_snippet", true),
        ("add_language", true),
        ("remove_language", true),
        ("create_folder", true),
    ] {
        assert!(
            mcp::TOOLS
                .iter()
                .any(|t| t.id == id && t.changes == changes),
            "{id}"
        );
    }
    let names = yadda_win::Names::RELEASE;
    assert_eq!(names.app, "Yadda");
    assert_eq!(names.instance, "yadda-single-instance");
    assert_eq!(names.ai_pipe, "yadda-ai");
    assert!(Backup::parse("yadda-MY-PC-2026-12-31_23-59-59.yadda").is_some());
}
