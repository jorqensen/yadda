# Roadmap: the first milestones

This roadmap only covers getting from an empty workspace to a working trial version and a UI decision.
Add later milestones after the UI choice is made.

Each milestone is one prompt (or a few) in Claude Code. Tick it off, commit, then move on.

---

## M1: Placeholder parser (`core`)

**Prompt idea:**
> Read CLAUDE.md. Implement M1 from docs/ROADMAP.md in `snippets-core`: a placeholder parser and renderer with unit tests. Propose the grammar first and wait for my OK.

Draft grammar (to decide in this milestone):

```
{{name}}                                   text field (default type)
{{name:text default="Bob"}}                text field with default
{{notes:multiline}}                        multi-line text
{{when:date format="%Y-%m-%d"}}            date picker
{{tone:select options="Formal,Casual"}}    dropdown
{{tags:multi options="A,B,C"}}             multiple choice
{{@date format="%d/%m/%Y"}}                built-in, no form field (also @time, @clipboard)
{{@cursor}}                                where to put the caret after inserting
\{{                                        literal "{{"
```

- Parsing a snippet produces a `Template` made of text segments, field references and built-ins.
- `Template::fields()` returns each field once, in order of first appearance (a reused `{{name}}` is filled once).
- `Template::render(values)` produces the final text plus the cursor offset.
- Errors include positions (unclosed `{{`, unknown type, bad option).

**Done when:** it's covered by tests, including edge cases (escapes, unicode, repeated fields, malformed input).

---

## M2: Trigger matcher (`core`)

**Prompt idea:**
> Implement M2: a trigger matcher fed one key event at a time.

- A rolling buffer of recently typed characters. Backspace edits it; Enter, Tab, Escape, clicks and focus changes reset it.
- Matches triggers (e.g. `;hi`), longest match first, with an optional "only after a word boundary" setting per snippet.
- Returns the match and how many characters to erase.

**Done when:** it's unit tested with simulated typing sequences.

---

## M3: Keyboard hook thread (`win`)

**Prompt idea:**
> Implement M3: a WH_KEYBOARD_LL hook on its own thread with its own message loop, sending events over a channel. In `app`, print matched triggers to the console using the M2 matcher.

- Translate keys to characters correctly (`ToUnicodeEx` with the foreground window's keyboard layout; dead keys and AltGr matter for Danish and other non-US layouts).
- Skip events we injected ourselves (`dwExtraInfo` tag).
- Shut down cleanly.

**Manual check:** type fast in Notepad, a browser and VS Code. No lag, no missed keys, and triggers are detected.

---

## M4: Text injection (`win`)

**Prompt idea:**
> Implement M4: erase the trigger and insert the expansion, with both clipboard-paste and SendInput-unicode strategies.

- Clipboard strategy: save every clipboard format, set the text, send Ctrl+V, wait, then restore.
- SendInput strategy: `KEYEVENTF_UNICODE`, sent in chunks.
- Make the strategy configurable (later per app). Default to clipboard for long text.
- Handle `{{@cursor}}` by moving left the right number of characters.

**Manual check:** plain snippets expand in Notepad, Chrome, VS Code, Word and Teams/Slack, and the clipboard is restored.

---

## M5: App shell (`win` + `app`)

**Prompt idea:**
> Implement M5: tray icon with a menu (Pause, Quit), global hotkey registration, single-instance guard, and the thread wiring from CLAUDE.md.

**Report:** idle memory without any UI.

---

## M6: Slint spike: spotlight + form

**Prompt idea:**
> Implement M6 in `crates/spike-slint`: a styled, borderless spotlight window that's created hidden at startup and shown on the hotkey, with fuzzy search over a hard-coded snippet list. Plus a form window built from `Template::fields()`, placed near the caret, that inserts the result and returns focus.

**Measure:** idle memory, memory after showing the windows, and time from hotkey to visible. Try both the Skia and FemtoVG renderers.

---

## M7: GPUI spike: same spotlight + form

**Prompt idea:**
> Implement M7 in `crates/spike-gpui`: the same features as M6 using GPUI (pin a specific git revision). Use the same `core`/`win` crates.

**Measure:** the same numbers as M6.

---

## M8: Decision

Compare M6 and M7 on memory, latency, styling effort, and how comfortable each was to build. Delete the losing spike, then write the next roadmap section:
storage (SQLite + FTS5), the snippet editor window, settings, portable/installed data paths, the installer (Inno Setup or WiX), code signing, and scripting/integrations.
