//! Preload small static cache hits and consume them in the existing entity order.

use super::{Assembly, Assets, Entity, IssueKey, SkinMeshKey, SkinnedMesh3D, StaticMesh3D, World};
use crate::skinning_3d::mesh_key;
use me_asset::gltf_skin::{PreparedStaticModel, StaticModelCache};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

const MAX_ROWS: usize = 128;
const MAX_JOBS: usize = 16;
const MAX_WORKERS: usize = 4;
const MAX_MISSES: usize = 8;
const MIN_ENTITIES: usize = 32;

pub(super) fn cache_for(project: &Path, entities: usize) -> Option<StaticModelCache> {
    if entities < MIN_ENTITIES || std::thread::available_parallelism().ok()?.get() < 2 { return None; }
    StaticModelCache::open(project.join("Library/Cache"))
}

struct Job {
    key: SkinMeshKey,
    path: PathBuf,
    output: Option<PreparedStaticModel>,
}

fn keep_preloading(attempted: usize, used: usize, misses: &mut usize) -> bool {
    *misses += attempted - used;
    used * 2 >= attempted && *misses < MAX_MISSES
}

impl Assets {
    pub(in crate::skinning_3d) fn sync_cold(&mut self, world: &mut World, mut entities: &[Entity], issues: &mut HashSet<IssueKey>, cache: &StaticModelCache) -> bool {
        let mut changed = false;
        let mut jobs = Vec::with_capacity(MAX_JOBS);
        let mut misses = 0;
        while !entities.is_empty() {
            let mut authored = HashSet::new();
            let mut keys = HashSet::new();
            let mut end = 0;
            while end < entities.len().min(MAX_ROWS) && jobs.len() < MAX_JOBS {
                let entity = entities[end];
                end += 1;
                let Ok(row) = world.get_entity(entity) else { continue; };
                if row.contains::<SkinnedMesh3D>() { continue; }
                let Some(binding) = row.get::<StaticMesh3D>() else { continue; };
                if row.get::<Assembly>().is_some_and(|assembly| assembly.matches_static(binding))
                    || !authored.insert((binding.model_guid, binding.model_path.as_str())) { continue; }
                let key = SkinMeshKey::new(binding.model_guid, &binding.model_path, 0);
                if self.models.contains_key(&key) { continue; }
                let Ok(source) = self.resolve_model(binding.model_guid, &binding.model_path, 0) else { continue; };
                let key = mesh_key(&source, 0);
                if self.models.contains_key(&key) || !keys.insert(key.clone()) { continue; }
                if !source.path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) { continue; }
                jobs.push(Job { key, path: source.path, output: None });
            }
            let attempted = jobs.len();
            if attempted < 2 { break; }
            let chunk_size = attempted.div_ceil(MAX_WORKERS);
            me_jobs::par_chunks_mut(&mut jobs, chunk_size, |chunk| {
                for job in chunk { job.output = cache.prepare(&job.path); }
            });
            let mut prepared: HashMap<_, _> = jobs.drain(..).filter_map(|job| Some((job.key, job.output?))).collect();
            let batch;
            (batch, entities) = entities.split_at(end);
            let mut used = 0;
            changed |= self.sync_entities(world, batch, &mut None, issues, |key, source| {
                let model = prepared.remove(key)?.into_current(&source.path)?;
                used += 1;
                Some(model)
            });
            if !keep_preloading(attempted, used, &mut misses) { break; }
        }
        changed | self.sync_entities(world, entities, &mut None, issues, |_, _| None)
    }
}

#[cfg(test)]
mod tests {
    use super::keep_preloading;

    #[test]
    fn cold_or_low_hit_batches_stop_and_misses_accumulate() {
        assert!(!keep_preloading(4, 0, &mut 0));
        assert!(!keep_preloading(5, 2, &mut 0));
        let mut misses = 0;
        assert!(keep_preloading(6, 4, &mut misses));
        assert!(keep_preloading(8, 5, &mut misses));
        assert!(!keep_preloading(8, 5, &mut misses));
        assert_eq!(misses, 8);
    }
}
