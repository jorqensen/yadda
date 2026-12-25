# Snippets: project context for Claude Code

A free, open source snippet manager for **Windows only**, inserting snippets through a spotlight-style search
(in the space of TextExpander, Espanso, Text Blaze, but without hijacking typing by default).
It replaces an earlier Go + Wails version that used ~136 MB across 7 processes. About 92 MB of that was WebView2.
The main goal of this rewrite is a **tiny, stable, always-on footprint** with an instant UI.

> "snippets" is a working name. Rename crates and binaries when a real name is chosen.

## Goals (in priority order)

1. **Stability.** Never interfere with the user's typing. If the optional keyboard hook is enabled, it never misses keys, never lags typing, and never gets removed by Windows.
2. **Footprint.** One process, target **< 25 MB idle** (private working set in Task Manager). No WebView, no Electron, no runtime to install.
3. **Speed.** The spotlight appears within one or two frames of the hotkey press. Forms open where the spotlight was, or next to the caret.
4. **Flexibility.** Dynamic placeholder forms now; scripting and integrations later.
5. **Distribution.** A single `.exe`, shipped as both an installer and a portable version.

## Required scope

- Spotlight search window (global hotkey, fuzzy search, insert on Enter). This is **the** way snippets get inserted.
- Dynamic forms for placeholders (`Hi {{name}}`), with window management: position over the spotlight or near the caret, return focus, then insert
- Installer + portable version

## Optional scope: typed triggers (opt-in)

Expanding snippets from typed triggers (e.g. `;hi`) is allowed only as an **opt-in** setting, **off by default**.
The app must never watch the user's keystrokes unless they deliberately turned this on.

- While it's off, **no keyboard hook is installed** at all (no `WH_KEYBOARD_LL`, no hook thread).
- Turning it on or off takes effect at runtime by installing or removing the hook.
- Everything else (spotlight, forms, injection) must work fully without it.

## Stack

- **Language:** Rust (stable, edition 2024), MSVC toolchain, x86_64 Windows 10/11
- **Win32:** the official `windows` crate (Microsoft). No other Win32 wrapper crates unless agreed.
- **UI:** **GPUI** (Zed's toolkit, used by Arke), pinned to an exact version. Chosen after the M4 probe (see `docs/ROADMAP.md`). Show/hide our popups with our own Win32 calls (`snippets_win::show_popup`), not GPUI's `activate_window()`, which injects a fake Alt key.
- **Storage:** JSON files in the data dir via `serde_json` (already in the tree through GPUI). SQLite only if libraries outgrow it.
- **UI components:** `gpui-component` (pinned), for the main window.
- **Later:** `nucleo` for fuzzy ranking if the hand-written matcher falls short, Lua (`mlua`) or Rhai for scripting.

## Workspace layout

```
crates/
  core/   snippets-core   Pure Rust, NO Windows dependencies. Snippet model, placeholder
                          parser, rendering, optional trigger matcher. Fully unit tested.
  win/    snippets-win    All Win32: text injection (clipboard + SendInput), focus/caret
                          helpers, global hotkey, tray icon, optional edge tab, optional keyboard hook thread.
  app/    snippets-app    The binary. Wires threads together and owns the UI.
```

## Architecture: one process, two threads (three with typed triggers)

```
UI thread ◀──(invoke on UI loop)── Engine thread ◀──(channel)── Hook thread (opt-in only)
spotlight + form windows,          placeholder parsing,         WH_KEYBOARD_LL + own message
created at startup and kept        storage, injection,          loop. Only copies events out.
HIDDEN, shown on demand.           trigger matching (opt-in)    Not started unless enabled.
Global hotkey via RegisterHotKey.
```

The spotlight hotkey uses `RegisterHotKey`, never a keyboard hook.

## Hard rules

- **No keyboard hook unless typed triggers are enabled.** It's opt-in, off by default, and never installed implicitly.
- **Never do work inside the low-level keyboard hook callback.** Copy the event, send it on a channel, return immediately. Windows silently removes hooks that exceed `LowLevelHooksTimeout`.
- **No panics across FFI.** No `unwrap()`/`expect()` in the hook, engine or injection paths. Return `Result`s and log errors.
- **`snippets-core` must stay platform-free** so it can be tested with plain `cargo test`.
- **Ask before adding a dependency.** Every crate costs binary size and memory. Prefer the standard library.
- **Pre-create and hide windows** for the spotlight and forms. Never create a window on the hotkey path.
- **Ignore our own injected input.** Tag `SendInput` events via `dwExtraInfo` and skip them in the hook, so expansions don't trigger other expansions.
- **Restore the user's clipboard** after paste-based injection.
- **Memory test flow after major implementations** (a new window, a new thread, storage, a new heavy dependency), not after every small edit: idle before first show, after a few uses, and settled ~30 s later (private working set). Report it in the summary.

## Known Windows constraints (document them; don't fight them)

- A normal-privilege app can't inject into elevated (admin) windows because of UIPI. `uiAccess` requires a signed exe installed in Program Files, so it's never possible in portable mode.
- `SetForegroundWindow` has restrictions. Remember the target HWND before showing any window, and restore it before injecting.
- For caret position, try `GetGUIThreadInfo` first, then UI Automation, then fall back to the mouse position.
- Unsigned apps with keyboard hooks get flagged by antivirus. Keeping the hook opt-in helps, but plan for code signing (e.g. SignPath for OSS) before public releases.

## Conventions

- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must pass.
- Write unit tests for everything in `core`. Write small manual test checklists (in the PR or summary) for Win32 behaviour.
- Use `#![windows_subsystem = "windows"]` in release builds only, so debug builds keep a console for logs.
- Logging: `log` facade. Writing to a file in the data dir is fine; no telemetry, ever.
- Data location: if a file named `portable` sits next to the exe, keep all data beside the exe. Otherwise use `%APPDATA%\snippets-rust` (plain `snippets` collides with another app).

## Working style

- Work one milestone at a time from `docs/ROADMAP.md`. Don't jump ahead.
- Propose a short plan before large changes. Keep diffs focused.
- When something is a design decision (grammar, storage format, UI choice), list the options and ask.
