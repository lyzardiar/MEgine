use super::{PATH_INVALID, failure};
use me_project::{Result, cache_paths::is_reparse_or_symlink};
use std::{cmp::Ordering, collections::BTreeMap, fs::{self, File, OpenOptions}, io, path::{Path, PathBuf}};

pub(super) fn validate_path(path: &str) -> std::result::Result<(), &'static str> {
    if path.encode_utf16().count() >= 32_767 { return Err("path exceeds the Windows length limit"); }
    for part in path.split('/') {
        if part.is_empty() || matches!(part, "." | "..") { return Err("expected a normalized relative path"); }
        if part.encode_utf16().count() > 255 { return Err("path component exceeds the Windows length limit"); }
        if part.ends_with(['.', ' ']) { return Err("Windows path component ends with a dot or space"); }
        if part.chars().any(|ch| ch < '\u{20}' || matches!(ch, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')) {
            return Err("Windows path component contains a reserved character");
        }
        let stem = part.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$")
            || ["COM", "LPT"].into_iter().any(|prefix| stem.strip_prefix(prefix).is_some_and(|suffix| matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))) {
            return Err("Windows device name is reserved");
        }
    }
    Ok(())
}

struct OrdinalName {
    text: String,
    #[cfg(windows)]
    units: Vec<u16>,
}

impl OrdinalName {
    fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            #[cfg(windows)]
            units: text.encode_utf16().collect(),
        }
    }
}

impl PartialEq for OrdinalName {
    fn eq(&self, other: &Self) -> bool { self.cmp(other) == Ordering::Equal }
}

impl Eq for OrdinalName {}

impl Ord for OrdinalName {
    fn cmp(&self, other: &Self) -> Ordering {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Globalization::CompareStringOrdinal;
            // Both buffers have explicit lengths. Components are limited to 255 UTF-16 units.
            match unsafe { CompareStringOrdinal(self.units.as_ptr(), self.units.len() as i32, other.units.as_ptr(), other.units.len() as i32, 1) } {
                1 => Ordering::Less,
                2 => Ordering::Equal,
                3 => Ordering::Greater,
                _ => self.text.cmp(&other.text),
            }
        }
        #[cfg(not(windows))]
        self.text.to_uppercase().cmp(&other.text.to_uppercase())
    }
}

impl PartialOrd for OrdinalName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}

struct Node {
    children: Option<usize>,
    listed: bool,
}

/// Index all explicit names and implicit parent directories under Windows ordinal comparison.
pub(super) struct Namespace(Vec<BTreeMap<OrdinalName, Node>>);

impl Namespace {
    pub(super) fn new() -> Self { Self(vec![BTreeMap::new()]) }

    pub(super) fn insert(&mut self, path: &str, directory: bool) -> std::result::Result<(), &'static str> {
        let mut parent = 0;
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            let leaf = parts.peek().is_none();
            let needs_directory = !leaf || directory;
            let name = OrdinalName::new(part);
            if let Some((existing, node)) = self.0[parent].get_key_value(&name) {
                if existing.text != part { return Err("Windows-equivalent name has different spelling"); }
                if needs_directory != node.children.is_some() { return Err("file and directory paths conflict"); }
                if leaf {
                    if node.listed { return Err("duplicate entry"); }
                    self.0[parent].get_mut(&name).expect("existing directory").listed = true;
                } else {
                    parent = node.children.expect("validated directory");
                }
                continue;
            }
            let children = needs_directory.then(|| {
                let index = self.0.len();
                self.0.push(BTreeMap::new());
                index
            });
            self.0[parent].insert(name, Node { children, listed: leaf });
            if !leaf { parent = children.expect("parent directory"); }
        }
        Ok(())
    }
}

pub(super) fn same_path(a: &str, b: &str) -> bool {
    a.split('/').map(OrdinalName::new).cmp(b.split('/').map(OrdinalName::new)) == Ordering::Equal
}

/// Open through the directory entry itself. On Windows the retained handles also prevent
/// replacing an ancestor while creating children or hashing through the directory chain.
pub(super) fn lock_chain(path: &Path, stage: &str) -> Result<Vec<File>> {
    let absolute = std::path::absolute(path).map_err(|err| failure(PATH_INVALID, stage, path, err))?;
    absolute.ancestors().collect::<Vec<_>>().into_iter().rev().map(|ancestor| {
        open_directory(ancestor).map_err(|err| failure(PATH_INVALID, stage, ancestor, err))
    }).collect()
}

fn open_directory(path: &Path) -> io::Result<File> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || is_reparse_or_symlink(&metadata) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a directory without a link or reparse point"));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ};
        options.access_mode(0).share_mode(FILE_SHARE_READ).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_dir() || is_reparse_or_symlink(&metadata) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "directory changed or is a link or reparse point"));
    }
    Ok(file)
}

pub(super) fn read_regular(path: &Path, stage: &str, invalid_code: &str) -> Result<File> {
    let unreadable = |err| failure(invalid_code, stage, path, err);
    let metadata = fs::symlink_metadata(path).map_err(unreadable)?;
    if !metadata.is_file() || is_reparse_or_symlink(&metadata) {
        return Err(failure(PATH_INVALID, stage, path, "expected a regular file without a link or reparse point"));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ};
        options.share_mode(FILE_SHARE_READ).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).map_err(unreadable)?;
    let metadata = file.metadata().map_err(unreadable)?;
    if !metadata.is_file() || is_reparse_or_symlink(&metadata) {
        return Err(failure(PATH_INVALID, stage, path, "file changed or is a link or reparse point"));
    }
    if is_hard_link(&file, &metadata).map_err(unreadable)? {
        return Err(failure(PATH_INVALID, stage, path, "hard-linked files are not permitted"));
    }
    Ok(file)
}

#[cfg(windows)]
fn is_hard_link(file: &File, _: &fs::Metadata) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // The handle is live and the output points to an initialized Win32 data structure.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 { return Err(io::Error::last_os_error()); }
    Ok(info.nNumberOfLinks > 1)
}

#[cfg(unix)]
fn is_hard_link(_: &File, metadata: &fs::Metadata) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(metadata.nlink() > 1)
}

// Caller holds the root chain while creating and opening each new child directory.
pub(super) fn ensure_parent(root: &Path, relative: &str, created: &mut std::collections::HashSet<PathBuf>) -> Result<Vec<File>> {
    let mut parent = root.to_owned();
    let mut guards = Vec::new();
    let mut parts = relative.split('/').peekable();
    while let Some(part) = parts.next().filter(|_| parts.peek().is_some()) {
        parent.push(part);
        if created.insert(parent.clone()) {
            fs::create_dir(&parent).map_err(|err| failure(PATH_INVALID, "extract", &parent, err))?;
        }
        guards.push(open_directory(&parent).map_err(|err| failure(PATH_INVALID, "extract", &parent, err))?);
    }
    Ok(guards)
}
