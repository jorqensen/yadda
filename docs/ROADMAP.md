# Roadmap: the first milestones

This roadmap only covers getting from an empty workspace to a working trial version and a UI decision.
Add later milestones after the UI choice is made.

Each milestone is one prompt (or a few) in Claude Code. Tick it off, commit, then move on.

Snippets are inserted through the spotlight. Typed triggers (`;hi`) are an optional, opt-in extra and come
after the UI decision (see "Later" below).

---

## M1: Placeholder parser (`core`) ✅

**Prompt idea:**
> Read CLAUDE.md. Implement M1 from docs/ROADMAP.md in `snippets-core`: a placeholder parser and renderer with unit tests. Propose the grammar first and wait for my OK.

The grammar is documented in `crates/core/src/lib.rs`.

- Parsing a snippet produces a `Template` made of text segments, field references and built-ins.
- `Template::fields()` returns each field once, in order of first appearance (a reused `{{name}}` is filled once).
- `Template::render(values, ctx)` produces the final text plus the cursor offset.
- Errors include positions (unclosed `{{`, unknown type, bad option).

**Done when:** it's covered by tests, including edge cases (escapes, unicode, repeated fields, malformed input).

---

## M2: Text injection (`win`) ✅

**Prompt idea:**
> Implement M2: insert text into the target window, with both clipboard-paste and SendInput-unicode strategies.

- Remember the target HWND, restore focus to it, then insert.
- Clipboard strategy: save every clipboard format, set the text, send Ctrl+V, wait, then restore.
- SendInput strategy: `KEYEVENTF_UNICODE`, sent in chunks.
- Tag injected events via `dwExtraInfo` (needed later by the optional hook).
- Make the strategy configurable (later per app). Default to clipboard for long text.
- Handle `{{@cursor}}` by moving left the right number of characters.

**Manual check:** a small test binary inserts a rendered snippet into Notepad, Chrome, VS Code, Word and
Teams/Slack, and the clipboard is restored.

---

## M3: App shell (`win` + `app`) ✅

**Prompt idea:**
> Implement M3: tray icon with a menu (Pause, Quit), global hotkey via `RegisterHotKey`, single-instance guard, caret-position helper, and the thread wiring from CLAUDE.md.

- Until a UI exists, the hotkey inserts a hard-coded snippet into the focused window using M2.
- Caret position: `GetGUIThreadInfo`, then the mouse position. (The UI Automation fallback moves to M4,
  where the form first needs it.)

**Manual check:** the hotkey inserts the snippet in the apps from M2; Quit exits cleanly; a second launch
doesn't start a second instance.

**Report:** idle memory without any UI.

---

## UI approach

GPUI (Zed's toolkit, as used by Arke) was tried first because its look and flexibility are what we want.
It passed the M4 probe, so it's the UI toolkit. (Slint was the fallback and isn't needed.)

---

## M4: GPUI probe (gate) ✅

**Prompt idea:**
> Implement M4 in `crates/spike-gpui`: the smallest GPUI app that answers the gate questions below.

A borderless, always-on-top window without a taskbar entry, created hidden at startup, with a styled text
input and a short styled list. The M3 hotkey shows it; Escape or clicking elsewhere hides it and returns
focus to the previous window.

**Pass criteria** (fail any, and we switch to a Slint probe):
- Idle private working set ≤ 25 MB, and it settles back after hiding.
- Hotkey to first frame within ~2 frames (≤ 35 ms), with no flicker or white flash.
- Hidden-at-startup and show/hide work reliably, with no taskbar entry, and focus returns.
- Builds on our pinned stable toolchain without patches.

**Report:** idle memory, memory after showing, hotkey-to-visible time, release exe size, clean build time.

**Result (passed):** idle 16.8 MB before first show, 17.6 MB settled after use; hotkey to render 2.4–2.7 ms;
no flash, no taskbar entry, focus returns. Release exe 10.5 MB, clean release build about 3 minutes.
One unexplained 49 MB reading on an earlier run; re-measure in M5.

---

## M5: Spotlight ✅

**Prompt idea:**
> Implement M5: the spotlight in the toolkit chosen in M4.

- `core`: a `Snippet` type and a hand-written fuzzy matcher (ordered characters, bonuses for word starts and
  consecutive matches) returning ranked results with match positions for highlighting.
