use super::{Adapter, done, flag, value};
use crate::client::PluginEvent;
use crate::commands::HostCommand;
use crate::host_messages as msg;
use crate::languages::Language;
use crate::paths::{self, file_name};
use crate::port::{EditorPort, Panel};
use crate::protocol::{Reply, Request};
use crate::types::{BufferId, BufferInfo, Encoding, Eol, StatusField, ViewId};

const COMPATIBILITY_VERSION: (i64, i64) = (8, 991);
const MAX_QUERY_TEXT: usize = 2047;
const UTF8_CODE_PAGE: i64 = 65001;

const LIGHT_PALETTE: [u32; 12] = [
    0xf5f5f5, 0xffffff, 0xe6d8cc, 0xfafafa, 0x3030c0, 0x202020, 0x505050, 0x909090, 0xb05010,
    0xb0b0b0, 0x606060, 0xd0d0d0,
];
const DARK_PALETTE: [u32; 12] = [
    0x262220, 0x343030, 0x4c4644, 0x1e1a18, 0x2020a0, 0xe0e0e0, 0xb8b8b8, 0x7c7c7c, 0xffb060,
    0x605a58, 0x989290, 0x444040,
];

impl Adapter {
    pub(super) fn host_message(
        &mut self,
        port: &mut dyn EditorPort,
        request: &Request,
    ) -> Option<Reply> {
        self.query(port, request)
            .or_else(|| self.buffer_message(port, request))
            .or_else(|| self.environment(port, request))
            .or_else(|| self.panel_message(port, request))
            .or_else(|| {
                let reply = self.action(port, request);
                self.touch();
                reply
            })
    }

    fn query(&self, port: &mut dyn EditorPort, request: &Request) -> Option<Reply> {
        let view = port.active_view();
        let path = || self.buffer_path(port, port.active_buffer());
        let caret = || {
            let selections = port.selections(view);
            let main = port.main_selection(view);
            let (anchor, caret) = selections.get(main).copied().unwrap_or_default();
            (anchor, caret)
        };
        let line_of = |position| port.line_from_position(view, position);
        let line_text = |line| {
            port.text(
                view,
                port.position_from_line(view, line)..port.line_end_position(view, line),
            )
        };
        let text = match request.message {
            msg::GET_FULL_CURRENT_PATH => path(),
            msg::GET_CURRENT_DIRECTORY => paths::directory(&path()).to_owned(),
            msg::GET_FILE_NAME => file_name(&path()).to_owned(),
            msg::GET_NAME_PART => paths::stem(&path()).to_owned(),
            msg::GET_EXTENSION => paths::extension(&path()).to_owned(),
            msg::GET_APP_FULL_PATH => self.config.paths.to_plugin(&self.config.app_path),
            msg::GET_APP_DIRECTORY => {
                paths::directory(&self.config.paths.to_plugin(&self.config.app_path)).to_owned()
            }
            msg::GET_CURRENT_WORD => {
                let (anchor, caret) = caret();
                if anchor == caret {
                    let line = line_of(caret);
                    let offset = caret - port.position_from_line(view, line);
                    token_at(&line_text(line), offset, |c| {
                        c.is_alphanumeric() || c == '_'
                    })
                } else {
                    let start = anchor.min(caret);
                    let limit = port.floor_boundary(view, start + MAX_QUERY_TEXT);
                    port.text(view, start..anchor.max(caret).min(limit))
                }
            }
            msg::GET_FILE_NAME_AT_CURSOR => {
                let caret = caret().1;
                let line = line_of(caret);
                let offset = caret - port.position_from_line(view, line);
                token_at(&line_text(line), offset, |c| {
                    !c.is_whitespace() && !matches!(c, '"' | '\'' | '<' | '>' | '|' | '*' | '?')
                })
            }
            msg::GET_CURRENT_LINE_TEXT => line_text(line_of(caret().1)),
            msg::GET_CURRENT_LINE => return value(line_of(caret().1)),
            msg::GET_CURRENT_COLUMN => {
                let caret = caret().1;
                let start = port.position_from_line(view, line_of(caret));
                let tab = port.tab_width(view).max(1);
                let column = port
                    .text(view, start..caret)
                    .chars()
                    .fold(0, |column, c| match c {
                        '\t' => (column / tab + 1) * tab,
                        _ => column + 1,
                    });
                return value(column);
            }
            _ => return None,
        };
        let text: String = text.chars().take(MAX_QUERY_TEXT).collect();
        Some(Reply {
            value: 1,
            data: text.into_bytes(),
            ..Reply::default()
        })
    }

