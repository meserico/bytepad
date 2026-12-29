# Plugins

A BytePad plugin is a small WebAssembly module. The same file runs on Windows, macOS and Linux, inside a sandbox: it can only do what BytePad offers, and a plugin that fails or never ends is stopped without touching your documents.

Plugins can add commands with shortcuts, react to events, read and edit any open document, select, mark and bookmark text, run editor commands, store their own data and show panels.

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
[commands.titles]
it = "Grida"
```

[`plugins/text-tools`](../plugins/text-tools) is a complete example with commands, a panel, stored data and an action before saving.

## Manifest

| Field | Meaning |
| --- | --- |
| `id` | Lowercase letters, digits and `-`. Unique |
| `api` | Version of the plugin interface, now `1` |
| `module` | File name of the module, `plugin.wasm` by default |
| `permissions` | `files` (read, write, list and open files) and `clipboard`. Everything else needs no permission |
| `events` | Events the plugin wants. A plugin without events is loaded only when one of its commands runs |
| `commands` | Menu entries. `titles` holds translations by language code |

Events: `startup`, `document_opened`, `document_activated`, `document_closed`, `before_save`, `document_saved`, `language_changed`, `text_changed`, `selection_changed`, `character_typed`, `theme_changed`. `text_changed` and `selection_changed` arrive shortly after the user pauses. Edits a plugin makes do not trigger them for that plugin again.

## Rules

- Positions are UTF-8 byte offsets, lines start at 0. Positions outside the text or inside a character are moved to a valid one.
- All edits made while handling one event are a single undo step.
- Several edits in one call use positions of the text before the call.
- An error returned from `on_event` is shown to the user and the plugin keeps running. A crash, too much memory (256 MB) or too much time stops it until plugins are restarted.
- Plugins cannot reach the network or start programs.

## Other languages

Any language that compiles to WebAssembly works. The module exports `memory` and two functions:

| Export | Meaning |
| --- | --- |
| `bytepad_alloc(length: i32) -> i32` | Returns a buffer. BytePad fills it and the module owns it afterwards |
| `bytepad_event(pointer: i32, length: i32) -> i64` | Receives an event as JSON. Returns 0, or an error message packed as `pointer << 32 \| length` |

It imports one function, `bytepad.request(pointer: i32, length: i32) -> i64`, which takes a request as JSON and returns the response packed the same way. The JSON shapes are the `Event`, `Request` and `Response` types in [`crates/bytepad-plugin/src/protocol.rs`](../crates/bytepad-plugin/src/protocol.rs).
