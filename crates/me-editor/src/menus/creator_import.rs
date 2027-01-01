//! File-menu entry for importing a Creator document into a new native project.

use crate::state::EditorState;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

pub(crate) const ACTION: &str = "ImportCreatorDocumentBtn";

enum Event {
    Started(PathBuf),
    Finished(Result<Option<PathBuf>, String>),
}

#[derive(Default)]
pub(crate) struct ImportState {
    events: Option<Receiver<Event>>,
}

pub(crate) fn available(state: &EditorState) -> bool {
    (cfg!(windows) || me_platform::dialog::SUPPORTED) && state.creator_import.events.is_none()
}

pub(crate) fn start(state: &mut EditorState) {
    if !available(state) {
        return;
    }
    state.close_menus();
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new()
        .name("creator-import".into())
        .spawn(move || {
            let result = choose_and_import(&tx);
            let _ = tx.send(Event::Finished(result));
        });
    match spawned {
        Ok(_) => {
            state.creator_import.events = Some(rx);
            state.status_message = "Choose a Creator scene or prefab to import.".into();
        }
        Err(error) => show_error(state, error.to_string()),
    }
}

fn show_error(state: &mut EditorState, error: String) {
    state.push_console(
        "ERR",
        format!("Creator import failed · {error}"),
        None,
        false,
    );
}

pub(crate) fn poll(state: &mut EditorState) {
    let Some(events) = &state.creator_import.events else {
        return;
    };
    match events.try_recv() {
        Ok(Event::Started(path)) => state.log(
            "INFO",
            format!("Importing Creator document into {}", path.display()),
        ),
        Err(TryRecvError::Empty) => {}
        outcome => {
            state.creator_import.events = None;
            match outcome {
                Ok(Event::Finished(Ok(Some(path)))) => state.log(
                    "INFO",
                    format!("Imported native project · {}", path.display()),
                ),
                Ok(Event::Finished(Ok(None))) => {
                    state.status_message = "Creator import cancelled.".into()
                }
                Ok(Event::Finished(Err(error))) => show_error(state, error),
                _ => show_error(state, "Import worker stopped unexpectedly.".into()),
            }
        }
    }
}

fn source_document(selected: &Path) -> Result<(PathBuf, String), String> {
    let path = selected.canonicalize().map_err(|e| e.to_string())?;
    if !path.is_file()
        || !path.extension().is_some_and(|ext| {
            ext.eq_ignore_ascii_case("scene") || ext.eq_ignore_ascii_case("prefab")
        })
    {
        return Err("Choose an existing .scene or .prefab file.".into());
    }
    for assets in path.ancestors().skip(1) {
        if assets.file_name().is_none_or(|name| name != "assets") {
            continue;
        }
        let Some(root) = assets.parent() else {
            continue;
        };
        if root.join("package.json").is_file() {
            let relative = path.strip_prefix(root).unwrap();
            let document = relative
                .to_str()
                .ok_or("The selected document path must be valid Unicode.")?;
            return Ok((
                root.to_owned(),
                document.replace(std::path::MAIN_SEPARATOR, "/"),
            ));
        }
    }
    Err("Choose a document under the assets directory of a Creator project containing package.json.".into())
}

fn destination(source: &Path, selected_parent: &Path) -> Result<PathBuf, String> {
    let parent = selected_parent.canonicalize().map_err(|e| e.to_string())?;
    if !parent.is_dir() || parent.starts_with(source) {
        return Err("Choose a destination folder outside the source Creator project.".into());
    }
    let name = source
        .file_name()
        .ok_or("The source project needs a directory name.")?
        .to_string_lossy();
    for suffix in 1u64.. {
        let folder = if suffix == 1 {
            format!("{name}-Native")
        } else {
            format!("{name}-Native-{suffix}")
        };
        let candidate = parent.join(folder);
        match std::fs::symlink_metadata(&candidate) {
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(candidate),
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("No free project directory name.".into())
}

#[derive(Clone, Copy)]
enum Pick {
    Selection,
    Source,
    Destination,
}

fn is_recipe(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".meimport.json"))
}

