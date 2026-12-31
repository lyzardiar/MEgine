//! Synchronize scene model bindings and their renderer slots.

use super::{Assembly, Assets, CookedGltfModel, IssueKey, Model, ModelSource, SkinningIssue, StaticMesh3D, UNRESOLVED_MESH, same_binding, skinning_issues};
use bevy_ecs::prelude::*;
use me_anim::AnimatorController;
use me_ecs::SceneRecordId;
use me_render::{MeshRenderer, SceneRenderer, SkinMeshKey, SkinnedMesh3D, pbr_pipeline::MODEL_SOURCE_ALBEDO};
use std::collections::HashSet;

#[cfg(all(feature = "gltf-import", not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod cold;

type ModelSyncFilter = Or<(With<SkinnedMesh3D>, (With<StaticMesh3D>, With<MeshRenderer>))>;

impl Assets {
    pub(super) fn sync(&mut self, world: &mut World, mut renderer: Option<&mut SceneRenderer>) -> bool {
        #[cfg(all(feature = "gltf-import", not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        let first_local_cpu_pass = self.static_pass == 0 && self.mounted.is_none() && self.models.is_empty() && self.index.is_none() && renderer.is_none();
        let detached = super::rig::clear_detached_skins(world);
        self.advance_static_pass();
        if let Some(renderer) = renderer.as_deref_mut() && std::mem::take(&mut self.clear_renderer) {
            renderer.clear_custom_assets();
            for model in self.models.values_mut() { model.gpu = None; }
        }
        let (mut entities, needs_record_ids) = if self.mounted.is_some() {
            let mut needs_record_ids = false;
            let entities = world.query_filtered::<(Entity, Has<SceneRecordId>), With<SkinnedMesh3D>>().iter(world).map(|(entity, has_id)| {
                needs_record_ids |= !has_id;
                entity
            }).collect();
            (entities, needs_record_ids)
        } else {
            self.collect_sync_entities(world, renderer.as_deref().map(|renderer| move |key: &SkinMeshKey| renderer.static_model_id(key)))
        };
        if needs_record_ids {
            // Assign IDs before committing any residency checks or rebuilding models.
            if self.mounted.is_none() { entities = world.query_filtered::<Entity, ModelSyncFilter>().iter(world).collect(); }
            self.advance_static_pass();
            crate::record_keys::assign_document_ids(world);
        }
        let mut current_issues = HashSet::new();
        #[cfg(all(feature = "gltf-import", not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        if first_local_cpu_pass && let Some(cache) = cold::cache_for(&self.project, entities.len()) {
            let changed = self.sync_cold(world, &entities, &mut current_issues, &cache);
            self.reported = current_issues;
            return changed || detached;
        }
        let changed = self.sync_entities(world, &entities, &mut renderer, &mut current_issues, |_, _| None);
        self.reported = current_issues;
        changed || detached
    }

    fn sync_entities(&mut self, world: &mut World, entities: &[Entity], renderer: &mut Option<&mut SceneRenderer>, current_issues: &mut HashSet<IssueKey>, mut prepared: impl FnMut(&SkinMeshKey, &ModelSource) -> Option<CookedGltfModel>) -> bool {
        let mut changed = false;
        for &entity in entities {
            let Ok(row) = world.get_entity(entity) else { continue };
            let assembly = row.get::<Assembly>();
            if let Some(binding) = row.get::<SkinnedMesh3D>() {
                let controller_bound = row.contains::<AnimatorController>();
                if assembly.is_none_or(|a| !a.matches_skinned(binding, controller_bound)) {
                    let binding = binding.clone();
                    self.assemble(world, entity, binding);
                    changed = true;
                } else {
                    changed |= self.sync_authored_rig(world, entity);
                }
            } else if let Some(binding) = row.get::<StaticMesh3D>() {
                if let Some(assembly) = assembly.filter(|a| a.matches_static(binding)) {
                    if renderer.as_deref().is_none_or(|renderer| row.get::<MeshRenderer>().is_some_and(|mesh| {
                        self.static_mesh_is_current(assembly, mesh, |key| renderer.static_model_id(key))
                    })) {
                        self.report_issues(current_issues, &assembly.issues);
                        continue;
                    }
                } else {
                    let binding = binding.clone();
                    self.assemble_static(world, entity, binding, &mut prepared);
                    changed = true;
                }
            }
            if let Some(renderer) = renderer.as_deref_mut() { changed |= self.upload(world, entity, renderer); }
            self.report_issues(current_issues, skinning_issues(world, entity));
        }
        changed
    }

    pub(super) fn collect_sync_entities(&mut self, world: &mut World, slot: Option<impl Fn(&SkinMeshKey) -> Option<u32>>) -> (Vec<Entity>, bool) {
        let mut needs_record_ids = false;
        let mut defer_remaining = false;
        let entities = world.query_filtered::<(
            Entity, Has<SceneRecordId>, Option<&Assembly>, Option<&SkinnedMesh3D>, Option<&StaticMesh3D>, Option<&MeshRenderer>, Has<AnimatorController>,
        ), ModelSyncFilter>().iter(world)
            .filter_map(|(entity, has_id, assembly, skinned, static_mesh, mesh, controller_bound)| {
                needs_record_ids |= !has_id;
                if defer_remaining { return Some(entity); }
                let assembly = if let Some(binding) = skinned {
                    assembly.filter(|a| a.matches_skinned(binding, controller_bound))
                } else {
                    assembly.filter(|a| static_mesh.is_some_and(|binding| a.matches_static(binding)))
                };
                let Some(assembly) = assembly else {
                    // Reassembly can resolve a different key. Recheck later rows after it runs.
                    defer_remaining = true;
                    return Some(entity);
                };
                let clean_static = assembly.static_model && assembly.issues.is_empty();
                if let Some(slot) = &slot {
                    if let Some(key) = &assembly.key && let Some(model) = self.models.get_mut(key) {
                        if clean_static && model.deferred_static_pass != self.static_pass
                            && mesh.is_some_and(|mesh| model.static_mesh_is_current(self.static_pass, mesh, || slot(key))) { return None; }
                        // A pending upload can change residency for later entities sharing this model.
                        model.deferred_static_pass = self.static_pass;
                    }
                } else if clean_static {
                    return None;
                }
                Some(entity)
            }).collect();
        (entities, needs_record_ids)
    }

    pub(super) fn static_mesh_is_current(&mut self, assembly: &Assembly, mesh: &MeshRenderer, slot: impl FnOnce(&SkinMeshKey) -> Option<u32>) -> bool {
        let Some(key) = assembly.key.as_ref() else { return false };
        self.models.get_mut(key).is_some_and(|model| model.static_mesh_is_current(self.static_pass, mesh, || slot(key)))
    }

    pub(super) fn advance_static_pass(&mut self) {
        self.static_pass = self.static_pass.wrapping_add(1);
        if self.static_pass != 0 { return; }
        for model in self.models.values_mut() {
            model.checked_static_pass = 0;
            model.deferred_static_pass = 0;
        }
        self.static_pass = 1;
    }

    fn report_issues(&mut self, current: &mut HashSet<IssueKey>, issues: &[SkinningIssue]) {
        for issue in issues {
            let key = (issue.stable_id, issue.model_guid, issue.code.clone());
            if current.insert(key.clone()) && !self.reported.contains(&key) { self.pending.push(issue.clone()); }
        }
    }
}

impl Model {
    /// Reuse the renderer slot check until the next sync or upload for this model.
    fn static_mesh_is_current(&mut self, pass: u64, mesh: &MeshRenderer, slot: impl FnOnce() -> Option<u32>) -> bool {
        if mesh.mesh_id == UNRESOLVED_MESH || mesh.albedo_tex == MODEL_SOURCE_ALBEDO { return false; }
        if self.cooked.is_err() || self.gpu != Some((mesh.mesh_id, false)) { return false; }
        if self.checked_static_pass == pass { return true; }
        if slot() != Some(mesh.mesh_id) { return false; }
        self.checked_static_pass = pass;
        true
    }
}

impl Assembly {
    fn matches_static(&self, binding: &StaticMesh3D) -> bool {
        self.static_model && self.binding.model_guid == binding.model_guid && self.binding.model_path == binding.model_path
    }

    fn matches_skinned(&self, binding: &SkinnedMesh3D, controller_bound: bool) -> bool {
        !self.static_model && same_binding(&self.binding, binding) && self.controller_bound == controller_bound
    }
}
