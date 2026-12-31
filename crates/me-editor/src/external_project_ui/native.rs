use super::{Dialog, Folder, State};
use crate::state::EditorState;
use me_app::App;
use me_project::{PROJECT_FILE, Project, ProjectError};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use winit::window::Window;

pub(crate) struct Replacement {
    pub(super) state: EditorState,
    pub(super) app: App,
    pub(super) reporter: me_project::StartupReporter,
    pub(super) scene: Option<PathBuf>,
}

pub(super) fn prepare(state: &mut EditorState, root: &Path, headless: bool) -> Option<Replacement> {
    let mut args = vec![OsString::from("--project"), root.as_os_str().to_owned()];
    if headless { args.push("--nographics".into()); }
    let result = (|| -> me_project::Result<Replacement> {
        let startup = crate::project_startup::Startup::parse(&args)?;
        let project = startup.project.expect("--project resolved the project");
        let mut next = crate::project_startup::editor_state_with(Some(project), !headless);
        if !headless {
            next.native_docks.enabled = state.native_docks.enabled();
            next.ui_scale_factor = state.ui_scale_factor;
        }
        let mut app = crate::build_editor_app(headless);
        crate::preview_lighting::restore(&mut next, &mut app);
        if let Err(error) = next.mixer.sync(&mut app) { next.log("WARN", error); }
        next.sync_game_layout(&mut app);
        let mut scene_path = startup.scene;
        if headless && let Some(scene) = scene_path.take() {
            next.open_scene_document(&scene, &mut app)
                .map_err(|error| me_project::ProjectError::at("SceneCorruptOrUnsupported", &scene, error))?;
        }
        if scene_path.is_none() && !headless { next.select_by_name(&mut app, "HeroSphere"); }
        if !headless {
            next.code.debugger.enable_native_controls();
            next.defer_profiler_start();
        }
        next.apply_camera_to_world(&mut app);
        Ok(Replacement { state: next, app, reporter: startup.reporter, scene: scene_path })
    })();
    match result {
        Ok(next) => Some(next),
        Err(error) => { reject_open(&mut state.external_projects, root, error); None }
    }
}

pub(super) fn open_checked(path: &Path) -> me_project::Result<Project> {
    Project::open(path).and_then(|project| {
        if let Err(error) = project.scene(None, me_project::Role::Editor, false)
            && !crate::scene_recovery::allows_missing_startup(&project.root, &error)
        { return Err(error); }
        Ok(project)
    })
}

pub(super) fn validate_selected(ui: &mut State, path: &Path) {
    if let Err(error) = open_checked(path) {
        reject_open(ui, path, error);
    }
}

pub(super) fn reject_open(ui: &mut State, root: &Path, error: ProjectError) {
    if !matches!(ui.dialog, Some(Dialog::Folder(Folder::Native))) {
        ui.choose_folder(Folder::Native);
        ui.path = me_project::cache_paths::display(root);
    }
    let dir = project_dir(root, &error);
    let reason = match error.code.as_str() {
        "ProjectMissing" => "Project folder does not exist",
        "ProjectUnreadable" => unreadable_reason(dir),
        "ManifestMissing" if looks_like_creator_project(dir) => "Cocos Creator project. Use Open External Project.",
        "ManifestMissing" => "Project folder is missing meproject.ron",
        "InvalidManifest" => "meproject.ron is unreadable or invalid",
        "UnsupportedProjectSchema" => "meproject.ron uses an unsupported schema",
        "SceneCorruptOrUnsupported" => "Could not load the startup scene",
        _ => "Could not open MEgine project",
    };
    ui.native_folder_hint = if error.code == "ProjectMissing" { error.path.as_deref().or(Some(root)).and_then(nearby_project) } else { None };
    ui.error = Some(format!("{reason} · {error}"));
    ui.focus("ExternalPath");
}

fn project_dir<'a>(root: &'a Path, error: &'a ProjectError) -> &'a Path {
    let path = error.path.as_deref().unwrap_or(root);
    if path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PROJECT_FILE)) {
        path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(path)
    } else {
        path
    }
}