fn choose_and_import(events: &Sender<Event>) -> Result<Option<PathBuf>, String> {
    let Some(selected) = browse(Pick::Selection)? else {
        return Ok(None);
    };
    let mut command = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    let root = if is_recipe(&selected) {
        let Some(folder) = browse(Pick::Source)? else {
            return Ok(None);
        };
        command.arg("--import-recipe").arg(&selected);
        folder.canonicalize().map_err(|e| e.to_string())?
    } else if selected
        .file_name()
        .is_some_and(|v| v.eq_ignore_ascii_case("package.json"))
    {
        selected
            .parent()
            .ok_or("Select the project's package.json")?
            .canonicalize()
            .map_err(|e| e.to_string())?
    } else {
        let (root, document) = source_document(&selected)?;
        command.arg("--import-document").arg(document);
        root
    };
    if !root.join("package.json").is_file() || !root.join("assets").is_dir() {
        return Err("Choose a Creator project containing package.json and assets/.".into());
    }
    let Some(parent) = browse(Pick::Destination)? else {
        return Ok(None);
    };
    let output = destination(&root, &parent)?;
    command
        .arg("--import-cocos")
        .arg(root)
        .arg("--import-to")
        .arg(&output);
    #[cfg(windows)]
    let mut diagnostics = {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        let file =
            diagnostic_file().map_err(|e| format!("Could not create the import log · {e}"))?;
        command.stderr(file.try_clone().map_err(|e| e.to_string())?);
        file
    };
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start the editor · {e}"))?;
    let _ = events.send(Event::Started(output.clone()));
    // The importer publishes the complete native project with a single rename.
    // Once published, release the process handle and leave the new window running.
    let report = output.join("Migration/cocos-import.json");
    let manifest = output.join(me_project::PROJECT_FILE);
    loop {
        let status = child.try_wait().map_err(|e| e.to_string())?;
        if let Some(status) = status
            && !status.success()
        {
            let message = format!(
                "Editor exited with {status} while opening {}.",
                output.display()
            );
            #[cfg(windows)]
            if let Ok(detail) = diagnostic_tail(&mut diagnostics)
                && !detail.is_empty()
            {
                return Err(format!("{message}\n{detail}"));
            }
            return Err(message);
        }
        if manifest.is_file() && report.is_file() {
            return Ok(Some(output));
        }
        if status.is_some() {
            return Err(format!(
                "Editor exited before publishing {}.",
                output.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(windows)]
fn diagnostic_file() -> io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_DELETE_ON_CLOSE,
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir();
    loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .attributes(FILE_ATTRIBUTE_TEMPORARY)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(dir.join(format!("me-creator-import-{}-{id}.log", std::process::id())));
        match file {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            other => return other,
        }
    }
}

#[cfg(windows)]
fn diagnostic_tail(file: &mut std::fs::File) -> io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    const MAX: u64 = 4096;
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(MAX)))?;
    let mut bytes = Vec::new();
    file.take(MAX).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
}

#[cfg(not(windows))]
fn browse(pick: Pick) -> Result<Option<PathBuf>, String> {
    use me_platform::dialog::{self, Filter, Kind};
    let (kind, title) = match pick {
        Pick::Selection => (Kind::Open(Some(Filter { label: "Creator assets, package.json or trusted recipe", patterns: &["*.scene", "*.prefab", "package.json", "*.meimport.json"] })), "Import Creator project, scene, Prefab or trusted MEngine recipe"),
        Pick::Source => (Kind::Folder, "Trusted recipe with native scripts — choose the source Creator project folder"),
        Pick::Destination => (Kind::Folder, "Choose a parent folder for the new MEngine project"),
    };
    dialog::choose(kind, title)
}

/// RAII guard for a thread-local COM apartment (`COINIT_APARTMENTTHREADED`).
#[cfg(windows)]
pub(crate) struct ComGuard(());

