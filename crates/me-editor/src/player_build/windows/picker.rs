use super::Browse;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use ::windows::{Win32::{
    Foundation::HWND,
    System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
    UI::Shell::{Common::COMDLG_FILTERSPEC, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
}, core::{Error, w}};
use winit::{raw_window_handle::{HasWindowHandle, RawWindowHandle}, window::Window};

pub(super) fn choose(window: &Window, browse: Browse) -> Result<Vec<PathBuf>, String> {
    let hwnd = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    };
    let error = |error: Error| error.to_string();
    let (title, name, filter) = match browse {
        Browse::Player => (w!("Choose a Windows x64 LAN Player"), w!("Windows executable"), w!("*.exe")),
        Browse::Runtimes => (w!("Choose runtime DLLs to include"), w!("Windows runtime DLLs"), w!("*.dll")),
    };
    // Keep the file dialog and its COM objects on the editor window thread.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(error)?;
        struct Apartment;
        impl Drop for Apartment { fn drop(&mut self) { unsafe { CoUninitialize() }; } }
        let _apartment = Apartment;
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(error)?;
        let mut options = FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST;
        if matches!(browse, Browse::Runtimes) { options |= FOS_ALLOWMULTISELECT; }
        dialog.SetOptions(options).map_err(error)?;
        dialog.SetTitle(title).map_err(error)?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: name, pszSpec: filter }]).map_err(error)?;
        if let Err(error) = dialog.Show(hwnd) {
            if error.code().0 as u32 == 0x800704c7 { return Ok(Vec::new()); }
            return Err(error.to_string());
        }
        let results = dialog.GetResults().map_err(error)?;
        (0..results.GetCount().map_err(error)?).map(|index| {
            let value = results.GetItemAt(index).and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).map_err(error)?;
            let path = PathBuf::from(OsString::from_wide(value.as_wide()));
            CoTaskMemFree(Some(value.0.cast()));
            Ok(path)
        }).collect()
    }
}
