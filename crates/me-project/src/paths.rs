use crate::{PROJECT_FILE, ProjectError, Result, Role, SCHEMA_VERSION};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectTemplate {
    Canvas2D,
    Pixel2D,
    Basic3D,
    Empty,
    CavernLantern,
}

impl ProjectTemplate {
    pub fn is_canvas(self) -> bool {
        matches!(self, Self::Canvas2D | Self::CavernLantern)
    }

    pub fn flag(self) -> &'static str {
        match self {
            Self::Canvas2D => "2d",
            Self::Pixel2D => "pixel-2d",
            Self::Basic3D => "3d",
            Self::Empty => "empty",
            Self::CavernLantern => "cavern-lantern",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Canvas2D => "Canvas 2D Starter",
            Self::Pixel2D => "Pixel 2D",
            Self::Basic3D => "Basic 3D",
            Self::Empty => "Empty",
            Self::CavernLantern => "Cavern Lantern",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "2d" => Ok(Self::Canvas2D),
            "pixel-2d" => Ok(Self::Pixel2D),
            "3d" => Ok(Self::Basic3D),
            "empty" => Ok(Self::Empty),
            "cavern-lantern" => Ok(Self::CavernLantern),
            _ => Err(ProjectError::new("InvalidArgument", format!("expected 2d, pixel-2d, 3d, empty or cavern-lantern, got {value:?}"))),
        }
    }
}

