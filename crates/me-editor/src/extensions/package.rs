//! User-local package inventory. Authorization and execution belong to the editor session.
mod paths;
#[cfg(test)]
mod tests;

use me_project::{ProjectError, atomic_bytes_checked, open_plain_file, open_plain_single_link_file, same_open_file};
use serde::{Deserialize, Serialize, de::{self, SeqAccess, Visitor}};
use std::{fmt, fs::{File, TryLockError}, io::{self, Read}, path::{Path, PathBuf}};

const INVENTORY: &str = "editor-extensions.ron";
const LOCK: &str = "editor-extensions.ron.lock";
const MAX_PACKAGES: usize = 32;
const MANIFEST_LIMIT: usize = 8 * 1024;
const SOURCE_LIMIT: usize = 64 * 1024;
const MAX_PANELS: usize = 4;
const MAX_INSPECTORS: usize = 4;
const MAX_HOOKS: usize = 4;
// Each installed package may have one previous version, including escaped RON text.
const INVENTORY_LIMIT: usize = 2 * MAX_PACKAGES * (SOURCE_LIMIT + MANIFEST_LIMIT) * 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ExtensionPermission {
    SelectionRead,
    ConsoleWrite,
    PanelRender,
    InspectorDraw,
    AssetPostprocess,
    ProjectRead,
    ProjectWrite,
}

impl ExtensionPermission {
    pub(super) fn parse(s: &str) -> Option<Self> {
        match s {
            "selection.read" => Some(Self::SelectionRead),
            "console.write" => Some(Self::ConsoleWrite),
            "panel.render" => Some(Self::PanelRender),
            "inspector.draw" => Some(Self::InspectorDraw),
            "asset.postprocess" => Some(Self::AssetPostprocess),
            "project.read" => Some(Self::ProjectRead),
            "project.write" => Some(Self::ProjectWrite),
            _ => None,
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::SelectionRead => "selection.read",
            Self::ConsoleWrite => "console.write",
            Self::PanelRender => "panel.render",
            Self::InspectorDraw => "inspector.draw",
            Self::AssetPostprocess => "asset.postprocess",
            Self::ProjectRead => "project.read",
            Self::ProjectWrite => "project.write",
        }
    }

    pub(super) fn description(self) -> &'static str {
        match self {
            Self::SelectionRead => "Read scene selection",
            Self::ConsoleWrite => "Write to editor Console",
            Self::PanelRender => "Render custom dock panels",
            Self::InspectorDraw => "Draw custom Inspector sections",
            Self::AssetPostprocess => "Run asset import post-process hooks",
            Self::ProjectRead => "Read files in assets/ and ProjectSettings/",
            Self::ProjectWrite => "Write non-executable files in assets/ (no .meta)",
        }
    }

    pub(super) fn allowed_for_api(self, api: u32) -> bool {
        match api {
            1 => matches!(self, Self::SelectionRead | Self::ConsoleWrite),
            2 => true,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExtensionPanelDecl {
    pub(super) id: String,
    pub(super) title: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExtensionInspectorDecl {
    pub(super) id: String,
    pub(super) title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) target_component: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    pub(super) api: u32,
    pub(super) id: String,
    pub(super) name: String,
    pub(super) version: String,
    pub(super) command: String,
    pub(super) permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) panels: Vec<ExtensionPanelDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) inspectors: Vec<ExtensionInspectorDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) hooks: Vec<String>,
}

