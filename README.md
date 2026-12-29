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
- Compatible with [Windows binary plugins](docs/PLUGINS.md), which run in a separate process so they cannot take your documents down

## Build

```sh
cargo run --release -p bytepad
```

On Linux you need the development packages of `libxkbcommon` and `wayland`.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Language definitions](docs/LANGUAGES.md)
- [Plugins](docs/PLUGINS.md)