/// Read an optional unit template, ignoring future template identifiers in schema v1.
pub fn deserialize_template_opt<'de, D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Option<ProjectTemplate>, D::Error> {
    #[derive(Deserialize)]
    enum Template {
        Canvas2D,
        Pixel2D,
        Basic3D,
        Empty,
        CavernLantern,
        #[serde(other)]
        Unknown,
    }

    Ok(match Option::<Template>::deserialize(deserializer)? {
        Some(Template::Canvas2D) => Some(ProjectTemplate::Canvas2D),
        Some(Template::Pixel2D) => Some(ProjectTemplate::Pixel2D),
        Some(Template::Basic3D) => Some(ProjectTemplate::Basic3D),
        Some(Template::Empty) => Some(ProjectTemplate::Empty),
        Some(Template::CavernLantern) => Some(ProjectTemplate::CavernLantern),
        Some(Template::Unknown) | None => None,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectManifest {
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    pub name: String,
    pub engine_version: String,
    #[serde(default)]
    pub engine_build: Option<String>,
    #[serde(default, deserialize_with = "deserialize_template_opt")]
    pub template: Option<ProjectTemplate>,
    pub startup_scene: String,
    #[serde(default)]
    pub script_entry: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenes: Option<Vec<crate::ProjectSceneEntry>>,
}

fn schema_version() -> u32 { SCHEMA_VERSION }

impl ProjectManifest {
    #[cfg(feature = "ron-format")]
    pub fn from_ron_bytes(bytes: &[u8]) -> Result<Self> {
        let path = Path::new(PROJECT_FILE);
        let text = std::str::from_utf8(bytes).map_err(|error| ProjectError::at("InvalidManifest", path, error))?;
        Self::parse(text, path)
    }

    #[cfg(feature = "ron-format")]
    fn parse(source: &str, path: &Path) -> Result<Self> {
        // Check the header first so future schemas keep their dedicated diagnostic.
        #[derive(Deserialize)]
        struct Header {
            #[serde(default = "schema_version")]
            schema_version: u32,
        }
        let source = source.trim_start_matches('\u{feff}');
        let invalid = |err| ProjectError::at("InvalidManifest", path, err);
        let mut manifest: ProjectManifest = match ron::from_str(source) {
            Ok(manifest) => manifest,
            Err(err) => {
                if let Ok(header) = ron::from_str::<Header>(source)
                    && header.schema_version != SCHEMA_VERSION
                {
                    return Err(ProjectError::at("UnsupportedProjectSchema", path, header.schema_version));
                }
                return Err(invalid(err));
            }
        };
        if manifest.schema_version != SCHEMA_VERSION {
            return Err(ProjectError::at("UnsupportedProjectSchema", path, manifest.schema_version));
        }
        manifest.name = manifest.name.trim().into();
        if manifest.name.is_empty() || Version::parse(&manifest.engine_version).is_err()
            || manifest.engine_build.as_ref().is_some_and(|build| build.trim().is_empty())
        {
            return Err(ProjectError::at("InvalidManifest", path, "invalid name, engine_version or engine_build"));
        }
        for value in std::iter::once(manifest.startup_scene.as_str()).chain((!manifest.script_entry.is_empty()).then_some(manifest.script_entry.as_str())) {
            relative_path(Path::new(value)).map_err(|err| ProjectError::at("InvalidManifest", path, err))?;
        }
        Ok(manifest)
    }

    pub fn matches(&self, version: &str, build: &str) -> bool {
        matches!((Version::parse(&self.engine_version), Version::parse(version)), (Ok(required), Ok(installed)) if required == installed)
            && self.engine_build.as_deref().is_none_or(|required| required == build)
    }
}

#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub assets: PathBuf,
    pub manifest: ProjectManifest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneLocation {
    pub relative: PathBuf,
    pub absolute: PathBuf,
    pub flat_fallback: bool,
}

impl Project {
    #[cfg(feature = "ron-format")]
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_manifest_source(path).map(|(project, _)| project)
    }

    /// Return the exact manifest revision parsed into this project.
    #[cfg(feature = "ron-format")]
    pub fn open_with_manifest_source(path: &Path) -> Result<(Self, Vec<u8>)> {
        let dir = if path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PROJECT_FILE)) {
            path.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."))
        } else {
            path
        };
        let root = fs::canonicalize(dir).map_err(|err| {
            let code = if err.kind() == std::io::ErrorKind::NotFound { "ProjectMissing" } else { "ProjectUnreadable" };
            ProjectError::at(code, dir, err)
        })?;
        if !root.is_dir() {
            return Err(ProjectError::at("ProjectUnreadable", dir, "select the directory containing meproject.ron"));
        }
        let path = root.join(PROJECT_FILE);
        let source = fs::read_to_string(&path).map_err(|err| {
            let code = if err.kind() == std::io::ErrorKind::NotFound { "ManifestMissing" } else { "InvalidManifest" };
            ProjectError::at(code, &path, err)
        })?;
        let manifest = ProjectManifest::parse(&source, &path)?;
        let assets = asset_mount(&root);
        Ok((Self { root, assets, manifest }, source.into_bytes()))
    }

    #[cfg(feature = "ron-format")]
    pub fn scene(&self, override_path: Option<&Path>, role: Role, nographics: bool) -> Result<SceneLocation> {
        if let Some(path) = override_path { return self.locate_scene(path, role, nographics, false); }
        let list = self.scene_list()?;
        for warning in &list.warnings { eprintln!("{warning}"); }
        let first = list.catalog.startup()?;
        self.locate_scene(Path::new(&first.path), role, nographics, false).map(|mut scene| {
            scene.flat_fallback = first.flat_fallback;
            scene
        }).map_err(|mut error| {
            if self.manifest.scenes.is_some() && error.code == "StartupSceneMissing" { error.code = "SceneFileMissing".into(); }
            if self.manifest.scenes.is_some() && error.code == "UnsupportedSceneForTarget" { error.code = "SceneCorruptOrUnsupported".into(); }
            error
        })
    }

    /// Resolve a renderer-backed Player launch, including offscreen capture.
    #[cfg(feature = "ron-format")]
    pub fn player_scene(&self, override_path: Option<&Path>) -> Result<SceneLocation> {
        let startup = self.manifest.scenes.is_none().then(|| Path::new(&self.manifest.startup_scene));
        let legacy = override_path.or(startup).and_then(Path::extension).is_some_and(|extension| extension == "mscene");
        self.scene(override_path, if legacy { Role::Editor } else { Role::Player }, false)
    }

    pub(crate) fn scene_path(&self, path: &Path, allow_flat: bool) -> Result<(PathBuf, bool)> {
        let mut relative = relative_path(path)?;
        let fallback = allow_flat && self.assets == self.root
            && matches!(fs::symlink_metadata(self.root.join(&relative)), Err(err) if err.kind() == std::io::ErrorKind::NotFound);
        let mut flat_fallback = false;
        if fallback && let Ok(tail) = relative.strip_prefix("assets/scenes")
            && tail.components().count() == 1
        {
            let candidate = Path::new("scenes").join(tail);
            if self.root.join(&candidate).is_file() {
                relative = candidate;
                flat_fallback = true;
            }
        }
        Ok((relative, flat_fallback))
    }

    fn locate_scene(&self, path: &Path, role: Role, nographics: bool, allow_flat: bool) -> Result<SceneLocation> {
        let (relative, flat_fallback) = self.scene_path(path, allow_flat)?;
        let absolute = contained_file(&self.root, &relative, "StartupSceneMissing")?;
        let name = relative.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        let supported = name.ends_with(".mscene.ron")
            || match role {
                Role::Editor => name.ends_with(".mscene") || name.ends_with(".mscene.bin"),
                Role::Player => name.ends_with(".mscene.bin"),
                Role::Cli => false,
            };
        if !supported {
            return Err(ProjectError::at("UnsupportedSceneForTarget", &relative, role.flag()));
        }
        if role == Role::Editor && nographics && name.ends_with(".mscene") {
            return Err(ProjectError::at("RendererRequired", &relative, "legacy scene needs the windowed Editor"));
        }
        Ok(SceneLocation { relative, absolute, flat_fallback })
    }

    pub fn script_warning(&self) -> Option<ProjectError> {
        if self.manifest.script_entry.is_empty() {
            return None;
        }
        relative_path(Path::new(&self.manifest.script_entry))
            .and_then(|path| contained_file(&self.root, &path, "ScriptEntryMissing")).err()
    }
}

