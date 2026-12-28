//! What an AI can do with the snippets.
//!
//! It sees and writes a snippet's text with its options in front, as one text. Yadda only takes
//! texts that the user can edit without seeing any `{{…}}`. It can't delete a snippet or a folder, only one of a snippet's
//! languages.

use gpui::App;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use yadda_core::{Field, Snippet, TagKind, lift_options, option_fields, parse, tags_with};

use super::Outcome;
use crate::id::Id;
use crate::state::{self, AppState};
use crate::store::{SnippetRecord, Store, Version, same_language};
use crate::ui::body_edit::is_simple;

pub const INSTRUCTIONS: &str = "Yadda is a snippet manager: the user presses a hotkey, picks a snippet and its text is inserted in the app they're in. Snippets can have fields that a small form asks for first. The user never sees the {{...}} syntax: talk about fields, dates and text that depends on an answer instead.";

/// Only what the editor has settings for.
const TEXT_SYNTAX: &str = r#"The snippet's text, as plain text. It can hold these tags, each on one line:
{{name label="Full name"}} - a text field the user fills in when inserting; optional default="..."
{{notes:multiline label="Notes"}} - a longer text
{{when:date label="Date" format="%d/%m/%Y"}} - a date to pick
{{size:select label="Size" options="Small|Large" default="Small"}} - one choice
{{extras:multi label="Extras" options="A|B|C" separator=", "}} - several choices
{{name}} - the same answer again, once the field is defined earlier in the text
{{@date format="%d/%m/%Y"}}, {{@date add="7 days"}}, {{@time}} - the date or time when inserting
{{@clipboard}} - what the user has copied
{{name case=upper}}, {{name trim=yes max=20}} - an answer changed on the way in: case is upper, lower, title or sentence. {{@clipboard}} and long texts also take oneline=yes (line breaks become spaces) and bullets=yes (each line starts with "- ")
{{@cursor}} - where the text cursor ends up; at most one
{{ps:toggle label="Add a P.S."}} - a checkbox that inserts nothing itself. Put it on its own line at the top, and use it as {{#if ps}}...{{#else}}...{{/if}}
{{#if size = "Large"}}...{{/if}} - text that depends on a choice. Also {{#if not isempty(name)}} for a text that's filled in, and {{#if contains(extras, "A")}} for several choices
Field names are letters, digits and _. Don't put an if inside another, and don't use formulas. Write \{{ for a literal {{."#;

/// A tool as the user sees it.
pub struct Tool {
    /// What the AI calls it, and the settings file.
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// Whether it changes the library. Those start out not allowed.
    pub changes: bool,
}

/// Every tool, in the order of [`list`], which has the same ids and titles.
pub const TOOLS: [Tool; 8] = [
    Tool {
        id: "search_snippets",
        title: "Search snippets",
        description: "Finds snippets by name or text.",
        changes: false,
    },
    Tool {
        id: "get_snippet",
        title: "Read a snippet",
        description: "Gets the text of one snippet, in all its languages.",
        changes: false,
    },
    Tool {
        id: "list_folders",
        title: "List folders",
        description: "Sees the names of your folders.",
        changes: false,
    },
    Tool {
        id: "create_snippet",
        title: "Add a snippet",
        description: "Writes a new snippet, with fields if it needs them.",
        changes: true,
    },
    Tool {
        id: "update_snippet",
        title: "Edit a snippet",
        description: "Changes a snippet's name, text or folder. You can't undo it.",
        changes: true,
    },
    Tool {
        id: "add_language",
        title: "Add a language",
        description: "Writes a snippet's text in one more language.",
        changes: true,
    },
    Tool {
        id: "remove_language",
        title: "Remove a language",
        description: "Removes a snippet's text in one language, never the last one. You can't undo it.",
        changes: true,
    },
    Tool {
        id: "create_folder",
        title: "Add a folder",
        description: "Makes a new, empty folder.",
        changes: true,
    },
];

/// The tools, as the protocol describes them.
pub fn list() -> Value {
    let read = json!({ "readOnlyHint": true, "openWorldHint": false });
    let add = json!({ "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false });
    let change = json!({ "readOnlyHint": false, "destructiveHint": true, "openWorldHint": false });
    json!([
        {
            "name": "search_snippets",
            "title": "Search snippets",
            "description": "Finds snippets by name or text, the best match first. Without a query it lists them all. Use get_snippet for the text.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "A few letters or a word or two; not a sentence." },
                    "limit": { "type": "integer", "minimum": 1, "description": "The most to return. 50 if left out." }
                }
            },
            "annotations": read
        },
        {
            "name": "get_snippet",
            "title": "Read a snippet",
            "description": "Reads a snippet's text, in each of its languages.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            },
            "annotations": read
        },
        {
            "name": "list_folders",
            "title": "List folders",
            "description": "Lists the folders. They can't be inside each other.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": read
        },
        {
            "name": "create_snippet",
            "title": "Add a snippet",
            "description": "Adds a snippet.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Short; the user searches for it." },
                    "text": { "type": "string", "description": TEXT_SYNTAX },
                    "folder_id": { "type": "string", "description": "Leave out for no folder." }
                },
                "required": ["name", "text"]
            },
            "annotations": add
        },
        {
            "name": "update_snippet",
            "title": "Edit a snippet",
            "description": "Changes a snippet. What's left out stays as it is. The text is replaced whole and the user can't undo it, so read it with get_snippet first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "text": { "type": "string", "description": "The new text, in the same syntax as for create_snippet." },
                    "language": { "type": "string", "description": "Which language the text is for. Only for a snippet that has several." },
                    "folder_id": { "type": "string", "description": "The folder to move it to, or an empty string for no folder." }
                },
                "required": ["id"]
            },
            "annotations": change
        },
        {
            "name": "add_language",
            "title": "Add a language",
            "description": "Adds a text in another language to a snippet. The user picks the language when inserting. Read the snippet with get_snippet first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "language": { "type": "string", "description": "The language to add, by its own name, such as Dansk." },
                    "text": { "type": "string", "description": "The whole text in that language, in the same syntax as for create_snippet. It shares nothing with the other languages, so define its fields again, with translated labels." },
                    "current_language": { "type": "string", "description": "The language of the text it already has. Needed when get_snippet shows null for it." }
                },
                "required": ["id", "language", "text"]
            },
            "annotations": add
        },
        {
            "name": "remove_language",
            "title": "Remove a language",
            "description": "Removes a snippet's text in one language. The others stay as they are, and the last one can't be removed. The user can't undo it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "language": { "type": "string" }
                },
                "required": ["id", "language"]
            },
            "annotations": change
        },
        {
            "name": "create_folder",
            "title": "Add a folder",
            "description": "Adds a folder.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"]
            },
            "annotations": add
        }
    ])
}

