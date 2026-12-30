# Work log

What was done and what comes next. Update it in the same commit as the work: move finished items from *Next* to *Done*, newest first, and write down decisions, checks and open doubts.

## Next

### Now
- [ ] Replace the generic side picture of the Windows installer.
- [ ] Fix what comes out of the user's local test of the app.

### To check on real computers, and catalog (only when the user asks)
- [ ] Use the app on a Windows computer with a real graphics card. So far it was used in a virtual machine without one.
- [ ] Use the app on a real Mac. So far it was only started from the `.dmg` on the build machines, where the window looks right.
- [ ] Submit the x86_64 AppImage to the AppImageHub catalog. It needs a public repository, a public release and the screenshot in `docs/screenshots/main.png`.

### Known gaps
- [ ] Window position on Wayland: the protocol does not allow it.
- [ ] Have native speakers review the translations.
- [ ] Mirror the window layout for right-to-left languages and order right-to-left text in the editor area.
- [ ] Shadow on X11: it depends on the window manager.
- [ ] Shadow of a window tiled to half of the screen: may cover the edge of the window next to it, not tried.
- [ ] The Windows installer is not signed.

### Ideas, not decided
- Spell checker: dictionaries are large and have their own licenses.
- Hexadecimal editor: needs its own view inside the app.
- Network access or starting programs from plugins: refused for now, the sandbox is a protection.

## Done
### 2026-12-30
**Release 0.1.2**
- Asked for by the user. It takes the place of 0.1.1, which was tagged but never published because it did not start on Windows without a full graphics driver. Its draft is deleted, the tag stays.
- Published after workflow 52737630581 passed for all five packages; the Intel Mac job needed two more runs because GitHub had no free Mac. Links and checksums are right and the website offers 0.1.2.

**BytePad did not start on Windows without a full graphics driver**
- Found by installing the 0.1.1 package in a Windows 11 virtual machine: `egui_glow requires opengl 2.0+`, and the app ended without a word. The 0.1.0 release, since deleted, draws in the same way. The installer pages are right and in Italian.
- On Windows the interface is now drawn with DirectX 12 (`wgpu`), which has a software fallback in the system. Linux and macOS keep OpenGL. If the graphics cannot start, Windows shows the error.
- Seen in the virtual machine with that build: the app starts, and position, size and maximized state come back. Two defects fixed after it: white pixels around the rounded corners, and a tiny window after closing it while minimized. The next build (workflow 52733505269) passes every case there: moved, maximized, closed while minimized, monitor gone, dragged and resized with the mouse, clean corners.
- `pad-cmd.py smoke-test` on Windows now opens the window: before, it only ran `--version`, so the release workflow could not notice.

**No more CI at every push (user request)**
- Removed the CI workflow. `pad-cmd.py check` runs locally before a push, and the release workflow still runs the tests on Linux, Windows and macOS before it builds the packages.

**The window comes back where it was (user request, after 0.1.0)**
- Size, position and the maximized or full screen state are kept in `window.ron` in the data folder, written on exit and at most 5 seconds after a change. Uses the `persistence` feature of `eframe`, which also handles monitors that are gone. A second window started with `--new-window` opens there too but does not change what is kept.
- The interface scale is now set before the window is created, otherwise the window would shrink or grow at every start. A window closed while minimized keeps its last real place.
- On Wayland programs can neither read nor choose their position: only size and state come back, the desktop decides the place.
- Tried on virtual screens: X11 at 100% and 150% scale (moved, resized, closed, reopened twice) and Wayland (size, maximized). Windows: see above. Not tried on macOS.

**First release, 0.1.0**
- Asked for by the user. Tag `v0.1.0`, packages built by the release workflow, published with `pad-cmd.py release`. The website has a button for every package, and `pad-cmd.py release` publishes it again so that the links follow the version.
- The user had the 0.1.0 release deleted on 2026-12-30, after 0.1.2 replaced it. The tag `v0.1.0` stays.
- GitHub had no free Mac for a while and cancelled the macOS jobs after 15 minutes in the queue. `gh run rerun <id> --failed` is enough: no new tag is needed.
- Checked after publishing: every link answers, the checksums match, the x86_64 AppImage starts.