    fn buffer_message(&mut self, port: &mut dyn EditorPort, request: &Request) -> Option<Reply> {
        let (w, l) = (request.wparam, request.lparam);
        let id = BufferId(w as u64);
        let info = |port: &dyn EditorPort| port.buffer_info(id);
        match request.message {
            msg::GET_CURRENT_VIEW => value(port.active_view().index()),
            msg::GET_CURRENT_EDITOR => written(port.active_view().index() as i64),
            msg::GET_CURRENT_LANGUAGE => written(active_info(port).language.code()),
            msg::GET_CURRENT_BUFFER_ID => value(port.active_buffer().0 as i64),
            msg::GET_OPEN_FILE_COUNT => {
                let count = |view| port.buffers(view).len();
                value(match l {
                    0 => count(ViewId::Main) + count(ViewId::Second),
                    1 => count(ViewId::Main),
                    2 => count(ViewId::Second),
                    _ => 0,
                })
            }
            msg::GET_OPEN_FILE_NAMES
            | msg::GET_OPEN_FILE_NAMES_MAIN
            | msg::GET_OPEN_FILE_NAMES_SECOND => {
                let limit = usize::try_from(l).unwrap_or(0);
                let items: Vec<Vec<u8>> = ViewId::ALL
                    .into_iter()
                    .filter(|&view| match request.message {
                        msg::GET_OPEN_FILE_NAMES_MAIN => view == ViewId::Main,
                        msg::GET_OPEN_FILE_NAMES_SECOND => view == ViewId::Second,
                        _ => true,
                    })
                    .flat_map(|view| port.buffers(view))
                    .take(limit)
                    .map(|id| self.buffer_path(port, id).into_bytes())
                    .collect();
                Some(Reply {
                    value: items.len() as i64,
                    items,
                    ..Reply::default()
                })
            }
            msg::GET_CURRENT_DOCUMENT_INDEX => {
                let view = ViewId::from_index(l).unwrap_or_default();
                value(port.active_index(view).map_or(-1, |index| index as i64))
            }
            msg::GET_POSITION_FROM_BUFFER_ID => {
                let first = ViewId::from_index(l).unwrap_or_default();
                let found = [first, first.other()].into_iter().find_map(|view| {
                    let index = port.buffers(view).iter().position(|&other| other == id)?;
                    Some((view.index() << 30 | index) as i64)
                });
                value(found.unwrap_or(-1))
            }
            msg::GET_BUFFER_ID_FROM_POSITION => {
                let buffer = ViewId::from_index(l).and_then(|view| {
                    let index = usize::try_from(w).ok()?;
                    port.buffers(view).get(index).copied()
                });
                value(buffer.map_or(0, |id| id.0 as i64))
            }
            msg::GET_FULL_PATH_FROM_BUFFER_ID => {
                if info(port).is_none() {
                    return value(-1);
                }
                Some(Reply::data(self.buffer_path(port, id)))
            }
            msg::GET_BUFFER_LANGUAGE => value(info(port).map_or(-1, |info| info.language.code())),
            msg::GET_BUFFER_ENCODING => value(info(port).map_or(-1, |info| info.encoding.code())),
            msg::GET_BUFFER_EOL => value(info(port).map_or(-1, |info| info.eol.code())),
            msg::ENCODE_VIEW | msg::DECODE_VIEW => {
                let buffer = ViewId::from_index(w)
                    .and_then(|view| port.buffers(view).get(port.active_index(view)?).copied())
                    .and_then(|id| port.buffer_info(id));
                value(buffer.map_or(-1, |info| info.encoding.code()))
            }
            msg::SET_CURRENT_LANGUAGE => {
                if let Some(language) = Language::from_code(l) {
                    let id = port.active_buffer();
                    port.set_language(id, language);
                }
                flag(true)
            }
            msg::SET_BUFFER_LANGUAGE => flag(
                info(port).is_some()
                    && Language::from_code(l)
                        .is_some_and(|language| port.set_language(id, language)),
            ),
            msg::SET_BUFFER_ENCODING => flag(
                info(port).is_some()
                    && Encoding::from_code(l)
                        .is_some_and(|encoding| port.set_encoding(id, encoding)),
            ),
            msg::SET_BUFFER_EOL => flag(
                info(port).is_some()
                    && Eol::from_code(l).is_some_and(|eol| port.set_buffer_eol(id, eol)),
            ),
            msg::GET_TAB_COLOR => {
                let view = ViewId::from_index(w).unwrap_or_else(|| port.active_view());
                let index = usize::try_from(l).ok().or_else(|| port.active_index(view));
                let color = index.and_then(|index| port.tab_color(view, index));
                value(color.map_or(-1, i64::from))
            }
            _ => None,
        }
    }

