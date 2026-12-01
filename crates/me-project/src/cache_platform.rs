use std::{fs::Metadata, io, path::Path};

#[cfg(windows)]
pub(crate) fn parent_process_id() -> Option<u32> {
    use windows_sys::Win32::{Foundation::{CloseHandle, INVALID_HANDLE_VALUE}, System::Diagnostics::ToolHelp::*};
    // The snapshot and PROCESSENTRY32W remain valid while walking the process table.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE { return None; }
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let pid = std::process::id();
        let mut found = None;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            if entry.th32ProcessID == pid { found = Some(entry.th32ParentProcessID); break; }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

#[cfg(unix)]
pub(crate) fn parent_process_id() -> Option<u32> { Some(unsafe { libc::getppid() } as u32) }

#[cfg(not(any(unix, windows)))]
pub(crate) fn parent_process_id() -> Option<u32> { None }

/// Check Windows sharing for deletion without changing the entry. Ask for write-attributes
/// access only when the caller has explicitly authorized clearing a read-only file.
#[cfg(windows)]
pub(crate) fn preflight_delete(path: &Path, meta: &Metadata, clear_readonly: bool) -> io::Result<()> {
    use std::{fs::OpenOptions, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}};
    use windows_sys::Win32::Storage::FileSystem::*;
    let attributes = if clear_readonly && meta.permissions().readonly() { FILE_WRITE_ATTRIBUTES } else { 0 };
    let file = OpenOptions::new().access_mode(DELETE | FILE_READ_ATTRIBUTES | attributes)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    if attributes != 0 && meta.is_file() {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 { return Err(io::Error::last_os_error()); }
        if info.nNumberOfLinks != 1 { return Err(io::Error::other("read-only cache file has multiple hard links")); }
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn preflight_delete(_path: &Path, meta: &Metadata, clear_readonly: bool) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    if clear_readonly && meta.permissions().readonly() && meta.is_file() && meta.nlink() != 1 {
        return Err(io::Error::other("read-only cache file has multiple hard links"));
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn preflight_delete(_path: &Path, _meta: &Metadata, _clear_readonly: bool) -> io::Result<()> { Ok(()) }
