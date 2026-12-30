# BytePad

A fast, modern text and source code editor for Linux, Windows and macOS, written in Rust.

**[Website](https://meserico.github.io/bytepad/)**

> [!WARNING]
> BytePad is still in development. Expect bugs and changes, keep a copy of important files, and report the problems you find. There is no released version yet: build it from the source code as described below.

BytePad is developed with [Claude](https://claude.com/claude-code), the AI model by Anthropic.

## Highlights

- 186 languages with highlighting, folding, completion and a function list, plus [your own languages](docs/LANGUAGES.md)
- 38 interface languages
- Multiple carets, column editing, macros, bookmarks, change history, split view, document map
- Find and replace with regular expressions, in the document, in all open documents or in whole folders
- More than 50 text encodings, all line ending styles
- Unsaved work is kept between sessions
- Light and dark themes with a style configurator, configurable shortcuts and a command palette
- 30 included [plugins](docs/PLUGINS.md), off until you want them: compare, XML, JSON, CSV, SQL, snippets and more
- Your own plugins in a single file for every platform, sandboxed and with explicit permissions

## Build and run

You need Rust 1.95 or later and Python 3.11 or later. On Linux also install the development packages of `libxkbcommon` and `wayland`.

Everything goes through `pad-cmd.py`. Run it without arguments for a menu, or with `--help`.

| Command | What it does |
| --- | --- |
| `./pad-cmd.py run [files]` | Builds and starts the app |
| `./pad-cmd.py build [--release]` | Debug or release build |
| `./pad-cmd.py test [name]` | Runs the tests |
| `./pad-cmd.py check` | Format, lints and tests, exactly like CI |
| `./pad-cmd.py plugins` | Builds the plugins shipped with the app |
| `./pad-cmd.py site` | Builds the website in `site/_site` |
| `./pad-cmd.py clean [--all]` | Frees disk space |

On Windows use `python pad-cmd.py`.

## Packages and releases

`./pad-cmd.py package` builds the package for the current system, and `./pad-cmd.py smoke-test` tries it.

| System | Package | Needs |
| --- | --- | --- |
| Linux x86_64 and aarch64 | AppImage with its `.zsync` file, for systems with glibc 2.35 or later | podman or docker |
| Windows x64 | Installer | NSIS (`choco install nsis`) |
| macOS Apple silicon and Intel | `.dmg` | Xcode command line tools |

On Linux make the AppImage executable and open it: `chmod +x BytePad-*.AppImage`.

```sh
./pad-cmd.py bump minor --push   # new version, commit, tag and push
./pad-cmd.py release             # wait for the packages, then publish
```

The `vX.Y.Z` tag makes GitHub Actions (`.github/workflows/release.yml`) test and build every package, write their checksums and draft a release. Nothing is public until `release` confirms it.

The workflow signs the macOS packages with the Developer ID certificate and has Apple notarize them. It reads the organization secrets `APPLE_CERTIFICATE_P12`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_ID` and `APPLE_BYTEPAD_PASSWORD`, and fails without them. On a Mac, `package` does the same when the keychain has the certificate and `APPLE_ID` and `APPLE_PASSWORD` are set; otherwise the app is signed for that Mac only. `BYTEPAD_TEAM_ID` chooses among several certificates.

The Windows installer is not signed: the first start asks for a confirmation.

## Known limits

- Interface text in Arabic, Hebrew and Persian reads correctly, but the window layout is not mirrored and the editor area shows right-to-left words in logical order.
- Printing opens the document in the web browser, ready to print.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Language definitions](docs/LANGUAGES.md)
- [Plugins](docs/PLUGINS.md)
- [Work log](docs/WORKLOG.md)

## License

[GPL-3.0-or-later](LICENSE). The bundled fonts keep their own license, the SIL Open Font License.