    fn environment(&mut self, port: &mut dyn EditorPort, request: &Request) -> Option<Reply> {
        let (w, l) = (request.wparam, request.lparam);
        let config = &self.config;
        let directory = |path: &str| {
            let path = config.paths.to_plugin(path);
            Some(Reply::data(path.trim_end_matches(['/', '\\'])))
        };
        match request.message {
            msg::GET_PLUGINS_CONFIG_DIR => directory(&config.config_dir),
            msg::GET_PLUGIN_HOME_PATH => directory(&config.plugins_dir),
            msg::GET_SETTINGS_DIR => directory(&config.settings_dir),
            msg::GET_CLOUD_SETTINGS_PATH => Some(Reply::default()),
            msg::GET_COMMAND_LINE => Some(Reply::data(port.command_line())),
            msg::GET_UI_LANGUAGE_FILE => Some(Reply::data(config.locale.as_str())),
            msg::GET_UI_LANGUAGE_CODE_PAGE => value(UTF8_CODE_PAGE),
            msg::GET_VERSION => value(COMPATIBILITY_VERSION.0 << 16 | COMPATIBILITY_VERSION.1),
            msg::GET_LANGUAGE_NAME => Some(Reply::data(
                Language::from_code(w).map_or("", Language::name),
            )),
            msg::GET_LANGUAGE_DESCRIPTION => Some(Reply::data(
                Language::from_code(w).map_or("", Language::description),
            )),
            msg::GET_USER_LANGUAGE_COUNT => Some(Reply {
                value: port.user_language_count() as i64,
                range: (Language::USER_DEFINED.code(), 0),
                ..Reply::default()
            }),
            msg::ALLOCATE_COMMAND_IDS => allocation(self.commands.allocate(w)),
            msg::ALLOCATE_MARKERS => allocation(self.markers.allocate(w)),
            msg::ALLOCATE_INDICATORS => allocation(self.indicators.allocate(w)),
            msg::ALLOCATE_SUPPORTED => flag(true),
            msg::GET_BOOKMARK_ID => value(msg::BOOKMARK_MARKER),
            msg::ADD_MODIFIED_FLAGS => {
                self.modified_mask |= l as i32;
                flag(true)
            }
            msg::IS_DARK_MODE_ENABLED => flag(config.dark),
            msg::GET_DARK_MODE_COLORS => {
                let palette = if config.dark {
                    DARK_PALETTE
                } else {
                    LIGHT_PALETTE
                };
                let bytes: Vec<u8> = palette
                    .iter()
                    .flat_map(|color| color.to_le_bytes())
                    .collect();
                if w != bytes.len() as i64 {
                    return flag(false);
                }
                Some(Reply {
                    value: 1,
                    data: bytes,
                    ..Reply::default()
                })
            }
            msg::GET_DEFAULT_FOREGROUND => value(port.default_colors().0),
            msg::GET_DEFAULT_BACKGROUND => value(port.default_colors().1),
            msg::IS_AUTO_INDENT_ON => flag(port.auto_indent()),
            msg::GET_MACRO_STATUS => value(port.macro_status()),
            msg::GET_LINE_NUMBER_WIDTH_MODE => value(self.line_number_mode),
            msg::SET_LINE_NUMBER_WIDTH_MODE => {
                self.line_number_mode = l;
                flag((0..=1).contains(&l))
            }
            msg::ARE_USER_PLUGINS_ALLOWED | msg::GET_TOOLBAR_ICON_SET => done(),
            msg::DISABLE_EXTENSION_COLUMN
            | msg::DISABLE_PATH_COLUMN
            | msg::SET_SMOOTH_FONT
            | msg::SET_EDITOR_BORDER
            | msg::DISABLE_AUTO_UPDATE => flag(true),
            _ => None,
        }
    }

