#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathStyle {
    #[default]
    Native,
    WineDrive,
}

impl PathStyle {
    pub fn to_plugin(self, path: &str) -> String {
        match self {
            PathStyle::WineDrive if path.starts_with('/') => {
                format!("Z:{}", path.replace('/', "\\"))
            }
            _ => path.to_owned(),
        }
    }

    pub fn from_plugin(self, path: &str) -> String {
        let drive = path.get(..2).map(str::to_ascii_lowercase);
        match (self, drive.as_deref()) {
            (PathStyle::WineDrive, Some("z:")) => path[2..].replace('\\', "/"),
            _ => path.to_owned(),
        }
    }
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub fn directory(path: &str) -> &str {
    match path.rfind(['/', '\\']) {
        Some(0) => &path[..1],
        Some(index) if path[..index].ends_with(':') => &path[..=index],
        Some(index) => &path[..index],
        None => "",
    }
}

pub fn stem(path: &str) -> &str {
    let name = file_name(path);
    name.rfind('.').map_or(name, |index| &name[..index])
}

pub fn extension(path: &str) -> &str {
    let name = file_name(path);
    name.rfind('.').map_or("", |index| &name[index..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_wine_paths_both_ways() {
        let style = PathStyle::WineDrive;
        assert_eq!(style.to_plugin("/home/a/b.txt"), "Z:\\home\\a\\b.txt");
        assert_eq!(style.from_plugin("z:\\home\\a\\b.txt"), "/home/a/b.txt");
        assert_eq!(style.from_plugin("C:\\x"), "C:\\x");
        assert_eq!(style.from_plugin("é"), "é");
    }

    #[test]
    fn splits_paths() {
        assert_eq!(file_name("C:\\a\\b.c.txt"), "b.c.txt");
        assert_eq!(directory("C:\\b.txt"), "C:\\");
        assert_eq!(directory("/b.txt"), "/");
        assert_eq!(directory("/a/b.txt"), "/a");
        assert_eq!(stem("/a/b.c.txt"), "b.c");
        assert_eq!(extension("/a/b.c.txt"), ".txt");
        assert_eq!(extension("new 1"), "");
    }
}
