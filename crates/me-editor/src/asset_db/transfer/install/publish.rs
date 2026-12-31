use super::{AssetMeta, DirectoryNames, Entry, at, file_matches, pin_chain, plan};
use me_project::{DirectoryFileId, directory_file_id, open_plain_file, opened_file_id, pin_plain_directory, rename_exclusive, unique_id};
use std::{fs::{self, File}, io::{self, Write}, path::{Path, PathBuf}};

struct AddedFile<'a> {
    staged: PathBuf,
    target: PathBuf,
    expected: &'a [u8],
    written: usize,
    id: DirectoryFileId,
    published: bool,
}

struct Transfer<'a> {
    scratch: PathBuf,
    id: DirectoryFileId,
    pin: Option<File>,
    files: Vec<AddedFile<'a>>,
    directories: Vec<(PathBuf, DirectoryFileId)>,
}

pub(super) fn apply_with(
    project: &Path, entries: &[Entry], expected: &[bool], mut publish: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), String> {
    let project = std::path::absolute(project).map_err(|error| at(project, error))?;
    let _pins = pin_chain(&project).map_err(|error| at(&project, error))?;
    check_plan(&project, entries, expected)?;
    if !expected.contains(&true) { return Ok(()); }
    let mut transfer = Transfer::new(&project)?;
    let result = (|| {
        for (entry, &add) in entries.iter().zip(expected) {
            if !add { continue; }
            let target = project.join(&entry.path);
            transfer.stage_file(AssetMeta::sidecar_path(&target), &entry.meta)?;
            transfer.stage_file(target, &entry.bytes)?;
        }
        check_plan(&project, entries, expected)?;
        transfer.publish_files(&project, &mut publish)?;
        if plan(&project, entries)?.contains(&true) { return Err("Asset targets changed during publication".into()); }
        transfer.remove_stage()
    })();
    result.map_err(|error| {
        let issues = transfer.rollback();
        if issues.is_empty() { error } else { format!("{error}. Rollback: {}", issues.join(". ")) }
    })
}

fn check_plan(project: &Path, entries: &[Entry], expected: &[bool]) -> Result<(), String> {
    if plan(project, entries)?.as_slice() == expected { Ok(()) } else { Err("Asset targets changed after the import preview".into()) }
}

impl<'a> Transfer<'a> {
    fn new(project: &Path) -> Result<Self, String> {
        let scratch = project.join(format!(".mengine-transfer-{}", unique_id().map_err(|error| error.to_string())?));
        fs::create_dir(&scratch).map_err(|error| at(&scratch, error))?;
        let id = directory_file_id(&scratch).map_err(|error| at(&scratch, error))?;
        let pin = pin_plain_directory(&scratch).map_err(|error| at(&scratch, error))?;
        Ok(Self { scratch, id, pin: Some(pin), files: Vec::new(), directories: Vec::new() })
    }

    fn stage_file(&mut self, target: PathBuf, expected: &'a [u8]) -> Result<(), String> {
        let staged = self.scratch.join(format!("file-{}", self.files.len()));
        let mut file = File::create_new(&staged).map_err(|error| at(&staged, error))?;
        let id = opened_file_id(&file).map_err(|error| at(&staged, error))?;
        self.files.push(AddedFile { staged, target, expected, written: 0, id, published: false });
        let added = self.files.last_mut().unwrap();
        while added.written < expected.len() {
            match file.write(&expected[added.written..]) {
                Ok(0) => return Err(at(&added.staged, io::ErrorKind::WriteZero)),
                Ok(count) => added.written += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(at(&added.staged, error)),
            }
        }
        file.sync_all().map_err(|error| at(&added.staged, error))
    }

    fn publish_files(&mut self, project: &Path, publish: &mut impl FnMut(&Path, &Path) -> io::Result<()>) -> Result<(), String> {
        for file in &mut self.files {
            let folder = file.target.parent().unwrap();
            let _pins = ensure_folders(project, folder, &self.scratch, &mut self.directories)?;
            let source = open_plain_file(&file.staged, false, false).map_err(|error| at(&file.staged, error))?;
            if opened_file_id(&source).map_err(|error| at(&file.staged, error))? != file.id {
                return Err(at(&file.staged, "temporary file changed"));
            }
            publish(&file.staged, &file.target).map_err(|error| at(&file.target, error))?;
            file.published = true;
        }
        Ok(())
    }

    fn remove_stage(&mut self) -> Result<(), String> {
        drop(self.pin.take());
        if directory_file_id(&self.scratch).map_err(|error| at(&self.scratch, error))? != self.id {
            return Err(at(&self.scratch, "temporary directory changed"));
        }
        fs::remove_dir(&self.scratch).map_err(|error| at(&self.scratch, error))
    }

