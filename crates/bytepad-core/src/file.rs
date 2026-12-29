use crate::search::Matcher;
use ignore::{WalkBuilder, WalkState, overrides::OverrideBuilder};
use std::{
    fs,
    io::{self, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let existing = fs::metadata(&target).ok();
    let swap = existing
        .as_ref()
        .is_none_or(|meta| !has_hard_links(meta) && !meta.permissions().readonly());
    if swap && write_and_swap(&target, bytes, existing.as_ref()).is_ok() {
        return Ok(());
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&target)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn write_and_swap(target: &Path, bytes: &[u8], existing: Option<&fs::Metadata>) -> io::Result<()> {
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut temporary = std::ffi::OsString::from(".");
    temporary.push(name);
    temporary.push(format!(".{:x}.tmp", crate::lines::random_u64()));
    let temporary = target.with_file_name(temporary);
    let written = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        if let Some(meta) = existing {
            keep_owner(&file, meta)?;
            file.set_permissions(meta.permissions())?;
        }
        file.sync_all()?;
        fs::rename(&temporary, target)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(unix)]
fn has_hard_links(meta: &fs::Metadata) -> bool {
    std::os::unix::fs::MetadataExt::nlink(meta) > 1
}

#[cfg(not(unix))]
fn has_hard_links(_: &fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
fn keep_owner(file: &fs::File, meta: &fs::Metadata) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, fchown};
    let own = file.metadata()?;
    if (own.uid(), own.gid()) == (meta.uid(), meta.gid()) {
        return Ok(());
    }
    fchown(file, Some(meta.uid()), Some(meta.gid()))
}

#[cfg(not(unix))]
fn keep_owner(_: &fs::File, _: &fs::Metadata) -> io::Result<()> {
    Ok(())
}

#[derive(Clone, Debug)]
pub struct FileSearch {
    pub root: PathBuf,
    pub filters: String,
    pub recursive: bool,
    pub hidden: bool,
    pub max_size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineHit {
    pub line: usize,
    pub text: String,
    pub ranges: Vec<Range<usize>>,
}

impl FileSearch {
    pub fn run(
        &self,
        cancel: &AtomicBool,
        visit: impl Fn(&Path) + Send + Sync,
    ) -> Result<(), ignore::Error> {
        let mut overrides = OverrideBuilder::new(&self.root);
        for filter in self
            .filters
            .split([' ', ';', ','])
            .filter(|f| !f.is_empty())
        {
            if filter != "*" && filter != "*.*" {
                overrides.add(filter)?;
            }
        }
        let hidden = self.hidden;
        WalkBuilder::new(&self.root)
            .standard_filters(false)
            .filter_entry(move |entry| {
                hidden
                    || entry.depth() == 0
                    || !entry.file_name().as_encoded_bytes().starts_with(b".")
            })
            .overrides(overrides.build()?)
            .max_depth((!self.recursive).then_some(1))
            .max_filesize(Some(self.max_size))
            .threads(std::thread::available_parallelism().map_or(2, |n| n.get().min(4)))
            .build_parallel()
            .run(|| {
                Box::new(|entry| {
                    if cancel.load(Ordering::Relaxed) {
                        return WalkState::Quit;
                    }
                    if let Ok(entry) = entry
                        && entry.file_type().is_some_and(|t| t.is_file())
                    {
                        visit(entry.path());
                    }
                    WalkState::Continue
                })
            });
        Ok(())
    }
}

pub fn is_binary(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(8192)];
    sample.contains(&0) && !crate::encoding::detect(sample).is_unicode()
        || sample.contains(&0) && std::str::from_utf8(sample).is_ok()
}

pub fn hits(matcher: &Matcher, text: &str) -> Vec<LineHit> {
    const MAX_LINE: usize = 1000;
    let mut found: Vec<LineHit> = Vec::new();
    let mut line = 0;
    let mut start = 0;
    let mut open_line = None;
    for range in matcher.iter(text, 0..text.len()) {
        while let Some(length) =
            next_line(&text[start..]).filter(|length| start + length <= range.start)
        {
            start += length;
            line += 1;
        }
        let end = start
            + text[start..]
                .find(['\n', '\r'])
                .unwrap_or(text.len() - start);
        let limit = floor_boundary(text, end.min(start + MAX_LINE));
        let local = |at: usize| at.clamp(start, limit) - start;
        let relative = local(range.start)..local(range.end);
        if open_line == Some(line) {
            if let Some(hit) = found.last_mut() {
                hit.ranges.push(relative);
            }
        } else {
            open_line = Some(line);
            found.push(LineHit {
                line,
                text: text[start..limit].to_owned(),
                ranges: vec![relative],
            });
        }
    }
    found
}

fn next_line(text: &str) -> Option<usize> {
    let at = text.find(['\n', '\r'])?;
    Some(at + if text[at..].starts_with("\r\n") { 2 } else { 1 })
}

fn floor_boundary(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Query;
    use std::sync::Mutex;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("bytepad-{name}-{:x}", crate::lines::random_u64()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_write_replaces_and_leaves_nothing_behind() {
        let dir = scratch("write");
        let path = dir.join("a.txt");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_keeps_links_and_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("links");
        let (path, link) = (dir.join("a.sh"), dir.join("b.sh"));
        fs::write(&path, "x").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(&path, &link).unwrap();
        write_atomic(&link, b"y").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&path).unwrap(), b"y");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o755
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn walks_with_filters() {
        let dir = scratch("walk");
        fs::create_dir(dir.join("sub")).unwrap();
        for name in ["a.rs", "b.txt", "sub/c.rs", "sub/.hidden.rs"] {
            fs::write(dir.join(name), "x").unwrap();
        }
        let count = |filters: &str, recursive, hidden| {
            let found = Mutex::new(0);
            FileSearch {
                root: dir.clone(),
                filters: filters.into(),
                recursive,
                hidden,
                max_size: 100,
            }
            .run(&AtomicBool::new(false), |_| *found.lock().unwrap() += 1)
            .unwrap();
            found.into_inner().unwrap()
        };
        assert_eq!(count("*.rs", true, false), 2);
        assert_eq!(count("*.rs", false, false), 1);
        assert_eq!(count("*.*", true, true), 4);
        assert_eq!(count("!*.rs", true, false), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn groups_hits_by_line() {
        let matcher = Query::literal("a", true, false).compile().unwrap();
        let found = hits(&matcher, "aa\r\nb\nca");
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].line, found[0].ranges.len()), (0, 2));
        assert_eq!((found[1].line, found[1].ranges[0].clone()), (2, 1..2));
    }
}
