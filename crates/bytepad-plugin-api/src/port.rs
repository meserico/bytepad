use std::ops::Range;

use crate::commands::HostCommand;
use crate::languages::Language;
use crate::notification::EditorNotification;
use crate::types::{BufferId, BufferInfo, Encoding, Eol, StatusField, ViewId};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompletionList {
    pub typed: usize,
    pub items: Vec<String>,
    pub user_list: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Indicator {
        id: u32,
        style: i64,
        color: u32,
        alpha: u8,
    },
    Marker {
        id: u32,
        symbol: i64,
        foreground: u32,
        background: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndicatorRun {
    pub range: Range<usize>,
    pub value: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    TabBar,
    Toolbar,
    MenuBar,
    StatusBar,
    DocumentList,
}

pub trait TextPort {
    fn length(&self, view: ViewId) -> usize;
    fn text(&self, view: ViewId, range: Range<usize>) -> String;
    fn floor_boundary(&self, view: ViewId, position: usize) -> usize;
    fn line_count(&self, view: ViewId) -> usize;
    fn line_from_position(&self, view: ViewId, position: usize) -> usize;
    fn position_from_line(&self, view: ViewId, line: usize) -> usize;
    fn selections(&self, view: ViewId) -> Vec<(usize, usize)>;
    fn set_selections(&mut self, view: ViewId, selections: Vec<(usize, usize)>, main: usize);
    fn replace(&mut self, view: ViewId, range: Range<usize>, text: &str);
    fn begin_undo(&mut self, view: ViewId);
    fn end_undo(&mut self, view: ViewId);
    fn undo(&mut self, view: ViewId);
    fn redo(&mut self, view: ViewId);
    fn can_undo(&self, view: ViewId) -> bool;
    fn can_redo(&self, view: ViewId) -> bool;
    fn read_only(&self, view: ViewId) -> bool;
    fn set_read_only(&mut self, view: ViewId, read_only: bool);
    fn modified(&self, view: ViewId) -> bool;
    fn set_save_point(&mut self, view: ViewId);
    fn eol(&self, view: ViewId) -> Eol;
    fn set_eol(&mut self, view: ViewId, eol: Eol);
    fn tab_width(&self, view: ViewId) -> usize;
    fn use_tabs(&self, view: ViewId) -> bool;

    fn main_selection(&self, _view: ViewId) -> usize {
        0
    }
    fn rectangular_selection(&self, _view: ViewId) -> bool {
        false
    }
    fn set_tab_width(&mut self, _view: ViewId, _width: usize) {}
    fn set_use_tabs(&mut self, _view: ViewId, _use_tabs: bool) {}
    fn clear_undo_history(&mut self, _view: ViewId) {}
    fn clipboard(&mut self) -> Option<String> {
        None
    }
    fn set_clipboard(&mut self, _text: String) {}

    fn line_end_position(&self, view: ViewId, line: usize) -> usize {
        let start = self.position_from_line(view, line);
        if line + 1 >= self.line_count(view) {
            return self.length(view);
        }
        let next = self.position_from_line(view, line + 1);
        let from = self.floor_boundary(view, next.saturating_sub(2).max(start));
        let tail = self.text(view, from..next);
        next - (tail.len() - tail.trim_end_matches(['\r', '\n']).len())
    }
}

pub trait ViewPort {
    fn first_visible_line(&self, _view: ViewId) -> usize {
        0
    }
    fn set_first_visible_line(&mut self, _view: ViewId, _line: usize) {}
    fn lines_on_screen(&self, _view: ViewId) -> usize {
        1
    }
    fn scroll_to_caret(&mut self, _view: ViewId) {}
    fn scroll_columns(&mut self, _view: ViewId, _columns: i64) {}
    fn point_from_position(&self, _view: ViewId, _position: usize) -> (i32, i32) {
        (0, 0)
    }
    fn position_from_point(&self, _view: ViewId, _x: i32, _y: i32) -> Option<usize> {
        None
    }
    fn line_height(&self, _view: ViewId) -> u32 {
        16
    }
    fn char_width(&self, _view: ViewId) -> u32 {
        8
    }
    fn zoom(&self, _view: ViewId) -> i32 {
        0
    }
    fn set_zoom(&mut self, _view: ViewId, _zoom: i32) {}
    fn wrap(&self, _view: ViewId) -> bool {
        false
    }
    fn set_wrap(&mut self, _view: ViewId, _wrap: bool) {}
    fn show_whitespace(&self, _view: ViewId) -> bool {
        false
    }
    fn set_show_whitespace(&mut self, _view: ViewId, _show: bool) {}
    fn show_eol(&self, _view: ViewId) -> bool {
        false
    }
    fn set_show_eol(&mut self, _view: ViewId, _show: bool) {}
    fn overtype(&self, _view: ViewId) -> bool {
        false
    }
    fn set_overtype(&mut self, _view: ViewId, _overtype: bool) {}
    fn focused(&self, _view: ViewId) -> bool {
        true
    }
    fn focus(&mut self, _view: ViewId) {}

    fn markers(&self, _view: ViewId, _line: usize) -> u32 {
        0
    }
    fn set_markers(&mut self, _view: ViewId, _line: usize, _mask: u32) {}
    fn next_marker(&self, view: ViewId, from: usize, lines: usize, mask: u32) -> Option<usize> {
        (from..lines).find(|&line| self.markers(view, line) & mask != 0)
    }
    fn previous_marker(&self, view: ViewId, from: usize, mask: u32) -> Option<usize> {
        (0..=from)
            .rev()
            .find(|&line| self.markers(view, line) & mask != 0)
    }

    fn fill_indicator(&mut self, _view: ViewId, _id: u32, _range: Range<usize>, _value: i32) {}
    fn clear_indicator(&mut self, _view: ViewId, _id: u32, _range: Range<usize>) {}
    fn indicator_run(&self, _view: ViewId, _id: u32, _position: usize) -> Option<IndicatorRun> {
        None
    }
    fn set_appearance(&mut self, _view: ViewId, _appearance: Appearance) {}
    fn set_annotation(&mut self, _view: ViewId, _line: usize, _text: Option<&str>) {}

    fn style_at(&self, _view: ViewId, _position: usize) -> u8 {
        0
    }
    fn set_styles(&mut self, _view: ViewId, _start: usize, _styles: &[u8]) {}
    fn default_colors(&self) -> (u32, u32) {
        (0x000000, 0xffffff)
    }

    fn fold_level(&self, _view: ViewId, _line: usize) -> i64 {
        0x400
    }
    fn fold_expanded(&self, _view: ViewId, _line: usize) -> bool {
        true
    }
    fn set_fold_expanded(&mut self, _view: ViewId, _line: usize, _expanded: bool) {}
    fn line_visible(&self, _view: ViewId, _line: usize) -> bool {
        true
    }
    fn set_lines_visible(&mut self, _view: ViewId, _lines: Range<usize>, _visible: bool) {}
    fn reveal_line(&mut self, _view: ViewId, _line: usize) {}
    fn visible_from_line(&self, _view: ViewId, line: usize) -> usize {
        line
    }
    fn line_from_visible(&self, _view: ViewId, visible: usize) -> usize {
        visible
    }

    fn show_completion(&mut self, _view: ViewId, _list: CompletionList) {}
    fn cancel_completion(&mut self, _view: ViewId) {}
    fn accept_completion(&mut self, _view: ViewId) {}
    fn completion(&self, _view: ViewId) -> Option<String> {
        None
    }
    fn show_call_tip(&mut self, _view: ViewId, _position: usize, _text: &str) {}
    fn highlight_call_tip(&mut self, _view: ViewId, _range: Range<usize>) {}
    fn cancel_call_tip(&mut self, _view: ViewId) {}
    fn call_tip_active(&self, _view: ViewId) -> bool {
        false
    }
    fn highlight_braces(&mut self, _view: ViewId, _braces: Option<(usize, Option<usize>)>) {}
}

pub trait WorkspacePort {
    fn active_view(&self) -> ViewId;
    fn active_buffer(&self) -> BufferId;
    fn buffers(&self, view: ViewId) -> Vec<BufferId>;
    fn active_index(&self, view: ViewId) -> Option<usize>;
    fn buffer_info(&self, id: BufferId) -> Option<BufferInfo>;
    fn open(&mut self, path: &str) -> bool;
    fn activate(&mut self, view: ViewId, index: usize) -> bool;
    fn save(&mut self, id: BufferId) -> bool;
    fn save_all(&mut self) -> bool;
    fn save_as(&mut self, id: BufferId, path: &str, copy: bool) -> bool;
    fn reload(&mut self, id: BufferId, confirm: bool) -> bool;
    fn set_language(&mut self, id: BufferId, language: Language) -> bool;
    fn run_command(&mut self, command: HostCommand) -> bool;

    fn set_encoding(&mut self, _id: BufferId, _encoding: Encoding) -> bool {
        false
    }
    fn set_buffer_eol(&mut self, _id: BufferId, _eol: Eol) -> bool {
        false
    }
    fn mark_dirty(&mut self, _id: BufferId) {}
    fn rename_untitled(&mut self, _id: BufferId, _name: &str) -> bool {
        false
    }
    fn set_status(&mut self, _field: StatusField, _text: &str) {}
    fn panel_visible(&self, _panel: Panel) -> bool {
        true
    }
    fn set_panel_visible(&mut self, _panel: Panel, _visible: bool) {}
    fn find_in_files(&mut self, _directory: &str, _filter: &str) {}
    fn load_session(&mut self, _path: &str) -> bool {
        false
    }
    fn save_session(&mut self, _path: &str, _files: Option<Vec<String>>) -> bool {
        false
    }
    fn session_files(&self, _path: &str) -> Option<Vec<String>> {
        None
    }
    fn user_language_count(&self) -> usize {
        0
    }
    fn auto_indent(&self) -> bool {
        true
    }
    fn macro_status(&self) -> i64 {
        0
    }
    fn tab_color(&self, _view: ViewId, _index: usize) -> Option<u8> {
        None
    }
    fn command_line(&self) -> String {
        String::new()
    }
    fn take_notifications(&mut self) -> Vec<EditorNotification> {
        Vec::new()
    }
}

pub trait EditorPort: TextPort + ViewPort + WorkspacePort {}

impl<T: TextPort + ViewPort + WorkspacePort> EditorPort for T {}