- Built directly in `app` (GPUI won, so there's no spike to share code with); the probe crate is deleted.
- Spotlight over a hard-coded list of ~15 snippets: a real text input (dead keys, AltGr, IME), highlighted
  matches, a preview of the selected snippet, ↑/↓, Enter inserts, Escape hides. Snippets with fields insert
  their defaults until M6.

**Result:** idle 17.4 MB, 18.3 MB settled after use; hotkey to render 2.4–2.6 ms; release exe 10.9 MB.

---

## M6: Storage

- Snippets in `snippets.json` and settings in `settings.json`, in the data dir. `serde`/`serde_json` are
  already compiled in through GPUI, so this adds no weight.
- Crash-safe writes (write a temp file, keep a `.bak`, then rename). A file that fails to load is kept
  aside as `.corrupt`, never overwritten.
- First run seeds the demo snippets. A shared store on the UI thread; the spotlight refreshes when it
  changes. Edits are saved after a short debounce.

---

## M7: Main window: snippet editor + theme

- Uses `gpui-component` (Apache-2.0, built for GPUI 0.3.0) for inputs, a multi-line editor, buttons and
  theming. Run the memory test flow right after adding it; drop it if it costs too much.
- One normal window, opened from the tray (not pre-created; closing it frees it). It opens on an
  overview: a search over all snippets, folders to browse, and the snippets. Opening one shows the builder
  instead; Back or Esc returns to the same place, Ctrl+F to the search. Settings is in the overview's header.
- Snippets page: searchable list; name and body editing; placeholder errors with line/column; live preview;
  new, duplicate, delete.
- Light/dark theme following the system, with a manual override. The spotlight uses the same theme.

---

## M8: Settings

- Hotkey (modifiers + key), theme (system/light/dark), insert method (paste/type) and paste delay, start
  with Windows. Applied immediately; the hotkey is re-registered live.

---

## M9: Form + caret position ✅

**Prompt idea:**
> Implement M9: the placeholder form, placed near the caret.

- A form built from `Template::fields()`: text, multiline, date, select and multi fields. Tab moves between
  fields, Enter (Ctrl+Enter in multiline) inserts, Escape cancels.
- UI Automation caret fallback in `win` for Chrome, Electron and Office, which don't report a caret through
  `GetGUIThreadInfo`.

**Flow (decided):**
- The hotkey reads `GetGUIThreadInfo` and the focused child window before the spotlight takes focus. UI
  Automation is asked only when a snippet needs a form, off the UI thread: querying it switches on Chrome's
  accessibility tree, which slows Chrome. The form appears once it answers (400 ms timeout).
- The form is a pre-created normal window: taskbar and Alt+Tab, draggable by its header. Where it
  opens and whether it's topmost are settings (M13). At the caret it goes below it, or above it if there's no room, inside the work area.
- Losing focus never closes it, so values can be copied from other apps. The hotkey brings an open form back
  instead of opening the spotlight. Alt+F4, the close button and Escape cancel.
- Controls: text and date inputs, a multiline textarea, chips for select (arrows choose) and multi (arrows
  move, Space toggles). Dates are typed as `YYYY-MM-DD`; ↑/↓ change the day. A live preview sits below.
- On insert the engine focuses the target and inserts. If the target window was closed, the text goes to
  the clipboard instead, and the footer says so before you submit.

---

## M9.5: Visual snippet editor

The audience isn't technical: nobody should have to type `{{…}}` or know about `|` between options.

- Storage stays `{{…}}` text (hand-editable, and the format for import/export later). `core` gains
  `tags()` (every valid tag with its byte range, skipping broken ones) and a writer (`Field::to_tag`,
  `TagKind::to_tag`, `field_name`) that `parse` reads back exactly.
- The editor shows each valid tag as a chip (icon + label) via gpui-component's inline tokens; a broken tag
  stays text and the line/column error shows. Backspace deletes a chip whole.
- "Insert field" opens a dialog: pick a kind (Text, Long text, Date, Dropdown, Multiple choice; Today's
  date, Current time, Clipboard, Cursor position), then only its settings: name, pre-filled text, choices
  with a default, a date/time format picked by example, how multiple choices are joined. Clicking a chip
  edits it; Remove deletes it (a reused field's definition moves to its next use).
- Spotlight rows show fields by their label instead of `{{…}}`.
- Folders (one level): browsed in the overview, with new, rename and delete (keeping or deleting the
  snippets), and a folder picker under the snippet's name. New snippets go in the folder being browsed.
- Save/Discard: edits are a draft until saved (Ctrl+S), so the spotlight never inserts a half-edited
  snippet. Leaving a snippet, closing the window or quitting with unsaved edits asks Save / Discard /
  Cancel. A body with a broken field saves only after a warning.
  Stored in `snippets.json` (`folders`, and `folder` per snippet); older files load unchanged.
  First run puts the starter snippets in an Examples folder.
- Ten "Form: …" starter snippets cover the form cases (several fields, two dates, reuse, dropdowns with and
  without defaults, one-per-line choices, many wrapping choices, a long scrolling form, every kind).

---

## M11: Logic, formulas and languages

Text Blaze–style dynamic snippets, without making the user write code.

- **Grammar (`core`).** `{{= formula}}` inserts a computed value; `{{#if …}}…{{#elif …}}…{{#else}}…{{/if}}`
  inserts text conditionally; `{{name: toggle}}` is a checkbox; `insert="no"` asks a field without inserting
  it (for fields only used by conditions). Lines holding only block tags or silent fields disappear.
  Formulas: text, numbers, yes/no and lists; `=`/`==`, `<>`/`!=`, `and`/`&&`, `or`/`||`, `not`/`!`, `&`
  joins text, `[i]` indexes. Functions in six groups (logic, text, numbers, dates, lists, patterns),
  including `clipboard()` and regex (`testregex`, `extractregex`, `replaceregex`, via `regex` with size
  limits). Unknown fields and wrong argument counts are parse errors; runtime problems show under the form
  preview instead of failing the insert.
- **Form.** Checkboxes; fields inside a false branch are hidden and skipped by Tab; the window resizes to fit.
- **Editor.** The modal is replaced by a side panel with three lists that work alike (a title, an Add button,
  rows that open for editing): Form elements (everything the form asks, in its order), Conditions (with the
  text each is about) and Automatic values (date, time, clipboard, formula, cursor). A condition goes around
  the highlighted text and is built from rules (form element, is/is not/contains/is empty/is ticked…; all or
  any). A rule can make a new checkbox on the spot, and a checkbox nothing uses yet is preselected. "Write as
  a formula" covers the rest. Enter applies. Formulas get a live result, field pills and a function
  reference. If-blocks get "Otherwise if"/"Otherwise". Logic chips are magenta, formulas cyan.
- **Options.** What's only asked (a checkbox, or a dropdown just for choosing a greeting) isn't in the text:
  it's a global question about the text. `options` in `snippets.json` holds one field tag each. To parse or insert, `core` puts the options the text uses in front of it
  (`with_options`), so the grammar and the form are unchanged and unused ones aren't asked. Library version
  2; on load, version 1 files get their silent tags moved there (`lift_options`; the old file is kept as
  `snippets.json.v1`). A tag stays in the text if it's inside a condition.
- **Optional text.** In the editor, text inside a condition is tinted, starts with a chip naming what it
  depends on and ends with a thin mark. Deleting either chip removes both and keeps the text. A condition on
  lines of its own takes those lines with it when it inserts nothing.
- **Languages.** A snippet can be written in several languages (`language` + `translations` in
  `snippets.json`; older files load unchanged). They're all equal: no default or main one. In the editor,
  "Add language" asks which one to add (and, the first time, which one the text is in), suggesting those
  already used in the library; then there's one tab per language. Each has its own text, fields, options and
  conditions, as the layout may differ too; a new one starts as a copy of the one shown, or empty. Text
  pasted from another language brings copies of the options it uses. Library version 3; on load, the options
  that version 2 shared are copied to each language that uses them (the old file is kept as
  `snippets.json.v2`). The name is shared, and searching looks at the text in every language. When inserting, each
  step asks one thing: search, then pick the language in the same list (only if there are several, the last
  one picked is preselected), then the form if there are fields. Esc goes back from the languages to the
  search. Languages without text aren't offered. The last pick is remembered for all snippets
  (`preferred_language` in settings).
- Starters: four "Logic: …" and two "Languages: …" examples.

---

## M12: Optional text

Replaces M11's way of making text conditional. The grammar, the form and `snippets.json` are unchanged.

- **Optional text.** The one way to include text only sometimes. Highlighting text shows a button at it,
  "Only include when…" (or Add under Optional text in the panel), which asks what decides: a new checkbox, made on
  the spot, or a field there is already. It becomes one chip: what decides, and an excerpt. A click opens the side
  panel with the question or condition, the text, and what to insert otherwise; further cases are optional text
  inside "otherwise". A checkbox is only there to decide about text, so it's made and listed under
  Optional text and not under Fields.
- **What a field can be asked.** Only what makes sense for its kind (`RuleOp::for_field`): a checkbox is ticked or
  not, a dropdown is or isn't a choice, multiple choice contains one, and text is filled in or left empty (to leave
  out "Call me at …" without a number). A date always has an answer, so it isn't offered. Other comparisons are
  written as a formula; older ones still show.
- **A text per choice.** A dropdown inserts the choice, or a text per choice, also as one chip. Texts are written like the snippet, with chips of their own; those open on top. The same
  question can be used in several places, with other texts in each. Renaming a choice follows through in every text
  of that language.
- **How it's stored.** All of it is if-blocks (`core`'s `placed` reads them): one about a dropdown alone with at
  least two branches is a text per choice, any other is optional text. An `{{#elif}}` is read as optional text
  inside "otherwise", and written that way once edited. Chips can't hold
  line breaks, so the editor swaps them for private-use characters inside one (`body_edit::pack`/`unpack`); they
  never reach the library file.