    fn panel_message(&mut self, port: &mut dyn EditorPort, request: &Request) -> Option<Reply> {
        let (panel, hides) = match request.message {
            msg::HIDE_TAB_BAR => (Panel::TabBar, true),
            msg::IS_TAB_BAR_HIDDEN => (Panel::TabBar, false),
            msg::HIDE_TOOLBAR => (Panel::Toolbar, true),
            msg::IS_TOOLBAR_HIDDEN => (Panel::Toolbar, false),
            msg::HIDE_MENU => (Panel::MenuBar, true),
            msg::IS_MENU_HIDDEN => (Panel::MenuBar, false),
            msg::HIDE_STATUS_BAR => (Panel::StatusBar, true),
            msg::IS_STATUS_BAR_HIDDEN => (Panel::StatusBar, false),
            msg::SHOW_DOCUMENT_LIST => {
                port.set_panel_visible(Panel::DocumentList, request.lparam != 0);
                return flag(true);
            }
            msg::IS_DOCUMENT_LIST_SHOWN => return flag(port.panel_visible(Panel::DocumentList)),
            _ => return None,
        };
        let hidden = !port.panel_visible(panel);
        if hides {
            port.set_panel_visible(panel, request.lparam == 0);
        }
        flag(hidden)
    }

    fn action(&mut self, port: &mut dyn EditorPort, request: &Request) -> Option<Reply> {
        let (w, l) = (request.wparam, request.lparam);
        let text = String::from_utf8_lossy(&request.text);
        let path = self.config.paths.from_plugin(&text);
        match request.message {
            msg::ACTIVATE_DOCUMENT | msg::TRIGGER_TAB_CONTEXT_MENU => {
                let view = ViewId::from_index(w).unwrap_or_else(|| port.active_view());
                if let Ok(index) = usize::try_from(l) {
                    port.activate(view, index);
                }
                flag(true)
            }
            msg::OPEN_FILE => flag(!path.is_empty() && port.open(&path)),
            msg::SWITCH_TO_FILE => {
                let position = self.find_by_path(port, &path);
                flag(position.is_some_and(|(view, index, _)| port.activate(view, index)))
            }
            msg::RELOAD_FILE => {
                let found = self.find_by_path(port, &path);
                flag(found.is_some_and(|(_, _, id)| port.reload(id, w != 0)))
            }
            msg::RELOAD_BUFFER_ID => {
                let id = BufferId(w as u64);
                flag(port.buffer_info(id).is_some() && port.reload(id, l != 0))
            }
            msg::SAVE_CURRENT_FILE => {
                let id = port.active_buffer();
                flag(port.save(id))
            }
            msg::SAVE_ALL_FILES => flag(port.save_all()),
            msg::SAVE_FILE => {
                let found = self.find_by_path(port, &path);
                flag(found.is_some_and(|(_, _, id)| port.save(id)))
            }
            msg::SAVE_CURRENT_FILE_AS => {
                let id = port.active_buffer();
                flag(!path.is_empty() && port.save_as(id, &path, w != 0))
            }
            msg::MAKE_CURRENT_BUFFER_DIRTY => {
                let id = port.active_buffer();
                port.mark_dirty(id);
                flag(true)
            }
            msg::SET_UNTITLED_NAME => {
                let id = match w {
                    0 => port.active_buffer(),
                    id => BufferId(id as u64),
                };
                flag(!text.is_empty() && port.rename_untitled(id, &text))
            }
            msg::MENU_COMMAND => {
                let command = i32::try_from(l).ok().and_then(HostCommand::from_id);
                if let Some(command) = command {
                    port.run_command(command);
                    return flag(true);
                }
                None
            }
            msg::SET_STATUS_BAR => {
                let field = StatusField::from_code(w).filter(|_| !text.is_empty());
                if let Some(field) = field {
                    port.set_status(field, &text);
                    self.events.push(PluginEvent::StatusText {
                        field,
                        text: text.into_owned(),
                    });
                }
                flag(field.is_some())
            }
            msg::LAUNCH_FIND_IN_FILES => {
                let filter = request.extra.first().map_or(&[][..], Vec::as_slice);
                port.find_in_files(&path, &String::from_utf8_lossy(filter));
                flag(true)
            }
            msg::LOAD_SESSION => {
                port.load_session(&path);
                flag(true)
            }
            msg::SAVE_CURRENT_SESSION => flag(port.save_session(&path, None)),
            msg::SAVE_SESSION => {
                let files = request
                    .extra
                    .iter()
                    .map(|file| {
                        self.config
                            .paths
                            .from_plugin(&String::from_utf8_lossy(file))
                    })
                    .collect();
                flag(port.save_session(&path, Some(files)))
            }
            msg::GET_SESSION_FILE_COUNT | msg::GET_SESSION_FILES => {
                let Some(files) = port.session_files(&path) else {
                    return Some(Reply::default());
                };
                Some(Reply {
                    value: files.len() as i64,
                    range: (1, 0),
                    items: files
                        .iter()
                        .map(|file| self.config.paths.to_plugin(file).into_bytes())
                        .collect(),
                    ..Reply::default()
                })
            }
            _ => None,
        }
    }

