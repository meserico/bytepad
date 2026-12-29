use super::{
    super::{
        icons::{Icon, IconButton},
        menu,
    },
    Row, filter_box,
};
use crate::{
    app::{App, files::file_name, jobs::Purpose},
    command::Action,
    settings::ProjectNode,
};
use bytepad_i18n::t;
use eframe::egui::{ScrollArea, TextEdit, Ui};
use std::path::{Path, PathBuf};

const LISTING_LIMIT: usize = 5000;

fn read(path: &Path) -> Vec<(PathBuf, bool)> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    let mut list: Vec<(PathBuf, bool)> = entries
        .flatten()
        .take(LISTING_LIMIT)
        .map(|entry| {
            let path = entry.path();
            let folder = entry
                .file_type()
                .is_ok_and(|t| t.is_dir() || t.is_symlink() && path.is_dir());
            (path, folder)
        })
        .collect();
    list.sort_by_cached_key(|(path, folder)| (!folder, file_name(path).to_lowercase()));
    list
}

pub fn workspace(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if IconButton::new(Icon::Plus, Action::OpenFolder.label())
            .size(26.0)
            .show(ui)
            .clicked()
        {
            app.run(&ui.ctx().clone(), Action::OpenFolder.into());
        }
        if IconButton::new(Icon::Refresh, t!("panel.refresh"))
            .size(26.0)
            .show(ui)
            .clicked()
        {
            app.panels.listings.clear();
        }
        if IconButton::new(Icon::ChevronRight, t!("panel.collapse"))
            .size(26.0)
            .show(ui)
            .clicked()
        {
            app.panels.expanded.clear();
        }
    });
    filter_box(app, ui);
    if app.folders.is_empty() {
        super::super::muted(ui, t!("panel.no_folder"));
        return;
    }
    ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        for folder in app.folders.clone() {
            node(app, ui, &folder, true, 0);
        }
    });
}

fn node(app: &mut App, ui: &mut Ui, path: &Path, folder: bool, depth: usize) {
    let name = file_name(path);
    let filter = app.panels.filter.to_lowercase();
    if !folder && !filter.is_empty() && !name.to_lowercase().contains(&filter) {
        return;
    }
    let open = folder && app.panels.expanded.contains(path);
    let selected = app.current().and_then(|d| d.doc.path.as_deref()) == Some(path);
    let color = if folder { app.theme.accent } else { app.theme.muted };
    let row = Row {
        depth,
        icon: Some((if folder { Icon::Folder } else { Icon::File }, color)),
        arrow: folder.then_some(open),
        text: &name,
        detail: "",
        selected,
    };
    let response = row.show(app, ui);
    response.context_menu(|ui| {
        menu::context(ui, |ui| {
            if depth == 0 && menu::item(ui, t!("panel.remove"), "", false, true) {
                app.folders.retain(|f| f != path);
            }
            if menu::item(ui, Action::CopyPath.label(), "", false, true) {
                app.copy_text(path.display().to_string());
            }
            if menu::item(ui, Action::OpenDefault.label(), "", false, true) {
                let _ = open::that_detached(path);
            }
            if folder && menu::item(ui, Action::FindInFiles.label(), "", false, true) {
                app.open_find(crate::ui::dialogs::FindTab::Files);
                app.find.directory = path.display().to_string();
            }
            if folder && menu::item(ui, Action::OpenTerminal.label(), "", false, true) {
                let _ = crate::platform::open_terminal(path);
            }
        });
    });
    if response.clicked() {
        if folder {
            if open {
                app.panels.expanded.remove(path);
            } else {
                app.panels.listings.remove(path);
                app.panels.expanded.insert(path.to_owned());
            }
        } else {
            app.open_path(path);
        }
    }
    if open {
        let children = app
            .panels
            .listings
            .entry(path.to_owned())
            .or_insert_with(|| read(path))
            .clone();
        for (child, is_folder) in children {
            node(app, ui, &child, is_folder, depth + 1);
        }
    }
}

pub fn children_at<'a>(projects: &'a mut Vec<ProjectNode>, path: &[usize]) -> &'a mut Vec<ProjectNode> {
    let Some((first, rest)) = path.split_first() else {
        return projects;
    };
    if !matches!(projects.get(*first), Some(ProjectNode::Group { .. })) {
        return projects;
    }
    match &mut projects[*first] {
        ProjectNode::Group { children, .. } => children_at(children, rest),
        ProjectNode::File(_) => unreachable!("checked above"),
    }
}

enum Edit {
    Remove(Vec<usize>),
    AddGroup(Vec<usize>),
    AddFiles(Vec<usize>),
    Rename(Vec<usize>, String),
}

