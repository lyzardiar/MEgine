//! User color swatches share the Editor's user settings directory.

use std::{
    collections::BTreeSet,
    fs::{self, File, TryLockError},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

pub(super) const PAGE_SIZE: usize = 8;
const MAX_SWATCHES: usize = 96;
// Interactive settings load. Even 96 fully expanded RGBA tuples fit with
// plenty of room for formatting. Leave oversized external files untouched.
const MAX_FILE_BYTES: u64 = 128 * 1024;
const READ_ERROR: &str = "Cannot read color-swatches.ron. Check file access.";
const INVALID: &str = "Invalid color-swatches.ron. Repair or move it, then retry.";
const CHANGED: &str = "Swatches reloaded. Review and retry.";
const BUSY: &str = "Another editor is saving swatches. Retry.";
const WRITE_ERROR: &str = "Could not save swatches. Check folder access.";

type Revision = Option<blake3::Hash>;

fn read_disk(path: &Path) -> Result<(Revision, Vec<[f32; 4]>), &'static str> {
    let file = match me_project::open_plain_file(path, false, false) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok((None, Vec::new())),
        Err(_) => return Err(READ_ERROR),
    };
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(|_| READ_ERROR)?;
    if bytes.len() as u64 > MAX_FILE_BYTES { return Err(INVALID); }
    let colors: Vec<[f32; 4]> = ron::de::from_bytes(&bytes).map_err(|_| INVALID)?;
    if colors.len() > MAX_SWATCHES || !colors.iter().flatten().all(|c| (0.0..=1.0).contains(c)) {
        return Err(INVALID);
    }
    Ok((Some(blake3::hash(&bytes)), colors))
}

pub(super) struct Palette {
    pub colors: Vec<[f32; 4]>,
    pub selected: BTreeSet<usize>,
    pub page: usize,
    path: Option<PathBuf>,
    revision: Result<Revision, &'static str>,
}

impl Default for Palette {
    fn default() -> Self {
        #[cfg(not(test))]
        let path = Some(crate::external_projects::user_settings_dir().join("color-swatches.ron"));
        #[cfg(test)]
        let path = None;
        Self::load(path)
    }
}

impl Palette {
    fn load(path: Option<PathBuf>) -> Self {
        let snapshot = path.as_deref().map_or_else(|| Ok((None, Vec::new())), read_disk);
        let (revision, colors) = match snapshot {
            Ok((revision, colors)) => (Ok(revision), colors),
            Err(error) => (Err(error), Vec::new()),
        };
        Self { colors, selected: BTreeSet::new(), page: 0, path, revision }
    }

    pub(super) fn read_error(&self) -> Option<&'static str> { self.revision.err() }
    pub(super) fn last_page(&self) -> usize { self.colors.len().saturating_sub(1) / PAGE_SIZE }
    pub(super) fn clear_selection(&mut self) { self.selected.clear(); }