- **Interactive preview (next).** Tick and choose in the preview to see each result.

---

## M13: Appearance and search settings

- **Tabs.** Settings has General (hotkey, inserting, the app itself), Search & forms, Appearance and Storage,
  in a pill floating at the top.
- **Storage.** Opens the data folder, adds back missing examples, or deletes all snippets and
  folders with their backup files. Settings are kept. Backups and import/export go here later.
- **Themes.** Well-known palettes (Catppuccin, Dracula, Everforest, Gruvbox, Nord, One, Rosé Pine, Solarized,
  Tokyo Night) next to our own, one picked for light and one for dark. Each is 16 colors in `ui/palette.rs`;
  gpui-component derives the rest. An accent color overrides the theme's, in the theme's own shade.
- **Font, text size, animations.** Any installed font. What holds text is sized in rems (`ui::em`), so the
  spotlight and form windows scale with the text size.
- **Search.** Opens centered, at the text cursor or at the mouse; lists 6, 8 or 10 results, with or without
  their text. The hotkey is recorded by pressing it, and is given up meanwhile.
- **Hotkey per app.** Works everywhere (default), only in the listed apps, or everywhere except in them,
  matched by exe name. Elsewhere it's unregistered, so the app gets the keys. A `SetWinEventHook` for
  foreground changes follows the active app, installed only while the hotkey is limited.
