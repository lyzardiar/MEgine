//! Synchronize scene model bindings and their renderer slots.

use super::{Assembly, Assets, IssueKey, SkinningIssue, StaticMesh3D, UNRESOLVED_MESH, same_binding, skinning_issues};
use bevy_ecs::prelude::*;
use me_anim::AnimatorController;
use me_ecs::SceneRecordId;
use me_render::{MeshRenderer, SceneRenderer, SkinMeshKey, SkinnedMesh3D, pbr_pipeline::MODEL_SOURCE_ALBEDO};
use std::collections::HashSet;

impl Assets {
    pub(super) fn sync(&mut self, world: &mut World, mut renderer: Option<&mut SceneRenderer>) -> bool {
        self.advance_static_pass();
        if let Some(renderer) = renderer.as_deref_mut() && std::mem::take(&mut self.clear_renderer) {
            renderer.clear_custom_assets();
            for model in self.models.values_mut() { model.gpu = None; }
        }
        let mut needs_record_ids = false;
        let entities: Vec<_> = world.query_filtered::<(Entity, Has<SceneRecordId>), Or<(With<SkinnedMesh3D>, (With<StaticMesh3D>, With<MeshRenderer>))>>()
            .iter(world).map(|(entity, has_id)| { needs_record_ids |= !has_id; entity }).collect();
        if needs_record_ids { crate::record_keys::assign_document_ids(world); }
        let mut changed = false;
        let mut current_issues = HashSet::new();
        for entity in entities {
            let Ok(row) = world.get_entity(entity) else { continue };
            let assembly = row.get::<Assembly>();
            if let Some(binding) = row.get::<SkinnedMesh3D>() {
                let controller_bound = row.contains::<AnimatorController>();
                if assembly.is_none_or(|a| a.static_model || !same_binding(&a.binding, binding) || a.controller_bound != controller_bound) {
                    let binding = binding.clone();
                    self.assemble(world, entity, binding);
                    changed = true;
                }
            } else if let Some(binding) = row.get::<StaticMesh3D>() {
                if let Some(assembly) = assembly.filter(|a| a.static_model && a.binding.model_guid == binding.model_guid && a.binding.model_path == binding.model_path) {
                    if renderer.as_deref().is_none_or(|renderer| row.get::<MeshRenderer>().is_some_and(|mesh| {
                        self.static_mesh_is_current(assembly, mesh, |key| renderer.static_model_id(key))
                    })) {
                        self.report_issues(&mut current_issues, &assembly.issues);
                        continue;
                    }
                } else {
                    let binding = binding.clone();
                    self.assemble_static(world, entity, binding);
                    changed = true;
                }
            }
            if let Some(renderer) = renderer.as_deref_mut() { changed |= self.upload(world, entity, renderer); }
            self.report_issues(&mut current_issues, skinning_issues(world, entity));
        }
        self.reported = current_issues;
        changed
    }

    /// Reuse the renderer slot check until the next sync or upload for this model.
    pub(super) fn static_mesh_is_current(&mut self, assembly: &Assembly, mesh: &MeshRenderer, slot: impl FnOnce(&SkinMeshKey) -> Option<u32>) -> bool {
        if mesh.mesh_id == UNRESOLVED_MESH || mesh.albedo_tex == MODEL_SOURCE_ALBEDO { return false; }
        let Some(key) = assembly.key.as_ref() else { return false };
        let Some(model) = self.models.get_mut(key) else { return false };
        if model.cooked.is_err() || model.gpu != Some((mesh.mesh_id, false)) { return false; }
        if model.checked_static_pass == self.static_pass { return true; }
        if slot(key) != Some(mesh.mesh_id) { return false; }
        model.checked_static_pass = self.static_pass;
        true
    }

    pub(super) fn advance_static_pass(&mut self) {
        self.static_pass = self.static_pass.wrapping_add(1);
        if self.static_pass != 0 { return; }
        for model in self.models.values_mut() { model.checked_static_pass = 0; }
        self.static_pass = 1;
    }

    fn report_issues(&mut self, current: &mut HashSet<IssueKey>, issues: &[SkinningIssue]) {
        for issue in issues {
            let key = (issue.stable_id, issue.model_guid, issue.code.clone());
            if current.insert(key.clone()) && !self.reported.contains(&key) { self.pending.push(issue.clone()); }
        }
    }
}
