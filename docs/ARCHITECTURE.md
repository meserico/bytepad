# Architecture

The UI depends on the engine crates; the engine crates never depend on the UI.

```
bytepad (egui) ──> bytepad-core
       ├─────────> bytepad-syntax
       ├─────────> bytepad-i18n
       └─────────> bytepad-plugin-runtime ──> plugin.wasm (sandbox, built with bytepad-plugin)
```

## Text model

Text is a rope indexed by `char`. Every edit is a `Transaction`: a sorted list of non-overlapping replacements that knows how to apply itself, invert itself and map positions. Undo, multi-caret editing, bookmarks, marks and the second view are all built on that one type.

## Highlighting

Highlighting is line based. The lexer turns a line and an entry state into spans and an exit state. States are interned to a `u32`, so the cache costs four bytes per line, and only the lines above the viewport need to be lexed.

## Plugins

Plugins are WebAssembly modules run by an interpreter inside BytePad. The only door out of the sandbox is one function that carries a request. Calling it suspends the plugin; the runtime checks the permission, asks the application, which implements the `Host` trait, and resumes the plugin with the answer. No reference to the editor is ever held by plugin code, so there is no locking and no `unsafe` on the host side. Modules are compiled lazily and only when an event or command needs them. See [PLUGINS.md](PLUGINS.md).

## Design patterns

| Pattern | Where |
| --- | --- |
| Command | `Command` identifiers, shortcuts, menus, toolbar and macros share one dispatch path |
| Memento | Undo history, session snapshots |
| Strategy | Search modes, line sort orders, lexers |
| State | Lexer state, macro recorder |
| Adapter | Plugin requests to editor operations, imported user languages |
| Facade | `Document`, `LanguageRegistry` |
| Flyweight | Interned lexer states, shared language definitions, message catalogs |
| Factory Method | Lexer creation from a language definition |
| Proxy | `Editor` in the plugin SDK stands in for the real editor |
| Observer | Plugins subscribe to editor events in their manifest |
| Prototype | New user languages cloned from an existing definition |
| Chain of Responsibility | Language detection: file name, extension, first line |
| Mediator | The application object coordinates panels, dialogs and documents |
