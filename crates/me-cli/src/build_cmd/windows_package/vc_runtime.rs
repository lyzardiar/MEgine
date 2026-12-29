use super::player_abi;
use std::{collections::{BTreeMap, VecDeque}, fs, path::{Component, Path, PathBuf}};

const VC_FILES: [&str; 3] = ["VCRUNTIME140.dll", "MSVCP140.dll", "VCRUNTIME140_1.dll"];
type RuntimeFiles = BTreeMap<String, PathBuf>;

pub(super) fn complete(player: &Path, files: &mut RuntimeFiles) -> Result<Option<SourceDirectory>, String> {
    let Some((_, bootstrap)) = find(files, VC_FILES[0]) else { return Ok(None); };
    let bootstrap = bootstrap.clone();
    let parent = bootstrap.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut directory = None;
    resolve(player, files, |dll, importer| {
        if directory.is_none() { directory = Some(SourceDirectory::open(parent)?); }
        directory.as_ref().unwrap().find(dll)?.ok_or_else(|| {
            format!("WindowsRuntimeDependencyMissing: {} imports {dll}. Pass --runtime for it or place it beside {}.", importer.display(), bootstrap.display())
        })
    })?;
    Ok(directory)
}

pub(super) fn validate_staged(stage: &Path, player: &str, names: impl Iterator<Item = String>) -> Result<(), String> {
    let mut files: RuntimeFiles = names.map(|name| { let path = stage.join(&name); (name, path) }).collect();
    if find(&files, VC_FILES[0]).is_none() { return Ok(()); }
    resolve(&stage.join(player), &mut files, |dll, importer| {
        Err(format!("WindowsRuntimeDependencyMissing: {} imports {dll}, which is missing from the staged package.", importer.display()))
    })
}

fn find<'a>(files: &'a RuntimeFiles, name: &str) -> Option<(&'a String, &'a PathBuf)> {
    files.iter().find(|(file, _)| file.eq_ignore_ascii_case(name))
}

fn resolve(player: &Path, files: &mut RuntimeFiles, mut missing: impl FnMut(&str, &Path) -> Result<(String, PathBuf), String>) -> Result<(), String> {
    let mut visited = [false; VC_FILES.len()];
    let mut pending = VecDeque::new();
    let mut read_imports = |path: &Path, dll, pending: &mut VecDeque<_>| player_abi::imports(path, dll, |name| {
        if let Some(index) = VC_FILES.iter().position(|file| file.as_bytes().eq_ignore_ascii_case(name)) && !visited[index] {
            visited[index] = true;
            pending.push_back((VC_FILES[index], path.to_owned()));
        }
    });
    let machine = read_imports(player, false, &mut pending)?;
    while let Some((dll, importer)) = pending.pop_front() {
        let path = match find(files, dll) {
            Some((_, path)) => path.clone(),
            None => {
                let (name, path) = missing(dll, &importer)?;
                files.insert(name, path.clone());
                path
            }
        };
        let actual = read_imports(&path, true, &mut pending)?;
        if actual != machine {
            return Err(format!("WindowsRuntimeArchitectureMismatch: {} imports {dll} from {} (machine 0x{actual:04x}); Player {} uses 0x{machine:04x}.",
                importer.display(), path.display(), player.display()));
        }
    }
    Ok(())
}

pub(super) struct SourceDirectory {
    root: PathBuf,
    #[cfg(windows)]
    _pins: Vec<fs::File>,
}

impl SourceDirectory {
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        let error = |path: &Path, error| format!("WindowsRuntimeDirectoryInvalid: {}: {error}", path.display());
        let absolute = std::path::absolute(path).map_err(|err| error(path, err))?;
        let mut root = PathBuf::new();
        #[cfg(windows)]
        let mut pins = Vec::new();
        for component in absolute.components() {
            match component {
                Component::ParentDir => { root.pop(); }
                Component::Normal(_) => {
                    root.push(component);
                    let metadata = fs::symlink_metadata(&root).map_err(|err| error(&root, err))?;
                    if !metadata.is_dir() || crate::font_pack::reparse(&metadata) {
                        return Err(format!("WindowsRuntimeDirectoryInvalid: expected an ordinary directory at {}", root.display()));
                    }
                    #[cfg(windows)]
                    pins.push(me_project::pin_plain_directory(&root).map_err(|err| error(&root, err))?);
                }
                _ => root.push(component),
            }
        }
        Ok(Self { root, #[cfg(windows)] _pins: pins })
    }

    #[cfg(not(windows))]
    pub(super) fn path(&self) -> &Path { &self.root }

    fn find(&self, dll: &str) -> Result<Option<(String, PathBuf)>, String> {
        let error = |error| format!("WindowsRuntimeDirectoryInvalid: {}: {error}", self.root.display());
        let mut found = None;
        for entry in fs::read_dir(&self.root).map_err(error)? {
            let entry = entry.map_err(error)?;
            let Ok(name) = entry.file_name().into_string() else { continue; };
            if !name.eq_ignore_ascii_case(dll) { continue; }
            if found.replace((name, entry.path())).is_some() {
                return Err(format!("WindowsRuntimeDirectoryInvalid: {} contains ambiguous case variants of {dll}.", self.root.display()));
            }
        }
        Ok(found)
    }
}
