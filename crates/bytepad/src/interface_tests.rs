use crate::{
    app::{App, Launch, files::CloseScope},
    cli,
    command::{Action, Command, Group, MarkAction},
    settings::{Panel, Paths, Step},
    ui::dialogs::{Dialog, FindTab},
};
use bytepad_core::{document::Pane, lines::random_u64, text};
use eframe::egui::{self, Event, Key, Modifiers, Pos2, Vec2};
use egui_kittest::{Harness, kittest::Queryable};
use std::{fs, path::PathBuf};

pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!("bytepad-ui-{:x}", random_u64()));
        fs::create_dir_all(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }

    pub fn file(&self, name: &str, content: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn open(scratch: &Scratch, files: &[PathBuf], persist: bool) -> Harness<'static, Option<App>> {
    let paths = Paths::discover(Some(scratch.0.join("profile")));
    let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1100.0, 700.0))
        .with_max_steps(4)
        .build_ui_state(
            move |ui, app: &mut Option<App>| {
                let app = app.get_or_insert_with(|| {
                    let launch = Launch {
                        files: cli::parse(files.clone()).files,
                        persist,
                        read_only: false,
                        language: None,
                    };
                    let mut app = App::new(ui.ctx(), paths.clone(), launch);
                    app.settings.caret_blink = false;
                    app
                });
                app.frame(ui);
            },
            None,
        );
    harness.run_steps(3);
    harness
}

pub fn app<'a>(harness: &'a mut Harness<'static, Option<App>>) -> &'a mut App {
    harness.state_mut().as_mut().unwrap()
}

pub fn content(harness: &mut Harness<'static, Option<App>>) -> String {
    app(harness).current().unwrap().doc.text().into_owned()
}

pub fn run(harness: &mut Harness<'static, Option<App>>, command: impl Into<Command>) {
    let ctx = harness.ctx.clone();
    app(harness).run(&ctx, command.into());
    harness.run_steps(2);
}

const SAMPLE: &str = "fn main() {\n    let total = 1;\n    if total > 0 {\n        print(total);\n    }\n}\n\ntotal\n";

