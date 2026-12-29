# Plugins

A BytePad plugin is a small WebAssembly module. The same file runs on Windows, macOS and Linux, inside a sandbox: it can only do what BytePad offers, and a plugin that fails or never ends is stopped without touching your documents.

Plugins can add commands with shortcuts, react to events, read and edit any open document, select, mark and bookmark text, run editor commands, store their own data and show panels.

## Included plugins

BytePad ships with a set of plugins in the read-only `plugins` folder of the package. They are off until you turn them on in *Plugins → Plugin manager*, use no memory while off, cannot be removed, and are updated together with BytePad. A plugin you install with the same `id` takes the place of the included one.

## Install

Choose *Plugins → Plugin manager → Install plugin* and pick the `plugin.toml` of the plugin. BytePad shows the permissions it asks for before installing. You can also copy its folder into the plugins folder.

## Write one in Rust

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
bytepad-plugin = { git = "https://github.com/meserico/bytepad" }
```

```rust
use bytepad_plugin::{Editor, Error, Event, Plugin, register};

#[derive(Default)]
struct Shout;

register!(Shout);

impl Plugin for Shout {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        if let Event::Command { id } = event
            && id == "shout"
        {
            editor.replace_selections(editor.active()?, |text| text.to_uppercase())?;
        }
        Ok(())
    }
}
```

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

Put the module next to its manifest, `plugin.toml`:

```toml
id = "shout"
name = "Shout"
version = "1.0.0"
api = 1
description = "Turns the selection into capitals."
module = "shout.wasm"
permissions = []
events = []

[[commands]]
id = "shout"
title = "Shout"
shortcut = "Ctrl+Alt+U"
```

[`plugins/text-tools`](../plugins/text-tools) is a small complete example with commands, a panel, stored data and an action before saving. [`plugins/compare`](../plugins/compare) shows dialogs, decorations and two documents side by side.

## Texts

Put the texts of the plugin in `locales/<code>.lang` next to the manifest, one `key = text` per line. `en.lang` is the fallback.

```
name = Shout
description = Turns the selection into capitals.
cmd.shout = Shout
done = Changed: {count}
```

`name`, `description` and `cmd.<command id>` are used by the menus and the plugin manager. The plugin reads any key with `editor.tr("key")` and `editor.tr_with("done", &[("count", &3)])`.

## Interface

- **Panels**: `show_panel` replaces the content of a side panel. Each change of a widget arrives as `Event::Panel`.
- **Dialogs**: `show_dialog` opens a dialog. When the user confirms, all the values arrive in one `Event::Dialog`, read with `text_value`, `checked_value` and `selected_value`.
- **Widgets**: headings, labels, code, buttons, inputs, text areas, checkboxes, choices, lists, trees, tables and rows.
- **Decorations**: `decorate` colors lines and ranges, shows color samples under the text and adds blank rows that keep two documents aligned. Each call replaces the previous decorations of the plugin in that document. Send them again after `text_changed`.

## Manifest

| Field | Meaning |
| --- | --- |
| `id` | Lowercase letters, digits, `-` and `_`. Unique |
| `api` | Version of the plugin interface, now `1` |
| `module` | File name of the module, `plugin.wasm` by default |
| `permissions` | `files` (read, write, list and open files) and `clipboard`. Everything else needs no permission |
| `events` | Events the plugin wants. A plugin without events is loaded only when one of its commands runs |
| `commands` | Menu entries: `id`, optional `shortcut`, and `title` unless it comes from the texts |

Events: `startup`, `document_opened`, `document_activated`, `document_closed`, `before_save`, `document_saved`, `language_changed`, `text_changed`, `selection_changed`, `character_typed`, `tab_pressed`, `theme_changed`. When a plugin uses the Tab key itself it calls `editor.consume()`. `text_changed` and `selection_changed` arrive shortly after the user pauses. Edits a plugin makes do not trigger them for that plugin again.

## Rules

- Positions are UTF-8 byte offsets, lines start at 0. Positions outside the text or inside a character are moved to a valid one.
- All edits made while handling one event are a single undo step.
- Several edits in one call use positions of the text before the call.
- An error returned from `on_event` is shown to the user and the plugin keeps running. A crash, too much memory (256 MB) or too much time (about one second for an event, five for a command) stops it until plugins are restarted. Check the size of the text first and return a clear error.
- Plugins cannot reach the network or start programs.

## Other languages

Any language that compiles to WebAssembly works. The module exports `memory` and two functions:

| Export | Meaning |
| --- | --- |
| `bytepad_alloc(length: i32) -> i32` | Returns a buffer. BytePad fills it and the module owns it afterwards |
| `bytepad_event(pointer: i32, length: i32) -> i64` | Receives an event as JSON. Returns 0, or an error message packed as `pointer << 32 \| length` |

It imports one function, `bytepad.request(pointer: i32, length: i32) -> i64`, which takes a request as JSON and returns the response packed the same way. The JSON shapes are the `Event`, `Request` and `Response` types in [`crates/bytepad-plugin/src/protocol.rs`](../crates/bytepad-plugin/src/protocol.rs).