#[cfg(windows)]
impl ComGuard {
    pub(crate) fn init() -> Result<Self, String> {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map(|()| Self(()))
            .map_err(|error| error.to_string())
    }
}

#[cfg(windows)]
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

#[cfg(windows)]
fn browse(pick: Pick) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
    use windows::Win32::UI::Shell::{
        Common::COMDLG_FILTERSPEC, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
        FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    use windows::core::w;
    let error = |e: windows::core::Error| e.to_string();
    // Each modal shell dialog runs on the import worker's own STA.
    let _com = ComGuard::init()?;
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(error)?;
        let folder = !matches!(pick, Pick::Selection);
        let flags = if folder {
            FOS_PICKFOLDERS
        } else {
            FOS_FILEMUSTEXIST
        };
        dialog
            .SetOptions(FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | flags)
            .map_err(error)?;
        if folder {
            dialog
                .SetTitle(if matches!(pick,Pick::Source) {w!("Trusted recipe with native scripts — choose the source Creator project folder")} else {w!("Choose a parent folder for the new MEngine project")})
                .map_err(error)?;
        } else {
            dialog
                .SetTitle(w!(
                    "Import Creator project, scene, Prefab or trusted MEngine recipe"
                ))
                .map_err(error)?;
            dialog
                .SetFileTypes(&[
                    COMDLG_FILTERSPEC {
                        pszName: w!("Creator assets, package.json or trusted recipe"),
                        pszSpec: w!("*.scene;*.prefab;package.json;*.meimport.json"),
                    },
                    COMDLG_FILTERSPEC {
                        pszName: w!("Trusted MEngine import recipe (may include scripts)"),
                        pszSpec: w!("*.meimport.json"),
                    },
                ])
                .map_err(error)?;
        }
        if let Err(e) = dialog.Show(None) {
            if e.code().0 as u32 == 0x800704c7 {
                return Ok(None);
            }
            return Err(error(e));
        }
        let path = dialog
            .GetResult()
            .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
            .map_err(error)?;
        let value = std::ffi::OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(value.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn resolves_document_under_project_assets_and_chooses_fresh_sibling_output() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base =
            std::env::temp_dir().join(format!("me-creator-menu-{}-{nonce}", std::process::id()));
        fs::create_dir(&base).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(base.clone());
        let project = base.join("示例 Game");
        let assets = project.join("assets");
        let documents = assets.join("levels/assets");
        fs::create_dir_all(&documents).unwrap();
        let selected = documents.join("关卡.scene");
        fs::write(&selected, "[]").unwrap();
        assert!(source_document(&selected).is_err());
        fs::write(project.join("package.json"), "{}").unwrap();
        let (source, document) = source_document(&selected).unwrap();
        assert_eq!(source, project.canonicalize().unwrap());
        assert_eq!(document, "assets/levels/assets/关卡.scene");
        let prefab = assets.join("Sprite.prefab");
        fs::write(&prefab, "[]").unwrap();
        assert_eq!(source_document(&prefab).unwrap().1, "assets/Sprite.prefab");
        let outside = project.join("outside.prefab");
        fs::write(&outside, "[]").unwrap();
        assert!(source_document(&outside).is_err());
        assert!(source_document(&project.join("package.json")).is_err());
        assert!(is_recipe(&base.join("塔防.MEIMPORT.JSON")));
        assert!(!is_recipe(&project.join("package.json")));
        assert!(destination(&source, &documents).is_err());
        let first = destination(&source, &base).unwrap();
        assert_eq!(first.file_name().unwrap(), "示例 Game-Native");
        fs::write(&first, "keep").unwrap();
        let second = destination(&source, &base).unwrap();
        assert_eq!(second.file_name().unwrap(), "示例 Game-Native-2");
        assert!(!second.exists());
        assert_eq!(fs::read(&first).unwrap(), b"keep");
    }
}
