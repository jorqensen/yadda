# Yadda

A free, open source snippet manager for **Windows only**. Press a hotkey, search, press Enter, and the snippet is
inserted into the app you were in. Snippets can hold fields, which a small form asks for first.

## Priorities, in order

1. **Stability.** Never interfere with the user's typing, focus or clipboard.
2. **Footprint.** One small, always-on process: **< 25 MB idle** (private working set). No WebView, no runtime to install.
3. **Speed.** The search shows within a frame or two of the hotkey.
4. **Simplicity.** Users aren't technical. Nobody should have to see or type `{{…}}`, and the editor offers only what
   reads at a glance: nothing nested, no formulas. Ask before adding logic to it.

## Layout

```
crates/
  core/   yadda-core   Pure Rust, no Windows dependencies: placeholder parser, rendering, fuzzy search.
                       The grammar is documented in lib.rs.
  win/    yadda-win    All Win32: injection, focus, caret, hotkey, tray, edge tab, screens, popups.
  mcp/    yadda-mcp    `yadda-mcp.exe`, which AI apps start: passes messages between them and Yadda.
  app/    yadda-app    The binary: store, settings and the UI (`src/ui`).
```

Module docs (`//!`) explain each part; read those first.

## How it works

- **UI thread.** Runs GPUI, the store and a hidden Win32 window for the hotkey (`RegisterHotKey`) and tray. The search
  and form windows are created hidden at startup and shown on demand. The main window (library and settings) is
  created when opened and freed when closed. It opens by itself only on the first start, with the examples.
- **Engine thread.** Renders snippets and inserts them: focuses the target window, then pastes (and restores the
  clipboard) or types.
- **Inserting.** The target window is remembered before any of ours is shown, and gets focus back before inserting.
- **Editor.** The snippet reads as text with pills in it: blue for what the form asks, green for values that are filled
  in, purple for text that's only inserted sometimes. That's one pill, in a sentence or on lines of its own, showing the
  start of its texts, with what's in those as small chips. Nothing opens over the text: a click on any pill shows its
  settings in the side panel, where a condition has an input for each of its texts, and what's in one of those opens in
  the same place with a way back. The panel lists what's there otherwise, and is always as wide. New things are added by
  typing `/`, with Add, or from highlighted text, and need no other way of working: they're another pill with settings.
  A new condition gets a checkbox of its own. There's no Apply: a valid change goes into the snippet right away. Texts
  that depend on something don't nest in what the editor makes.
- **Edge tab.** Optional, off by default. Opens the search by mouse and never takes focus.
- **Data.** `snippets.json` and `settings.json`, in a `data` folder beside the exe if a file named `portable` is there,
  otherwise in `%APPDATA%\Yadda`. Copies of them go in `backups`. Snippet bodies are stored as `{{…}}` text. Ids are
  random UUIDs. The library's format stays version 1 until the first release; from then on, older files must keep
  loading. A file that's newer or can't be read stops the start, so it's never saved over.
- **Sharing.** A snippet, a folder or everything is exported to a `.yadda` file, in the same format as the library.
  Importing only adds copies, never into the user's own folders: names that clash get a number, and what's already
  there in full is skipped.
- **Backups.** One way, to any number of places the user adds. A kind of place is a `Driver` in `backup/`: list, read,
  write and delete a file. When to back up, what to keep and restoring are shared.
- **AI apps.** Optional, off by default. AI apps start `yadda-mcp.exe`, which connects to a pipe that Yadda only has
  open while this is on, and quits when the pipe closes. Yadda speaks the protocol (MCP) itself, in `mcp`, and uses the
  store on the UI thread. The user allows each tool on its own; those that change something start out
  off. None can insert a snippet, or delete one or a folder.

## Stack

- Rust stable (edition 2024, MSVC), Windows 10/11 x64.
- `windows` for Win32; no other Win32 wrappers.
- GPUI and `gpui-component` for the UI, pinned to exact versions. Show and hide popups with `yadda_win::show_popup`,
  not GPUI's `activate_window()`, which injects a fake Alt key. Never during a GPUI update: use `ui::after_update`.

## Hard rules

- **Never watch keystrokes.** There's no keyboard hook. Typed triggers (`;hi`) may come later, only as an opt-in
  setting that's off by default, with no hook installed while it's off.
- **No panics across FFI**, and no `unwrap()`/`expect()` in injection, engine or window procedure code. Log errors.
- **Never create a window on the hotkey path.**
- **Restore the clipboard** after pasting, and tag our `SendInput` events via `dwExtraInfo`.
- **`yadda-core` stays platform-free.**
- **Ask before adding a dependency.** Each one costs size and memory.
- **No telemetry, ever.**

## Windows limits (don't fight them)

- We can't insert into elevated windows (UIPI) without a signed exe in Program Files.
- `SetForegroundWindow` only works while handling the user's input, so show popups directly from the hotkey or click.
- Many apps don't report their caret. The order is `GetGUIThreadInfo`, UI Automation, then the mouse. UI Automation
  slows Chrome down, so it's only asked when a form needs it, off the UI thread.

## Working here

- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` must pass.
- Build with `--profile fast` day to day, and `--release` for shipping and measuring memory.
- Unit test everything in `core`. For Win32 behaviour, give a short manual checklist in the summary.
- After adding a window, thread or heavy dependency, measure memory: idle before first show, after a few uses, and
  ~30 s later. Report it.
- Keep diffs focused. Propose a short plan before large changes, and ask about design decisions (grammar, storage
  format, UI).

## Not done yet

Installer and portable build, code signing, syncing, and scripting.
