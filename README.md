# BytePad

A fast, modern text and source code editor for Linux, Windows and macOS, written in Rust.

## Highlights

- 186 languages with highlighting, folding, completion and a function list, plus [your own languages](docs/LANGUAGES.md)
- 38 interface languages
- Multiple carets, column editing, macros, bookmarks, change history, split view, document map
- Find and replace with regular expressions, in the document, in all open documents or in whole folders
- More than 50 text encodings, all line ending styles
- Unsaved work is kept between sessions
- Light and dark themes with a style configurator, configurable shortcuts and a command palette
- [Plugins](docs/PLUGINS.md) in a single file for every platform, sandboxed and with explicit permissions

## Build

```sh
cargo run --release -p bytepad
```

On Linux you need the development packages of `libxkbcommon` and `wayland`.

## Known limits

- Interface text in Arabic, Hebrew and Persian reads correctly, but the window layout is not mirrored and the editor area shows right-to-left words in logical order.
- Printing opens the document in the web browser, ready to print.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Language definitions](docs/LANGUAGES.md)
- [Plugins](docs/PLUGINS.md)
