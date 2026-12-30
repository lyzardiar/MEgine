use super::{MainLightShadows, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, ProjectEnvironmentSettings};
use crate::{DirectoryFileId, PROJECT_FILE, ProjectError, ProjectManifest, Result, atomic_bytes_checked, directory_file_id, open_plain_file, pin_plain_directory, ron_fields};
use std::{fs, io::{ErrorKind, Read}, path::{Path, PathBuf}};

/// An editor save is valid only for the project, settings and sidecar that were opened.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentRevision {
    root: PathBuf,
    project: DirectoryFileId,
    directory: Option<DirectoryFileId>,
    source: Option<Vec<u8>>,
    sidecar: Option<Vec<u8>>,
    settings: Option<ProjectEnvironmentSettings>,
    writable: bool,
}

fn failed(path: &Path, error: impl std::fmt::Display) -> ProjectError {
    ProjectError::at("EnvironmentUnavailable", path, error)
}

fn plain_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(path, error)),
        Ok(meta) if !meta.is_file() || crate::cache_paths::is_reparse_or_symlink(&meta) => return Err(failed(path, "expected an ordinary file")),
        Ok(_) => {}
    }
    let mut bytes = Vec::new();
    open_plain_file(path, false, false).and_then(|mut file| file.read_to_end(&mut bytes)).map_err(|e| failed(path, e))?;
    Ok(Some(bytes))
}

fn writer_lock(root: &Path) -> Result<fs::File> {
    let dir = root.join("Library");
    if let Err(error) = fs::create_dir(&dir) && error.kind() != ErrorKind::AlreadyExists { return Err(failed(&dir, error)); }
    let _dir = pin_plain_directory(&dir).map_err(|e| failed(&dir, e))?;
    let path = dir.join(".environment-settings.lock");
    let lock = open_plain_file(&path, true, true).map_err(|e| failed(&path, e))?;
    lock.try_lock().map_err(|e| ProjectError::at("EnvironmentBusy", &path, e))?;
    Ok(lock)
}

impl EnvironmentRevision {
    pub fn read(root: &Path) -> Result<Self> {
        let _project = pin_plain_directory(root).map_err(|e| failed(root, e))?;
        let root = fs::canonicalize(root).map_err(|e| failed(root, e))?;
        let project = directory_file_id(&root).map_err(|e| failed(&root, e))?;
        let path = root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        let dir = path.parent().unwrap();
        let _settings = match fs::symlink_metadata(dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(failed(dir, error)),
            Ok(_) => Some(pin_plain_directory(dir).map_err(|e| failed(dir, e))?),
        };
        let directory = _settings.as_ref().map(|_| directory_file_id(dir)).transpose().map_err(|e| failed(dir, e))?;
        let source = plain_bytes(&path)?;
        let sidecar = plain_bytes(&path.with_extension("ron.meta"))?;
        let settings = source.as_deref().map(ProjectEnvironmentSettings::from_ron_bytes).transpose()?;
        let writable = plain_bytes(&root.join(PROJECT_FILE)).ok().flatten().is_some_and(|bytes| ProjectManifest::from_ron_bytes(&bytes).is_ok())
            && (source.is_none() || fs::metadata(&path).is_ok_and(|meta| !meta.permissions().readonly()));
        Ok(Self { root, project, directory, source, sidecar, settings, writable })
    }

    pub fn settings(&self) -> Option<&ProjectEnvironmentSettings> { self.settings.as_ref() }

    pub fn shadows(&self) -> Option<MainLightShadows> { self.settings()?.main_light_shadows }

    pub fn writable(&self) -> bool { self.writable }

    fn check(&self, root: &Path) -> Result<()> {
        if self.writable && Self::read(root)? == *self { return Ok(()); }
        Err(ProjectError::at("EnvironmentChanged", root, "Project or environment changed. Reload project shadows before saving."))
    }

    pub fn save_shadows(&self, root: &Path, value: MainLightShadows) -> Result<Self> {
        let path = self.root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        if !value.is_valid() { return Err(ProjectError::at("InvalidEnvironmentSettings", &path, "Invalid main light shadows")); }
        let _project = pin_plain_directory(root).map_err(|e| failed(root, e))?;
        self.check(root)?;
        if self.shadows() == Some(value) { return Ok(self.clone()); }
        // Shared editor sessions may save concurrently. Recheck under a separate writer lock.
        let _writer = writer_lock(&self.root)?;
        self.check(root)?;
        let source = self.source.as_deref().unwrap_or(b"()\n");
        let next = edit_shadows(source, value, self.shadows()).map_err(|e| ProjectError::at("CannotPreserveEnvironment", &path, e))?;
        let mut expected = ProjectEnvironmentSettings::from_ron_bytes(source)?;
        expected.main_light_shadows = Some(value);
        if ProjectEnvironmentSettings::from_ron_bytes(&next)? != expected {
            return Err(ProjectError::at("CannotPreserveEnvironment", &path, "The edited settings did not round-trip"));
        }
        let dir = path.parent().unwrap();
        let mut revision = self.clone();
        if self.directory.is_none() {
            fs::create_dir(dir).map_err(|e| failed(dir, e))?;
            revision.directory = Some(directory_file_id(dir).map_err(|e| failed(dir, e))?);
        }
        let _settings = pin_plain_directory(dir).map_err(|e| failed(dir, e))?;
        atomic_bytes_checked(&path, dir, &next, self.source.is_some(), || revision.check(root))?;
        revision.source = Some(next);
        revision.settings = Some(expected);
        Ok(revision)
    }
}

fn edit_shadows(source: &[u8], value: MainLightShadows, previous: Option<MainLightShadows>) -> std::result::Result<Vec<u8>, String> {
    const KEY: &str = "main_light_shadows";
    let source = std::str::from_utf8(source).map_err(|e| e.to_string())?;
    let extensions = ron::de::Deserializer::from_str(source.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?.extensions();
    let unwrap = extensions.contains(ron::extensions::Extensions::UNWRAP_VARIANT_NEWTYPES);
    let fields = ron_fields::top_level_fields(source, [KEY])?;
    let mut edits = Vec::new();
    if let Some(previous) = previous {
        let range = fields.values[0].as_ref().ok_or("Missing main light shadows")?.range.clone();
        let inner = if unwrap { 0..range.len() } else { ron_fields::option_payload(&source[range.clone()])? };
        let start = range.start + inner.start;
        let block = &source[start..range.start + inner.end];
        let members = ron_fields::top_level_fields(block, ["resolution", "soft_shadows", "softness"])?;
        let changes = [
            (value.resolution != previous.resolution, value.resolution.to_string()),
            (value.soft_shadows != previous.soft_shadows, value.soft_shadows.to_string()),
            (value.softness != previous.softness, ron::to_string(&value.softness).map_err(|e| e.to_string())?),
        ];
        for (field, (changed, text)) in members.values.into_iter().zip(changes) {
            if !changed { continue; }
            let field = field.filter(|field| !field.comment).ok_or("Cannot safely replace a shadow field")?;
            edits.push((start + field.range.start..start + field.range.end, text));
        }
    } else {
        let text = if unwrap {
            format!("Some{}", ron::to_string(&value).map_err(|e| e.to_string())?)
        } else {
            ron::to_string(&Some(value)).map_err(|e| e.to_string())?
        };
        if let Some(span) = &fields.values[0] {
            if span.comment { return Err("Cannot safely replace an annotated shadow field".into()); }
            edits.push((span.range.clone(), text));
        } else { fields.insert(&mut edits, source, KEY, &text); }
    }
    Ok(ron_fields::apply(source, edits))
}

#[cfg(test)]
mod tests;
