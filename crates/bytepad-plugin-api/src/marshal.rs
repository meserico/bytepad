use crate::{host_messages as msg, sci};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SciShape {
    Plain,
    TextIn,
    CountedIn,
    TextOut { terminated: bool },
    SizedOut,
    Range { full: bool, styled: bool },
    Find { full: bool },
    KeyIn,
    PairIn,
    KeyOut,
    CharacterPointer,
    RangePointer,
    DirectFunction,
    DirectStatusFunction,
    DirectPointer,
}

impl SciShape {
    pub fn of(message: u32) -> Self {
        match message {
            sci::INSERT_TEXT
            | sci::SET_TEXT
            | sci::REPLACE_SEL
            | sci::STYLE_SET_FONT
            | sci::SET_WORD_CHARS
            | sci::SET_WHITESPACE_CHARS
            | sci::SET_PUNCTUATION_CHARS
            | sci::AUTO_C_SHOW
            | sci::USER_LIST_SHOW
            | sci::AUTO_C_STOPS
            | sci::AUTO_C_SELECT
            | sci::AUTO_C_SET_FILL_UPS
            | sci::CALL_TIP_SHOW
            | sci::SEARCH_NEXT
            | sci::SEARCH_PREV
            | sci::MARGIN_SET_TEXT
            | sci::ANNOTATION_SET_TEXT
            | sci::EOL_ANNOTATION_SET_TEXT
            | sci::SET_COPY_SEPARATOR
            | sci::TOGGLE_FOLD_SHOW_TEXT
            | sci::SET_DEFAULT_FOLD_DISPLAY_TEXT
            | sci::TEXT_WIDTH
            | sci::SET_KEY_WORDS => Self::TextIn,
            sci::ADD_TEXT
            | sci::ADD_STYLED_TEXT
            | sci::CHANGE_INSERTION
            | sci::APPEND_TEXT
            | sci::REPLACE_TARGET
            | sci::REPLACE_TARGET_RE
            | sci::REPLACE_TARGET_MINIMAL
            | sci::REPLACE_RECTANGULAR
            | sci::SEARCH_IN_TARGET
            | sci::COPY_TEXT
            | sci::SET_STYLING_EX => Self::CountedIn,
            sci::GET_SEL_TEXT
            | sci::GET_TAG
            | sci::STYLE_GET_FONT
            | sci::AUTO_C_GET_CURRENT_TEXT
            | sci::GET_COPY_SEPARATOR
            | sci::GET_DEFAULT_FOLD_DISPLAY_TEXT
            | sci::GET_LEXER_LANGUAGE
            | sci::PROPERTY_NAMES
            | sci::DESCRIBE_KEY_WORD_SETS
            | sci::NAME_OF_STYLE => Self::TextOut { terminated: true },
            sci::GET_LINE
            | sci::GET_TARGET_TEXT
            | sci::TARGET_AS_UTF8
            | sci::GET_WORD_CHARS
            | sci::GET_WHITESPACE_CHARS
            | sci::GET_PUNCTUATION_CHARS
            | sci::MARGIN_GET_TEXT
            | sci::ANNOTATION_GET_TEXT
            | sci::EOL_ANNOTATION_GET_TEXT => Self::TextOut { terminated: false },
            sci::GET_TEXT | sci::GET_CUR_LINE => Self::SizedOut,
            sci::GET_TEXT_RANGE => Self::Range {
                full: false,
                styled: false,
            },
            sci::GET_TEXT_RANGE_FULL => Self::Range {
                full: true,
                styled: false,
            },
            sci::GET_STYLED_TEXT => Self::Range {
                full: false,
                styled: true,
            },
            sci::GET_STYLED_TEXT_FULL => Self::Range {
                full: true,
                styled: true,
            },
            sci::FIND_TEXT => Self::Find { full: false },
            sci::FIND_TEXT_FULL => Self::Find { full: true },
            sci::GET_PROPERTY_INT => Self::KeyIn,
            sci::SET_PROPERTY => Self::PairIn,
            sci::GET_PROPERTY | sci::GET_PROPERTY_EXPANDED | sci::ENCODED_FROM_UTF8 => Self::KeyOut,
            sci::GET_CHARACTER_POINTER => Self::CharacterPointer,
            sci::GET_RANGE_POINTER => Self::RangePointer,
            sci::GET_DIRECT_FUNCTION => Self::DirectFunction,
            sci::GET_DIRECT_STATUS_FUNCTION => Self::DirectStatusFunction,
            sci::GET_DIRECT_POINTER => Self::DirectPointer,
            _ => Self::Plain,
        }
    }
}