#[derive(Deserialize)]
struct Search {
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct Get {
    id: Id,
}

#[derive(Deserialize)]
struct Create {
    name: String,
    text: String,
    #[serde(default)]
    folder_id: Option<String>,
}

#[derive(Deserialize)]
struct Update {
    id: Id,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    folder_id: Option<String>,
}

#[derive(Deserialize)]
struct AddLanguage {
    id: Id,
    language: String,
    text: String,
    #[serde(default)]
    current_language: Option<String>,
}

#[derive(Deserialize)]
struct RemoveLanguage {
    id: Id,
    language: String,
}

#[derive(Deserialize)]
struct CreateFolder {
    name: String,
}

/// Runs the tool called `tool`.
pub fn run(tool: &str, args: Value, cx: &mut App) -> Outcome {
    let store = cx.global::<AppState>().store.clone();
    let Some(known) = TOOLS.iter().find(|t| t.id == tool) else {
        return Err(format!("There's no tool called '{tool}'."));
    };
    if !store.read(cx).settings().ai_allows(tool) {
        return Err(format!(
            "The user doesn't allow this. They can turn on \"{}\" in Yadda, under Settings > AI.",
            known.title
        ));
    }
    match tool {
        "search_snippets" => return Ok(search(read(args)?, store.read(cx))),
        "get_snippet" => return get(read(args)?, store.read(cx)),
        "list_folders" => return Ok(folders(store.read(cx))),
        _ => {}
    }
    let id = match tool {
        "create_snippet" => {
            let args: Create = read(args)?;
            let name = name(&args.name)?;
            let (body, options) = split(&args.text)?;
            let folder = folder(args.folder_id.as_deref(), store.read(cx))?;
            store.update(cx, |store, cx| {
                let id = store.add(name, body.clone(), folder, cx);
                let version = Version {
                    language: None,
                    body,
                    options,
                };
                store.set_content(id, vec![version], cx);
                id
            })
        }
        "update_snippet" => {
            let args: Update = read(args)?;
            let id = args.id;
            // All checked before anything changes.
            let record = record(id, store.read(cx))?;
            let new_name = args.name.as_deref().map(name).transpose()?;
            let versions = match &args.text {
                Some(text) => Some(with_text(record, text, args.language.as_deref())?),
                None => None,
            };
            let new_folder = match &args.folder_id {
                Some(id) => Some(folder(Some(id), store.read(cx))?),
                None => None,
            };
            check_not_edited(id, cx)?;
            store.update(cx, |store, cx| {
                if let Some(name) = new_name {
                    store.set_name(id, name, cx);
                }
                if let Some(versions) = versions {
                    store.set_content(id, versions, cx);
                }
                if let Some(folder) = new_folder {
                    store.set_folder(id, folder, cx);
                }
            });
            state::reload_snippet(id, cx);
            id
        }
        "add_language" => {
            let args: AddLanguage = read(args)?;
            let versions = with_language(record(args.id, store.read(cx))?, &args)?;
            check_not_edited(args.id, cx)?;
            store.update(cx, |store, cx| store.set_content(args.id, versions, cx));
            state::reload_snippet(args.id, cx);
            args.id
        }
        "remove_language" => {
            let args: RemoveLanguage = read(args)?;
            let versions = without_language(record(args.id, store.read(cx))?, &args.language)?;
            check_not_edited(args.id, cx)?;
            store.update(cx, |store, cx| store.set_content(args.id, versions, cx));
            state::reload_snippet(args.id, cx);
            args.id
        }
        _ => {
            let args: CreateFolder = read(args)?;
            let name = name(&args.name)?;
            store.update(cx, |store, cx| store.add_folder(name, cx))
        }
    };
    log::info!("an AI app used {tool}");
    Ok(json!({ "id": id }).to_string())
}

/// Changing a snippet would lose what the user hasn't saved.
fn check_not_edited(id: Id, cx: &mut App) -> Result<(), String> {
    if state::is_being_edited(id, cx) {
        return Err("The user has this snippet open in Yadda with changes they haven't saved. Ask them to save or discard those first.".to_owned());
    }
    Ok(())
}

fn read<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    // Clients may leave them out when there are none.
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args).map_err(|e| format!("Wrong arguments: {e}."))
}