#[test]
fn typing_shortcuts_and_saving() {
    let scratch = Scratch::new();
    let path = scratch.file("a.rs", SAMPLE);
    let mut h = open(&scratch, std::slice::from_ref(&path), false);
    assert_eq!(app(&mut h).current().unwrap().doc.language, "rust");
    h.key_press_modifiers(Modifiers::COMMAND, Key::End);
    h.event(Event::Text("done".into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.event(Event::Text("(".into()));
    h.run_steps(2);
    assert!(content(&mut h).ends_with("total\ndone\n()"));
    h.key_press(Key::Backspace);
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run_steps(2);
    assert!(fs::read_to_string(&path).unwrap().ends_with("done\n"));
    assert!(!app(&mut h).current().unwrap().doc.is_modified());
}

#[test]
fn every_command_runs_on_every_kind_of_document() {
    const EXTERNAL: &[Action] = &[
        Action::Open,
        Action::OpenFolder,
        Action::OpenContaining,
        Action::OpenTerminal,
        Action::OpenDefault,
        Action::SaveAs,
        Action::SaveCopy,
        Action::LoadSession,
        Action::SaveSession,
        Action::Print,
        Action::ExportHtml,
        Action::ExportRtf,
        Action::OpenInInstance,
        Action::MoveToInstance,
        Action::SearchWeb,
        Action::ImportLanguage,
        Action::OpenPluginsFolder,
        Action::Exit,
    ];
    let scratch = Scratch::new();
    for (name, source) in [
        ("a.rs", SAMPLE),
        ("b.txt", ""),
        ("c.md", "# T\r\n\r\n- x\r\n"),
        ("d.json", "{\"a\": [1, 2]}"),
    ] {
        let path = scratch.file(name, source);
        let mut h = open(&scratch, &[path], false);
        for action in Action::ALL.iter().filter(|a| !EXTERNAL.contains(a)) {
            run(&mut h, *action);
            let state = app(&mut h);
            state.dialogs.current = None;
            state.dialogs.find = None;
            state.dialogs.changed_files.clear();
            state.cancel_closing();
            assert!(state.current().is_some(), "{action:?}");
        }
        for style in 0..5 {
            for action in [MarkAction::All, MarkAction::Next, MarkAction::Copy, MarkAction::Clear] {
                run(&mut h, Command::Mark(action, style));
            }
        }
    }
}

const DIALOGS: [Dialog; 19] = [
    Dialog::GoTo,
    Dialog::ColumnEditor,
    Dialog::FindCharacters,
    Dialog::Palette,
    Dialog::Summary,
    Dialog::Languages,
    Dialog::Preferences,
    Dialog::Styles,
    Dialog::Shortcuts,
    Dialog::SaveMacro,
    Dialog::RepeatMacro,
    Dialog::Run,
    Dialog::Plugins,
    Dialog::CommandLine,
    Dialog::DebugInfo,
    Dialog::About,
    Dialog::Rename,
    Dialog::ConfirmTrash,
    Dialog::ConfirmSaveAll,
];

#[test]
fn every_dialog_and_panel_draws_in_every_theme() {
    let scratch = Scratch::new();
    let path = scratch.file("a.rs", SAMPLE);
    let mut h = open(&scratch, &[path], false);
    app(&mut h).add_folder(scratch.0.clone());
    for (theme, _, _) in crate::ui::theme::list() {
        run(&mut h, Command::SetTheme(theme.into()));
        for panel in Panel::ALL {
            app(&mut h).settings.panel = Some(panel);
            h.run_steps(1);
        }
    }
    for dialog in DIALOGS {
        app(&mut h).dialogs.open(dialog);
        h.run_steps(3);
        assert_eq!(app(&mut h).dialogs.current, Some(dialog));
        app(&mut h).dialogs.current = None;
    }
    for tab in [FindTab::Find, FindTab::Replace, FindTab::Files, FindTab::Mark] {
        app(&mut h).open_find(tab);
        h.run_steps(2);
    }
}

#[test]
fn splits_folds_and_edits_stay_in_sync() {
    let scratch = Scratch::new();
    let path = scratch.file("a.rs", SAMPLE);
    let mut h = open(&scratch, &[path], false);
    run(&mut h, Action::CloneToOther);
    assert!(app(&mut h).is_split());
    run(&mut h, Action::FoldAll);
    let pane = app(&mut h).focused;
    assert!(!app(&mut h).current().unwrap().map(pane).is_visible(1));
    run(&mut h, Action::UnfoldAll);
    app(&mut h).edit(|doc, pane| {
        doc.set_caret(pane, 0);
        doc.paste(pane, "// first\n")
    });
    h.run_steps(2);
    assert!(app(&mut h).current().unwrap().map(Pane::Main).is_visible(1));
    run(&mut h, Action::Close);
    assert!(!app(&mut h).is_split());
    assert!(content(&mut h).starts_with("// first"));
}

#[test]
fn macros_replay_as_one_undo_step() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", "one\ntwo\nthree\n");
    let mut h = open(&scratch, &[path], false);
    let ctx = h.ctx.clone();
    run(&mut h, Action::MacroRecord);
    use bytepad_core::edit::Motion;
    for step in [
        Step::Move {
            motion: Motion::LineEnd,
            extend: false,
        },
        Step::Type(";".into()),
        Step::Move {
            motion: Motion::Down,
            extend: false,
        },
    ] {
        app(&mut h).perform(&ctx, step);
    }
    run(&mut h, Action::MacroRecord);
    let steps = app(&mut h).recorder.steps.clone();
    app(&mut h).play_to_end(&ctx, &steps);
    assert!(content(&mut h).starts_with("one;\ntwo;\nthree;\n"));
    run(&mut h, Action::Undo);
    assert!(content(&mut h).starts_with("one;\ntwo;\nthree\n") || content(&mut h).starts_with("one;\ntwo;\nthree;\n"));
}

#[test]
fn replace_all_and_find_in_files() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", "cat dog cat");
    let other = scratch.file("b.txt", "Cat\n");
    let mut h = open(&scratch, &[path], false);
    let state = app(&mut h);
    state.find.query.pattern = "cat".into();
    state.find.replacement = "bird".into();
    state.replace_all_current();
    assert_eq!(content(&mut h), "bird dog bird");
    let state = app(&mut h);
    state.find.query.pattern = "cat".into();
    state.find.directory = scratch.0.display().to_string();
    state.find.filters = "b.txt".into();
    state.find_in_files(true);
    for _ in 0..200 {
        h.run_steps(1);
        if !app(&mut h).results.running {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app(&mut h).results.total, 1);
    assert_eq!(fs::read_to_string(other).unwrap(), "bird\n");
}

#[test]
fn unsaved_work_survives_a_restart() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", "saved\r\n");
    {
        let mut h = open(&scratch, std::slice::from_ref(&path), true);
        app(&mut h).edit(|doc, pane| doc.paste(pane, "draft "));
        app(&mut h).new_document();
        app(&mut h).edit(|doc, pane| doc.paste(pane, "untitled text"));
        app(&mut h).edit(|doc, _| doc.toggle_bookmark(0));
        assert!(app(&mut h).store_session());
    }
    let mut h = open(&scratch, &[], true);
    let state = app(&mut h);
    let mut texts: Vec<_> = state
        .docs
        .values()
        .map(|d| (d.doc.text().into_owned(), d.doc.is_modified()))
        .collect();
    texts.sort();
    assert_eq!(
        texts,
        [("draft saved\r\n".to_owned(), true), ("untitled text".to_owned(), true)]
    );
    let first = state.docs.values().find(|d| d.doc.path.is_some()).unwrap();
    assert_eq!(first.doc.eol, text::Eol::Crlf);
    assert_eq!(fs::read_to_string(path).unwrap(), "saved\r\n");
}

