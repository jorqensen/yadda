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

## M4: Slint spike: spotlight + form

**Prompt idea:**
> Implement M4 in `crates/spike-slint`: a styled, borderless spotlight window that's created hidden at startup and shown on the hotkey, with fuzzy search over a hard-coded snippet list. Plus a form window built from `Template::fields()`, placed near the caret, that inserts the result and returns focus.

Also add the UI Automation caret fallback in `win` (for Chrome, Electron and Office, which don't report a
caret through `GetGUIThreadInfo`). Both spikes share it.

**Measure:** idle memory, memory after showing the windows, and time from hotkey to visible. Try both the Skia and FemtoVG renderers.

---

## M5: GPUI spike: same spotlight + form

**Prompt idea:**
> Implement M5 in `crates/spike-gpui`: the same features as M4 using GPUI (pin a specific version or git revision). Use the same `core`/`win` crates.

**Measure:** the same numbers as M4.

---

## M6: Decision

Compare M4 and M5 on memory, latency, styling effort, and how comfortable each was to build. Delete the losing spike, then write the next roadmap section:
storage (SQLite + FTS5), the snippet editor window, settings, portable/installed data paths, the installer (Inno Setup or WiX), code signing, and scripting/integrations.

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
