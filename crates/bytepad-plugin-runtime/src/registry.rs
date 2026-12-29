use crate::{Host, Limits, Manifest, ManifestError, RunError, instance::Instance, manifest::FILE_NAME};
use bytepad_plugin::Event;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

pub struct PluginEntry {
    pub manifest: Manifest,
    pub folder: PathBuf,
    pub enabled: bool,
    pub stopped: Option<String>,
    instance: Option<Instance>,
}

#[derive(Debug)]
pub struct Failure {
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
    pub fn discover(root: &Path, disabled: &BTreeSet<String>) -> Self {
        Self::with_limits(root, disabled, Limits::default())
    }

    pub fn with_limits(root: &Path, disabled: &BTreeSet<String>, limits: Limits) -> Self {
        let mut registry = Self {
            limits,
            ..Self::default()
        };
        let mut folders: Vec<PathBuf> = fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.join(FILE_NAME).is_file())
            .collect();
        folders.sort();
        for folder in folders {
            match Manifest::load(&folder) {
                Ok(manifest) if registry.get(&manifest.id).is_some() => {
                    registry.invalid.push((folder, ManifestError::Identifier(manifest.id)));
                }
                Ok(manifest) => registry.entries.push(PluginEntry {
                    enabled: !disabled.contains(&manifest.id),
                    manifest,
                    folder,
                    stopped: None,
                    instance: None,
                }),
                Err(error) => registry.invalid.push((folder, error)),
            }
        }
        registry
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
                plugin: self.manifest.name.clone(),
                error,
            }
        })
    }

    fn run(&mut self, event: &Event, host: &mut dyn Host, limits: Limits) -> Result<(), RunError> {
        let mut instance = match self.instance.take() {
            Some(instance) => instance,
            None => Instance::new(&fs::read(self.folder.join(&self.manifest.module))?, limits)?,
        };
        let outcome = instance.send(&self.manifest.id, &self.manifest.permissions, event, host);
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
    Ok(())
}