pub fn relative_path(path: &Path) -> Result<PathBuf> {
    let invalid = || ProjectError::at("InvalidRelativePath", path, "expected a safe project-relative path");
    let value = path.to_str().ok_or_else(invalid)?.replace('\\', "/");
    let mut normalized = PathBuf::new();
    for part in value.split('/') {
        if part.is_empty() || part == ".." || part.contains([':', '\0']) || (cfg!(windows) && reserved_windows_name(part)) {
            return Err(invalid());
        }
        if part != "." {
            normalized.push(part);
        }
    }
    if normalized.as_os_str().is_empty() || !normalized.components().all(|part| matches!(part, Component::Normal(_))) {
        return Err(invalid());
    }
    Ok(normalized)
}

fn reserved_windows_name(part: &str) -> bool {
    if part == "." { return false; }
    let upper = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    part.ends_with(['.', ' ']) || part.contains(['<', '>', '"', '|', '?', '*'])
        || matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| upper.strip_prefix(prefix).is_some_and(|suffix| matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")))
}

// The caller supplies a resolved root. A file alias is accepted only within that root.
pub fn contained_file(root: &Path, relative: &Path, missing: &str) -> Result<PathBuf> {
    let path = root.join(relative_path(relative)?);
    let actual = path.canonicalize().map_err(|err| ProjectError::at(missing, &path, err))?;
    if !actual.starts_with(root) {
        return Err(ProjectError::at("PathOutsideRoot", &path, "resolved file escapes its root"));
    }
    if !actual.is_file() {
        return Err(ProjectError::at(missing, &path, "expected a regular file"));
    }
    Ok(actual)
}

pub fn asset_mount(root: &Path) -> PathBuf {
    let assets = root.join("assets");
    if matches!(fs::symlink_metadata(&assets), Err(err) if err.kind() == std::io::ErrorKind::NotFound)
        && root.join("scenes").is_dir()
    {
        root.to_owned()
    } else {
        assets
    }
}

pub fn asset_entry_visible(entry: &fs::DirEntry) -> bool {
    let name = entry.file_name();
    let name = name.to_string_lossy();
    !name.starts_with('.') && !name.eq_ignore_ascii_case("Library")
        && !matches!(name.as_ref(), "tmp" | "target" | PROJECT_FILE)
        && entry.file_type().is_ok_and(|kind| !kind.is_symlink())
        && !is_reparse_point(entry)
}

#[cfg(windows)]
fn is_reparse_point(entry: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    entry.metadata().is_ok_and(|metadata| metadata.file_attributes() & 0x400 != 0)
}

#[cfg(not(windows))]
fn is_reparse_point(_entry: &fs::DirEntry) -> bool { false }

#[cfg(any(windows, unix))]
pub fn same_directory(a: &Path, b: &Path) -> bool {
    if a == b { return true; }
    match (directory_id(a), directory_id(b)) {
        (Ok(a), Ok(b)) => a == b,
        (Err(a_err), Err(b_err)) if a_err.kind() == std::io::ErrorKind::NotFound && b_err.kind() == std::io::ErrorKind::NotFound => missing_path_eq(a, b),
        _ => false,
    }
}

/// Compare path spelling without opening a directory or following a link.
#[cfg(any(windows, unix))]
pub fn same_absolute_path(a: &Path, b: &Path) -> bool { missing_path_eq(a, b) }

#[cfg(windows)]
fn missing_path_eq(a: &Path, b: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Globalization::CompareStringOrdinal;

    fn dos_path(path: &Path) -> Vec<u16> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let mut units = path.as_os_str().encode_wide().map(|unit| if unit == b'/' as u16 { b'\\' as u16 } else { unit }).collect::<Vec<_>>();
        const PREFIX: &[u16] = &[92, 92, 63, 92]; // \\?\
        const UNC: &[u16] = &[85, 78, 67, 92]; // UNC\
        if let Some(rest) = units.strip_prefix(PREFIX) {
            units = if let Some(rest) = rest.strip_prefix(UNC) { [92, 92].into_iter().chain(rest.iter().copied()).collect() } else { rest.to_vec() };
        }
        units
    }

    let (a, b) = (dos_path(a), dos_path(b));
    // The buffers are valid for the explicit lengths passed to the Windows ordinal comparator.
    unsafe { CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1) == 2 }
}

