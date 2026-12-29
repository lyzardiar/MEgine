use super::{Dialog, Folder, OPEN_NATIVE};
use crate::state::EditorState;
use me_app::App;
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
        let mut next = EditorState::for_startup(Some((project.root, project.assets)), !headless);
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
        Err(error) => { reject_open(state, root, error); None }
    }
}

pub(super) fn reject_open(state: &mut EditorState, root: &Path, error: impl std::fmt::Display) {
    state.external_projects.show(Dialog::Folder(Folder::Native), OPEN_NATIVE);
    state.external_projects.path = root.to_string_lossy().into_owned();
    state.external_projects.focus("ExternalPath");
    state.external_projects.error = Some(format!("Could not open MEgine project · {error}"));
}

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
