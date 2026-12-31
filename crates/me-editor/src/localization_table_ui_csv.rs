use super::{App, EditorState, Table, UiNodeId, UiTree, actions, kit, pk, table_locales, ui};
use std::{fs, path::PathBuf};

const IMPORT: &str = "LocTableImportCsvBtn";
const EXPORT: &str = "LocTableExportCsvBtn";
const TEMPLATE: &str = "LocTableCsvTemplateBtn";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action { Import, Export, Template }

impl Action {
    fn title(self) -> &'static str {
        match self { Self::Import => "Import CSV", Self::Export => "Export CSV", Self::Template => "Save CSV Template" }
    }
}

pub(super) fn toolbar(tree: &mut UiTree, state: &EditorState, heading: UiNodeId, valid: bool) {
    let supported = cfg!(windows) || me_platform::dialog::SUPPORTED;
    let row = kit::row(tree, "LocTableCsvToolbar", 23.0, 4.0, [0.0; 2]);
    tree.add_child(heading, row);
    ui::button(tree, state, row, IMPORT, "Import CSV", pk::TEXT, supported && valid && !state.is_playing);
    ui::button(tree, state, row, EXPORT, "Export CSV", pk::TEXT, supported && valid);
    ui::button(tree, state, heading, TEMPLATE, "Save CSV Template", pk::TEXT, supported);
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool { command_with_picker(id, state, app, choose) }

fn command_with_picker(id: &str, state: &mut EditorState, app: &mut App, choose: impl FnOnce(Action) -> Result<Option<PathBuf>, String>) -> bool {
    let action = match id { IMPORT => Action::Import, EXPORT => Action::Export, TEMPLATE => Action::Template, _ => return false };
    if action == Action::Import && state.is_playing { return true; }
    let inspector = state.localization_authoring.table.get_mut();
    if state.selected_asset.as_deref() != Some(inspector.path.as_path()) || inspector.draft.is_none() { return true; }
    actions::finish_field(state, app);
    let inspector = state.localization_authoring.table.get_mut();
    let Some(draft) = &mut inspector.draft else { return true; };
    let result: Result<Option<String>, String> = (|| {
        let Some(path) = choose(action)? else { return Ok(None); };
        if action == Action::Import {
            let bytes = fs::read(&path).map_err(|error| format!("Could not read {}: {error}", path.display()))?;
            let imported = draft.author.import_csv(&bytes)?;
            if imported == draft.author { return Ok(Some("CSV matches the current draft.".into())); }
            draft.edit(|table| *table = imported);
            inspector.reveal = None;
            inspector.page = 0;
            state.insp_scroll = 0.0;
            return Ok(Some("Imported CSV into the draft. Apply to save changes.".into()));
        }
        if !path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("csv")) { return Err("Choose a .csv destination.".into()); }
        let locales = table_locales(app, &draft.author);
        let template = Table::new(String::new());
        let table = if action == Action::Template { &template } else { &draft.author };
        table.save_csv(&path, locales).map_err(|error| format!("Could not write {}: {error}", path.display()))?;
        Ok(Some(format!("Saved {}", path.display())))
    })();
    match result {
        Ok(None) => {}
        Ok(Some(status)) => { inspector.error = None; state.status_message = status; }
        Err(error) => {
            inspector.error = Some(error.clone());
            state.status_message = error.clone();
            state.log("ERR", error);
        }
    }
    true
}

fn choose(action: Action) -> Result<Option<PathBuf>, String> {
    let name = if action == Action::Template { "string-table-template.csv" } else { "string-table.csv" };
    choose_file(action == Action::Import, action.title(), FileFormat::Csv, name)
}

#[derive(Clone, Copy)]
pub(super) enum FileFormat { Csv, Xliff }

impl FileFormat {
    fn label(self) -> &'static str { match self { Self::Csv => "CSV files", Self::Xliff => "XLIFF files" } }
    fn patterns(self) -> &'static [&'static str] { match self { Self::Csv => &["*.csv"], Self::Xliff => &["*.xlf", "*.xliff"] } }
    #[cfg(windows)]
    fn extension(self) -> &'static str { match self { Self::Csv => "csv", Self::Xliff => "xlf" } }
}

#[cfg(windows)]
pub(super) fn choose_file(open: bool, title: &str, format: FileFormat, name: &'static str) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows::{Win32::{Foundation::HWND, System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{Common::COMDLG_FILTERSPEC, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FileOpenDialog, FileSaveDialog, IFileDialog, SIGDN_FILESYSPATH}}, core::PCWSTR};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    let error = |error: windows::core::Error| error.to_string();
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(error)?;
        struct Com;
        impl Drop for Com { fn drop(&mut self) { unsafe { CoUninitialize() }; } }
        let _com = Com;
        let (class, flag) = if open { (&FileOpenDialog, FOS_FILEMUSTEXIST) } else { (&FileSaveDialog, FOS_OVERWRITEPROMPT) };
        let dialog: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER).map_err(error)?;
        dialog.SetOptions(FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | flag).map_err(error)?;
        let wide = |value: &str| value.encode_utf16().chain([0]).collect::<Vec<_>>();
        let label = wide(format.label());
        let patterns = wide(&format.patterns().join(";"));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(patterns.as_ptr()) }]).map_err(error)?;
        let title = wide(title);
        dialog.SetTitle(PCWSTR(title.as_ptr())).map_err(error)?;
        if !open {
            let extension = wide(format.extension());
            let name = wide(name);
            dialog.SetDefaultExtension(PCWSTR(extension.as_ptr())).map_err(error)?;
            dialog.SetFileName(PCWSTR(name.as_ptr())).map_err(error)?;
        }
        let hwnd = GetActiveWindow();
        if let Err(err) = dialog.Show((!hwnd.is_null()).then_some(HWND(hwnd))) {
            if err.code().0 as u32 == 0x800704c7 { return Ok(None); }
            return Err(error(err));
        }
        let path = dialog.GetResult().and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).map_err(error)?;
        let value = std::ffi::OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(value.into()))
    }
}

#[cfg(not(windows))]
pub(super) fn choose_file(open: bool, title: &str, format: FileFormat, name: &'static str) -> Result<Option<PathBuf>, String> {
    use me_platform::dialog::{self, Filter, Kind};
    let filter = Some(Filter { label: format.label(), patterns: format.patterns() });
    let kind = if open { Kind::Open(filter) } else { Kind::Save { name, filter } };
    dialog::choose(kind, title)
}

#[cfg(test)]
#[path = "localization_table_ui_csv_tests.rs"]
mod tests;
