use super::buffer::Buffer;
use crate::{asset_db::file_actions::{is_text, text_path}, project_panel::preview_stamp::FileStamp, state::EditorState};
use me_project::{DirectoryFileId, ProjectError, directory_file_id, open_plain_file, pin_plain_directory};
use std::{cell::Cell, fs::File, io::Read, path::{Path, PathBuf}};

const BOM: &[u8] = b"\xef\xbb\xbf";
pub(super) const MAX_BYTES: usize = 2 * 1024 * 1024;
pub(super) const TOO_LARGE: &str = "The Code Editor supports files up to 2 MiB.";
const INVALID: &str = "Choose a supported text file inside the Project assets.";
const BINARY: &str = "The Code Editor supports UTF-8 text files.";
const CONFLICT: &str = "File or parent directory changed on disk. Reload to review the current copy.";

pub(super) struct Document {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) relative: String,
    pub(super) ext: String,
    pub(super) buffer: Buffer,
    pub(super) top: usize,
    pub(super) left: usize,
    disk: Disk,
    directories: Vec<DirectoryFileId>,
    bom_len: usize,
    dirty: Cell<(u64, bool)>,
}

impl Document {
    pub(super) fn load(state: &EditorState, path: &Path) -> Result<Self, String> {
        let pins = Parents::open(&state.project_root, &state.assets_root, path)?;
        text_path(state, path).ok_or(INVALID)?;
        let disk = Disk::read(path)?;
        pins.verify()?;
        let bom_len = disk.bytes.starts_with(BOM).then_some(BOM.len()).unwrap_or(0);
        let text = std::str::from_utf8(&disk.bytes[bom_len..]).map_err(|_| BINARY)?;
        validate_text(text)?;
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("js"))
            && crate::inspector_panel::script::creator_source::lookup(state, &state.rel_path(path)).is_some() {
            return Err("Generated JavaScript. Open the original TypeScript from Inspector.".into());
        }
        Ok(Self {
            path: path.to_owned(),
            name: path.file_name().ok_or(INVALID)?.to_string_lossy().into_owned(),
            relative: state.rel_path(path),
            ext: path.extension().ok_or(INVALID)?.to_string_lossy().to_ascii_lowercase(),
            buffer: Buffer::new(text.to_owned()),
            top: 0, left: 0, disk, directories: pins.ids().collect(), bom_len,
            dirty: Cell::new((0, false)),
        })
    }

    pub(super) fn debuggable(&self) -> bool { me_asset::is_script_asset(&self.path) }

    pub(super) fn room(&self) -> usize { MAX_BYTES.saturating_sub(self.bom_len + self.buffer.text.len()) }

    pub(super) fn dirty(&self) -> bool {
        let revision = self.buffer.revision;
        let (checked, dirty) = self.dirty.get();
        if checked == revision { return dirty; }
        let dirty = self.buffer.text.as_bytes() != &self.disk.bytes[self.bom_len..];
        self.dirty.set((revision, dirty));
        dirty
    }

    pub(super) fn save(&mut self, project_root: &Path, assets_root: &Path) -> Result<(), String> {
        if !self.dirty() { return Ok(()); }
        let len = self.bom_len + self.buffer.text.len();
        if len > MAX_BYTES { return Err(TOO_LARGE.into()); }
        validate_text(&self.buffer.text)?;
        let mut bytes = Vec::with_capacity(len);
        bytes.extend_from_slice(&self.disk.bytes[..self.bom_len]);
        bytes.extend_from_slice(self.buffer.text.as_bytes());

        let pins = Parents::open(project_root, assets_root, &self.path)?;
        if pins.ids().ne(self.directories.iter().copied()) { return Err(CONFLICT.into()); }
        let check = || -> Result<(), String> {
            pins.verify()?;
            let current = Disk::read(&self.path).map_err(|_| CONFLICT)?;
            pins.verify()?;
            if current != self.disk { return Err(CONFLICT.into()); }
            Ok(())
        };
        check()?;
        let parent = self.path.parent().ok_or(INVALID)?;
        me_project::atomic_bytes_checked(&self.path, parent, &bytes, true, || {
            check().map_err(|error| ProjectError::at("RevisionConflict", &self.path, error))
        }).map_err(|error| error.to_string())?;

        let saved = Disk::read(&self.path).map_err(|_| CONFLICT)?;
        pins.verify()?;
        if saved.bytes != bytes { return Err(CONFLICT.into()); }
        self.disk = saved;
        self.dirty.set((self.buffer.revision, false));
        Ok(())
    }
}

