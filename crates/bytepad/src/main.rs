#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cli;
mod command;
mod editor;
mod graphics;
mod instance;
mod platform;
mod plugins;
mod settings;
mod shadow;
mod shortcut;
mod ui;

#[cfg(test)]
mod interface_tests;
#[cfg(test)]
mod plugin_tests;

use eframe::egui::{ViewportBuilder, vec2};
use settings::{Paths, Settings};

fn main() -> eframe::Result {
    platform::restore_library_path();
    bytepad_i18n::select_system();
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let arguments = cli::parse(raw.clone());
    if arguments.version {
        println!("BytePad {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if arguments.help || !arguments.unknown.is_empty() {
        for unknown in &arguments.unknown {
            eprintln!("{unknown}: ?");
        }
        println!("bytepad [options] [file[:line[:column]]]…");
        for (option, key) in cli::OPTIONS {
            println!("  {option:<20} {}", bytepad_i18n::tr(key));
        }
        return Ok(());
    }
    let paths = Paths::discover(arguments.portable.clone());
    let settings: Settings = settings::load(&paths.settings());
    let absolute: Vec<String> = raw.iter().map(|a| absolute(a)).collect();
    let secondary = arguments.new_window || arguments.no_session;
    if settings.single_window && !secondary && instance::forward(&paths.data, &absolute) {
        return Ok(());
    }
    let persist = !secondary && !instance::is_running(&paths.data);
    let mut options = eframe::NativeOptions {
        viewport: ui::window::viewport(
            ViewportBuilder::default()
                .with_title("BytePad")
                .with_app_id("com.meserico.bytepad")
                .with_icon(ui::logo::icon())
                .with_inner_size(vec2(1180.0, 760.0))
                .with_min_inner_size(vec2(520.0, 340.0)),
        ),
        persist_window: persist,
        persistence_path: Some(paths.window()),
        ..Default::default()
    };
    graphics::configure(&mut options);
    let result = eframe::run_native_ext(
        "BytePad",
        options,
        Some(ui::window::context(settings.zoom())),
        Box::new(move |creation| {
            let launch = app::Launch {
                files: arguments.files,
                persist,
                read_only: arguments.read_only,
                language: arguments.language,
            };
            let mut app = app::App::new(&creation.egui_ctx, paths.clone(), launch);
            app.placement = ui::window::Placement::restored(creation.storage);
            app.native = graphics::NativeWindow::new(creation);
            app.shadow = shadow::Shadow::new(creation);
            if persist {
                let _ = instance::listen(&paths.data, app.jobs.outbox());
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(error) = &result {
        graphics::report(error);
    }
    result
}

fn absolute(argument: &str) -> String {
    if argument.starts_with('-') {
        return argument.to_owned();
    }
    std::path::absolute(argument).map_or_else(|_| argument.to_owned(), |p| p.display().to_string())
}
