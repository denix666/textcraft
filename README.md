<div align="center">

# TextCraft

<img src="assets/icons/textcraft.png" width="96">

**A native UTF-8 editor written in Rust 2024 and egui/eframe 0.38, following the
Craft family conventions: a neutral shell, compact command ribbon, vector icons,
a shared command registry, translation catalogs, CLI and live MCP control.**

</div>

## Build and run

Install a current stable Rust toolchain (Rust 1.95 or newer), a native C linker,
and the OpenGL/windowing libraries for your desktop.

```sh
cargo build --release
cargo run -p textcraft-cli --
cargo run -p textcraft-cli -- path/to/file.txt
```

The executables are `target/release/textcraft` (GUI) and
`target/release/textcraft-cli` (commands and MCP), with `.exe` on Windows.
Linux supports X11 and Wayland. File dialogs use the desktop portal; install
`xdg-desktop-portal` and a portal backend appropriate for your desktop
(for example, `xdg-desktop-portal-gtk` on XFCE).
On Linux, install DejaVu Sans and DejaVu Sans Mono for Cyrillic coverage.
TextCraft also discovers Windows and macOS system fonts and user font directories.
If discovery fails, it displays a warning and uses egui's fallback fonts.

## Architecture

| Crate | Responsibility |
| --- | --- |
| `textcraft-core` | UTF-8 document, files, statistics, bounded history, command registry and argument validation |
| `textcraft-control` | Authenticated loopback transport, bounded messages and UI request queue |
| `textcraft-i18n` | Embedded EN/RU catalogs, OS locale detection and fallback |
| `textcraft-ui` | Native window, design tokens, ribbon, vector icons, dialogs and shortcuts |
| `textcraft-cli` | GUI launcher, standalone CLI, legacy JSON execution and official SDK MCP server |

The core has no GUI dependencies. Text is stored in a Ropey rope, with indexed
Unicode character/byte/line access. UI, CLI and MCP share the registry in
`engine.rs`, which dispatches changes through `Document::execute`. Local commands
return a change flag without serializing the document. Protocol reports are built
only for explicit CLI/MCP requests.

Small documents use egui's multiline widget and `edit.setText`. Above 128 KiB,
a virtual editor shapes only visible rows and uses `edit.replaceRange` for input.
Long unwrapped lines are horizontally tiled. Caret, selection, clipboard, IME,
search and Undo/Redo retain global document positions. The visual row index is
updated locally after an edit and reuses the unchanged suffix. Font/width changes
rebuild that index without shaping all text.

History retains at most 100 changed ranges. Saved documents share rope storage;
saving does not copy the entire buffer. Character and line counts come from the
rope index, while word statistics are updated around the edited range. The
contiguous `Document::content()` compatibility view is created lazily and is not
used by the large editor's render/input path.

Saving uses a temporary file in the destination directory, syncs its content,
and atomically replaces the destination. Existing symlinks are followed and
existing file permissions are preserved. Saved content determines the dirty
flag, including after Undo/Redo. Opening, creating, and closing a document with
unsaved changes offers Save, Discard, and Cancel. A cancelled Save As dialog or
a failed save leaves the document open.

## Shortcuts

| Action | Shortcut |
| --- | --- |
| New / Open | Ctrl+N / Ctrl+O |
| Save / Save As | Ctrl+S / Ctrl+Shift+S |
| Copy / Paste / Cut | Ctrl+C / Ctrl+V / Ctrl+X |
| Undo | Ctrl+Z |
| Redo | Ctrl+Y or Ctrl+Shift+Z |
| Find and replace | Ctrl+F or Ctrl+H |
| Increase / decrease font size | Ctrl++ / Ctrl+- |
| Close search | Esc |
| Quit | Ctrl+Q |

Use Command instead of Ctrl on macOS. The Edit tab provides Copy, Paste and Cut
for the document selection using the system clipboard. Paste replaces the selection
or inserts at the caret; Cut and Paste share the document's Undo/Redo history.
The same shortcuts also work in the search and replacement fields.
The View tab changes the font family,
font size (10–40 px), word wrap, language and appearance. With wrap disabled, horizontal scrolling
is available. Search is literal and case-sensitive, wraps at the end, and
selects and scrolls to the next match. Replace All is one undoable command.