**Signed and notarized macOS packages**
- `pad-cmd.py package` signs the app with the hardened runtime, signs the `.dmg`, has Apple notarize it and staples the ticket. No entitlements are needed: plugins are interpreted. In the workflow a missing certificate or a refusal is an error.
- `pad-cmd.py smoke-test` works on macOS too: it mounts the image, copies the app, checks the notarization, starts the app and takes a picture of the screen.
- Removed the unused dependency `getrandom`.
- Release workflow 52675555597 (commit `cf61d38`, no tag, no release): all five packages pass, both `.dmg` files are accepted by Apple and the app starts from them on Apple silicon and as an Intel program.


### 2026-12-29
**Every plugin looked at on screen**
- All 30 plugins were started in Italian on a virtual screen with a fitting document, at least one main command each, in a light or a dark theme. None failed.
- Dialogs of plugins did not put the caret in their first field: it had to be clicked before typing. Now it is ready, with the proposed text selected.
- The horizontal scroll bar stayed after long lines became short, for example after formatting SQL or XML.
- Table columns in the side panel are measured on the real text, so small tables are no longer cut.
- "Plain text" was not translated for `.txt` files and appeared twice in the language menu.

**Website and public repository**
- The user made the repository public. It has a description on GitHub.
- Website in `site/`, built by `pad-cmd.py site` and published on <https://meserico.github.io/bytepad/> by `pages.yml`, in English, Italian, German, Spanish and French. Themes, languages, plugins and interface languages are read from the sources, so they stay right by themselves. The screenshots are real ones of the app; no outside service is contacted.
- The footer links to <https://meserico.github.io/>, and that page has a card for BytePad.
- Website and README say that BytePad is still in development and that it is developed with Claude.

**Dialogs off center (user report)**
- The position was computed only the first time a dialog opened, so enlarging the window left it to one side. Dialogs are now centered each time they open and when the window changes size; one moved by hand stays there until it is closed. Find keeps its place near the top and where it was dragged, and is centered sideways when the window changes size.


**Windows build with plugins**
- Eight plugin tests failed on Windows because they expected `\n` in new documents, where the default there is `\r\n`. The tests now set the line ending; the plugins were right.
- A file without line breaks now takes the line ending chosen in the preferences instead of the one of the system.
- A failed package no longer cancels the packages of the other systems.
- Second run passed (release workflow 52526795120, commit `05b9d5f`): both AppImages open their window without network, the Windows installer installs, starts and removes the app, both `.dmg` files are built. CI passes on Linux and Windows.

**Included plugins**
- 30 plugins shipped with the app, off by default, not removable, translated into 38 languages.
- Plugin interface: dialogs, trees, tables, line and color decorations, aligned side by side view, localized texts, use of the Tab key.
- Plugin manager with search, switches and separate sections for included and installed plugins.
- Interpreter about three times faster; commands get more compute time than events. Plugins tried with documents up to 4 MB.
- Checks: 331 tests, format and lints pass; AppImage smoke test passes.

**Look**
- New icon: a green and blue "b", chosen by the user among several proposals.
- Window shadow on Wayland, drawn outside the window so its size and clicks do not change.
- Menus stay below the bar, fit their text and scroll when the window is short.

**Packages**
- `pad-cmd.py` for builds, tests, packages and releases, used locally and by the workflows.
- AppImage for x86_64 and aarch64, built on Ubuntu 22.04 (glibc 2.35) and started without network in a minimal container. It prefers the keyboard libraries of the system, since the older bundled ones reject recent compose files.
- Windows installer in 37 languages, `.dmg` for both Mac architectures.
- License: GPL-3.0-or-later. Application id: `com.meserico.bytepad`.

**Plugin system**
- Support for Windows binary plugins was written, then dropped at the user's request: too complex and not portable.
- Replaced by WebAssembly plugins: one file for every system, sandboxed, explicit permissions, time and memory limits.

**Editor**
- Editing engine, 186 languages, desktop application with its own window frame, 38 interface languages.
- Fixed: shortcuts typing text, parallel instances overwriting the session, dialogs going behind the backdrop, word order of right-to-left messages.
