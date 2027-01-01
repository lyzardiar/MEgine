//! Entity handle rebinding for `TransactionLog`, `SceneOp`, and `InverseOp`.

use super::{
    CanvasSpawnParent, CommittedTransaction, HashMap, InverseOp, SceneOp, TransactionLog,
    rebind_control_binding, rebind_entity,
};
use bevy_ecs::prelude::*;

impl TransactionLog {
    /// Rebind undo/redo history after a snapshot restore or replayed creation allocates new ECS handles.
    pub fn rebind_scene_entities(&mut self, entities: &HashMap<u64, Entity>) {
        self.rebind_history(entities, &HashMap::new());
    }

    pub(in crate::transaction) fn rebind_history(&mut self, entities: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        if entities.is_empty() { return; }
        for tx in self.undo_stack.iter_mut().chain(&mut self.redo_stack) {
            tx.rebind(entities, stable_ids);
        }
    }
}

impl CommittedTransaction {
    pub(in crate::transaction) fn rebind(&mut self, entities: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        if entities.is_empty() { return; }
        let rebind_bits = |bits: &mut u64| {
            if let Some(new) = entities.get(bits) { *bits = new.to_bits(); }
        };
        self.spawned_entities.iter_mut().for_each(|entity| rebind_entity(entities, entity));
        if let Some(entry) = &mut self.editor_history { entry.targets.iter_mut().for_each(|entity| rebind_entity(entities, entity)); }
        for op in &mut self.forward_ops {
            match op {
                SceneOp::CreateSpriteIkTarget2D { host_bits, .. } => rebind_bits(host_bits),
                SceneOp::SetTimelinePlayer { entity_bits, .. } | SceneOp::SetAnimatorController { entity_bits, .. } => rebind_bits(entity_bits),
                SceneOp::Spawn { .. } | SceneOp::SpawnSpotLight { .. } | SceneOp::SpawnParticle2D { .. } | SceneOp::SpawnPhysics3D { .. } | SceneOp::SpawnSpriteShape2D { .. }
                | SceneOp::ReorderSpawned { .. } | SceneOp::SetPhysicsSettings2D(_) | SceneOp::SetPhysicsSettings3D(_) => {}
                SceneOp::SpawnGltfModel { parent, .. } | SceneOp::SpawnStaticGltfModel { parent, .. } | SceneOp::SpawnCameraFollow2D { parent, .. } | SceneOp::SpawnTimelineDirector { parent, .. } => {
                    if let Some(parent) = parent { rebind_entity(entities, parent); }
                }
                SceneOp::AddCameraFollow2D { entity_bits, follow } | SceneOp::UpdateCameraFollow2D { entity_bits, follow } => {
                    rebind_bits(entity_bits);
                    crate::format::camera_follow::rebind(follow, entities);
                }
                SceneOp::SetVirtualCamera2D { entity_bits, rig, .. } => {
                    rebind_bits(entity_bits);
                    if let Some(rig) = rig { crate::format::virtual_camera::rebind(rig, entities); }
                }
                SceneOp::SetCameraStack2D { entity_bits, stack } => {
                    rebind_bits(entity_bits);
                    if let Some(stack) = stack { crate::format::camera_stack::rebind(stack, entities); }
                }
                SceneOp::RemoveLodGroup { entity_bits } => rebind_bits(entity_bits),
                SceneOp::SetLodGroup { entity_bits, group } => {
                    rebind_bits(entity_bits);
                    crate::format::lod_group::rebind(group, entities);
                }
                SceneOp::SpawnTilemap { grid, .. } => {
                    if let Some(grid) = grid { rebind_entity(entities, grid); }
                }
                SceneOp::SpawnCanvas(records) => {
                    for record in records {
                        if let Some(CanvasSpawnParent::Existing(entity)) = &mut record.parent { rebind_entity(entities, entity); }
                        for component in &mut record.components { component.rebind(entities, stable_ids); }
                    }
                }
                SceneOp::PasteSubtree { subtree, parent, .. } => {
                    if let Some(parent) = parent { rebind_entity(entities, parent); }
                    subtree.rebind_scene_entities(entities);
                }
                SceneOp::InstantiatePrefab { canvas_parent, .. } => {
                    if let Some(parent) = canvas_parent { rebind_entity(entities, parent); }
                }
                SceneOp::SetCollisionMasks3D { updates } => updates.iter_mut().for_each(|(bits, _)| rebind_bits(bits)),
                SceneOp::SetCompositeCollider2D { entity_bits, .. } | SceneOp::SetPhysicsMaterial2D { entity_bits, .. } => rebind_bits(entity_bits),
                SceneOp::SetCompositeMembers2D { group_bits, members } => {
                    if let Some(bits) = group_bits { rebind_bits(bits); }
                    members.iter_mut().for_each(rebind_bits);
                }
                SceneOp::EditJoint3D { entity_bits, edit } => { rebind_bits(entity_bits); edit.rebind(entities, stable_ids); }
                SceneOp::SetPrefabLinks(links) => {
                    for (owner, node) in links { rebind_entity(entities, owner); rebind_entity(entities, &mut node.instance_root); }
                }
                SceneOp::RevertPrefabInstance { instance_root_bits } | SceneOp::RevertPrefabInstanceWithOrigin { instance_root_bits }
                | SceneOp::UnpackPrefabInstance { instance_root_bits } => rebind_bits(instance_root_bits),
                SceneOp::RevertPrefabField { entity_bits, .. } | SceneOp::RevertPrefabComponent { entity_bits, .. } | SceneOp::SetPrefabField { entity_bits, .. }
                | SceneOp::Despawn { entity_bits } | SceneOp::SetName { entity_bits, .. } | SceneOp::SetTransform { entity_bits, .. }
                | SceneOp::SetRigidBody3D { entity_bits, .. } | SceneOp::SetCollider3D { entity_bits, .. } | SceneOp::SetColliderMaterial3D { entity_bits, .. } | SceneOp::SetPhysicsCombine3D { entity_bits, .. } | SceneOp::SetSceneLayer { entity_bits, .. }
                | SceneOp::SetColliderGeometry3D { entity_bits, .. } | SceneOp::SetCharacterController3D { entity_bits, .. }
                | SceneOp::SetMeshMaterial { entity_bits, .. } | SceneOp::SetMeshColor { entity_bits, .. } | SceneOp::SetSkinnedMesh3D { entity_bits, .. } | SceneOp::SetRig3D { entity_bits, .. } | SceneOp::SetAnimatorMotion3D { entity_bits, .. } | SceneOp::PatchTileCells { entity_bits, .. }
                | SceneOp::EditParticle2D { entity_bits, .. } | SceneOp::SetParticle3D { entity_bits, .. } | SceneOp::SetParticleModules3D { entity_bits, .. } | SceneOp::EditTrail2D { entity_bits, .. } | SceneOp::SetGridLayout { entity_bits, .. } | SceneOp::SetGridCellSize { entity_bits, .. } | SceneOp::SetTilemapStyle { entity_bits, .. }
                | SceneOp::SetNavMeshSurface3D { entity_bits, .. } | SceneOp::SetNavMeshLink3D { entity_bits, .. } | SceneOp::SetNavMeshObstacle3D { entity_bits, .. } | SceneOp::SetNavAgent3D { entity_bits, .. } | SceneOp::SetRagdoll3D { entity_bits, .. } | SceneOp::SetDecalProjector { entity_bits, .. } | SceneOp::SetReflectionProbe { entity_bits, .. } | SceneOp::SetWaterSurface3D { entity_bits, .. } | SceneOp::SetFoliageSway3D { entity_bits, .. } | SceneOp::SetInstancedFoliage3D { entity_bits, .. } | SceneOp::SetAdvancedPbr3D { entity_bits, .. } | SceneOp::SetMorphTargets3D { entity_bits, .. } | SceneOp::SetHumanoidAvatar3D { entity_bits, .. } | SceneOp::SetTimelineDirector { entity_bits, .. } | SceneOp::SetTerrain3D { entity_bits, .. } | SceneOp::SetBakedLightmap3D { entity_bits, .. } | SceneOp::SetPostProcessVolume3D { entity_bits, .. }
                | SceneOp::SetBehaviorTreeAgent3D { entity_bits, .. } | SceneOp::SetAiPerception3D { entity_bits, .. } | SceneOp::SetAiStimulusSource3D { entity_bits, .. } | SceneOp::SetVehicle3D { entity_bits, .. } | SceneOp::SetCloth3D { entity_bits, .. } | SceneOp::SetSoftBody3D { entity_bits, .. }
                | SceneOp::SetNetworkObject3D { entity_bits, .. } | SceneOp::SetNetworkTransform3D { entity_bits, .. }
                | SceneOp::SetLineRenderer2D { entity_bits, .. }
                | SceneOp::AddSpriteShape2D { entity_bits } | SceneOp::UpdateSpriteShape2D { entity_bits, .. } | SceneOp::RemoveSpriteShape2D { entity_bits }
                | SceneOp::RemoveCameraFollow2D { entity_bits } | SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits } | SceneOp::RemoveCamera3D { entity_bits } | SceneOp::SetSpotLight { entity_bits, .. } | SceneOp::SetLight3D { entity_bits, .. } | SceneOp::SetCameraActive { entity_bits, .. }
                | SceneOp::AddLight2D { entity_bits, .. } | SceneOp::UpdateLight2D { entity_bits, .. }
                | SceneOp::RemoveLight2D { entity_bits } | SceneOp::AddShadowCaster2D { entity_bits, .. } | SceneOp::UpdateShadowCaster2D { entity_bits, .. }
                | SceneOp::AddSortingGroup { entity_bits, .. } | SceneOp::UpdateSortingGroup { entity_bits, .. }
                | SceneOp::RemoveSortingGroup { entity_bits } | SceneOp::WrapWithSpawnedParent { entity_bits, .. } | SceneOp::ReorderSibling { entity_bits, .. } | SceneOp::ReparentToSpawned { entity_bits, .. }
                | SceneOp::RemoveShadowCaster2D { entity_bits } | SceneOp::SetSpriteLightMode { entity_bits, .. }
                | SceneOp::SetAudioSource { entity_bits, .. } | SceneOp::SetAudioListener { entity_bits, .. } | SceneOp::SetAudioListenerState { entity_bits, .. }
                | SceneOp::SetSharedSpriteSkeleton2D { entity_bits, .. }
                | SceneOp::SetSpriteIk2D { entity_bits, .. }
                | SceneOp::SetSpriteSkin2D { entity_bits, .. } => rebind_bits(entity_bits),
                SceneOp::SetCanvasComponent { entity_bits, component } => {
                    rebind_bits(entity_bits);
                    component.rebind(entities, stable_ids);
                }
                SceneOp::BindCanvasControl { owner, target, .. } => {
                    owner.rebind(entities);
                    if let Some(target) = target { target.rebind(entities); }
                }
                SceneOp::SetScripts { entity_bits, before, after } => {
                    rebind_bits(entity_bits);
                    super::super::script_transaction::rebind_scripts(before, entities);
                    super::super::script_transaction::rebind_scripts(after, entities);
                }
                SceneOp::SetParent { entity_bits, parent_bits } | SceneOp::ReparentEntity { entity_bits, new_parent_bits: parent_bits, .. } => {
                    rebind_bits(entity_bits);
                    if let Some(parent) = parent_bits { rebind_bits(parent); }
                }
            }
        }
        for replay in self.prefab_replay.iter_mut().flatten() { replay.rebind(entities); }
        for op in &mut self.inverse_ops { op.rebind(entities, stable_ids); }
    }
}