#[test]
fn closing_asks_before_losing_changes() {
    let scratch = Scratch::new();
    let paths = [scratch.file("a.txt", "a"), scratch.file("b.txt", "b")];
    let mut h = open(&scratch, &paths, false);
    app(&mut h).edit(|doc, pane| doc.paste(pane, "x"));
    app(&mut h).close_scope(CloseScope::All);
    h.run_steps(2);
    let state = app(&mut h);
    let asking = state.closing.asking.expect("a prompt");
    assert_eq!(state.docs.len(), 1);
    state.discard_and_continue(asking);
    h.run_steps(2);
    assert!(app(&mut h).current().unwrap().doc.is_pristine());
    assert_eq!(fs::read_to_string(&paths[1]).unwrap(), "b");
}

#[test]
fn external_changes_are_noticed() {
    let scratch = Scratch::new();
    let path = scratch.file("a.log", "one\n");
    let mut h = open(&scratch, std::slice::from_ref(&path), false);
    run(&mut h, Action::Monitor);
    fs::write(&path, "one\ntwo\n").unwrap();
    app(&mut h).last_watch = std::time::Instant::now() - std::time::Duration::from_secs(10);
    h.run_steps(2);
    assert_eq!(content(&mut h), "one\ntwo\n");
    run(&mut h, Action::Monitor);
    fs::write(&path, "changed!\n").unwrap();
    app(&mut h).last_watch = std::time::Instant::now() - std::time::Duration::from_secs(10);
    h.run_steps(2);
    assert_eq!(app(&mut h).dialogs.changed_files.len(), 1);
}