    fn check_disk(&mut self, path: &Path) -> Result<(), &'static str> {
        let (revision, colors) = read_disk(path).inspect_err(|&error| self.revision = Err(error))?;
        if self.revision == Ok(revision) { return Ok(()); }
        self.revision = Ok(revision);
        self.colors = colors;
        self.page = self.page.min(self.last_page());
        self.clear_selection();
        Err(CHANGED)
    }

    fn begin_edit(&mut self) -> Result<Option<File>, &'static str> {
        let Some(path) = self.path.clone() else { return Ok(None) };
        let parent = path.parent().ok_or(WRITE_ERROR)?;
        fs::create_dir_all(parent).map_err(|_| WRITE_ERROR)?;
        // The file identity must survive replacement of the RON and release of this handle.
        let lock = me_project::open_plain_file(&path.with_added_extension("lock"), true, true)
            .map_err(|_| WRITE_ERROR)?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => BUSY,
            TryLockError::Error(_) => WRITE_ERROR,
        })?;
        self.check_disk(&path)?;
        Ok(Some(lock))
    }

    fn publish(&mut self, next: Vec<[f32; 4]>) -> Result<(), &'static str> {
        if let Some(path) = self.path.clone() {
            let parent = path.parent().ok_or(WRITE_ERROR)?;
            let replace = self.revision?.is_some();
            let mut failure = WRITE_ERROR;
            let bytes = me_project::atomic_ron_checked(&path, parent, &next, replace, || {
                self.check_disk(&path).map_err(|error| {
                    failure = error;
                    me_project::ProjectError::new("SwatchesChanged", error)
                })
            }).map_err(|_| failure)?;
            self.revision = Ok(Some(blake3::hash(&bytes)));
        }
        self.colors = next;
        Ok(())
    }

    pub(super) fn add(&mut self, color: [f32; 4]) -> Result<(), &'static str> {
        if !color.iter().all(|c| (0.0..=1.0).contains(c)) {
            return Err("Swatches require RGBA values from 0 to 1.");
        }
        let _lock = self.begin_edit()?;
        let index = if let Some(index) = self.colors.iter().position(|&saved| saved == color) {
            index
        } else {
            if self.colors.len() == MAX_SWATCHES { return Err("Swatch library is full."); }
            let index = self.colors.len();
            let mut next = self.colors.clone();
            next.push(color);
            self.publish(next)?;
            index
        };
        self.page = index / PAGE_SIZE;
        self.clear_selection();
        self.selected.insert(index);
        Ok(())
    }

    /// Select multiple swatches for deletion without applying them to the object.
    pub(super) fn select(&mut self, index: usize, additive: bool) -> Option<[f32; 4]> {
        let color = *self.colors.get(index)?;
        if additive {
            if !self.selected.remove(&index) { self.selected.insert(index); }
            None
        } else {
            self.clear_selection();
            self.selected.insert(index);
            Some(color)
        }
    }

    pub(super) fn remove_selected(&mut self) -> Result<(), &'static str> {
        if self.selected.is_empty() { return Ok(()); }
        let _lock = self.begin_edit()?;
        let next = self.colors.iter().copied().enumerate().filter_map(|(index, color)|
            (!self.selected.contains(&index)).then_some(color)).collect();
        self.publish(next)?;
        self.page = self.page.min(self.last_page());
        self.clear_selection();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_swatches_reload_with_alpha_and_batch_delete() {
        let folder = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let path = folder.path().join("swatches.ron");
        let mut palette = Palette::load(Some(path.clone()));
        let colors = [[0.0, 0.5, 1.0, 0.25], [0.5; 4], [1.0; 4]];
        for color in colors { palette.add(color).unwrap(); }
        let mut palette = Palette::load(Some(path.clone()));
        assert_eq!(palette.colors, colors);
        assert_eq!(palette.select(0, false), Some(colors[0]));
        assert_eq!(palette.select(2, true), None);
        palette.remove_selected().unwrap();
        assert_eq!(Palette::load(Some(path.clone())).colors, [colors[1]]);
    }

    #[test]
    fn invalid_swatches_preserve_bytes_and_allow_repair() {
        let folder = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let path = folder.path().join("swatches.ron");
        let over_limit = ron::to_string(&vec![[0.0f32; 4]; MAX_SWATCHES + 1]).unwrap();
        let oversized = [b"[]".as_slice(), &vec![b' '; MAX_FILE_BYTES as usize]].concat();
        for invalid in [&b"broken RON"[..], &[0xff], b"[(2.0,0.0,0.0,1.0)]", over_limit.as_bytes(), &oversized] {
            fs::write(&path, invalid).unwrap();
            let mut palette = Palette::load(Some(path.clone()));
            assert_eq!(palette.read_error(), Some(INVALID));
            assert_eq!(palette.add([1.0; 4]), Err(INVALID));
            assert_eq!(fs::read(&path).unwrap(), invalid);

            // The persisted palette is a variable-length RON list, not a tuple.
            me_project::atomic_ron(&path, &vec![[0.5f32; 4]], true).unwrap();
            assert_eq!(palette.add([1.0; 4]), Err(CHANGED));
            assert_eq!(palette.colors, [[0.5; 4]]);
            assert_eq!(palette.read_error(), None);
            palette.add([1.0; 4]).unwrap();
            assert_eq!(Palette::load(Some(path.clone())).colors, [[0.5; 4], [1.0; 4]]);
        }
    }

    #[test]
    fn conflicting_editors_reload_before_add_or_indexed_delete() {
        let folder = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let path = folder.path().join("swatches.ron");
        let mut first = Palette::load(Some(path.clone()));
        let mut second = Palette::load(Some(path.clone()));
        first.add([0.25; 4]).unwrap();
        assert_eq!(second.add([0.5; 4]), Err(CHANGED));
        assert_eq!(second.colors, [[0.25; 4]]);
        second.add([0.5; 4]).unwrap();
        second.select(0, false);
        second.remove_selected().unwrap();
        // Index zero now refers to a different swatch.
        assert_eq!(first.remove_selected(), Err(CHANGED));
        assert!(first.selected.is_empty());
        first.remove_selected().unwrap();
        assert_eq!(Palette::load(Some(path.clone())).colors, [[0.5; 4]]);
        first.select(0, false);
        first.remove_selected().unwrap();
        assert!(Palette::load(Some(path)).colors.is_empty());
    }

    #[test]
    fn unreadable_or_removed_swatches_recover_without_recreating_old_entries() {
        let folder = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let path = folder.path().join("swatches.ron");
        fs::create_dir(&path).unwrap();
        let mut palette = Palette::load(Some(path.clone()));
        assert_eq!(palette.read_error(), Some(READ_ERROR));
        assert_eq!(palette.add([0.5; 4]), Err(READ_ERROR));
        fs::remove_dir(&path).unwrap();
        assert_eq!(palette.add([0.5; 4]), Err(CHANGED));
        palette.add([0.5; 4]).unwrap();
        fs::remove_file(&path).unwrap();
        // Duplicate add must also notice the deleted file.
        assert_eq!(palette.add([0.5; 4]), Err(CHANGED));
        assert!(palette.colors.is_empty());
        assert!(!path.exists());
        palette.add([1.0; 4]).unwrap();
        assert_eq!(Palette::load(Some(path)).colors, [[1.0; 4]]);
    }

    #[test]
    fn swatch_writer_contention_releases_on_handle_drop() {
        let folder = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let path = folder.path().join("swatches.ron");
        let mut palette = Palette::load(Some(path.clone()));
        let held = palette.begin_edit().unwrap().unwrap();
        assert_eq!(palette.add([0.5; 4]), Err(BUSY));
        assert!(!path.exists());
        drop(held);
        palette.add([0.5; 4]).unwrap();
        assert_eq!(Palette::load(Some(path)).colors, [[0.5; 4]]);
    }

    #[test]
    fn memory_swatches_preserve_validation_selection_and_capacity() {
        let mut palette = Palette::load(None);
        assert!(palette.add([f32::NAN; 4]).is_err());
        for n in 0..MAX_SWATCHES {
            palette.add([n as f32 / MAX_SWATCHES as f32; 4]).unwrap();
        }
        assert!(palette.add([1.0; 4]).is_err());
        palette.add([0.0; 4]).unwrap();
        assert_eq!(palette.page, 0);
        assert_eq!(palette.selected, BTreeSet::from([0]));
        palette.select(1, true);
        palette.remove_selected().unwrap();
        assert_eq!(palette.colors.len(), MAX_SWATCHES - 2);
        assert!(palette.selected.is_empty());
    }
}