impl Manifest {
    pub(super) fn allows(&self, perm: ExtensionPermission) -> bool {
        self.permissions.iter().any(|p| p == perm.as_str())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Package {
    pub(super) manifest: Manifest,
    pub(super) source: String,
}

impl Package {
    fn read(source_dir: &paths::Directory) -> Result<Self, String> {
        let manifest_path = source_dir.path.join("extension.json");
        let source_path = source_dir.path.join("main.js");
        let (manifest_file, manifest) = read_file(&manifest_path, MANIFEST_LIMIT).map_err(|e| paths::error(&manifest_path, e))?;
        let (source_file, source) = read_file(&source_path, SOURCE_LIMIT).map_err(|e| paths::error(&source_path, e))?;
        verify_file(&source_path, SOURCE_LIMIT, &source_file, &source)?;
        verify_file(&manifest_path, MANIFEST_LIMIT, &manifest_file, &manifest)?;
        source_dir.check()?;
        let manifest = serde_json::from_slice(&manifest).map_err(|e| paths::error(&manifest_path, e))?;
        let source = String::from_utf8(source).map_err(|e| paths::error(&source_path, e))?;
        let package = Self { manifest, source };
        package.validate()?;
        Ok(package)
    }

    fn validate(&self) -> Result<(), String> {
        let manifest = &self.manifest;
        if manifest.api != 1 && manifest.api != 2 {
            return Err(format!("Unsupported editor extension API {}. Expected API 1 or 2.", manifest.api));
        }
        let valid_id = manifest.id.len() <= 128 && !paths::reserved_name(manifest.id.split('.').next().unwrap_or_default())
            && manifest.id.split('.').all(|part| {
                let alphanumeric = |byte: &u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
                let bytes = part.as_bytes();
                bytes.first().is_some_and(alphanumeric) && bytes.last().is_some_and(alphanumeric)
                    && bytes.iter().all(|byte| alphanumeric(byte) || *byte == b'-')
            });
        if !valid_id { return Err("Invalid extension ID. Use lowercase ASCII letters, digits, dots and hyphens.".into()); }
        if manifest.version.len() > 64 || semver::Version::parse(&manifest.version).is_err() {
            return Err("Extension version must be a semantic version of at most 64 bytes, such as 1.0.0.".into());
        }
        if !valid_label(&manifest.name) || !valid_label(&manifest.command) { return Err("Extension name and command must be single-line labels of 1 to 80 characters without direction controls.".into()); }
        for (index, permission) in manifest.permissions.iter().enumerate() {
            let Some(parsed) = ExtensionPermission::parse(permission) else {
                return Err(format!("Unknown extension permission {permission:?}."));
            };
            if !parsed.allowed_for_api(manifest.api) {
                return Err(format!("Permission {permission:?} requires editor extension API 2."));
            }
            if manifest.permissions[..index].contains(permission) { return Err(format!("Duplicate extension permission {permission:?}.")); }
        }
        if manifest.api == 1 && (!manifest.panels.is_empty() || !manifest.inspectors.is_empty() || !manifest.hooks.is_empty()) {
            return Err("Panels, inspectors, and hooks require editor extension API 2.".into());
        }
        if manifest.panels.len() > MAX_PANELS {
            return Err(format!("Extension declares more than {MAX_PANELS} panels."));
        }
        for (i, panel) in manifest.panels.iter().enumerate() {
            if !valid_slot_id(&panel.id) { return Err(format!("Invalid extension panel ID {:?}.", panel.id)); }
            if !valid_label(&panel.title) { return Err(format!("Invalid extension panel title {:?}.", panel.title)); }
            if manifest.panels[..i].iter().any(|p| p.id == panel.id) { return Err(format!("Duplicate extension panel ID {:?}.", panel.id)); }
        }
        if manifest.inspectors.len() > MAX_INSPECTORS {
            return Err(format!("Extension declares more than {MAX_INSPECTORS} inspectors."));
        }
        for (i, insp) in manifest.inspectors.iter().enumerate() {
            if !valid_slot_id(&insp.id) { return Err(format!("Invalid extension inspector ID {:?}.", insp.id)); }
            if !valid_label(&insp.title) { return Err(format!("Invalid extension inspector title {:?}.", insp.title)); }
            if let Some(target) = &insp.target_component && !valid_label(target) {
                return Err(format!("Invalid extension target_component {target:?}."));
            }
            if manifest.inspectors[..i].iter().any(|p| p.id == insp.id) { return Err(format!("Duplicate extension inspector ID {:?}.", insp.id)); }
        }
        if manifest.hooks.len() > MAX_HOOKS {
            return Err(format!("Extension declares more than {MAX_HOOKS} hooks."));
        }
        for (i, hook) in manifest.hooks.iter().enumerate() {
            if hook != "asset.postprocess" { return Err(format!("Unknown extension hook {hook:?}.")); }
            if manifest.hooks[..i].contains(hook) { return Err(format!("Duplicate extension hook {hook:?}.")); }
        }
        if serde_json::to_vec(manifest).map_err(|e| e.to_string())?.len() > MANIFEST_LIMIT { return Err("extension.json exceeds 8 KiB.".into()); }
        if self.source.is_empty() || self.source.len() > SOURCE_LIMIT || self.source.contains('\0') { return Err("main.js must be nonempty, fit in 64 KiB and contain no NUL characters.".into()); }
        Ok(())
    }
}

pub(super) fn valid_slot_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn valid_label(text: &str) -> bool {
    !text.is_empty() && text.trim() == text && text.chars().take(81).count() <= 80 && !text.chars().any(|ch| {
        ch.is_control() || matches!(ch, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
    })
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    // Reinstalling identical bytes in another window must still invalidate session grants.
    revision: u64,
    #[serde(deserialize_with = "bounded_packages")]
    items: Vec<Package>,
    #[serde(default, deserialize_with = "bounded_packages", skip_serializing_if = "Vec::is_empty")]
    previous: Vec<Package>,
}

impl Inventory {
    fn validate(&self) -> Result<(), String> {
        for (index, package) in self.items.iter().enumerate() {
            package.validate()?;
            check_duplicate(&self.items[..index], package)?;
        }
        for (index, package) in self.previous.iter().enumerate() {
            package.validate()?;
            check_duplicate(&self.previous[..index], package)?;
            let current = self.items.iter().find(|item| item.manifest.id == package.manifest.id)
                .ok_or("The extension inventory contains an orphaned rollback.")?;
            check_upgrade(package, current)?;
        }
        Ok(())
    }
}

fn bounded_packages<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<Package>, D::Error> {
    struct Packages;
    impl<'de> Visitor<'de> for Packages {
        type Value = Vec<Package>;
        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result { write!(formatter, "up to {MAX_PACKAGES} editor extensions") }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut items = Vec::new();
            while items.len() < MAX_PACKAGES {
                let Some(package) = seq.next_element()? else { return Ok(items); };
                items.push(package);
            }
            if seq.next_element::<de::IgnoredAny>()?.is_some() { return Err(de::Error::invalid_length(MAX_PACKAGES + 1, &self)); }
            Ok(items)
        }
    }
    input.deserialize_seq(Packages)
}

pub(super) struct Registry {
    directory: PathBuf,
    project: PathBuf,
    snapshot: Option<blake3::Hash>,
    inventory: Inventory,
}

impl Registry {
    pub(super) fn load(directory: &Path, project: &Path) -> Result<Self, String> {
        paths::validate_absolute(project)?;
        let project = project.canonicalize().map_err(|error| paths::error(project, error))?;
        let mut registry = Self { directory: directory.to_owned(), project, snapshot: None, inventory: Inventory::default() };
        let Some(directory) = paths::Directory::open(directory, &registry.project, false)? else { return Ok(registry); };
        let Some(bytes) = read_inventory(&directory)? else { return Ok(registry); };
        let inventory: Inventory = ron::de::from_bytes(&bytes).map_err(|e| paths::error(&directory.path.join(INVENTORY), e))?;
        inventory.validate()?;
        registry.snapshot = Some(blake3::hash(&bytes));
        registry.inventory = inventory;
        Ok(registry)
    }

    pub(super) fn items(&self) -> &[Package] { &self.inventory.items }
    pub(super) fn revision(&self) -> u64 { self.inventory.revision }

    pub(super) fn check(&self) -> Result<(), String> {
        let directory = paths::Directory::open(&self.directory, &self.project, false)?;
        self.check_snapshot(directory.as_ref())
    }

    pub(super) fn install(&mut self, source_dir: &Path) -> Result<usize, String> {
        if self.items().len() == MAX_PACKAGES { return Err(format!("The extension inventory is full ({MAX_PACKAGES} packages).")); }
        let package = self.read_candidate(source_dir)?;
        check_duplicate(self.items(), &package)?;
        let mut next = self.inventory.clone();
        let index = next.items.len();
        next.items.push(package);
        self.publish(next)?;
        Ok(index)
    }

    pub(super) fn remove(&mut self, index: usize) -> Result<(), String> {
        let current = self.selected(index)?;
        let mut next = self.inventory.clone();
        next.previous.retain(|package| package.manifest.id != current.manifest.id);
        next.items.remove(index);
        self.publish(next)
    }

    pub(super) fn previous(&self, index: usize) -> Option<&Package> {
        let id = &self.items().get(index)?.manifest.id;
        self.inventory.previous.iter().find(|package| &package.manifest.id == id)
    }

    pub(super) fn upgrade(&mut self, index: usize, source_dir: &Path) -> Result<(), String> {
        let current = self.selected(index)?;
        let candidate = self.read_candidate(source_dir)?;
        check_upgrade(current, &candidate)?;

        let mut next = self.inventory.clone();
        next.previous.retain(|package| package.manifest.id != current.manifest.id);
        next.previous.push(std::mem::replace(&mut next.items[index], candidate));
        self.publish(next)
    }

    pub(super) fn rollback(&mut self, index: usize) -> Result<(), String> {
        let current = self.selected(index)?;
        let mut next = self.inventory.clone();
        let previous = next.previous.iter().position(|package| package.manifest.id == current.manifest.id)
            .ok_or("No previous version is available.")?;
        next.items[index] = next.previous.remove(previous);
        self.publish(next)
    }

    fn selected(&self, index: usize) -> Result<&Package, String> {
        self.items().get(index).ok_or_else(|| "The selected extension is unavailable.".into())
    }

    fn read_candidate(&self, source_dir: &Path) -> Result<Package, String> {
        let source = paths::Directory::open(source_dir, &self.project, false)?
            .ok_or_else(|| paths::error(source_dir, "extension directory does not exist"))?;
        Package::read(&source)
    }

    fn check_snapshot(&self, directory: Option<&paths::Directory>) -> Result<(), String> {
        let bytes = directory.map(read_inventory).transpose()?.flatten();
        if bytes.as_deref().map(blake3::hash) != self.snapshot {
            return Err("The extension inventory changed on disk. Reload and review it again.".into());
        }
        Ok(())
    }

    fn publish(&mut self, mut inventory: Inventory) -> Result<(), String> {
        self.check()?;
        let directory = paths::Directory::open(&self.directory, &self.project, true)?.ok_or("Could not create the extension inventory directory.")?;
        let path = directory.path.join(INVENTORY);
        let lock_path = directory.path.join(LOCK);
        let lock = open_plain_file(&lock_path, true, true).map_err(|e| paths::error(&lock_path, e))?;
        verify_lock(&lock_path, &lock)?;
        lock.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => "Another editor is updating the extension inventory.".into(),
            TryLockError::Error(e) => paths::error(&lock_path, e),
        })?;
        self.check_snapshot(Some(&directory))?;
        inventory.revision = self.inventory.revision.checked_add(1).ok_or("Extension inventory revision exhausted.")?;
        let bytes = ron::ser::to_string(&inventory).map_err(|e| paths::error(&path, e))?;
        if bytes.len() > INVENTORY_LIMIT { return Err("The extension inventory exceeds its size limit.".into()); }
        atomic_bytes_checked(&path, &directory.path, bytes.as_bytes(), self.snapshot.is_some(), || {
            directory.check().and_then(|()| verify_lock(&lock_path, &lock)).and_then(|()| self.check_snapshot(Some(&directory)))
                .map_err(|e| ProjectError::at("ExtensionInventoryChanged", &path, e))
        }).map_err(|e| e.to_string())?;
        self.snapshot = Some(blake3::hash(bytes.as_bytes()));
        self.inventory = inventory;
        Ok(())
    }
}

