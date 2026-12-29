# Plugins
BytePad runs binary Windows editor plugins in a separate process, `bytepad-plugin-host`. The host owns the windows the plugins expect, loads the libraries and forwards their messages to BytePad over standard input and output. A plugin that crashes ends the host, never the editor.

## Folder layout
```
<plugins>/<Name>/<Name>.dll
```
A library loads when its machine type matches the host and it exports `isUnicode`, `setInfo`, `getName`, `beNotified`, `messageProc` and `getFuncsArray`. Every rejected library is reported with a `LoadFailure` value that the application translates.

On Linux and macOS, `HostConfig::launcher` names the Wine executable. Unix paths are presented to plugins as `Z:\…` and converted back.

## Pieces
| Piece | Role |
| --- | --- |
| `PluginClient` | Lives in BytePad. Non-blocking proxy for the host, polled once per frame |
| `Adapter` | Turns native messages into `EditorPort` calls. Platform independent |
| `EditorPort` | `TextPort`, `ViewPort` and `WorkspacePort`, implemented by the application |
| `bytepad-plugin-host` | Marshals pointers, owns windows, menus and floating panels |
| `bytepad-plugin-sample` | Test plugin that the Windows end-to-end test loads |

## Rules for `EditorPort`
- Positions are UTF-8 byte offsets. The adapter clamps every value a plugin sends and only passes offsets on character boundaries.
- A selection is `(anchor, caret)`. There is always at least one.
- `replace` moves the selections through the edit. Text inserted exactly at a caret leaves that caret before the text.
- Changes made between `begin_undo` and `end_undo` are one undo step. Calls nest.
- `take_notifications` returns the notifications that the last call caused. They reach the plugin before the call returns, as native plugins expect.
- `BufferId` values are never zero and should stay below 2^32 so that 32-bit hosts can carry them.
- Colors are `0x00BBGGRR`.

## Rules for the application
- Call `poll` every frame. It answers pending requests within the budget and never waits for an idle plugin. The `wake` callback asks for a new frame when a message arrives.
- Report every text change with `EditorNotification::Modified`, including changes a plugin made. Cached text is invalidated by that notification.
- `notify` returns a ticket for notifications that plugins may act on, such as `FileBeforeSave`. Continue the operation after `PluginEvent::NotificationHandled`, or after a timeout.
- `Crashed` names the plugin that was loading or running a command. Add it to `HostConfig::disabled` before starting the host again.

## Protocol
Any executable can take the place of the host: set `HostConfig::host` to it and leave `launcher` empty. The protocol version is 1.

A frame is a little-endian `u32` length followed by that many bytes, at most 2^30. The first byte of the payload is the message tag. Values use these encodings:

| Type | Encoding |
| --- | --- |
| `flag`, `byte` | One byte. A flag is 0 or 1 |
| `uint` | LEB128 |
| `int` | Zigzag, then LEB128 |
| `blob`, `text` | `uint` length and bytes. Text is UTF-8 |
| `list<T>` | `uint` count and the items |
| `option<T>` | `flag`, then the value when the flag is 1 |

### Host to BytePad
| Tag | Message | Fields |
| --- | --- | --- |
| 1 | Hello | `uint` protocol version, `uint` machine type |
| 2 | Loading | `text` file |
| 3 | Loaded | `text` file, `text` name, `option<text>` version, `list<command>` |
| 4 | LoadFailed | `text` file, failure |
| 5 | Ready | |
| 6 | Request | `uint` id, request |
| 7 | MenuChecked | `int` command, `flag` checked |
| 8 | CommandDone | `int` command |
| 9 | NotificationDone | `uint` ticket |
| 10 | ShortcutRemoved | `int` command |

- **command**: `int` id, `text` name, `option<flag ctrl, flag alt, flag shift, byte key>`, `flag` checked, `flag` separator.
- **failure**: `byte` kind. 0 not a library; 1 wrong architecture, `uint` expected and `uint` found; 2 system error, `uint` code; 3 not Unicode; 4 missing export, `text` name; 5 no commands.
- **request**: `byte` target (0 application, 1 main view, 2 second view), `uint` message, `int` wparam, `int` lparam, `int` range start, `int` range end, `blob` text, `list<blob>` extra.

### BytePad to host
| Tag | Message | Fields |
| --- | --- | --- |
| 1 | Configure | `text` plugins folder, `text` locale, `flag` dark, `list<text>` disabled files |
| 2 | Reply | `uint` id, `int` value, `int` range start, `int` range end, `blob` data, `list<blob>` items |
| 3 | RunCommand | `int` command |
| 4 | Notify | `uint` ticket, notification |
| 5 | Shutdown | |

- **notification**: `byte` source (0 application, 1 main view, 2 second view, 3 buffer), `uint` code, `uint` id, `uint` origin, then `int` position, length, lines added, line, character, modifiers, modification type, updated flags, list type, margin, then `option<blob>` text.

`Configure` is always the first message. The host answers with `Hello`, then one result per plugin, then `Ready`. Requests may be sent at any time after that. While a request waits for its reply, notifications can arrive and must be handled first; replies carry the id of their request and may arrive out of order when requests nest. A non-zero ticket must be answered with `NotificationDone`.

Editor requests use the Scintilla message numbers with pointers replaced by the `text`, `range` and `data` fields. An output string is returned in `data` when `lparam` is not zero. The full mapping is in `marshal.rs`.

## Limits
- Plugins cannot create extra editor controls, provide lexers, draw in the editor or add toolbar buttons.
- Panels are floating tool windows.
- Regular expressions have no look-around or back-references inside the pattern.
- Plugins that subclass the editor window to watch the keyboard or the mouse receive no input events.
- All plugins share one host process.
- Messages without an implementation return 0 and are listed by `PluginClient::unknown_messages`.