fn validate_text(text: &str) -> Result<(), String> {
    if text.bytes().any(|byte| matches!(byte, 0..=8 | 14..=31 | 127)) { return Err(BINARY.into()); }
    Ok(())
}

// Keep all parents pinned through I/O. Recheck identities on systems that allow
// directory replacement while a handle is open.
struct Parents<'a>(Vec<(&'a Path, DirectoryFileId, File)>);

impl<'a> Parents<'a> {
    fn open(project: &Path, assets: &Path, path: &'a Path) -> Result<Self, String> {
        assets.strip_prefix(project).map_err(|_| INVALID)?;
        let relative = path.strip_prefix(assets).map_err(|_| INVALID)?;
        let project_relative = path.strip_prefix(project).map_err(|_| INVALID)?;
        let checked = me_project::relative_path(project_relative).map_err(|_| INVALID)?;
        if !is_text(path) || relative.as_os_str().is_empty() || checked != project_relative
            || project_relative.iter().any(|part| {
                part.to_string_lossy().starts_with('.')
                    || ["Library", "target", "tmp", me_project::PROJECT_FILE].iter().any(|name| part.eq_ignore_ascii_case(name))
            })
            || project_relative.iter().next().is_some_and(|part| part.eq_ignore_ascii_case("ProjectSettings"))
        {
            return Err(INVALID.into());
        }

        let mut parents: Vec<_> = path.parent().ok_or(INVALID)?.ancestors().take_while(|dir| dir.starts_with(project)).collect();
        parents.reverse();
        parents.into_iter().map(|dir| {
            let pin = pin_plain_directory(dir).map_err(|error| format!("Cannot access a Project directory: {error}"))?;
            let id = directory_file_id(dir).map_err(|_| CONFLICT)?;
            Ok((dir, id, pin))
        }).collect::<Result<Vec<_>, String>>().map(Self)
    }

    fn ids(&self) -> impl Iterator<Item = DirectoryFileId> + '_ {
        self.0.iter().map(|(_, id, _)| *id)
    }

    fn verify(&self) -> Result<(), String> {
        for &(path, id, _) in &self.0 {
            if directory_file_id(path).ok() != Some(id) { return Err(CONFLICT.into()); }
        }
        Ok(())
    }
}

#[derive(PartialEq, Eq)]
struct Disk {
    stamp: FileStamp,
    bytes: Vec<u8>,
}

impl Disk {
    fn read(path: &Path) -> Result<Self, String> {
        let file = open_plain_file(path, false, false).map_err(|error| format!("Cannot open text asset: {error}"))?;
        let stamp = FileStamp::from_open(&file).ok_or(CONFLICT)?;
        if stamp.len > MAX_BYTES as u64 { return Err(TOO_LARGE.into()); }
        let mut bytes = Vec::with_capacity(stamp.len as usize);
        (&file).take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        if bytes.len() > MAX_BYTES { return Err(TOO_LARGE.into()); }
        let current = open_plain_file(path, false, false).map_err(|_| CONFLICT)?;
        if bytes.len() as u64 != stamp.len || FileStamp::from_open(&current) != Some(stamp)
            || !me_project::same_open_file(&file, &current).unwrap_or(false)
        {
            return Err(CONFLICT.into());
        }
        Ok(Self { stamp, bytes })
    }
}

#[cfg(test)]
mod tests;