fn unreadable_reason(path: &Path) -> &'static str {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_dir() => "Path is not a folder",
        Err(err) => unreadable_reason_for_kind(err.kind()),
        Ok(_) => "Could not access the project folder",
    }
}

fn unreadable_reason_for_kind(kind: std::io::ErrorKind) -> &'static str {
    if kind == std::io::ErrorKind::PermissionDenied { "Permission denied accessing folder" }
    else { "Could not access the project folder" }
}

fn looks_like_creator_project(dir: &Path) -> bool {
    const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
    if !std::fs::symlink_metadata(dir.join("assets")).is_ok_and(|meta| meta.is_dir()) { return false; }
    let manifest = dir.join("package.json");
    if !std::fs::symlink_metadata(&manifest).is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_MANIFEST_BYTES) {
        return false;
    }
    let Ok(bytes) = std::fs::read(&manifest) else { return false; };
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .is_ok_and(|value| value.get("creator").is_some_and(serde_json::Value::is_object))
}

fn nearby_project(missing: &Path) -> Option<String> {
    let name = missing.file_name()?.to_str()?;
    let base = name.trim_end_matches(|ch: char| ch.is_ascii_digit());
    if base.is_empty() || base == name { return None; }
    let sibling = missing.with_file_name(base);
    let parent = missing.parent()?.canonicalize().ok()?;
    let target = sibling.canonicalize().ok()?;
    if target.parent()? != parent.as_path() || !std::fs::symlink_metadata(target.join(PROJECT_FILE)).ok()?.is_file() { return None; }
    let project = Project::open(&target).ok()?;
    (project.root == target).then(|| me_project::cache_paths::display(&sibling))
}

#[cfg(test)]
mod tests;

#[cfg(windows)]
pub(super) fn browse(window: &Window, kind: Folder) -> Result<Option<PathBuf>, String> {
    use windows::Win32::{Foundation::HWND, System::Com::{COINIT_APARTMENTTHREADED, CLSCTX_INPROC_SERVER, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileDialog, SIGDN_FILESYSPATH}};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let error = |err: windows::core::Error| err.to_string();
    let hwnd = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    };
    // The modal picker owns its COM interfaces on the editor window thread.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(error)?;
        struct Com;
        impl Drop for Com { fn drop(&mut self) { unsafe { CoUninitialize() }; } }
        let _com = Com;
        let (class, flags) = if kind == Folder::Export { (&FileSaveDialog, FOS_OVERWRITEPROMPT) } else { (&FileOpenDialog, FOS_PICKFOLDERS) };
        let dialog: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER).map_err(error)?;
        dialog.SetOptions(FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | flags).map_err(error)?;
        if kind == Folder::Export {
            use windows::{Win32::UI::Shell::Common::COMDLG_FILTERSPEC, core::w};
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("JSON report"), pszSpec: w!("*.json") }]).map_err(error)?;
            dialog.SetDefaultExtension(w!("json")).map_err(error)?;
            dialog.SetFileName(w!("compatibility-report.json")).map_err(error)?;
        }
        if let Err(err) = dialog.Show(hwnd) {
            if err.code().0 as u32 == 0x800704c7 { return Ok(None); }
            return Err(error(err));
        }
        let path = dialog.GetResult().and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).map_err(error)?;
        use std::os::windows::ffi::OsStringExt;
        let value = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(PathBuf::from(value)))
    }
}

#[cfg(not(windows))]
pub(super) fn browse(_window: &Window, kind: Folder) -> Result<Option<PathBuf>, String> {
    use me_platform::dialog::{self, Filter, Kind};
    let (kind, title) = match kind {
        Folder::Native => (Kind::Folder, "Choose a folder"),
        Folder::External => (Kind::Folder, "Choose an external project folder"),
        Folder::Export => (Kind::Save { name: "compatibility-report.json", filter: Some(Filter { label: "JSON report", patterns: &["*.json"] }) }, "Export Compatibility Report"),
    };
    dialog::choose(kind, title)
}