pub fn is_sci_message(message: u32) -> bool {
    (2000..5000).contains(&message)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutResult {
    Success,
    Length,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostShape {
    Plain,
    WideIn,
    WidePairIn,
    SizedWideOut { queryable: bool, result: OutResult },
    SizedNarrowOut,
    UnsizedWideOut,
    IntOut { required: bool },
    ColorsOut,
    FileNames,
    SessionCount,
    SessionFiles,
    SaveSession,
    Local,
}

impl HostShape {
    pub fn of(message: u32) -> Self {
        let query = Self::SizedWideOut {
            queryable: false,
            result: OutResult::Success,
        };
        let directory = Self::SizedWideOut {
            queryable: true,
            result: OutResult::Length,
        };
        match message {
            msg::SAVE_CURRENT_SESSION
            | msg::SET_STATUS_BAR
            | msg::LOAD_SESSION
            | msg::RELOAD_FILE
            | msg::SWITCH_TO_FILE
            | msg::OPEN_FILE
            | msg::SAVE_CURRENT_FILE_AS
            | msg::SAVE_FILE
            | msg::SET_UNTITLED_NAME => Self::WideIn,
            msg::LAUNCH_FIND_IN_FILES => Self::WidePairIn,
            msg::GET_FULL_CURRENT_PATH
            | msg::GET_CURRENT_DIRECTORY
            | msg::GET_FILE_NAME
            | msg::GET_NAME_PART
            | msg::GET_EXTENSION
            | msg::GET_CURRENT_WORD
            | msg::GET_APP_DIRECTORY
            | msg::GET_APP_FULL_PATH
            | msg::GET_FILE_NAME_AT_CURSOR
            | msg::GET_CURRENT_LINE_TEXT => query,
            msg::GET_PLUGINS_CONFIG_DIR => Self::SizedWideOut {
                queryable: true,
                result: OutResult::Success,
            },
            msg::GET_PLUGIN_HOME_PATH
            | msg::GET_CLOUD_SETTINGS_PATH
            | msg::GET_SETTINGS_DIR
            | msg::GET_COMMAND_LINE => directory,
            msg::GET_UI_LANGUAGE_FILE => Self::SizedNarrowOut,
            msg::GET_FULL_PATH_FROM_BUFFER_ID | msg::GET_LANGUAGE_NAME | msg::GET_LANGUAGE_DESCRIPTION => {
                Self::UnsizedWideOut
            }
            msg::GET_CURRENT_EDITOR
            | msg::GET_CURRENT_LANGUAGE
            | msg::ALLOCATE_COMMAND_IDS
            | msg::ALLOCATE_MARKERS
            | msg::ALLOCATE_INDICATORS => Self::IntOut { required: true },
            msg::GET_USER_LANGUAGE_COUNT => Self::IntOut { required: false },
            msg::GET_DARK_MODE_COLORS => Self::ColorsOut,
            msg::GET_OPEN_FILE_NAMES | msg::GET_OPEN_FILE_NAMES_MAIN | msg::GET_OPEN_FILE_NAMES_SECOND => {
                Self::FileNames
            }
            msg::GET_SESSION_FILE_COUNT => Self::SessionCount,
            msg::GET_SESSION_FILES => Self::SessionFiles,
            msg::SAVE_SESSION => Self::SaveSession,
            msg::MODELESS_DIALOG
            | msg::CREATE_EDITOR
            | msg::DESTROY_EDITOR
            | msg::GET_MENU_HANDLE
            | msg::DOCK_SHOW
            | msg::DOCK_HIDE
            | msg::DOCK_UPDATE
            | msg::DOCK_REGISTER
            | msg::DOCK_VIEW_OTHER_TAB
            | msg::DOCK_FIND_WINDOW
            | msg::SET_MENU_ITEM_CHECK
            | msg::ADD_TOOLBAR_ICON
            | msg::ADD_TOOLBAR_ICON_DARK
            | msg::GET_WINDOWS_VERSION
            | msg::GET_THEME_TEXTURE_FUNCTION
            | msg::MESSAGE_TO_PLUGIN
            | msg::GET_SHORTCUT_BY_COMMAND
            | msg::REMOVE_SHORTCUT_BY_COMMAND
            | msg::GET_EXTERNAL_AUTO_INDENT
            | msg::SET_EXTERNAL_AUTO_INDENT
            | msg::CREATE_LEXER
            | msg::DARK_MODE_THEME_WINDOW => Self::Local,
            _ => Self::Plain,
        }
    }
}

pub fn is_host_message(message: u32) -> bool {
    (msg::FIRST..msg::LAST).contains(&message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_cover_the_documented_layouts() {
        assert_eq!(SciShape::of(2182), SciShape::SizedOut);
        assert_eq!(SciShape::of(2170), SciShape::TextIn);
        assert_eq!(SciShape::of(2006), SciShape::Plain);
        assert_eq!(HostShape::of(0x400 + 1000 + 33), HostShape::Local);
        assert!(is_host_message(msg::GET_CURRENT_LINE));
        assert!(!is_host_message(0x400));
    }
}