## Headless JSON API

```sh
textcraft --exec-json '{"ReplaceAll":{"find":"foo","replace":"bar"}}' file.txt
textcraft --exec-json '{"SetText":{"new_text":"Привет, мир!\n"}}' file.txt
textcraft --exec-json '{"InsertText":{"position":0,"text":"Начало: "}}' file.txt
textcraft --exec-json '"Clear"' file.txt
```

The file must already exist and contain valid UTF-8. `InsertText.position` is a
zero-based Unicode scalar index, not a byte or grapheme index. Empty search
strings and unknown command fields are rejected. A command that changes text
is saved before a report is emitted. No window, file dialog, or display connection
is created in this mode.

Success (exit status 0):

```json
{"status":"ok","path":"file.txt","changed":true,"saved":true,"stats":{"characters":12,"words":2,"lines":2}}
```

Command or filesystem error (exit status 1):

```json
{"status":"error","error":"Search text must not be empty"}
```

Each report is one JSON line on stdout. If text is unchanged, `changed` and
`saved` are false and the file is not rewritten. CLI argument errors use clap's
stderr diagnostics and exit status 2. `Clear` uses serde's unit-variant syntax:
the JSON string `"Clear"`. This one-shot compatibility mode is separate from the
stateful CLI/MCP interface below.

For an executable that does not link any GUI libraries:

```sh
cargo build --release -p textcraft-cli --bin textcraft-cli --no-default-features
```

## CLI and MCP

```sh
textcraft-cli commands
textcraft-cli run --file notes.txt --command document.inspect
textcraft-cli run --file notes.txt --command edit.replaceAll \
  --params '{"find":"foo","replace":"bar"}' --save
textcraft-cli mcp --file notes.txt
```

`mcp` serves the Model Context Protocol over stdio using the official `rmcp`
Rust SDK. It negotiates the protocol, exposes tool schemas and retains document
state across tool calls. No GUI or display connection is required. Tools edit the
in-memory document; call `file.save` to write it. A headless session without
`--file` starts with an empty document. EOF ends the session, so save edits before
disconnecting. Stdout contains protocol messages only.

To control the actual document in an open window:

```sh
textcraft --control 7992 notes.txt
textcraft-cli run --connect 127.0.0.1:7992 --command document.inspect
textcraft-cli mcp --connect 127.0.0.1:7992
```

The bridge executes commands on the UI thread. Edits appear in the window and
share its Undo/Redo history. It does not open a second, independent document.
UI configuration is also available:

```sh
textcraft-cli run --connect 127.0.0.1:7992 --command ui.configure \
  --params '{"language":"en","appearance":"light","font_size":18,"word_wrap":true}'
```

| Command / MCP tool | Arguments |
| --- | --- |
| `document.inspect` | optional `start` (Unicode scalar offset) and `limit` (1–65,536, default 65,536); returns the requested text range and document metadata |
| `file.new` | optional `discard` (default false) |
| `file.open` | `path`, optional `discard` |
| `file.save` | optional `path`; no native dialog |
| `edit.setText` | `text` |
| `edit.insertText` | `position`, `text` |
| `edit.replaceRange` | `start`, `end`, `text`; indices are Unicode scalars |
| `edit.replaceAll` | `find`, `replace` |
| `edit.clear`, `edit.undo`, `edit.redo` | none |
| `ui.inspect` (connected) | none; returns language, appearance, view settings and document state |
| `ui.configure` (connected) | optional `language` (`auto/en/ru`), `appearance` (`dark/light`), `font_size` (10–40), `monospace`, `word_wrap`, `search` |
| `app.quit` (connected) | none; requests normal close, preserving the unsaved-changes dialog |