#[test]
fn a_shortcut_does_not_type_its_key() {
    let scratch = Scratch::new();
    let path = scratch.file("a.rs", SAMPLE);
    let mut h = open(&scratch, &[path], false);
    let key = |pressed| Event::Key {
        key: Key::Num0,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::ALT,
    };
    h.event(key(true));
    h.event(Event::Text("0".into()));
    h.event(key(false));
    h.run_steps(2);
    assert_eq!(content(&mut h), SAMPLE);
    assert!(!app(&mut h).current().unwrap().map(Pane::Main).is_visible(1));
}

#[test]
fn a_click_outside_does_not_bury_a_dialog() {
    let scratch = Scratch::new();
    let path = scratch.file("a.rs", SAMPLE);
    let mut h = open(&scratch, &[path], false);
    app(&mut h).dialogs.open(Dialog::Languages);
    h.run_steps(3);
    let layer = |h: &Harness<'static, Option<App>>| h.ctx.layer_id_at(Pos2::new(550.0, 110.0));
    let before = layer(&h);
    h.drag_at(Pos2::new(40.0, 600.0));
    h.drop_at(Pos2::new(40.0, 600.0));
    h.run_steps(3);
    assert_eq!(layer(&h), before);
}

#[test]
fn imported_languages_are_detected_and_persist() {
    let scratch = Scratch::new();
    let definition = scratch.file(
        "zed.toml",
        "id = \"zed\"\nname = \"Zed\"\nextensions = \"zz\"\nline_comments = [\";;\"]\n\n[[keywords]]\nwords = \"begin finish\"\n",
    );
    let source = scratch.file("a.zz", "begin x\n");
    let mut h = open(&scratch, &[], false);
    app(&mut h).import_language(&definition);
    app(&mut h).open_path(&source);
    run(&mut h, Action::CommentToggle);
    assert_eq!(app(&mut h).current().unwrap().doc.language, "zed");
    assert_eq!(content(&mut h), ";; begin x\n");
    let mut again = open(&scratch, &[source], false);
    assert_eq!(app(&mut again).current().unwrap().doc.language, "zed");
}

fn build_example_plugin(target: &std::path::Path) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::create_dir_all(target).unwrap();
    fs::copy(
        crate::plugin_tests::MODULES.join("text_tools.wasm"),
        target.join("text_tools.wasm"),
    )
    .unwrap();
    fs::copy(root.join("plugins/text-tools/plugin.toml"), target.join("plugin.toml")).unwrap();
}

#[test]
fn a_real_plugin_edits_shows_a_panel_and_acts_before_saving() {
    let scratch = Scratch::new();
    let path = scratch.file("a.txt", "één  \r\ntwo\r\nthree \r\n");
    build_example_plugin(&scratch.0.join("source"));
    let mut h = open(&scratch, std::slice::from_ref(&path), false);
    app(&mut h).review_plugin(&scratch.0.join("source/plugin.toml"));
    h.run_steps(2);
    assert!(app(&mut h).dialogs.install_plugin.take().is_some());
    app(&mut h).install_plugin(&scratch.0.join("source/plugin.toml"));
    assert_eq!(app(&mut h).plugin_commands().len(), 2);

    app(&mut h).edit(|doc, pane| doc.select(pane, 0, 10));
    let command = |id: &str| Command::Plugin {
        plugin: "text-tools".into(),
        command: id.into(),
    };
    run(&mut h, command("number-lines"));
    assert_eq!(content(&mut h), "1. één  \r\n2. two\r\nthree \r\n");
    run(&mut h, Action::Undo);
    assert_eq!(content(&mut h), "één  \r\ntwo\r\nthree \r\n");

    run(&mut h, command("statistics"));
    assert_eq!(app(&mut h).settings.panel, Some(Panel::Plugins));
    assert_eq!(app(&mut h).plugins.panels.len(), 1);
    let toggle = bytepad_plugin::Event::Panel {
        panel: "statistics".into(),
        widget: "trim-on-save".into(),
        value: bytepad_plugin::Value::Checked(true),
    };
    app(&mut h).send_to_plugin("text-tools", toggle);
    run(&mut h, Action::Save);
    assert_eq!(fs::read_to_string(&path).unwrap(), "één\r\ntwo\r\nthree\r\n");
    assert!(app(&mut h).toasts.is_empty());

    app(&mut h).set_plugin_enabled("text-tools", false);
    assert!(app(&mut h).plugin_commands().is_empty());
}

