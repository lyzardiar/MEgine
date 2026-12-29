//! Desktop file chooser helpers for Linux and macOS.

use std::path::PathBuf;

#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
mod linux;
#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
mod macos;

pub const SUPPORTED: bool = cfg!(all(any(target_os = "linux", target_os = "macos"), not(target_arch = "wasm32")));

#[derive(Clone, Copy)]
pub struct Filter<'a> {
    pub label: &'a str,
    pub patterns: &'a [&'a str],
}

#[derive(Clone, Copy)]
pub enum Kind<'a> {
    Folder,
    Open(Option<Filter<'a>>),
    Save { name: &'a str, filter: Option<Filter<'a>> },
}

/// Return the selected absolute path, or `None` when the dialog is dismissed.
pub fn choose(kind: Kind<'_>, title: &str) -> Result<Option<PathBuf>, String> {
    #[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
    return linux::choose(kind, title);
    #[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
    return macos::choose(kind, title);
    #[cfg(not(all(any(target_os = "linux", target_os = "macos"), not(target_arch = "wasm32"))))]
    {
        let _ = (kind, title);
        Err("The desktop file chooser is unavailable on this platform.".into())
    }
}

#[cfg(any(test, all(any(target_os = "linux", target_os = "macos"), not(target_arch = "wasm32"))))]
fn selection(output: &[u8]) -> Result<Option<&[u8]>, String> {
    let path = output.strip_suffix(b"\n").unwrap_or(output);
    if path.is_empty() { return Ok(None); }
    if !path.starts_with(b"/") || path.contains(&0) { return Err("The file chooser returned an invalid local path.".into()); }
    Ok(Some(path))
}

#[cfg(all(any(target_os = "linux", target_os = "macos"), not(target_arch = "wasm32")))]
fn process_output(output: std::process::Output, program: &str, cancellation: Option<i32>) -> Result<Option<PathBuf>, String> {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    if output.status.success() { return selection(&output.stdout).map(|path| path.map(|path| PathBuf::from(OsString::from_vec(path.to_vec())))); }
    if cancellation.is_some_and(|code| output.status.code() == Some(code)) && output.stdout.is_empty() { return Ok(None); }
    let details = String::from_utf8_lossy(&output.stderr);
    let details = details.trim();
    if details.is_empty() { return Err(format!("The {program} file chooser failed ({}).", output.status)); }
    Err(format!("The {program} file chooser failed: {details}"))
}

#[cfg(test)]
mod tests {
    use super::selection;

    #[test]
    fn chooser_preserves_path_spaces_unicode_and_raw_unix_bytes() {
        assert_eq!(selection("/tmp/霜境 Backup \n".as_bytes()).unwrap(), Some("/tmp/霜境 Backup ".as_bytes()));
        assert_eq!(selection(b"/tmp/a\nname\xff\n").unwrap(), Some(b"/tmp/a\nname\xff".as_slice()));
    }

    #[test]
    fn chooser_distinguishes_cancellation_from_invalid_paths() {
        assert_eq!(selection(b"\n").unwrap(), None);
        assert_eq!(selection(b"").unwrap(), None);
        assert!(selection(b"relative-name\n").is_err());
        assert!(selection(b"file:///tmp/picked\n").is_err());
        assert!(selection(b"/tmp/not\0a-path\n").is_err());
    }
}
