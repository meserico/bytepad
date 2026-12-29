use crate::{
    CommandDef, Host, Limits, Manifest, ManifestError, RunError, instance::Instance, manifest::FILE_NAME,
    strings::Strings,
};
use bytepad_plugin::Event;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub struct PluginEntry {
    pub manifest: Manifest,
    pub folder: PathBuf,
    pub enabled: bool,
    pub builtin: bool,
    pub stopped: Option<String>,
    strings: Strings,
    instance: Option<Instance>,
}

pub struct Root<'a> {
    pub path: &'a Path,
    pub builtin: bool,
    pub enabled: &'a dyn Fn(&str) -> bool,
}

#[derive(Debug)]
pub struct Failure {
    pub id: String,
    pub plugin: String,
    pub error: RunError,
}

#[derive(Default)]
pub struct PluginRegistry {
    pub entries: Vec<PluginEntry>,
    pub invalid: Vec<(PathBuf, ManifestError)>,
    limits: Limits,
}

impl PluginRegistry {
    pub fn discover(roots: &[Root<'_>], locale: &str) -> Self {
        Self::with_limits(roots, locale, Limits::default())
    }

    pub fn with_limits(roots: &[Root<'_>], locale: &str, limits: Limits) -> Self {
        let mut registry = Self {
            limits,
            ..Self::default()
        };
        for root in roots {
            registry.scan(root, locale);
        }
        registry
    }

    fn scan(&mut self, root: &Root<'_>, locale: &str) {
        let mut folders: Vec<PathBuf> = fs::read_dir(root.path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.join(FILE_NAME).is_file())
            .collect();
        folders.sort();
        for folder in folders {
            match Manifest::load(&folder) {
                Ok(manifest) if self.get(&manifest.id).is_some() => {
                    if !root.builtin {
                        self.invalid.push((folder, ManifestError::Identifier(manifest.id)));
                    }
                }
                Ok(manifest) => {
                    let strings = if folder.join("locales").is_dir() {
                        Strings::load(&folder, "", locale)
                    } else {
                        Strings::load(root.path, &format!("{}.", manifest.id), locale)
                    };
                    self.entries.push(PluginEntry {
                        enabled: (root.enabled)(&manifest.id),
                        builtin: root.builtin,
                        manifest,
                        folder,
                        stopped: None,
                        strings,
                        instance: None,
                    });
                }
                Err(error) => self.invalid.push((folder, error)),
            }
        }
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.manifest.id == id) {
            entry.enabled = enabled;
            entry.stopped = None;
            entry.instance = None;
        }
    }

    pub fn get(&self, id: &str) -> Option<&PluginEntry> {
        self.entries.iter().find(|e| e.manifest.id == id)
    }

    pub fn wants(&self, event: &Event) -> bool {
        self.entries.iter().any(|entry| entry.wants(event))
    }

    pub fn broadcast(&mut self, event: &Event, host: &mut dyn Host) -> Vec<Failure> {
        let limits = self.limits;
        self.entries
            .iter_mut()
            .filter(|entry| entry.wants(event))
            .filter_map(|entry| entry.deliver(event, host, limits).err())
            .collect()
    }

    pub fn send(&mut self, plugin: &str, event: &Event, host: &mut dyn Host) -> Result<(), Failure> {
        let limits = self.limits;
        match self
            .entries
            .iter_mut()
            .find(|e| e.manifest.id == plugin && e.is_active())
        {
            Some(entry) => entry.deliver(event, host, limits),
            None => Ok(()),
        }
    }
}

impl PluginEntry {
    pub fn name(&self) -> &str {
        let fallback = if self.manifest.name.is_empty() {
            &self.manifest.id
        } else {
            &self.manifest.name
        };
        self.strings.get("name").unwrap_or(fallback)
    }

    pub fn description(&self) -> &str {
        self.strings.get("description").unwrap_or(&self.manifest.description)
    }

    pub fn command_title<'a>(&'a self, command: &'a CommandDef, locale: &str) -> &'a str {
        let title = Some(command.title(locale))
            .filter(|t| !t.is_empty())
            .unwrap_or(&command.id);
        self.strings.get(&format!("cmd.{}", command.id)).unwrap_or(title)
    }

    pub fn is_active(&self) -> bool {
        self.enabled && self.stopped.is_none()
    }

    pub fn is_running(&self) -> bool {
        self.instance.is_some()
    }

    fn wants(&self, event: &Event) -> bool {
        self.is_active() && event.kind().is_some_and(|kind| self.manifest.events.contains(&kind))
    }

    fn deliver(&mut self, event: &Event, host: &mut dyn Host, limits: Limits) -> Result<(), Failure> {
        let outcome = self.run(event, host, limits);
        outcome.map_err(|error| {
            if error.is_fatal() {
                self.instance = None;
                self.stopped = Some(error.to_string());
            }
            Failure {
                id: self.manifest.id.clone(),
                plugin: self.name().to_owned(),
                error,
            }
        })
    }

    fn run(&mut self, event: &Event, host: &mut dyn Host, limits: Limits) -> Result<(), RunError> {
        let mut instance = match self.instance.take() {
            Some(instance) => instance,
            None => Instance::new(&fs::read(self.folder.join(&self.manifest.module))?, limits)?,
        };
        let outcome = instance.send(
            &self.manifest.id,
            &self.manifest.permissions,
            &self.strings,
            event,
            host,
        );
        self.instance = Some(instance);
        outcome
    }
}

pub fn install(manifest_file: &Path, root: &Path) -> io::Result<()> {
    let source = manifest_file.parent().ok_or(io::ErrorKind::NotFound)?;
    let manifest = Manifest::load(source).map_err(io::Error::other)?;
    let module = fs::read(source.join(&manifest.module))?;
    Instance::new(&module, Limits::default()).map_err(io::Error::other)?;
    let target = root.join(&manifest.id);
    fs::create_dir_all(&target)?;
    if fs::canonicalize(source)? == fs::canonicalize(&target)? {
        return Ok(());
    }
    fs::write(target.join(&manifest.module), module)?;
    for name in [FILE_NAME, "README.md", "LICENSE"] {
        if source.join(name).is_file() {
            fs::copy(source.join(name), target.join(name))?;
        }
    }
    for entry in fs::read_dir(source.join("locales")).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == "lang") {
            fs::create_dir_all(target.join("locales"))?;
            fs::copy(entry.path(), target.join("locales").join(entry.file_name()))?;
        }
    }
    Ok(())
}