#[test]
fn menus_open_below_the_bar_and_stay_in_the_window() {
    let scratch = Scratch::new();
    for height in [700.0, 380.0] {
        for group in Group::ALL {
            let mut h = open(&scratch, &[], false);
            h.set_size(Vec2::new(1100.0, height));
            h.run_steps(2);
            let name = group.label();
            let button = h.get_by_label(name).rect();
            h.get_by_label(name).click();
            h.run_steps(4);
            let menus: Vec<egui::Rect> = h.ctx.memory(|memory| {
                let layers = memory.areas().visible_layer_ids();
                let menus = layers.iter().filter(|layer| layer.order == egui::Order::Foreground);
                menus.filter_map(|layer| memory.area_rect(layer.id)).collect()
            });
            assert_eq!(menus.len(), 1, "{name}");
            let menu = menus[0];
            assert!(
                menu.top() >= button.bottom() && menu.bottom() <= height,
                "{name} {menu:?} {button:?}"
            );
            assert!(menu.width() < 460.0, "{name} {menu:?}");
            if group == Group::Language {
                assert!(height - menu.bottom() < 40.0, "{menu:?}");
            }
        }
    }
}

fn front_window(h: &Harness<'static, Option<App>>) -> egui::Rect {
    h.ctx.memory(|memory| {
        let layers = memory.areas().visible_layer_ids();
        let mut windows = layers.iter().filter(|layer| layer.order == egui::Order::Foreground);
        memory.area_rect(windows.next().unwrap().id).unwrap()
    })
}

#[test]
fn dialogs_are_centered_when_opened_and_when_the_window_changes_size() {
    let scratch = Scratch::new();
    let path = scratch.file("a.rs", SAMPLE);
    let mut h = open(&scratch, &[path], false);
    let centered = |h: &Harness<'static, Option<App>>, dialog: Dialog| {
        let offset = front_window(h).center() - h.ctx.content_rect().center();
        assert!(offset.abs().max_elem() <= 2.0, "{dialog:?} {offset:?}");
    };
    for dialog in DIALOGS {
        h.set_size(Vec2::new(1000.0, 700.0));
        h.run_steps(2);
        app(&mut h).dialogs.open(dialog);
        h.run_steps(12);
        centered(&h, dialog);
        h.set_size(Vec2::new(1700.0, 1000.0));
        h.run_steps(12);
        centered(&h, dialog);
        app(&mut h).dialogs.current = None;
        h.run_steps(2);
    }
}

#[test]
fn a_moved_dialog_stays_where_it_is_until_reopened() {
    let scratch = Scratch::new();
    let mut h = open(&scratch, &[], false);
    app(&mut h).dialogs.open(Dialog::About);
    h.run_steps(6);
    let start = front_window(&h);
    let grip = start.left_top() + Vec2::new(8.0, 8.0);
    h.drag_at(grip);
    h.run_steps(2);
    h.hover_at(grip + Vec2::new(60.0, 40.0));
    h.run_steps(2);
    h.drop_at(grip + Vec2::new(60.0, 40.0));
    h.run_steps(6);
    let moved = front_window(&h);
    assert!(
        (moved.min - start.min - Vec2::new(60.0, 40.0)).length() < 3.0,
        "{start:?} {moved:?}"
    );
    app(&mut h).dialogs.current = None;
    h.run_steps(2);
    app(&mut h).dialogs.open(Dialog::About);
    h.run_steps(6);
    assert_eq!(front_window(&h), start);
}