fn search(args: Search, store: &Store) -> String {
    let snippets: Vec<Snippet> = store
        .snippets()
        .iter()
        .map(|s| Snippet {
            name: s.name.clone(),
            bodies: s.versions().into_iter().map(|v| v.body).collect(),
        })
        .collect();
    let found = yadda_core::search(args.query.as_deref().unwrap_or_default(), &snippets);
    let listed: Vec<Value> = found
        .iter()
        .take(args.limit.unwrap_or(50))
        .map(|m| {
            let s = &store.snippets()[m.index];
            json!({ "id": s.id, "name": s.name, "folder": folder_name(s, store) })
        })
        .collect();
    json!({ "found": found.len(), "snippets": listed }).to_string()
}

fn get(args: Get, store: &Store) -> Outcome {
    let record = record(args.id, store)?;
    let texts: Vec<Value> = record
        .versions()
        .iter()
        .map(|v| json!({ "language": v.language, "text": joined(v) }))
        .collect();
    Ok(json!({
        "id": record.id,
        "name": record.name,
        "folder": folder_name(record, store),
        "texts": texts,
    })
    .to_string())
}

fn folders(store: &Store) -> String {
    let folders: Vec<Value> = store
        .folders()
        .iter()
        .map(|f| json!({ "id": f.id, "name": f.name }))
        .collect();
    json!({ "folders": folders }).to_string()
}

fn record(id: Id, store: &Store) -> Result<&SnippetRecord, String> {
    store
        .get(id)
        .ok_or_else(|| "There's no snippet with that id.".to_owned())
}

fn folder_name<'a>(record: &SnippetRecord, store: &'a Store) -> Option<&'a str> {
    let folder = store.folder(record.folder?)?;
    Some(&folder.name)
}

/// The folder with the id in `text`; none if that's empty.
fn folder(text: Option<&str>, store: &Store) -> Result<Option<Id>, String> {
    let Some(text) = text.filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    serde_json::from_value(text.into())
        .ok()
        .filter(|id| store.folder(*id).is_some())
        .map(Some)
        .ok_or_else(|| "There's no folder with that id. Use list_folders to find it.".to_owned())
}

