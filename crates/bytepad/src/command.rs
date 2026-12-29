use crate::shortcut::Shortcut;
use bytepad_i18n::t;
use serde::{Deserialize, Serialize};

macro_rules! actions {
    ($($group:ident { $($variant:ident $id:literal $shortcut:literal;)* })*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
        pub enum Group { $($group),* }

        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Action { $($($variant),*),* }

        impl Action {
            pub const ALL: &'static [Self] = &[$($(Self::$variant),*),*];

            pub fn id(self) -> &'static str {
                match self { $($(Self::$variant => $id),*),* }
            }

            pub fn group(self) -> Group {
                match self { $($(Self::$variant => Group::$group),*),* }
            }

            pub fn default_shortcut(self) -> Option<Shortcut> {
                match self { $($(Self::$variant => Shortcut::parse($shortcut)),*),* }
            }

            pub fn label(self) -> &'static str {
                match self { $($(Self::$variant => bytepad_i18n::tr(concat!("cmd.", $id))),*),* }
            }
        }
    };
}

actions! {
    File {
        New "new" "Ctrl+N";
        Open "open" "Ctrl+O";
        OpenFolder "open_folder" "";
        OpenContaining "open_containing" "";
        OpenTerminal "open_terminal" "";
        OpenDefault "open_default" "";
        Reload "reload" "Ctrl+R";
        Save "save" "Ctrl+S";
        SaveAs "save_as" "Ctrl+Alt+S";
        SaveCopy "save_copy" "";
        SaveAll "save_all" "Ctrl+Shift+S";
        Rename "rename" "";
        Close "close" "Ctrl+W";
        CloseAll "close_all" "Ctrl+Shift+W";
        CloseOthers "close_others" "";
        CloseUnpinned "close_unpinned" "";
        CloseLeft "close_left" "";
        CloseRight "close_right" "";
        CloseUnchanged "close_unchanged" "";
        Trash "trash" "";
        LoadSession "load_session" "";
        SaveSession "save_session" "";
        Print "print" "Ctrl+P";
        ExportHtml "export_html" "";
        ExportRtf "export_rtf" "";
        RestoreClosed "restore_closed" "Ctrl+Shift+T";
        OpenAllRecent "open_all_recent" "";
        ClearRecent "clear_recent" "";
        Exit "exit" "Alt+F4";
    }
    Edit {
        Undo "undo" "Ctrl+Z";
        Redo "redo" "Ctrl+Y";
        Cut "cut" "Ctrl+X";
        Copy "copy" "Ctrl+C";
        Paste "paste" "Ctrl+V";
        Delete "delete" "";
        SelectAll "select_all" "Ctrl+A";
        BeginEndSelect "begin_end_select" "Ctrl+Shift+B";
        InsertDateShort "insert_date_short" "";
        InsertDateLong "insert_date_long" "";
        CopyPath "copy_path" "";
        CopyName "copy_name" "";
        CopyDir "copy_dir" "";
        CopyAllNames "copy_all_names" "";
        CopyAllPaths "copy_all_paths" "";
        IndentMore "indent_more" "";
        IndentLess "indent_less" "";
        CaseUpper "case_upper" "Ctrl+Shift+U";
        CaseLower "case_lower" "Ctrl+U";
        CaseProper "case_proper" "Alt+U";
        CaseProperBlend "case_proper_blend" "";
        CaseSentence "case_sentence" "";
        CaseSentenceBlend "case_sentence_blend" "";
        CaseInvert "case_invert" "";
        CaseRandom "case_random" "";
        DuplicateLine "duplicate_line" "Ctrl+D";
        DeleteLine "delete_line" "Ctrl+Shift+L";
        CutLine "cut_line" "Ctrl+L";
        CopyLine "copy_line" "";
        RemoveDuplicates "remove_duplicates" "";
        RemoveConsecutive "remove_consecutive" "";
        SplitLines "split_lines" "Ctrl+I";
        JoinLines "join_lines" "Ctrl+J";
        MoveLineUp "move_line_up" "Ctrl+Shift+Up";
        MoveLineDown "move_line_down" "Ctrl+Shift+Down";
        RemoveEmpty "remove_empty" "";
        RemoveBlank "remove_blank" "";
        InsertAbove "insert_above" "Ctrl+Alt+Enter";
        InsertBelow "insert_below" "Ctrl+Alt+Shift+Enter";
        ReverseLines "reverse_lines" "";
        ShuffleLines "shuffle_lines" "";
        SortLexAsc "sort_lex_asc" "";
        SortCaseAsc "sort_case_asc" "";
        SortLocaleAsc "sort_locale_asc" "";
        SortIntAsc "sort_int_asc" "";
        SortCommaAsc "sort_comma_asc" "";
        SortDotAsc "sort_dot_asc" "";
        SortLenAsc "sort_len_asc" "";
        SortLexDesc "sort_lex_desc" "";
        SortCaseDesc "sort_case_desc" "";
        SortLocaleDesc "sort_locale_desc" "";
        SortIntDesc "sort_int_desc" "";
        SortCommaDesc "sort_comma_desc" "";
        SortDotDesc "sort_dot_desc" "";
        SortLenDesc "sort_len_desc" "";
        CommentToggle "comment_toggle" "Ctrl+Q";
        CommentAdd "comment_add" "Ctrl+K";
        CommentRemove "comment_remove" "Ctrl+Shift+K";
        BlockComment "block_comment" "Ctrl+Shift+Q";
        BlockUncomment "block_uncomment" "";
        CompleteFunction "complete_function" "Ctrl+Space";
        CompleteWord "complete_word" "Ctrl+Enter";
        CompletePath "complete_path" "Ctrl+Alt+Space";
        ParameterHint "parameter_hint" "Ctrl+Shift+Space";
        EolCrlf "eol_crlf" "";
        EolLf "eol_lf" "";
        EolCr "eol_cr" "";
        TrimTrailing "trim_trailing" "";
        TrimLeading "trim_leading" "";
        TrimBoth "trim_both" "";
        EolToSpace "eol_to_space" "";
        TrimAndJoin "trim_and_join" "";
        TabsToSpaces "tabs_to_spaces" "";
        SpacesToTabs "spaces_to_tabs" "";
        SpacesToTabsLeading "spaces_to_tabs_leading" "";
        PasteHtml "paste_html" "";
        CopyBinary "copy_binary" "";
        PasteBinary "paste_binary" "";
        OpenSelection "open_selection" "";
        SearchWeb "search_web" "";
        Redact "redact" "";
        MultiSelectAll "multi_select_all" "Ctrl+Shift+Alt+J";
        MultiSelectNext "multi_select_next" "Ctrl+Alt+J";
        MultiSelectSkip "multi_select_skip" "";
        MultiSelectUndo "multi_select_undo" "";
        ColumnEditor "column_editor" "Alt+C";
        CharacterPanel "character_panel" "";
        ClipboardPanel "clipboard_panel" "";
        ReadOnly "read_only" "";
        ReadOnlyAll "read_only_all" "";
        ReadOnlyNone "read_only_none" "";
        FileReadOnly "file_read_only" "";
    }
    Search {
        Find "find" "Ctrl+F";
        FindInFiles "find_in_files" "Ctrl+Shift+F";
        FindNext "find_next" "F3";
        FindPrevious "find_previous" "Shift+F3";
        SelectFindNext "select_find_next" "Ctrl+F3";
        SelectFindPrevious "select_find_previous" "Ctrl+Shift+F3";
        Replace "replace" "Ctrl+H";
        IncrementalSearch "incremental_search" "Ctrl+Alt+I";
        ResultsPanel "results_panel" "F7";
        NextResult "next_result" "F4";
        PreviousResult "previous_result" "Shift+F4";
        GoTo "go_to" "Ctrl+G";
        GoToBrace "go_to_brace" "Ctrl+B";
        SelectBrace "select_brace" "Ctrl+Alt+B";
        MarkDialog "mark_dialog" "Ctrl+M";
        NextChange "next_change" "";
        PreviousChange "previous_change" "";
        ClearChanges "clear_changes" "";
        ClearMarks "clear_marks" "";
        CopyMarked "copy_marked" "";
        ToggleBookmark "toggle_bookmark" "Ctrl+F2";
        NextBookmark "next_bookmark" "F2";
        PreviousBookmark "previous_bookmark" "Shift+F2";
        ClearBookmarks "clear_bookmarks" "";
        CutBookmarked "cut_bookmarked" "";
        CopyBookmarked "copy_bookmarked" "";
        PasteBookmarked "paste_bookmarked" "";
        RemoveBookmarked "remove_bookmarked" "";
        RemoveUnbookmarked "remove_unbookmarked" "";
        InvertBookmarks "invert_bookmarks" "";
        FindCharacters "find_characters" "";
    }
    View {
        CommandPalette "command_palette" "Ctrl+Shift+P";
        AlwaysOnTop "always_on_top" "";
        FullScreen "full_screen" "F11";
        DistractionFree "distraction_free" "Shift+F11";
        ShowSpaces "show_spaces" "";
        ShowEol "show_eol" "";
        ShowControl "show_control" "";
        ShowIndentGuides "show_indent_guides" "";
        ShowWrapSymbol "show_wrap_symbol" "";
        ZoomIn "zoom_in" "Ctrl+Plus";
        ZoomOut "zoom_out" "Ctrl+Minus";
        ZoomReset "zoom_reset" "Ctrl+0";
        MoveToOther "move_to_other" "";
        CloneToOther "clone_to_other" "";
        MoveToInstance "move_to_instance" "";
        OpenInInstance "open_in_instance" "";
        FirstTab "first_tab" "";
        LastTab "last_tab" "";
        NextTab "next_tab" "Ctrl+PageDown";
        PreviousTab "previous_tab" "Ctrl+PageUp";
        MoveTabForward "move_tab_forward" "Ctrl+Shift+PageDown";
        MoveTabBackward "move_tab_backward" "Ctrl+Shift+PageUp";
        PinTab "pin_tab" "";
        WordWrap "word_wrap" "Alt+Z";
        FocusOther "focus_other" "F8";
        SplitOrientation "split_orientation" "";
        HideLines "hide_lines" "Alt+H";
        ShowHiddenLines "show_hidden_lines" "";
        FoldAll "fold_all" "Alt+0";
        UnfoldAll "unfold_all" "Alt+Shift+0";
        FoldCurrent "fold_current" "Ctrl+Alt+F";
        UnfoldCurrent "unfold_current" "Ctrl+Alt+Shift+F";
        Summary "summary" "";
        WorkspacePanel "workspace_panel" "";
        ProjectPanel "project_panel" "";
        DocumentMap "document_map" "";
        DocumentList "document_list" "";
        FunctionList "function_list" "";
        SyncVertical "sync_vertical" "";
        SyncHorizontal "sync_horizontal" "";
        Monitor "monitor" "";
        ToggleToolbar "toggle_toolbar" "";
        ToggleStatusBar "toggle_status_bar" "";
    }
    Language {
        DefineLanguage "define_language" "";
        ImportLanguage "import_language" "";
    }
    Settings {
        Preferences "preferences" "Ctrl+Comma";
        StyleConfigurator "style_configurator" "";
        ShortcutMapper "shortcut_mapper" "";
        ToggleTheme "toggle_theme" "";
    }
    Tools {
        HashMd5 "hash_md5" "";
        HashSha1 "hash_sha1" "";
        HashSha256 "hash_sha256" "";
        HashSha512 "hash_sha512" "";
        Base64Encode "base64_encode" "";
        Base64Decode "base64_decode" "";
        UrlEncode "url_encode" "";
        UrlDecode "url_decode" "";
        JsonFormat "json_format" "";
        JsonMinify "json_minify" "";
    }
    Macro {
        MacroRecord "macro_record" "";
        MacroPlay "macro_play" "Ctrl+Shift+M";
        MacroSave "macro_save" "";
        MacroRepeat "macro_repeat" "";
    }
    Run {
        Run "run" "F5";
    }
    Plugins {
        PluginManager "plugin_manager" "";
        OpenPluginsFolder "open_plugins_folder" "";
    }
    Help {
        CommandLineHelp "command_line_help" "";
        DebugInfo "debug_info" "";
        About "about" "F1";
    }
}

