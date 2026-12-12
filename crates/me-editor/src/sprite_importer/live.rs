use super::SpriteImportDraft;
use crate::state::EditorState;
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::{Duration, Instant, SystemTime},
};

const DISK_POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Stamp {
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    pub(super) len: u64,
}

pub(super) fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = std::fs::metadata(path).ok()?;
    metadata.is_file().then(|| Stamp {
        modified: metadata.modified().ok(),
        created: metadata.created().ok(),
        len: metadata.len(),
    })
}

#[derive(Default)]
pub(crate) struct Source {
    pub(crate) stamps: [Option<Stamp>; 2],
    pub(crate) preview_error: OnceLock<String>,
    pub(crate) size: Option<[u32; 2]>,
    pub(crate) meta: Option<Arc<AssetMeta>>,
    pub(super) fallback: OnceLock<SpriteImportDraft>,
}

impl Source {
    pub(super) fn fallback(&self, path: &Path) -> &SpriteImportDraft {
        self.fallback.get_or_init(|| SpriteImportDraft::load(path))
    }

    pub(crate) fn srgb(&self) -> bool {
        self.sprite_settings().is_none_or(|settings| settings.srgb)
    }

    pub(crate) fn sampling(&self) -> ([f32; 2], SpriteFilterMode) {
        self.sprite_settings()
            .map_or(([0.5, 0.5], SpriteFilterMode::Linear), |settings| {
                (settings.pivot, settings.filter_mode)
            })
    }

    fn sprite_settings(&self) -> Option<&me_asset::SpriteImportSettings> {
        self.meta
            .as_deref()
            .filter(|meta| meta.importer == ImporterKind::Sprite)
            .map(|meta| &meta.sprite)
    }
}

struct Entry {
    path: PathBuf,
    checked: Instant,
    revision: u64,
    data: Arc<Source>,
}

#[derive(Default)]
pub(crate) struct Cache {
    // Inspector and Sprite Editor can be visible in different dock windows.
    entries: Vec<Entry>,
}

impl Cache {
    fn get(
        &mut self,
        path: &Path,
        revision: u64,
        now: Instant,
        dimensions: impl FnOnce() -> Option<[u32; 2]>,
        metadata: impl FnOnce() -> Option<AssetMeta>,
    ) -> Arc<Source> {
        let old = self
            .entries
            .iter()
            .position(|entry| entry.path == path)
            .map(|index| self.entries.remove(index));
        let entry = match old {
            Some(entry)
                if entry.revision == revision
                    && now.saturating_duration_since(entry.checked) < DISK_POLL =>
            {
                entry
            }
            old => {
                let stamps = [stamp(path), stamp(&AssetMeta::sidecar_path(path))];
                let previous = old
                    .as_ref()
                    .filter(|entry| entry.revision == revision)
                    .map(|entry| &entry.data);
                let data = if let Some(source) = previous.filter(|source| source.stamps == stamps) {
                    Arc::clone(source)
                } else {
                    let size = previous
                        .filter(|source| source.stamps[0] == stamps[0])
                        .map_or_else(dimensions, |source| source.size);
                    let meta = previous
                        .filter(|source| source.stamps[1] == stamps[1])
                        .map_or_else(|| metadata().map(Arc::new), |source| source.meta.clone());
                    Arc::new(Source {
                        stamps,
                        size,
                        meta,
                        fallback: OnceLock::new(),
                        preview_error: OnceLock::new(),
                    })
                };
                Entry {
                    path: path.to_owned(),
                    checked: now,
                    revision,
                    data,
                }
            }
        };
        let data = Arc::clone(&entry.data);
        if self.entries.len() == 2 {
            self.entries.remove(0);
        }
        self.entries.push(entry);
        data
    }
}

pub(crate) fn read(state: &EditorState, path: &Path) -> Arc<Source> {
    if let Some(ready) = state.native_sprite_preview.ready(state, path) { return Arc::clone(&ready.live); }
    if state.native_sprite_preview.enabled && state.selected_asset.as_deref() == Some(path) {
        return Arc::clone(&state.native_sprite_preview.pending_source);
    }
    disk_read(state, path)
}