pub fn project(app: &mut App, ui: &mut Ui) {
    let mut edit = None;
    ui.horizontal(|ui| {
        if IconButton::new(Icon::Folder, t!("project.add_group"))
            .size(26.0)
            .show(ui)
            .clicked()
        {
            edit = Some(Edit::AddGroup(Vec::new()));
        }
        if IconButton::new(Icon::Plus, t!("project.add_files"))
            .size(26.0)
            .show(ui)
            .clicked()
        {
            edit = Some(Edit::AddFiles(Vec::new()));
        }
    });
    if app.projects.is_empty() {
        super::super::muted(ui, t!("project.empty"));
    }
    let nodes = app.projects.clone();
    ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        branch(app, ui, &nodes, &mut Vec::new(), &mut edit);
    });
    let Some(edit) = edit else { return };
    match edit {
        Edit::Remove(mut path) => {
            if let Some(last) = path.pop() {
                let siblings = children_at(&mut app.projects, &path);
                if last < siblings.len() {
                    siblings.remove(last);
                }
            }
        }
        Edit::AddGroup(mut path) => {
            let siblings = children_at(&mut app.projects, &path);
            siblings.push(ProjectNode::Group {
                name: t!("project.new_group").into(),
                children: Vec::new(),
            });
            let index = siblings.len() - 1;
            app.panels.open_groups.insert(path.clone());
            path.push(index);
            app.panels.renaming = Some((path, t!("project.new_group").into()));
        }
        Edit::AddFiles(path) => {
            app.panels.project_target = path;
            app.jobs.pick(Purpose::ProjectFiles, app.directory(), None);
        }
        Edit::Rename(mut path, new) => {
            if let Some(last) = path.pop()
                && let Some(ProjectNode::Group { name, .. }) = children_at(&mut app.projects, &path).get_mut(last)
                && !new.trim().is_empty()
            {
                *name = new;
            }
        }
    }
}

fn branch(app: &mut App, ui: &mut Ui, nodes: &[ProjectNode], path: &mut Vec<usize>, edit: &mut Option<Edit>) {
    for (index, node) in nodes.iter().enumerate() {
        path.push(index);
        match node {
            ProjectNode::Group { name, children } => {
                let open = app.panels.open_groups.contains(path);
                let renaming = app.panels.renaming.as_ref().is_some_and(|r| r.0 == *path);
                if renaming && let Some((_, text)) = &mut app.panels.renaming {
                    let response = ui.add(TextEdit::singleline(text).desired_width(f32::INFINITY));
                    if response.lost_focus() {
                        *edit = Some(Edit::Rename(path.clone(), text.clone()));
                        app.panels.renaming = None;
                    } else {
                        response.request_focus();
                    }
                } else {
                    let row = Row {
                        depth: path.len() - 1,
                        icon: Some((Icon::Project, app.theme.accent)),
                        arrow: Some(open),
                        text: name,
                        detail: "",
                        selected: false,
                    };
                    let response = row.show(app, ui);
                    if response.clicked() && !app.panels.open_groups.remove(path) {
                        app.panels.open_groups.insert(path.clone());
                    }
                    response.context_menu(|ui| {
                        menu::context(ui, |ui| {
                            if menu::item(ui, t!("project.add_files"), "", false, true) {
                                *edit = Some(Edit::AddFiles(path.clone()));
                            }
                            if menu::item(ui, t!("project.add_group"), "", false, true) {
                                *edit = Some(Edit::AddGroup(path.clone()));
                            }
                            if menu::item(ui, Action::Rename.label(), "", false, true) {
                                app.panels.renaming = Some((path.clone(), name.clone()));
                            }
                            if menu::item(ui, t!("panel.remove"), "", false, true) {
                                *edit = Some(Edit::Remove(path.clone()));
                            }
                        });
                    });
                }
                if open {
                    branch(app, ui, children, path, edit);
                }
            }
            ProjectNode::File(file) => {
                let selected = app.current().and_then(|d| d.doc.path.as_deref()) == Some(file);
                let name = file_name(file);
                let row = Row {
                    depth: path.len() - 1,
                    icon: Some((Icon::File, app.theme.muted)),
                    arrow: None,
                    text: &name,
                    detail: "",
                    selected,
                };
                let response = row.show(app, ui).on_hover_text(file.display().to_string());
                if response.clicked() {
                    app.open_path(file);
                }
                response.context_menu(|ui| {
                    menu::context(ui, |ui| {
                        if menu::item(ui, t!("panel.remove"), "", false, true) {
                            *edit = Some(Edit::Remove(path.clone()));
                        }
                    });
                });
            }
        }
        path.pop();
    }
}
