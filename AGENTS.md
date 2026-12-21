# Snippets: project context for Claude Code

A free, open source text expander / snippet manager for **Windows only** (like TextExpander, Espanso, Text Blaze).
It replaces an earlier Go + Wails version that used ~136 MB across 7 processes. About 92 MB of that was WebView2.
The main goal of this rewrite is a **tiny, stable, always-on footprint** with an instant UI.

> "snippets" is a working name. Rename crates and binaries when a real name is chosen.

## Goals (in priority order)

1. **Stability.** The keyboard hook never misses keys, never lags typing, and never gets removed by Windows.
2. **Footprint.** One process, target **< 25 MB idle** (private working set in Task Manager). No WebView, no Electron, no runtime to install.
3. **Speed.** The spotlight appears within one or two frames of the hotkey press. Forms open next to the caret.
4. **Flexibility.** Dynamic placeholder forms now; scripting and integrations later.
5. **Distribution.** A single `.exe`, shipped as both an installer and a portable version.

## Required scope

- Snippet expansion from typed triggers (e.g. `;hi`)
- Spotlight search window (global hotkey, fuzzy search, insert on Enter)
- Dynamic forms for placeholders (`Hi {{name}}`), with window management: position near the caret, return focus, then insert
- Installer + portable version

## Stack

- **Language:** Rust (stable, edition 2024), MSVC toolchain, x86_64 Windows 10/11
- **Win32:** the official `windows` crate (Microsoft). No other Win32 wrapper crates unless agreed.
- **UI:** still undecided. **Slint** and **GPUI** (Zed's toolkit, used by Arke) are both built as spikes behind the same interface, then compared on idle memory, hotkey-to-visible latency, and styling effort.
- **Later:** SQLite with FTS5 (`rusqlite`, bundled), `nucleo` for fuzzy ranking, Lua (`mlua`) or Rhai for scripting.

## Workspace layout

```
crates/
  core/   snippets-core   Pure Rust, NO Windows dependencies. Snippet model, placeholder
                          parser, trigger matcher, rendering. Fully unit tested.
  win/    snippets-win    All Win32: keyboard hook thread, text injection (clipboard +
                          SendInput), focus/caret helpers, global hotkey, tray icon.
  app/    snippets-app    The binary. Wires threads together and owns the UI.
```

UI spikes may live in `crates/spike-slint` and `crates/spike-gpui` until one is chosen.

## Architecture: one process, three threads

```
Hook thread ──(channel)──▶ Engine thread ──(invoke on UI loop)──▶ UI thread
WH_KEYBOARD_LL +            trigger matching, placeholder        spotlight + form windows,
own message loop.           parsing, storage, injection          created at startup and
Only copies events out.                                          kept HIDDEN, shown on demand
```

## Hard rules

- **Never do work inside the low-level keyboard hook callback.** Copy the event, send it on a channel, return immediately. Windows silently removes hooks that exceed `LowLevelHooksTimeout`.
- **No panics across FFI.** No `unwrap()`/`expect()` in the hook, engine or injection paths. Return `Result`s and log errors.
- **`snippets-core` must stay platform-free** so it can be tested with plain `cargo test`.
- **Ask before adding a dependency.** Every crate costs binary size and memory. Prefer the standard library.
- **Pre-create and hide windows** for the spotlight and forms. Never create a window on the hotkey path.
- **Ignore our own injected input.** Tag `SendInput` events via `dwExtraInfo` and skip them in the hook, so expansions don't trigger other expansions.
- **Restore the user's clipboard** after paste-based injection.
- After any milestone that touches the UI or threads, **report idle memory** (Task Manager, private working set) in the summary.

## Known Windows constraints (document them; don't fight them)

- A normal-privilege app can't inject into elevated (admin) windows because of UIPI. `uiAccess` requires a signed exe installed in Program Files, so it's never possible in portable mode.
- `SetForegroundWindow` has restrictions. Remember the target HWND before showing any window, and restore it before injecting.
- For caret position, try `GetGUIThreadInfo` first, then UI Automation, then fall back to the mouse position.
- Unsigned apps with keyboard hooks get flagged by antivirus. Plan for code signing (e.g. SignPath for OSS) before public releases.

## Conventions

- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must pass.
- Write unit tests for everything in `core`. Write small manual test checklists (in the PR or summary) for Win32 behaviour.
- Use `#![windows_subsystem = "windows"]` in release builds only, so debug builds keep a console for logs.
- Logging: `log` facade. Writing to a file in the data dir is fine; no telemetry, ever.
- Data location: if a file named `portable` sits next to the exe, keep all data beside the exe. Otherwise use `%APPDATA%\snippets`.

## Working style

- Work one milestone at a time from `docs/ROADMAP.md`. Don't jump ahead.
- Propose a short plan before large changes. Keep diffs focused.
- When something is a design decision (grammar, storage format, UI choice), list the options and ask.
