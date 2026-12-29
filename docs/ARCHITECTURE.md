# Architecture

The UI depends on the engine crates; the engine crates never depend on the UI.

```
bytepad (egui) ──> bytepad-core
       ├─────────> bytepad-syntax
       ├─────────> bytepad-i18n
       └─────────> bytepad-plugin-api <══ pipe ══> bytepad-plugin-host (Windows process) ──> plugin DLLs
```

## Text model

Text is a rope indexed by `char`. Every edit is a `Transaction`: a sorted list of non-overlapping replacements that knows how to apply itself, invert itself and map positions. Undo, multi-caret editing, bookmarks, marks and the second view are all built on that one type.

## Highlighting

Highlighting is line based. The lexer turns a line and an entry state into spans and an exit state. States are interned to a `u32`, so the cache costs four bytes per line, and only the lines above the viewport need to be lexed.

## Plugins

Binary plugins expect to live inside a Windows process and to talk to an editor control through window messages. They run in `bytepad-plugin-host`, a small separate process that owns the windows they need and forwards messages over a pipe. A crashing plugin cannot take the editor or unsaved text down. On Linux and macOS the same host can run through Wine.

## Design patterns

| Pattern | Where |
| --- | --- |
| Command | `Command` identifiers, shortcuts, menus, toolbar and macros share one dispatch path |
| Memento | Undo history, session snapshots |
| Strategy | Search modes, line sort orders, lexers |
| State | Lexer state, macro recorder |
| Adapter | Plugin messages to `EditorPort`, imported user languages |
| Facade | `Document`, `LanguageRegistry` |
| Flyweight | Interned lexer states, shared language definitions, message catalogs |
| Factory Method | Lexer creation from a language definition |
| Proxy | Plugin client standing in for the remote host |
| Observer | Editor events forwarded to plugins |
| Prototype | New user languages cloned from an existing definition |
| Chain of Responsibility | Language detection: file name, extension, first line |
| Mediator | The application object coordinates panels, dialogs and documents |
