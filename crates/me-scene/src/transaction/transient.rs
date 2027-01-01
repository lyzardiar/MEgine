//! Reject authored operations on runtime-only entities before applying a batch.

use super::{CanvasComponentEdit, CanvasEntityTarget, SceneOp, TxError};
use crate::{TransientSceneEntity, transaction::CanvasSpawnParent};
use bevy_ecs::prelude::*;

pub(crate) fn reject_transient(world: &World, entity: Entity) -> Result<(), TxError> {
    if world.get::<TransientSceneEntity>(entity).is_some() { return Err(TxError::TransientEntityUnsupported(entity.to_bits())); }
    Ok(())
}

pub(super) fn validate(world: &World, op: &SceneOp) -> Result<(), TxError> {
    let bits = |bits| Entity::try_from_bits(bits).map_or(Ok(()), |entity| reject_transient(world, entity));
    let target = |target| match target {
        CanvasEntityTarget::Existing(entity) => reject_transient(world, entity),
        CanvasEntityTarget::Spawned(_) => Ok(()),
    };
    let component = |component: &CanvasComponentEdit| {
        if let CanvasComponentEdit::VirtualList(Some(list)) = component {
            for entity in [list.scroll_rect.target(), list.row_template.target()].into_iter().flatten() { reject_transient(world, entity)?; }
        }
        if let CanvasComponentEdit::EventTrigger(Some(trigger)) = component {
            for kind in crate::CanvasTriggerKind::ALL {
                for entity in trigger.bindings(kind).iter().filter_map(|row| row.target.target()) { reject_transient(world, entity)?; }
            }
        }
        Ok(())
    };
    match op {
        SceneOp::CreateSpriteIkTarget2D { host_bits, .. } => bits(*host_bits),
        SceneOp::EditParticle2D { entity_bits, .. } | SceneOp::SetParticle3D { entity_bits, .. } | SceneOp::SetParticleModules3D { entity_bits, .. }
        | SceneOp::SetNavMeshSurface3D { entity_bits, .. } | SceneOp::SetNavMeshLink3D { entity_bits, .. } | SceneOp::SetNavMeshObstacle3D { entity_bits, .. } | SceneOp::SetNavAgent3D { entity_bits, .. } | SceneOp::SetRagdoll3D { entity_bits, .. } | SceneOp::SetDecalProjector { entity_bits, .. } | SceneOp::SetReflectionProbe { entity_bits, .. } | SceneOp::SetWaterSurface3D { entity_bits, .. } | SceneOp::SetFoliageSway3D { entity_bits, .. } | SceneOp::SetInstancedFoliage3D { entity_bits, .. } | SceneOp::SetAdvancedPbr3D { entity_bits, .. } | SceneOp::SetMorphTargets3D { entity_bits, .. } | SceneOp::SetHumanoidAvatar3D { entity_bits, .. } | SceneOp::SetTimelineDirector { entity_bits, .. } | SceneOp::SetTerrain3D { entity_bits, .. } | SceneOp::SetBakedLightmap3D { entity_bits, .. } | SceneOp::SetPostProcessVolume3D { entity_bits, .. }
        | SceneOp::SetBehaviorTreeAgent3D { entity_bits, .. } | SceneOp::SetAiPerception3D { entity_bits, .. } | SceneOp::SetAiStimulusSource3D { entity_bits, .. } | SceneOp::SetVehicle3D { entity_bits, .. } | SceneOp::SetCloth3D { entity_bits, .. } | SceneOp::SetSoftBody3D { entity_bits, .. }
        | SceneOp::SetNetworkObject3D { entity_bits, .. } | SceneOp::SetNetworkTransform3D { entity_bits, .. }
        | SceneOp::EditTrail2D { entity_bits, .. } | SceneOp::SetLineRenderer2D { entity_bits, .. } | SceneOp::SetScripts { entity_bits, .. }
        | SceneOp::AddSpriteShape2D { entity_bits } | SceneOp::UpdateSpriteShape2D { entity_bits, .. } | SceneOp::RemoveSpriteShape2D { entity_bits }
        | SceneOp::SetPrefabField { entity_bits, .. } | SceneOp::RevertPrefabField { entity_bits, .. }
        | SceneOp::RevertPrefabComponent { entity_bits, .. } | SceneOp::SetSkinnedMesh3D { entity_bits, .. } | SceneOp::SetRig3D { entity_bits, .. }
        | SceneOp::SetAnimatorMotion3D { entity_bits, .. } | SceneOp::SetTimelinePlayer { entity_bits, .. }
        | SceneOp::SetAnimatorController { entity_bits, .. } | SceneOp::Despawn { entity_bits, .. }
        | SceneOp::SetName { entity_bits, .. } | SceneOp::SetTransform { entity_bits, .. }
        | SceneOp::SetMeshMaterial { entity_bits, .. } | SceneOp::SetMeshColor { entity_bits, .. } | SceneOp::AddCameraFollow2D { entity_bits, .. }
        | SceneOp::UpdateCameraFollow2D { entity_bits, .. } | SceneOp::RemoveCameraFollow2D { entity_bits, .. }
        | SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits, .. } | SceneOp::RemoveCamera3D { entity_bits, .. } | SceneOp::SetCameraActive { entity_bits, .. }
        | SceneOp::SetLight3D { entity_bits, .. }
        | SceneOp::SetSpotLight { entity_bits, .. } | SceneOp::SetVirtualCamera2D { entity_bits, .. } | SceneOp::SetCameraStack2D { entity_bits, .. }
        | SceneOp::SetLodGroup { entity_bits, .. } | SceneOp::RemoveLodGroup { entity_bits } | SceneOp::AddLight2D { entity_bits, .. }
        | SceneOp::UpdateLight2D { entity_bits, .. } | SceneOp::RemoveLight2D { entity_bits, .. }
        | SceneOp::AddShadowCaster2D { entity_bits, .. } | SceneOp::UpdateShadowCaster2D { entity_bits, .. }
        | SceneOp::AddSortingGroup { entity_bits, .. } | SceneOp::UpdateSortingGroup { entity_bits, .. }
        | SceneOp::RemoveSortingGroup { entity_bits } | SceneOp::WrapWithSpawnedParent { entity_bits, .. } | SceneOp::ReorderSibling { entity_bits, .. } | SceneOp::ReparentToSpawned { entity_bits, .. }
        | SceneOp::RemoveShadowCaster2D { entity_bits, .. } | SceneOp::SetSpriteLightMode { entity_bits, .. }
        | SceneOp::SetSpriteIk2D { entity_bits, .. } | SceneOp::SetSharedSpriteSkeleton2D { entity_bits, .. } | SceneOp::SetSpriteSkin2D { entity_bits, .. }
        | SceneOp::SetAudioSource { entity_bits, .. } | SceneOp::SetAudioListener { entity_bits, .. } | SceneOp::SetAudioListenerState { entity_bits, .. }
        | SceneOp::EditJoint3D { entity_bits, .. } | SceneOp::SetCompositeCollider2D { entity_bits, .. }
        | SceneOp::SetPhysicsMaterial2D { entity_bits, .. }
        | SceneOp::SetRigidBody3D { entity_bits, .. } | SceneOp::SetCollider3D { entity_bits, .. } | SceneOp::SetColliderMaterial3D { entity_bits, .. } | SceneOp::SetPhysicsCombine3D { entity_bits, .. }
        | SceneOp::SetColliderGeometry3D { entity_bits, .. } | SceneOp::SetCharacterController3D { entity_bits, .. }
        | SceneOp::SetSceneLayer { entity_bits, .. } | SceneOp::SetGridLayout { entity_bits, .. }
        | SceneOp::SetGridCellSize { entity_bits, .. } | SceneOp::SetTilemapStyle { entity_bits, .. }
        | SceneOp::PatchTileCells { entity_bits, .. } => bits(*entity_bits),
        SceneOp::SetCanvasComponent { entity_bits, component: edit } => { bits(*entity_bits)?; component(edit) }
        SceneOp::SetParent { entity_bits, parent_bits } | SceneOp::ReparentEntity { entity_bits, new_parent_bits: parent_bits, .. } => { bits(*entity_bits)?; parent_bits.map_or(Ok(()), bits) }
        SceneOp::RevertPrefabInstance { instance_root_bits } | SceneOp::RevertPrefabInstanceWithOrigin { instance_root_bits }
        | SceneOp::UnpackPrefabInstance { instance_root_bits } => bits(*instance_root_bits),
        SceneOp::SpawnGltfModel { parent, .. } | SceneOp::SpawnStaticGltfModel { parent, .. } | SceneOp::SpawnCameraFollow2D { parent, .. } | SceneOp::SpawnTimelineDirector { parent, .. }
        | SceneOp::PasteSubtree { parent, .. } | SceneOp::SpawnTilemap { grid: parent, .. } => parent.map_or(Ok(()), |entity| reject_transient(world, entity)),
        SceneOp::ReorderSpawned { .. } => Ok(()),
        SceneOp::BindCanvasControl { owner, target: binding, .. } => { target(*owner)?; binding.map_or(Ok(()), target) }
        SceneOp::SpawnCanvas(records) => records.iter().try_for_each(|record| {
            if let Some(CanvasSpawnParent::Existing(parent)) = record.parent { reject_transient(world, parent)?; }
            record.components.iter().try_for_each(component)
        }),
        SceneOp::SetPrefabLinks(links) => links.iter().try_for_each(|(entity, node)| {
            reject_transient(world, *entity)?;
            reject_transient(world, node.instance_root)
        }),
        SceneOp::SetCompositeMembers2D { group_bits, members } => {
            group_bits.map_or(Ok(()), bits)?;
            members.iter().try_for_each(|&member| bits(member))
        }
        SceneOp::SetCollisionMasks3D { updates } => updates.iter().try_for_each(|&(entity, _)| bits(entity)),
        SceneOp::Spawn { .. } | SceneOp::SpawnSpotLight { .. } | SceneOp::SpawnParticle2D { .. } | SceneOp::SpawnPhysics3D { .. } | SceneOp::SpawnSpriteShape2D { .. }
        | SceneOp::InstantiatePrefab { .. } | SceneOp::SetPhysicsSettings2D(_) | SceneOp::SetPhysicsSettings3D(_) => Ok(()),
    }
}
