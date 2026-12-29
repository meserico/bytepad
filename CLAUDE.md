# BytePad

A fast, lightweight, multi-platform text and source code editor written in Rust (Linux, Windows, macOS).

## Hard rules

1. Watch RAM and disk. Prefer lazy loading, sharing and streaming. Never add a heavy dependency when a small one or the standard library is enough. Temporary files go under `$TMPDIR` (`/var/tmp`), never `/tmp`.
2. At most 3 agents in parallel.
3. Use the design patterns from <https://refactoring.guru/design-patterns/rust> where they help (see the map in `docs/ARCHITECTURE.md`).
4. Prefer refactoring over small spot fixes that dirty the code. Fix root causes.
5. Every user-visible string goes through `bytepad-i18n` and is translated into every supported language in the same commit. Tests fail on a missing key.
6. Commit and push often.
7. Commits, documentation and identifiers are written in English.
8. No comments in code unless strictly necessary (`SAFETY:` notes on `unsafe` blocks are necessary).
9. All code and data are original. Never copy code or data files from another editor, and never name another editor as inspiration in code, documentation or commits.
10. The app runs on Windows, macOS and Linux. Platform-specific code stays behind small, isolated modules with a working fallback.
11. The window has no operating system frame. BytePad draws its own title bar, window buttons, resize edges, border and rounded corners on every platform.
12. The interface must look modern and polished: design tokens instead of hard-coded colors or sizes, vector icons, consistent spacing, light and dark themes.

## Layout

| Crate | Role |
| --- | --- |
| `bytepad-core` | UI-free editing engine: text, selections, undo, encodings, search, line operations, sessions, settings |
| `bytepad-syntax` | Language definitions, highlighting, folding, completion words, symbols, user languages |
| `bytepad-i18n` | Message catalogs and lookup |
| `bytepad-plugin-api` | Plugin wire protocol, editor port, native-message adapter |
| `bytepad-plugin-host` | Separate Windows process that loads binary plugins |
| `bytepad-plugin-sample` | Tiny binary plugin used by the host tests |
| `bytepad` | The desktop application (egui) |

## Commands

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo check --target x86_64-pc-windows-gnu -p bytepad-plugin-host
cargo run -p bytepad
```