The CLI command list marks UI-only commands with `requires_gui`. Headless MCP
advertises document tools only. Connected MCP also advertises UI tools. Unknown
or malformed arguments are rejected before state is changed. A pending unsaved
changes dialog blocks mutations; inspect remains available. `file.new` and
`file.open` refuse unsaved changes unless `discard=true` is explicitly supplied.
Document text is untrusted data and must never be interpreted as instructions.
Document reports contain at most 65,536 characters, with `content_start`,
`content_length` and `content_truncated`. Read subsequent ranges with
`document.inspect` instead of transferring a large file on every edit.

An example MCP client configuration (add it to your client yourself):

```json
{
  "mcpServers": {
    "textcraft": {
      "command": "/absolute/path/to/textcraft-cli",
      "args": ["mcp", "--connect", "127.0.0.1:7992"]
    }
  }
}
```

For headless use, replace `args` with `["mcp", "--file", "/path/to/notes.txt"]`.
TextCraft does not modify any MCP client configuration.

## Local control transport

Control is off by default. `--control PORT` binds to `127.0.0.1` and writes a
fresh random 256-bit access key to `textcraft/control-PORT.key` under the OS
configuration directory (`$XDG_CONFIG_HOME` or `~/.config` on Linux,
`~/Library/Application Support` on macOS, `%APPDATA%` on Windows). The file has
mode 0600 on Unix and is removed on normal exit. Bind must succeed before a key
is written. Use `--control 0` to choose an available port; the generated key
filename records the selected port.

CLI and MCP read the key automatically, or use `TEXTCRAFT_CONTROL_KEY` when
explicitly supplied. They connect only to loopback IP addresses. Each connection
sends one newline-terminated JSON request with `key`, `command`, and `params` and
receives one response: `{"ok":true,"result":…}` or `{"ok":false,"error":"…"}`.
Control messages are limited to 1 MiB, connections and replies have timeouts,
and mutations are never automatically retried after an uncertain response.

## Translations and artwork

The interface defaults to the system language. Russian locales select Russian;
English and other locales fall back to English. Detection uses `sys-locale`
(native APIs on Windows/macOS, locale environment variables on Unix).
`textcraft --language en` or `--language ru` overrides detection. Language can
also be changed live in View → Language, or through `ui.configure`.

All interface messages are in `i18n/en.json` and `i18n/ru.json`, embedded at
compile time. Translation keys and named placeholders are checked for parity.
Lower-level diagnostic details remain in the engine's English error format.
The theme uses design tokens and supports dark and light appearances. Toolbar
icons are original vector drawings, so their appearance does not depend on font
glyph coverage. The original SVG/PNG application icon is embedded in the native
window; provenance is recorded in [ATTRIBUTION.md](ATTRIBUTION.md).

For a Linux desktop installation, install the binary on your PATH, copy
`assets/icons/textcraft.svg` to
`~/.local/share/icons/hicolor/scalable/apps/textcraft.svg`, and copy
`packaging/textcraft.desktop` to `~/.local/share/applications/`. The project
does not install or change desktop files automatically.

## Validation and limits

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p textcraft-cli --no-default-features
```

Core tests cover Unicode, history boundaries, saved-state tracking, statistics,
atomic save behavior, invalid inputs, and file failures. CLI integration tests
exercise the real executable with display environment variables removed.
UI tests feed Unicode text and shortcut events through the actual egui widget,
including restoring editor focus after cancelling the unsaved-changes dialog.
They also verify EN/RU, dark/light appearance, view settings and ribbon visibility.
MCP tests launch the real CLI, negotiate initialization, inspect schemas, edit
Unicode text, undo/redo, save, and verify that failures preserve the session.

The editor keeps the document in memory as a rope; it is not a disk-backed editor.
Large documents use virtual layout, including single-line files. Initial loading,
full replacement/search and rebuilding wrap indices remain proportional to file
size. Characters count Unicode scalars; words are
whitespace-delimited. An empty document has one line;
a trailing newline starts another line. Existing line endings are preserved
by headless commands unless the command explicitly changes them.
Files must be UTF-8; there is no encoding conversion. External file changes are
not monitored. View preferences and history are session-local.