/// On one line, as the user would type it.
fn name(text: &str) -> Result<String, String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("The name can't be empty.".to_owned());
    }
    Ok(name)
}

/// A snippet's text with its options in front.
fn joined(version: &Version) -> String {
    let options: String = version.options.iter().map(|o| o.to_tag() + "\n").collect();
    options + &version.body
}

/// The opposite of [`joined`], for a text the editor can show.
fn split(text: &str) -> Result<(String, Vec<Field>), String> {
    let text = text.replace("\r\n", "\n");
    parse(&text).map_err(|e| {
        let (line, column) = e.line_col(&text);
        format!(
            "The text isn't valid at line {line}, column {column}: {}.",
            e.kind
        )
    })?;
    let (options, body) = lift_options(&text).unwrap_or_else(|| (Vec::new(), text));
    let options = option_fields(&options);
    let tags = tags_with(&options, &body);
    if tags.iter().any(|t| matches!(t.kind, TagKind::Formula(_))) {
        return Err(
            "The user can't edit formulas in Yadda. Write the text without them.".to_owned(),
        );
    }
    if !is_simple(&options, &body) {
        return Err("The user can't edit an if like that in Yadda. Make each depend on one field, and don't put one inside another.".to_owned());
    }
    Ok((body, options))
}

/// The snippet in every language, with `text` for the one in `language`.
fn with_text(
    record: &SnippetRecord,
    text: &str,
    language: Option<&str>,
) -> Result<Vec<Version>, String> {
    let mut versions = record.versions();
    let index = match language {
        Some(language) => versions.iter().position(|v| v.is_in(language)),
        None => (versions.len() == 1).then_some(0),
    };
    let Some(version) = index.and_then(|i| versions.get_mut(i)) else {
        return Err(unknown_language(&versions));
    };
    (version.body, version.options) = split(text)?;
    Ok(versions)
}

/// The snippet with one more language.
fn with_language(record: &SnippetRecord, args: &AddLanguage) -> Result<Vec<Version>, String> {
    let language = name(&args.language)?;
    let current = args.current_language.as_deref().map(name).transpose()?;
    let mut versions = record.versions();
    // Only the first can be without a language.
    if let Some(first) = versions.first_mut() {
        match (&first.language, current) {
            (None, None) => {
                return Err(
                    "Set `current_language` to the language of the text it already has.".to_owned(),
                );
            }
            (None, Some(current)) => {
                if record
                    .translations
                    .iter()
                    .any(|t| same_language(&t.language, &current))
                {
                    return Err(format!("There's already a {current} text."));
                }
                first.language = Some(current);
            }
            (Some(_), _) => {}
        }
    }
    if versions.iter().any(|v| v.is_in(&language)) {
        return Err(format!(
            "There's already a {language} text. Use update_snippet to change it."
        ));
    }
    let (body, options) = split(&args.text)?;
    versions.push(Version {
        language: Some(language),
        body,
        options,
    });
    Ok(versions)
}

/// The snippet without the text in `language`.
fn without_language(record: &SnippetRecord, language: &str) -> Result<Vec<Version>, String> {
    let mut versions = record.versions();
    if versions.len() < 2 {
        return Err("This is the snippet's only text, so it can't be removed.".to_owned());
    }
    let Some(index) = versions.iter().position(|v| v.is_in(language)) else {
        return Err(unknown_language(&versions));
    };
    versions.remove(index);
    Ok(versions)
}