pub(crate) fn disk_read(state: &EditorState, path: &Path) -> Arc<Source> {
    state.sprite_live_source.borrow_mut().get(
        path,
        state.asset_index_revision,
        Instant::now(),
        || image::image_dimensions(path).ok().map(|(w, h)| [w, h]),
        || crate::canvas_preview::asset_meta(path),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs};

    fn stage() -> me_project::StagingDir {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
        fs::create_dir_all(&root).unwrap();
        me_project::StagingDir::new(&root.canonicalize().unwrap()).unwrap()
    }

    fn png(path: &Path, width: u32, height: u32) {
        image::RgbaImage::from_pixel(width, height, image::Rgba([255, 50, 100, 255]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn sprite_live_preview_reads_image_and_sidecar_once_across_frames_and_return() {
        let temp = stage();
        let first = temp.path().join("First.png");
        let second = temp.path().join("Second.png");
        png(&first, 1536, 768);
        png(&second, 32, 16);
        let mut cache = Cache::default();
        let dimension_reads = Cell::new(0);
        let metadata_reads = Cell::new(0);
        let now = Instant::now();
        let mut sample = |path: &Path, ms| {
            cache.get(
                path,
                0,
                now + Duration::from_millis(ms),
                || {
                    dimension_reads.set(dimension_reads.get() + 1);
                    image::image_dimensions(path).ok().map(|(w, h)| [w, h])
                },
                || {
                    metadata_reads.set(metadata_reads.get() + 1);
                    crate::canvas_preview::asset_meta(path)
                },
            )
        };
        for frame in 0..120 {
            assert_eq!(sample(&first, frame * 16).size, Some([1536, 768]));
        }
        assert_eq!(sample(&second, 2000).size, Some([32, 16]));
        assert_eq!(sample(&first, 2016).size, Some([1536, 768]));
        assert_eq!((dimension_reads.get(), metadata_reads.get()), (2, 2));

        let sidecar = AssetMeta::sidecar_path(&first);
        let mut meta = AssetMeta::for_path("First.png", ImporterKind::Sprite);
        meta.sprite.srgb = false;
        fs::write(&sidecar, ron::to_string(&meta).unwrap()).unwrap();
        assert!(!sample(&first, 2300).srgb());
        assert_eq!((dimension_reads.get(), metadata_reads.get()), (2, 3));

        fs::remove_file(&first).unwrap();
        fs::write(&first, "not an image").unwrap();
        assert!(sample(&first, 2600).size.is_none());
        for frame in 0..120 {
            assert!(sample(&first, 2616 + frame * 16).size.is_none());
        }
        assert_eq!((dimension_reads.get(), metadata_reads.get()), (3, 3));
        png(&first, 64, 96);
        assert_eq!(sample(&first, 4800).size, Some([64, 96]));
        assert_eq!((dimension_reads.get(), metadata_reads.get()), (4, 3));
    }

    #[test]
    fn sprite_live_preview_hot_reloads_clean_draft_and_keeps_dirty_source_space() {
        let temp = stage();
        let path = temp.path().join("Source.png");
        png(&path, 32, 16);
        let mut state = EditorState::default();
        super::super::inspect(&mut state, &path);
        assert_eq!(state.sprite_import.as_ref().unwrap().source_size, [32, 16]);
        png(&path, 64, 96);
        super::super::poll_disk(&mut state);
        let draft = state.sprite_import.as_mut().unwrap();
        assert_eq!(draft.source_size, [64, 96]);
        draft.settings.pixels_per_unit += 20.0;
        let dirty_ppu = draft.settings.pixels_per_unit;

        png(&path, 10, 20);
        super::super::poll_disk(&mut state);
        let draft = state.sprite_import.as_ref().unwrap();
        assert_eq!(draft.source_size, [64, 96]);
        assert_eq!(draft.settings.pixels_per_unit, dirty_ppu);
        assert!(
            draft
                .diagnostics()
                .any(|line| line.contains("changed on disk"))
        );
    }
}