impl Group {
    pub const ALL: [Self; 11] = [
        Self::File,
        Self::Edit,
        Self::Search,
        Self::View,
        Self::Language,
        Self::Settings,
        Self::Tools,
        Self::Macro,
        Self::Run,
        Self::Plugins,
        Self::Help,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::File => t!("menu.file"),
            Self::Edit => t!("menu.edit"),
            Self::Search => t!("menu.search"),
            Self::View => t!("menu.view"),
            Self::Language => t!("menu.language"),
            Self::Settings => t!("menu.settings"),
            Self::Tools => t!("menu.tools"),
            Self::Macro => t!("menu.macro"),
            Self::Run => t!("menu.run"),
            Self::Plugins => t!("menu.plugins"),
            Self::Help => t!("menu.help"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkAction {
    All,
    One,
    Clear,
    Next,
    Previous,
    Copy,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Action(Action),
    Mark(MarkAction, u8),
    FoldLevel(u8),
    UnfoldLevel(u8),
    TabColor(u8),
    SelectTab(u8),
    SetLanguage(String),
    SetEncoding(String),
    ConvertEncoding(String),
    SetLocale(String),
    SetTheme(String),
    OpenPath(std::path::PathBuf),
    RunMacro(String),
    RunSaved(String),
    Plugin(u32),
}

impl From<Action> for Command {
    fn from(action: Action) -> Self {
        Self::Action(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn actions_have_messages_and_unique_shortcuts() {
        let mut shortcuts = HashSet::new();
        for action in Action::ALL {
            assert!(
                bytepad_i18n::has(&format!("cmd.{}", action.id())),
                "{action:?}"
            );
            if let Some(shortcut) = action.default_shortcut() {
                assert!(
                    shortcuts.insert(shortcut),
                    "{action:?} reuses {}",
                    shortcut.label()
                );
            }
        }
    }
}