#[cfg(unix)]
fn missing_path_eq(a: &Path, b: &Path) -> bool {
    matches!((std::path::absolute(a), std::path::absolute(b)), (Ok(a), Ok(b)) if a == b)
}

#[cfg(windows)]
fn directory_id(path: &Path) -> std::io::Result<(u64, [u8; 16])> {
    windows_directory_id(path, 0)
}

#[cfg(windows)]
pub(crate) fn cache_directory_id(path: &Path) -> std::io::Result<(u64, [u8; 16])> {
    windows_directory_id(path, windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT)
}

#[cfg(windows)]
fn windows_directory_id(path: &Path, flags: u32) -> std::io::Result<(u64, [u8; 16])> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
    let dir = fs::OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | flags).open(path)?;
    windows_file_id(&dir)
}

#[cfg(windows)]
pub(crate) fn windows_file_id(dir: &fs::File) -> std::io::Result<(u64, [u8; 16])> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx};
    let mut info = FILE_ID_INFO::default();
    // The open directory handle and writable FILE_ID_INFO remain valid throughout the call.
    let success = unsafe { GetFileInformationByHandleEx(dir.as_raw_handle(), FileIdInfo, (&raw mut info).cast(), size_of::<FILE_ID_INFO>() as u32) };
    if success == 0 { return Err(std::io::Error::last_os_error()); }
    Ok((info.VolumeSerialNumber, info.FileId.Identifier))
}

#[cfg(unix)]
fn directory_id(path: &Path) -> std::io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let info = path.metadata()?;
    Ok((info.dev(), info.ino()))
}

#[cfg(unix)]
pub(crate) fn cache_directory_id(path: &Path) -> std::io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let info = path.symlink_metadata()?;
    Ok((info.dev(), info.ino()))
}
