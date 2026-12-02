//! Native world mask bindings. A missing sample has no drawable coverage.

use super::{FileStamp, LoadedSprite, LoadedSpriteAlpha, SpriteAssets, SpriteReference, SpriteSampling, file_stamp};
use crate::SceneRenderer;
use me_asset::{AssetMeta, SpriteAtlasCatalog};
use me_base::AssetGuid;
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct SpriteMaskSample {
    pub sprite: LoadedSprite,
    pub sampling: SpriteSampling,
    pub generation: u64,
}

#[derive(Default)]
pub struct SpriteMaskAssets {
    references: BTreeSet<SpriteReference>,
    samples: HashMap<SpriteReference, (SpriteMaskSample, u64)>,
    failures: HashMap<MaskIdentity, String>,
    source_paths: HashMap<SpriteReference, PathBuf>,
    watched: HashMap<PathBuf, Option<FileStamp>>,
    retry_index_at: Option<Instant>,
    project: PathBuf,
    generation: u64,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct MaskIdentity(Option<AssetGuid>, String, u32);

impl From<&SpriteReference> for MaskIdentity {
    fn from(reference: &SpriteReference) -> Self {
        Self(reference.guid, if reference.guid.is_some() { String::new() } else { reference.path.replace('\\', "/") }, reference.slice_id)
    }
}

impl SpriteMaskAssets {
    pub fn get(&self, reference: &SpriteReference) -> Option<&SpriteMaskSample> {
        self.samples.get(reference).map(|(sample, _)| sample)
    }

    pub fn missing(&self, reference: &SpriteReference) -> Option<&str> {
        if self.samples.contains_key(reference) { return None; }
        self.failures.get(&MaskIdentity::from(reference)).map(String::as_str)
    }

    /// Refresh the native input and publish only the currently valid samples.
    pub fn sync(&mut self, project: &Path, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>,
        references: impl IntoIterator<Item = SpriteReference>,
        mut publish: impl FnMut(&mut SceneRenderer, &SpriteReference, Option<LoadedSpriteAlpha>) -> Option<u64>, mut warn: impl FnMut(String),
    ) {
        if self.project != project {
            for reference in self.samples.keys() { publish(renderer, reference, None); }
            *self = Self { project: project.to_owned(), ..Default::default() };
        }
        let references: BTreeSet<_> = references.into_iter().filter(|reference| !reference.is_empty()).collect();
        self.samples.retain(|reference, _| {
            if references.contains(reference) { return true; }
            publish(renderer, reference, None);
            false
        });
        if references.is_empty() {
            self.references.clear();
            self.failures.clear();
            self.source_paths.clear();
            self.watched.clear();
            self.retry_index_at = None;
            return;
        }

        let now = Instant::now();
        let input_changed = self.references != references;
        let disk_changed = self.watched.iter().any(|(path, stamp)| file_stamp(path) != *stamp);
        let retry_index = self.retry_index_at.is_some_and(|at| now >= at);
        if !input_changed && !disk_changed && !retry_index { return; }
        let mut watched = HashMap::new();
        watch(&mut watched, SpriteAtlasCatalog::index_path(project));
        let refresh = assets.is_some() && (disk_changed || retry_index || references.difference(&self.references).next().is_some());
        let assets = assets.get_or_insert_with(|| SpriteAssets::open(project));
        if refresh {
            let refresh = match assets { Ok(assets) => assets.refresh(), Err(_) => SpriteAssets::open(project).map(|opened| { *assets = Ok(opened); }) };
            if let Err(error) = refresh { *assets = Err(error); }
        }

        let mut failures = HashMap::new();
        self.source_paths.retain(|reference, _| references.contains(reference));
        let mut source_unindexed = false;
        for reference in &references {
            if let Some(path) = assets.as_ref().ok().and_then(|assets| assets.source_path(reference)) {
                self.source_paths.insert(reference.clone(), path.to_owned());
            } else {
                source_unindexed = true;
            }
            if let Some(path) = self.source_paths.get(reference) { watch_source(&mut watched, path); }
            if !reference.path.is_empty() && Path::new(&reference.path).components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)) {
                watch_source(&mut watched, &project.join(&reference.path));
            }
            match assets.as_mut().map_err(|error| error.clone()).and_then(|assets| {
                let loaded = assets.resolve_with_alpha(renderer, reference)?;
                if let SpriteSampling::Atlas(atlas) | SpriteSampling::SourceFallback { atlas, .. } = &loaded.sampling
                    && let Some(page) = assets.resident.pages.get(&(atlas.guid, atlas.page))
                    && let Some(path) = &page.path {
                    watched.insert(path.clone(), page.modified);
                }
                Ok(loaded)
            }) {
                Ok(loaded) => {
                    let sprite = loaded.sprite;
                    let slot_generation = renderer.frame_2d.sprite_slot_generations[&sprite.texture.texture];
                    if self.samples.get(reference).is_none_or(|(old, slot)| {
                        old.sprite.key != sprite.key || old.sprite.texture != sprite.texture || old.sampling != loaded.sampling || *slot != slot_generation
                    }) {
                        let sampling = loaded.sampling.clone();
                        publish(renderer, reference, Some(loaded));
                        self.generation += 1;
                        self.samples.insert(reference.clone(), (SpriteMaskSample { sprite, sampling, generation: self.generation }, slot_generation));
                    }
                }
                Err(error) => {
                    if self.samples.remove(reference).is_some() { publish(renderer, reference, None); }
                    let identity = MaskIdentity::from(reference);
                    if !self.failures.contains_key(&identity) && !failures.contains_key(&identity) {
                        warn(format!("SpriteMaskMissingSlice: GUID {:?}, path {:?}, slice #{}: {error}", reference.guid, reference.path, reference.slice_id));
                    }
                    failures.insert(identity, error);
                }
            }
        }
        self.references = references;
        self.failures = failures;
        self.watched = watched;
        self.retry_index_at = if source_unindexed {
            self.retry_index_at.filter(|&at| at > now).or_else(|| Some(now + Duration::from_secs(1)))
        } else { None };
    }
}

fn watch_source(watched: &mut HashMap<PathBuf, Option<FileStamp>>, path: &Path) {
    watch(watched, path.to_owned());
    watch(watched, AssetMeta::sidecar_path(path));
}

fn watch(watched: &mut HashMap<PathBuf, Option<FileStamp>>, path: PathBuf) {
    watched.entry(path).or_insert_with_key(|path| file_stamp(path));
}