fn check_duplicate(items: &[Package], package: &Package) -> Result<(), String> {
    if items.iter().any(|item| item.manifest.id.eq_ignore_ascii_case(&package.manifest.id)) {
        return Err(format!("Extension {:?} is already installed. Use Upgrade Folder to replace it.", package.manifest.id));
    }
    Ok(())
}

fn check_upgrade(current: &Package, candidate: &Package) -> Result<(), String> {
    if current.manifest.id != candidate.manifest.id {
        return Err(format!("Expected extension {:?}, found {:?}.", current.manifest.id, candidate.manifest.id));
    }
    let version = |manifest: &Manifest| semver::Version::parse(&manifest.version).map_err(|error| error.to_string());
    if !version(&candidate.manifest)?.cmp_precedence(&version(&current.manifest)?).is_gt() {
        return Err(format!("Choose a version newer than {}.", current.manifest.version));
    }
    Ok(())
}

fn read_inventory(directory: &paths::Directory) -> Result<Option<Vec<u8>>, String> {
    let path = directory.path.join(INVENTORY);
    let bytes = match read_file(&path, INVENTORY_LIMIT) {
        Ok((_, bytes)) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(paths::error(&path, e)),
    };
    directory.check()?;
    Ok(bytes)
}

fn read_file(path: &Path, limit: usize) -> io::Result<(File, Vec<u8>)> {
    let mut file = open_plain_single_link_file(path)?;
    if file.metadata()?.len() > limit as u64 { return Err(io::Error::other(format!("file exceeds {limit} bytes"))); }
    let mut bytes = Vec::new();
    (&mut file).take((limit + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > limit { return Err(io::Error::other(format!("file exceeds {limit} bytes"))); }
    Ok((file, bytes))
}

fn verify_file(path: &Path, limit: usize, file: &File, bytes: &[u8]) -> Result<(), String> {
    let (current, content) = read_file(path, limit).map_err(|e| paths::error(path, e))?;
    if !same_open_file(file, &current).map_err(|e| paths::error(path, e))? || content != bytes {
        return Err(paths::error(path, "extension source changed while it was being read"));
    }
    Ok(())
}

fn verify_lock(path: &Path, lock: &File) -> Result<(), String> {
    let current = open_plain_single_link_file(path).map_err(|e| paths::error(path, e))?;
    if !same_open_file(lock, &current).map_err(|e| paths::error(path, e))?
        || current.metadata().map_err(|e| paths::error(path, e))?.len() != 0
    {
        return Err(paths::error(path, "extension lock changed or is invalid"));
    }
    Ok(())
}
