use me_project::{pin_plain_directory, same_absolute_path, same_directory, same_open_file};
use std::{fmt::Display, fs::{DirBuilder, File}, io, path::{Component, Path, PathBuf}};

pub(super) struct Directory {
    pub(super) path: PathBuf,
    opened: Vec<(PathBuf, File)>,
}

impl Directory {
    pub(super) fn open(path: &Path, project: &Path, create: bool) -> Result<Option<Self>, String> {
        validate_absolute(path)?;
        let related = |left: &Path, right: &Path| same_absolute_path(left, right) || same_directory(left, right);
        if path.ancestors().any(|ancestor| related(ancestor, project)) || project.ancestors().any(|ancestor| related(ancestor, path)) {
            return Err(error(path, "extension directories must be outside the current project and must not contain it"));
        }
        let mut opened = Vec::new();
        let ancestors = path.ancestors().collect::<Vec<_>>();
        for ancestor in ancestors.into_iter().rev() {
            let handle = match pin_plain_directory(ancestor) {
                Ok(handle) => handle,
                Err(err) if err.kind() == io::ErrorKind::NotFound && !create => return Ok(None),
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    check_opened(&opened)?;
                    #[cfg_attr(not(unix), allow(unused_mut))]
                    let mut builder = DirBuilder::new();
                    #[cfg(unix)]
                    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
                    match builder.create(ancestor) {
                        Ok(()) => {}
                        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                        Err(err) => return Err(error(ancestor, err)),
                    }
                    pin_plain_directory(ancestor).map_err(|err| error(ancestor, err))?
                }
                Err(err) => return Err(error(ancestor, err)),
            };
            opened.push((ancestor.to_owned(), handle));
        }
        let directory = Self { path: path.to_owned(), opened };
        directory.check()?;
        Ok(Some(directory))
    }

    pub(super) fn check(&self) -> Result<(), String> { check_opened(&self.opened) }
}

fn check_opened(opened: &[(PathBuf, File)]) -> Result<(), String> {
    for (path, handle) in opened {
        let current = pin_plain_directory(path).map_err(|err| error(path, err))?;
        if !same_open_file(handle, &current).map_err(|err| error(path, err))? {
            return Err(error(path, "extension directory changed during access"));
        }
    }
    Ok(())
}

pub(super) fn validate_absolute(path: &Path) -> Result<(), String> {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(error(path, "expected an absolute path without parent traversal"));
    }
    #[cfg(windows)]
    for part in path.components() {
        use std::path::Prefix;
        let invalid = match part {
            Component::Prefix(prefix) => !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_) | Prefix::UNC(_, _) | Prefix::VerbatimUNC(_, _)),
            Component::Normal(name) => {
                let bytes = name.as_encoded_bytes();
                matches!(bytes.last(), Some(b' ' | b'.')) || bytes.iter().any(|byte| matches!(*byte, 0..=31 | b':' | b'*' | b'?' | b'"' | b'<' | b'>' | b'|'))
                    || name.to_str().is_some_and(|name| reserved_name(name.split('.').next().unwrap_or_default().trim_end()))
            }
            _ => false,
        };
        if invalid { return Err(error(path, "invalid Windows extension directory path")); }
    }
    Ok(())
}

pub(super) fn reserved_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(name.as_str(), "con" | "prn" | "aux" | "nul" | "clock$" | "conin$" | "conout$")
        || name.strip_prefix("com").or_else(|| name.strip_prefix("lpt")).is_some_and(|number| matches!(number, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
}

pub(super) fn error(path: &Path, failure: impl Display) -> String { format!("{}: {failure}", path.display()) }
