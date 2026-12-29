use super::{App, Tone, search::FileHits};
use bytepad_core::document::DocumentId;
use bytepad_i18n::t;
use eframe::egui;
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    Open,
    OpenFolder,
    SaveAs(DocumentId),
    SaveCopy(DocumentId),
    LoadSession,
    SaveSession,
    ExportHtml,
    ExportRtf,
    ImportLanguage,
    SearchFolder,
    PluginLauncher,
    ProjectFiles,
}

pub enum Message {
    Picked(Purpose, Vec<PathBuf>),
    Hits(u64, FileHits),
    SearchDone(u64, Result<usize, String>),
    External(Vec<String>),
    Failed(String),
}

pub struct Jobs {
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    ctx: egui::Context,
}

#[derive(Clone)]
pub struct Outbox {
    sender: Sender<Message>,
    ctx: egui::Context,
}

impl Outbox {
    pub fn send(&self, message: Message) {
        let _ = self.sender.send(message);
        self.ctx.request_repaint();
    }
}

impl Jobs {
    pub fn new(ctx: egui::Context) -> Self {
        let (sender, receiver) = channel();
        Self {
            sender,
            receiver,
            ctx,
        }
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    pub fn outbox(&self) -> Outbox {
        Outbox {
            sender: self.sender.clone(),
            ctx: self.ctx.clone(),
        }
    }

    pub fn pick(&self, purpose: Purpose, directory: Option<PathBuf>, name: Option<String>) {
        let mut dialog = rfd::AsyncFileDialog::new();
        if let Some(directory) = directory.filter(|d| d.is_dir()) {
            dialog = dialog.set_directory(directory);
        }
        if let Some(name) = name {
            dialog = dialog.set_file_name(name);
        }
        let outbox = self.outbox();
        let finish = move |purpose, paths: Vec<PathBuf>| {
            if !paths.is_empty() {
                outbox.send(Message::Picked(purpose, paths));
            }
        };
        let single = |handle: Option<rfd::FileHandle>| {
            handle.map(|h| h.path().to_owned()).into_iter().collect()
        };
        match purpose {
            Purpose::Open | Purpose::ProjectFiles => {
                let future = dialog.pick_files();
                std::thread::spawn(move || {
                    let picked = pollster::block_on(future).unwrap_or_default();
                    finish(
                        purpose,
                        picked.iter().map(|h| h.path().to_owned()).collect(),
                    );
                });
            }
            Purpose::LoadSession | Purpose::ImportLanguage | Purpose::PluginLauncher => {
                let future = dialog.pick_file();
                std::thread::spawn(move || finish(purpose, single(pollster::block_on(future))));
            }
            Purpose::OpenFolder | Purpose::SearchFolder => {
                let future = dialog.pick_folder();
                std::thread::spawn(move || finish(purpose, single(pollster::block_on(future))));
            }
            _ => {
                let future = dialog.save_file();
                std::thread::spawn(move || finish(purpose, single(pollster::block_on(future))));
            }
        }
    }
}

impl App {
    pub(super) fn handle_jobs(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.jobs.receiver.try_recv() {
            match message {
                Message::Picked(purpose, paths) => self.picked(ctx, purpose, paths),
                Message::Hits(search, hits) => self.results.add(search, hits),
                Message::SearchDone(search, outcome) => self.finish_file_search(search, outcome),
                Message::External(arguments) => {
                    let launch = crate::cli::parse(arguments);
                    self.open_targets(launch.files, launch.read_only, launch.language.as_deref());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                Message::Failed(text) => self.toast(Tone::Error, text),
            }
        }
    }

    fn picked(&mut self, ctx: &egui::Context, purpose: Purpose, paths: Vec<PathBuf>) {
        let Some(first) = paths.first().cloned() else {
            return;
        };
        match purpose {
            Purpose::Open => {
                for path in &paths {
                    self.open_path(path);
                }
            }
            Purpose::OpenFolder => self.add_folder(first),
            Purpose::SaveAs(id) => {
                self.save_to(id, first);
                self.continue_closing();
            }
            Purpose::SaveCopy(id) => self.save_copy(id, &first),
            Purpose::LoadSession => self.load_session_file(&first),
            Purpose::SaveSession => {
                let saved = self.write_session_file(&first);
                self.report(saved.map_err(|e| e.to_string()), t!("toast.session_saved"));
            }
            Purpose::ExportHtml => {
                let html = self.export_html(false);
                let saved = std::fs::write(&first, html).map_err(|e| e.to_string());
                self.report(saved, t!("toast.exported"));
            }
            Purpose::ExportRtf => {
                let rtf = self.export_rtf();
                let saved = std::fs::write(&first, rtf).map_err(|e| e.to_string());
                self.report(saved, t!("toast.exported"));
            }
            Purpose::ImportLanguage => self.import_language(&first),
            Purpose::SearchFolder => self.find.directory = first.display().to_string(),
            Purpose::PluginLauncher => self.settings.plugin_launcher = Some(first),
            Purpose::ProjectFiles => self.panels.add_project_files(&mut self.projects, paths),
        }
        ctx.request_repaint();
    }

    pub fn report(&mut self, outcome: Result<(), String>, success: &str) {
        match outcome {
            Ok(()) => self.toast(Tone::Success, success),
            Err(error) => self.toast(Tone::Error, error),
        }
    }
}