- **Forms.** Open centered where the search was (default) or at the text cursor, optionally always on top
  (off by default).
- **Views.** The overview is a grid or a list with one folder or snippet per line, switched in the title bar.
- Left out: icon packs, window transparency and custom theme files.

---

## M14: Simpler logic

The editor had grown into a small programming environment: formulas, a condition builder, and all of it nested. It
now offers only what reads at a glance. Scripts may come later for the rest (see M10); until then no new logic.

- **What the editor offers.** Fields, automatic values, optional text (and what to insert otherwise), and a dropdown
  with a text per choice. Those texts can hold fields, but no conditions or formulas, so nothing is nested.
- **What decides about optional text.** One thing: a checkbox made on the spot, or one field's answer (`Tone is
  Formal`, `Phone is filled in`), picked and never written. There's no "and"/"or". This replaces M11's formula
  editor and M12's rule builder.
- **A path to follow.** The panel for optional text reads from the top as steps on a line: When (`Status` `is`
  `Overdue`, picked from menus, with "New checkbox" first), Insert, Otherwise ("insert nothing" until something is
  added). If more is needed later, it's more steps on the same path ("and" lines under When, another When + Insert
  as an `{{#elif}}`), never something nested. The grammar has both already.
- **Another place.** A checkbox or dropdown can decide about several texts: "Use at the cursor too" in its panel.
- **Advanced.** The grammar still has formulas and combined conditions, so older snippets insert the same. In
  the editor each is one "Advanced" chip, edited as its source and listed in a group of its own that only shows
  when there are any (`body_edit::is_simple` decides).
- **If scripts are added,** they replace the formula language: one named chip that gets the form's answers and
  returns text, with its code in its own editor.

---

## M15: How answers are written

The useful part of formulas, as something to pick. Every panel now reads as M14's path: a field is Ask, then Insert;
a date or time that's filled in is only Insert.

- **Text, dropdowns and multiple choice.** "the answer written Uppercase", picked from a menu with an example of each: as typed, upper or lower case, each word or
  the first letter capitalized.
- **Dates**, today's and asked ones. "7 days after today": days, working days (Monday to Friday, no holidays), weeks,
  months or years, before or after, and the format.
- **At one spot.** It belongs to the tag and not the field, so a name can be uppercase in one place only:
  `{{name case=upper}}`, `{{due add="7 days"}}`, `{{@date add="-1 month"}}` (`core`'s `Style`). Conditions read the
  plain answer. A date's format at its first use is the field's, and later uses follow it unless they have their own.
- **Chips** say it after the name (`Invoice number Uppercase`, `Today's date + 7 days`), and nothing if it's as given.
- Left out: arithmetic, patterns and combining styles.

---

## M16: Edge tab

A way into the search for people who don't use hotkeys. Opt-in: "Tab on the screen edge" in the settings, off by
default. The tray icon stays as it was (a click opens the library).

- **What it is.** A tab that's always fully visible. A click does what the hotkey does, and right-click hides it.
  It's a bookmark (default; a quarter circle in a corner) or a button just off the edge.
- **Look.** A small piece of the search window: its surface, border and a shadow, with a mark (a few lines of text) in
  the accent color. Under the mouse it grows a little, unless animations are off.
- **Where.** Any edge or corner of any screen, picked in the settings or dragged there, snapping into corners. Screens
  go by their model, as in Windows' settings. The main screen stands in while the picked one isn't connected.
- **Focus.** It never becomes the active window, so the search inserts where the user was, as with the hotkey.
- **Cost.** A plain layered Win32 window (`snippets_win::EdgeTab`) that only exists while it's on. No hook on input,
  no thread, no polling.
- **Out of the way.** Hidden while a fullscreen window is in front on that screen and while the app is paused. Windows
  reports fullscreen changes to app bars, so it registers as one without setting aside space.
- Left out: a tab on every screen at once, and one per app.

**Manual check:** insert into Notepad and a browser by mouse only; drag to another edge, corner and screen, restart, and find it there;
unplug that screen and plug it in again;
play a fullscreen video (F11 too) and leave it; move the taskbar and change the scale; restart Explorer; Pause and Resume.

---

## M10: Next roadmap section

Plan: the installer (Inno Setup or WiX) and portable build, code signing, the final default hotkey, import/
export, and scripting/integrations.

---

## Later (optional, opt-in): typed triggers

Off by default. While disabled, no keyboard hook is installed. Plan these in detail after M6.

### Trigger matcher (`core`)

- A rolling buffer of recently typed characters. Backspace edits it; Enter, Tab, Escape, clicks and focus changes reset it.
- Matches triggers (e.g. `;hi`), longest match first, with an optional "only after a word boundary" setting per snippet.
- Returns the match and how many characters to erase.

**Done when:** it's unit tested with simulated typing sequences.

### Keyboard hook thread (`win`)

- A `WH_KEYBOARD_LL` hook on its own thread with its own message loop, sending events over a channel.
- Installed only when the user enables typed triggers; removed when they disable it, at runtime.
- Translate keys to characters correctly (`ToUnicodeEx` with the foreground window's keyboard layout; dead keys and AltGr matter for Danish and other non-US layouts).
- Skip events we injected ourselves (`dwExtraInfo` tag).
- Shut down cleanly.

**Manual check:** with the setting on, type fast in Notepad, a browser and VS Code. No lag, no missed keys, and
triggers expand. With it off, confirm no hook is installed.

---

## Later: UI polish (to discuss)

- Leaner spotlight: the probe's 640×400 logical size is too big (it doubles on scaled displays).
- Follow the system light/dark setting; a neutral dark theme closer to Zed/Arke instead of the purple.