impl InverseOp {
    pub(in crate::transaction) fn rebind(&mut self, entities: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        let rebind = |entity: &mut Entity| rebind_entity(entities, entity);
        match self {
            Self::RestorePrefabNode(snapshot) => rebind(&mut snapshot.entity),
            Self::RemoveCreatedSpriteIkTarget(created) => created.rebind(entities, stable_ids),
            Self::RestorePrefabOverrides(entity, _) => rebind(entity),
            Self::RestorePrefabInstance(instance) => instance.operations.iter_mut().for_each(|op| op.rebind(entities, stable_ids)),
            Self::RestorePrefabLinks(links) => {
                for (owner, node) in links {
                    rebind(owner);
                    if let Some(node) = node { rebind(&mut node.instance_root); }
                }
            }
            Self::DespawnSpawned(entity) | Self::RestoreName(entity, _) | Self::RestoreTransform(entity, _)
            | Self::RestoreMesh(entity, _) | Self::RestoreMeshMaterial(entity, ..) | Self::RestoreSkinBinding(entity, _) | Self::RestoreRig3D(entity, _) | Self::RestoreAnimatorMotion3D(entity, ..) | Self::RestoreTimelinePlayer(entity, _)
            | Self::RestoreAnimatorController(entity, _) | Self::RestoreGrid2D(entity, _) | Self::RestoreTilemapStyle(entity, _)
            | Self::PatchTileCells(entity, _) | Self::RestoreParticle(entity, _) | Self::RestoreParticle3D(entity, ..) | Self::RestoreParticleModules3D(entity, _) | Self::RestoreTrail(entity, _)
            | Self::RestoreNavMeshSurface3D(entity, _) | Self::RestoreNavMeshLink3D(entity, _) | Self::RestoreNavMeshObstacle3D(entity, _) | Self::RestoreNavAgent3D(entity, _) | Self::RestoreRagdoll3D(entity, _) | Self::RestoreDecalProjector(entity, _) | Self::RestoreReflectionProbe(entity, _) | Self::RestoreWaterSurface3D(entity, _) | Self::RestoreFoliageSway3D(entity, _) | Self::RestoreInstancedFoliage3D(entity, _) | Self::RestoreAdvancedPbr3D(entity, _) | Self::RestoreMorphTargets3D(entity, _) | Self::RestoreHumanoidAvatar3D(entity, _) | Self::RestoreTimelineDirector(entity, _) | Self::RestoreTerrain3D(entity, _) | Self::RestoreBakedLightmap3D(entity, _) | Self::RestorePostProcessVolume3D(entity, _)
            | Self::RestoreBehaviorTreeAgent3D(entity, _) | Self::RestoreAiPerception3D(entity, _) | Self::RestoreAiStimulusSource3D(entity, _) | Self::RestoreVehicle3D(entity, _) | Self::RestoreCloth3D(entity, _) | Self::RestoreSoftBody3D(entity, _)
            | Self::RestoreNetworkObject3D(entity, _) | Self::RestoreNetworkTransform3D(entity, _)
            | Self::RestoreLineRenderer2D(entity, _)
            | Self::RestoreSpriteShape2D(entity, _)
            | Self::RestoreSortingGroup(entity, _) | Self::RemoveSortingGroupWithTransforms(entity, ..)
            | Self::RestoreLightingComponent(entity, _) | Self::RestoreSpriteLightMode(entity, _)
            | Self::RestoreAudioSource(entity, _) | Self::RestoreAudioListener(entity, _)
            | Self::RestorePhysicsMaterial2D(entity, ..)
            | Self::RestoreSharedSpriteSkeleton2D(entity, _)
            | Self::RestoreSpriteIk2D(entity, _) | Self::RestoreSpriteSkin2D(entity, _) | Self::RestoreSpotLight(entity, _) | Self::RestoreLight3D(entity, _) | Self::RestoreCamera3D(entity, _) => rebind(entity),
            Self::RestoreCameraFollow(entity, before) => {
                rebind(entity);
                if let Some(follow) = &mut before.follow { crate::format::camera_follow::rebind(follow, entities); }
            }
            Self::RestoreVirtualCamera(entity, _, rig) => {
                rebind(entity);
                if let Some(rig) = rig { crate::format::virtual_camera::rebind(rig, entities); }
            }
            Self::RestoreCameraStack(entity, stack) => {
                rebind(entity);
                if let Some(stack) = stack { crate::format::camera_stack::rebind(stack, entities); }
            }
            Self::RestoreLodGroup(entity, group) => {
                rebind(entity);
                if let Some(group) = group { crate::format::lod_group::rebind(group, entities); }
            }
            Self::RestoreCanvasComponent(entity, component, _) => {
                rebind(entity);
                component.rebind(entities, stable_ids);
            }
            Self::RestoreControlBinding(entity, _, binding) => {
                rebind(entity);
                rebind_control_binding(entities, binding);
            }
            Self::RestoreScripts(entity, scripts) => {
                rebind(entity);
                super::super::script_transaction::rebind_scripts(scripts, entities);
            }
            Self::DespawnCanvas(entities) => entities.iter_mut().for_each(rebind),
            Self::RestoreHierarchyPlacement { entity, old_parent, peer_siblings, .. } => super::super::sorting_group_transaction::rebind_placement(entities, entity, old_parent, peer_siblings),
            Self::RestoreParent(entity, parent) => {
                rebind(entity);
                if let Some(parent) = parent { rebind(parent); }
            }
            Self::RespawnRemoved(removed) => removed.rebind(entities, stable_ids),
            Self::RestorePhysics3D(before) => before.rebind(entities),
            Self::RestoreJoint3D(before) => before.rebind(entities, stable_ids),
            Self::RestoreComposite2D(before) => before.rebind(entities),
            Self::RestorePhysicsSettings2D(_) | Self::Noop => {}
        }
    }
}