/// What to say when `language` isn't one of `versions`.
fn unknown_language(versions: &[Version]) -> String {
    let languages: Vec<&str> = versions
        .iter()
        .filter_map(|v| v.language.as_deref())
        .collect();
    if languages.is_empty() {
        "This snippet has no languages. Leave `language` out, or use add_language to add one."
            .to_owned()
    } else {
        format!("Set `language` to one of: {}.", languages.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library with only the examples.
    fn examples(test: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("yadda-ai-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::load(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        store
    }

    #[test]
    fn every_example_can_be_read_and_written_back() {
        for record in examples("round-trip").snippets() {
            for version in record.versions() {
                let (body, options) = split(&joined(&version)).unwrap();
                assert_eq!((body, options), (version.body, version.options));
            }
        }
    }

    #[test]
    fn the_settings_show_every_tool() {
        let listed = list();
        let listed = listed.as_array().unwrap();
        assert_eq!(listed.len(), TOOLS.len());
        for (tool, shown) in listed.iter().zip(&TOOLS) {
            assert_eq!(tool["name"], shown.id);
            assert_eq!(tool["title"], shown.title);
            assert_eq!(tool["annotations"]["readOnlyHint"], !shown.changes);
        }
    }

    #[test]
    fn finds_and_reads() {
        let store = examples("finds");
        let found = search(
            read(json!({ "query": "shrug", "limit": 1 })).unwrap(),
            &store,
        );
        let found: Value = serde_json::from_str(&found).unwrap();
        assert_eq!(found["snippets"][0]["name"], "Shrug");
        assert_eq!(found["snippets"][0]["folder"], "Examples");
        let id = found["snippets"][0]["id"].clone();
        let shrug = get(read(json!({ "id": id })).unwrap(), &store).unwrap();
        assert!(shrug.contains("(ツ)"));
        let all: Value = serde_json::from_str(&search(read(Value::Null).unwrap(), &store)).unwrap();
        assert_eq!(all["found"], store.snippets().len());
        assert!(read::<Get>(json!({ "id": "7" })).is_err());
    }

    #[test]
    fn refuses_what_the_editor_cant_show() {
        for bad in [
            "Hi {{name",
            "{{= upper(name)}} {{name}}",
            "{{a:toggle}}\n{{b:toggle}}\n{{#if a}}{{#if b}}x{{/if}}{{/if}}",
            "{{a:toggle}}\n{{b:toggle}}\n{{#if a and b}}x{{/if}}",
        ] {
            assert!(split(bad).is_err(), "{bad}");
        }
        assert!(split("{{a:toggle}}\r\n{{#if a}}x{{#else}}y{{/if}}").is_ok());
    }

    #[test]
    fn the_language_must_be_clear() {
        let store = examples("language");
        let named = |start: &str| {
            let mut all = store.snippets().iter();
            all.find(|s| s.name.starts_with(start)).unwrap()
        };
        let several = named("Languages: Out");
        assert!(with_text(several, "x", None).is_err());
        let changed = with_text(several, "x", Some("dansk")).unwrap();
        assert_eq!(changed[1].body, "x");
        assert_eq!(changed[0].body, several.body);
        let one = named("Shrug");
        assert_eq!(with_text(one, "x", None).unwrap()[0].body, "x");
        assert!(with_text(one, "x", Some("English")).is_err());
    }

    #[test]
    fn adds_and_removes_languages() {
        let store = examples("languages");
        let mut all = store.snippets().iter();
        let mut record = all.find(|s| s.name == "Shrug").unwrap().clone();
        let add = |record: &SnippetRecord, language: &str, current: Option<&str>| {
            let args = AddLanguage {
                id: record.id,
                language: language.to_owned(),
                text: "{{a:toggle}}\nHej{{#if a}}!{{/if}}".to_owned(),
                current_language: current.map(str::to_owned),
            };
            with_language(record, &args)
        };
        assert!(without_language(&record, "English").is_err());
        assert!(add(&record, "Dansk", None).is_err());
        assert!(add(&record, " ", Some("English")).is_err());
        assert!(add(&record, "dansk", Some("Dansk")).is_err());

        let added = add(&record, "Dansk", Some("English")).unwrap();
        assert_eq!(added.len(), 2);
        assert_eq!(added[0].body, record.body);
        assert!(added[0].is_in("English") && added[1].is_in("Dansk"));
        assert_eq!(added[1].body, "Hej{{#if a}}!{{/if}}");
        assert_eq!(added[1].options.len(), 1);

        record.language = added[0].language.clone();
        record.translations = vec![crate::store::Translation {
            language: "Dansk".to_owned(),
            body: "Hej".to_owned(),
            options: Vec::new(),
        }];
        assert!(add(&record, "dansk", None).is_err());
        assert_eq!(add(&record, "Deutsch", None).unwrap().len(), 3);
        assert!(without_language(&record, "Deutsch").is_err());
        let left = without_language(&record, "english").unwrap();
        assert_eq!(left.len(), 1);
        assert!(left[0].is_in("Dansk"));
    }

    #[test]
    fn folders_are_found_by_id() {
        let store = examples("folders");
        let id = store.folders()[0].id;
        assert_eq!(folder(Some(&id.to_string()), &store), Ok(Some(id)));
        assert_eq!(folder(Some(""), &store), Ok(None));
        assert_eq!(folder(None, &store), Ok(None));
        assert!(folder(Some("Examples"), &store).is_err());
    }
}