    fn rollback(&mut self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.pin.is_none() { self.pin = pin_plain_directory(&self.scratch).ok(); }
        match directory_file_id(&self.scratch) {
            Ok(id) if id == self.id && self.pin.is_some() => {}
            _ => return vec![at(&self.scratch, "temporary directory changed; installation files preserved")],
        }
        for (index, file) in self.files.iter().enumerate().rev() {
            let path = if file.published { &file.target } else { &file.staged };
            let expected = &file.expected[..file.written];
            if let Err(error) = remove_owned(path, &self.scratch.join(format!("recovery-file-{index}")), |path| {
                let read = rollback_read(path)?;
                Ok((opened_file_id(&read)? == file.id && file_matches(&read, expected)?).then_some(read))
            }, |path, _| fs::remove_file(path)) { issues.push(error); }
        }
        for (index, (path, id)) in self.directories.iter().enumerate().rev() {
            if let Err(error) = remove_owned(path, &self.scratch.join(format!("recovery-dir-{index}")), |path| {
                let own = directory_file_id(path)? == *id && fs::read_dir(path)?.next().is_none();
                Ok(own.then_some(()))
            }, |path, _| fs::remove_dir(path)) { issues.push(error); }
        }
        if let Err(error) = self.remove_stage() { issues.push(error); }
        issues
    }
}

fn ensure_folders(project: &Path, folder: &Path, scratch: &Path, created: &mut Vec<(PathBuf, DirectoryFileId)>) -> Result<Vec<File>, String> {
    let mut path = project.to_owned();
    let mut pins = Vec::new();
    for part in folder.strip_prefix(project).map_err(|error| at(folder, error))? {
        path.push(part);
        let pin = match pin_plain_directory(&path) {
            Ok(pin) => pin,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let source = scratch.join(format!("folder-{}", created.len()));
                fs::create_dir(&source).map_err(|error| at(&source, error))?;
                let id = directory_file_id(&source).map_err(|error| at(&source, error))?;
                if let Err(error) = rename_exclusive(&source, &path) {
                    let cleanup = if directory_file_id(&source).ok() == Some(id) { fs::remove_dir(&source).err() } else { None };
                    let error = at(&path, error);
                    return Err(match cleanup { Some(cleanup) => format!("{error}. {}", at(&source, cleanup)), None => error });
                }
                created.push((path.clone(), id));
                pin_plain_directory(&path).map_err(|error| at(&path, error))?
            }
            Err(error) => return Err(at(&path, error)),
        };
        pins.push(pin);
    }
    Ok(pins)
}

// A second writer can change the pathname between checking it and renaming it.
// Check again in quarantine and restore anything that we did not create.
fn remove_owned<T>(
    path: &Path, quarantine: &Path, check: impl Fn(&Path) -> io::Result<Option<T>>, remove: impl FnOnce(&Path, T) -> io::Result<()>,
) -> Result<(), String> {
    let absent = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    let parent = path.parent().unwrap();
    let _pins = match pin_chain(parent) {
        Ok(pins) => pins,
        Err(error) if absent(&error) => return Ok(()),
        Err(error) => return Err(at(path, error)),
    };
    if !DirectoryNames::default().exists(parent, path.file_name().and_then(|name| name.to_str()).unwrap())? { return Ok(()); }
    let owned = match check(path) {
        Ok(Some(owned)) => owned,
        Ok(None) => return Err(at(path, "external changes preserved")),
        Err(error) if absent(&error) => return Ok(()),
        Err(error) => return Err(at(path, error)),
    };
    match rename_exclusive(path, quarantine) {
        Ok(()) => {}
        Err(error) if absent(&error) => return Ok(()),
        Err(error) => return Err(at(path, error)),
    }
    let outcome = match check(quarantine) {
        Ok(Some(current)) => remove(quarantine, current).map_err(|error| at(path, error)),
        Ok(None) => Err(at(path, "external changes preserved")),
        Err(error) => Err(at(path, error)),
    };
    drop(owned);
    if let Err(error) = outcome {
        return Err(match rename_exclusive(quarantine, path) {
            Ok(()) => error,
            Err(restore) => format!("{error}. Cannot restore original name: {restore}. Data preserved at {}", quarantine.display()),
        });
    }
    Ok(())
}

#[cfg(windows)]
fn rollback_read(path: &Path) -> io::Result<File> {
    use me_project::cache_paths::is_reparse_or_symlink;
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ};
    let file = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    let metadata = file.metadata()?;
    if metadata.is_file() && !is_reparse_or_symlink(&metadata) { Ok(file) } else { Err(io::Error::other("expected an ordinary file")) }
}

#[cfg(not(windows))]
fn rollback_read(path: &Path) -> io::Result<File> { open_plain_file(path, false, false) }