    fn buffer_path(&self, port: &dyn EditorPort, id: BufferId) -> String {
        let info = port.buffer_info(id).unwrap_or_default();
        self.config.paths.to_plugin(&info.path)
    }

    fn find_by_path(&self, port: &dyn EditorPort, path: &str) -> Option<(ViewId, usize, BufferId)> {
        let same = |other: &str| {
            other == path || (cfg!(windows) && other.to_lowercase() == path.to_lowercase())
        };
        ViewId::ALL.into_iter().find_map(|view| {
            port.buffers(view)
                .into_iter()
                .enumerate()
                .find(|&(_, id)| port.buffer_info(id).is_some_and(|info| same(&info.path)))
                .map(|(index, id)| (view, index, id))
        })
    }
}

fn active_info(port: &dyn EditorPort) -> BufferInfo {
    port.buffer_info(port.active_buffer()).unwrap_or_default()
}

fn written(number: i64) -> Option<Reply> {
    Some(Reply {
        value: 1,
        range: (number, 0),
        ..Reply::default()
    })
}

fn allocation(start: Option<i32>) -> Option<Reply> {
    Some(Reply {
        value: i64::from(start.is_some()),
        range: (start.unwrap_or(0).into(), 0),
        ..Reply::default()
    })
}

fn token_at(line: &str, offset: usize, accept: impl Fn(char) -> bool) -> String {
    let (before, after) = line.split_at(line.floor_char_boundary(offset));
    let start = before
        .rfind(|c| !accept(c))
        .map_or(0, |index| line.ceil_char_boundary(index + 1));
    let end = after
        .find(|c| !accept(c))
        .map_or(line.len(), |index| before.len() + index);
    line[start..end].to_owned()
}
