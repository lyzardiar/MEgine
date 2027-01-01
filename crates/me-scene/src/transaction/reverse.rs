use super::sorting_group_transaction::{restore_group, restore_peers, set_parent};
use super::mesh_textures;
use me_ecs::{LocalTransform, WorldTransform};
use super::{InverseOp, PatchEffects, audio_transaction, camera_follow, camera_stack, camera_stack_transaction, canvas_transaction, decals, reflection_probes, joint_bindings, lod_group_transaction, nav_3d, particle_2d_transaction, particle_3d, post_process_volume, prefab_transaction, ragdoll_3d, record_id, replace_animator_motion, restore_legacy_component, restore_line_renderer_2d, script_transaction, sprite_skin_2d_transaction, trail_2d_transaction, wave8_transaction, wave9_transaction, wave10_transaction, wave11_transaction, wave12_transaction, wave13_transaction};
use bevy_ecs::prelude::{Entity, World};
use crate::SceneName;
use me_ecs::{ParentEntity, tilemap::{Grid2D, Tilemap}};
use me_physics::set_physics_settings_2d;
use me_render::{MeshRenderer, SpriteRenderer};
use std::collections::HashMap;

/// Recreated handles for clients holding references outside the scene transaction log.
#[derive(Debug)]
pub struct HistoryChange {
    pub id: u64,
    pub label: String,
    pub remapped: HashMap<u64, Entity>,
}

impl super::TransactionLog {
    pub fn undo_ids(&self) -> impl DoubleEndedIterator<Item = u64> + '_ { self.undo_stack.iter().map(|tx| tx.id) }
}

pub(super) fn reverse_ops(world: &mut World, inverses: impl IntoIterator<Item = InverseOp, IntoIter: DoubleEndedIterator>, mut effects: Option<&mut PatchEffects>) -> HashMap<u64, Entity> {
    let mut remapped = HashMap::new();
    let mut ik_targets = Vec::new();
    let mut stable_ids = HashMap::new();
    let mut pending: Vec<_> = inverses.into_iter().collect();
    while let Some(mut inverse) = pending.pop() {
        if let InverseOp::RestorePrefabInstance(instance) = inverse {
            pending.extend(instance.operations);
            continue;
        }
        inverse.rebind(&remapped, &stable_ids);
        if let InverseOp::PatchTileCells(entity, edits) = inverse {
            if let Some(effects) = &mut effects {
                if let Err(error) = effects.write_inverse(world, entity, &edits) {
                    tracing::error!(?entity, %error, "preflighted inverse Tilemap patch failed");
                }
            }
            continue;
        }
        if let InverseOp::RespawnRemoved(removed) = &inverse { ik_targets.push(removed.ik_target.clone()); }
        let particle_edit = match &inverse {
            InverseOp::RestoreParticle(entity, _) if world.get::<me_vfx::ParticleSystem2D>(*entity).is_some() => Some(*entity),
            _ => None,
        };
        let prefab_particle = match (&effects, &inverse) {
            (Some(_), InverseOp::RestorePrefabNode(node)) => Some(node.particle_changes(true)),
            _ => None,
        };
        let particle_hierarchy = match &inverse {
            InverseOp::RestoreHierarchyPlacement { entity, .. } => Some(*entity),
            InverseOp::RestoreParent(entity, _) => Some(*entity),
            InverseOp::RestoreCanvasComponent(entity, component, _) if matches!(component.as_ref(), canvas_transaction::CanvasComponentEdit::Active(Some(crate::SceneActive(false)))) => Some(*entity),
            _ => None,
        };
        let removed_emitters = if effects.is_some() {
            match &inverse {
                InverseOp::DespawnSpawned(entity) => particle_2d_transaction::emitters_under(world, *entity),
                InverseOp::DespawnCanvas(entities) => entities.iter().copied().filter(|&entity| world.get::<me_vfx::ParticleSystem2D>(entity).is_some()).collect(),
                _ => Vec::new(),
            }
        } else { Vec::new() };
        if let Some((before, restored)) = apply_inverse_op(world, inverse, effects.is_none()) {
            remapped.insert(before.to_bits(), restored);
            stable_ids.insert(record_id(world, restored), restored);
        }
        if let Some(effects) = &mut effects {
            if let Some(changes) = prefab_particle { effects.track_prefab_particle_changes(world, changes); }
            if let Some(entity) = particle_edit { effects.track_particle_edit(world, entity); }
            if let Some(entity) = particle_hierarchy { effects.track_particle_hierarchy(world, entity); }
            effects.removed_particle_emitters(world, removed_emitters);
        }
    }
    if !remapped.is_empty() || !ik_targets.is_empty() {
        stable_ids.retain(|_, &mut entity| world.get_entity(entity).is_ok());
        super::sprite_ik_transaction::reconnect(world, &ik_targets, &stable_ids);
        super::sprite_ik_transaction::rebind_world(world, &remapped, &stable_ids);
        joint_bindings::rebind_world(world, &remapped, &stable_ids);
        script_transaction::rebind_world_scripts(world, &remapped);
        camera_follow::rebind_world(world, &remapped);
        camera_stack::rebind_world(world, &remapped);
        crate::format::virtual_camera::rebind_world(world, &remapped);
        crate::format::lod_group::rebind_world(world, &remapped);
        crate::format::composite_2d::rebind_world(world, &remapped);
    }
    remapped
}

pub(super) fn restored_stable_ids(world: &World, handles: &HashMap<u64, Entity>) -> HashMap<u64, Entity> {
    handles.values().copied().filter(|&entity| world.get_entity(entity).is_ok()).map(|entity| (record_id(world, entity), entity)).collect()
}

pub(super) fn rebind_entity(entities: &HashMap<u64, Entity>, entity: &mut Entity) {
    if let Some(&new) = entities.get(&entity.to_bits()) { *entity = new; }
}

pub(super) fn apply_inverse_op(world: &mut World, inv: InverseOp, rollback: bool) -> Option<(Entity, Entity)> {
    match inv {
        InverseOp::Noop | InverseOp::PatchTileCells(..) => {}
        InverseOp::RestorePrefabInstance(_) => unreachable!("instance inverses expand in reverse_ops"),
        InverseOp::RestorePrefabNode(snapshot) => snapshot.restore(world),
        InverseOp::RestorePrefabOverrides(entity, previous) => {
            if let Some(mut node) = world.get_mut::<crate::PrefabInstanceNode>(entity) { node.overridden_fields = previous; }
        }
        InverseOp::RestorePrefabLinks(links) => prefab_transaction::restore_links(world, links),
        InverseOp::RestoreGrid2D(entity, grid) => {
            if let Some(mut live) = world.get_mut::<Grid2D>(entity) { *live = grid; }
        }
        InverseOp::RestoreTilemapStyle(entity, style) => {
            if let Some(mut live) = world.get_mut::<Tilemap>(entity) { style.apply_to(&mut live); }
        }
        InverseOp::DespawnCanvas(entities) => {
            let sync = joint_bindings::mark_targets_removed(world, &entities);
            for entity in entities.into_iter().rev() {
                crate::format::composite_2d::DetachedMembers::detach(world, entity);
                world.despawn(entity);
            }
            if sync { joint_bindings::sync_runtime_3d(world); }
        }
        InverseOp::RestoreCameraFollow(entity, previous) => previous.restore(world, entity),
        InverseOp::RestoreLight3D(entity, before) => {
            before.preview(world, entity);
        }
        InverseOp::RestoreSpotLight(entity, light) => {
            if let Some(mut value) = world.get_mut::<me_render::SpotLight>(entity) { *value = light; }
        }
        InverseOp::RestoreVirtualCamera(entity, camera, rig) => crate::virtual_camera_2d::restore_author(world, entity, camera, rig),
        InverseOp::RestoreCameraStack(entity, previous) => camera_stack_transaction::restore(world, entity, previous),
        InverseOp::RestoreLodGroup(entity, previous) => lod_group_transaction::restore(world, entity, previous),
        InverseOp::RestoreCamera3D(entity, previous) => if let Ok(mut owner) = world.get_entity_mut(entity) { owner.insert(previous); },
        InverseOp::RestoreParticle(entity, previous) => particle_2d_transaction::restore(world, entity, previous),
        InverseOp::RestoreParticle3D(entity, previous, modules) => {
            particle_3d::restore(world, entity, previous.map(|value| *value));
            particle_3d::restore_modules(world, entity, modules.map(|value| *value));
        }
        InverseOp::RestoreParticleModules3D(entity, previous) => particle_3d::restore_modules(world, entity, previous.map(|value| *value)),
        InverseOp::RestoreTrail(entity, previous) => trail_2d_transaction::restore(world, entity, previous.map(|value| *value)),
        InverseOp::RestoreSpriteShape2D(entity, previous) => super::sprite_shape_transaction::restore(world, entity, previous.map(|value| *value)),
        InverseOp::RestoreNavMeshSurface3D(entity, previous) => nav_3d::restore_surface(world, entity, previous),
        InverseOp::RestoreNavMeshLink3D(entity, previous) => nav_3d::restore_link(world, entity, previous),
        InverseOp::RestoreNavMeshObstacle3D(entity, previous) => nav_3d::restore_obstacle(world, entity, previous),
        InverseOp::RestoreNavAgent3D(entity, previous) => nav_3d::restore_agent(world, entity, previous),
        InverseOp::RestoreRagdoll3D(entity, previous) => ragdoll_3d::restore(world, entity, previous),
        InverseOp::RestoreDecalProjector(entity, previous) => decals::restore(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreReflectionProbe(entity, previous) => reflection_probes::restore(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreWaterSurface3D(entity, previous) => wave8_transaction::restore_water(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreFoliageSway3D(entity, previous) => wave8_transaction::restore_foliage_sway(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreInstancedFoliage3D(entity, previous) => wave8_transaction::restore_instanced_foliage(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreAdvancedPbr3D(entity, previous) => wave9_transaction::restore_advanced_pbr(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreMorphTargets3D(entity, previous) => wave10_transaction::restore_morph_targets(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreHumanoidAvatar3D(entity, previous) => wave10_transaction::restore_humanoid_avatar(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreTimelineDirector(entity, previous) => wave10_transaction::restore_timeline_director(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreTerrain3D(entity, previous) => wave11_transaction::restore_terrain(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreBakedLightmap3D(entity, previous) => wave11_transaction::restore_baked_lightmap(world, entity, previous),
        InverseOp::RestoreBehaviorTreeAgent3D(entity, previous) => wave12_transaction::restore_behavior_tree(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreAiPerception3D(entity, previous) => wave12_transaction::restore_ai_perception(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreAiStimulusSource3D(entity, previous) => wave12_transaction::restore_ai_stimulus(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreVehicle3D(entity, previous) => wave12_transaction::restore_vehicle(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreCloth3D(entity, previous) => wave12_transaction::restore_cloth(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreSoftBody3D(entity, previous) => wave12_transaction::restore_soft_body(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreNetworkObject3D(entity, previous) => wave13_transaction::restore_network_object(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreNetworkTransform3D(entity, previous) => wave13_transaction::restore_network_transform(world, entity, previous.map(|v| *v)),
        InverseOp::RestorePostProcessVolume3D(entity, previous) => post_process_volume::restore(world, entity, previous.map(|v| *v)),
        InverseOp::RestoreLineRenderer2D(entity, previous) => restore_line_renderer_2d(world, entity, previous.map(|value| *value)),
        InverseOp::RestoreCanvasComponent(entity, component, added) => canvas_transaction::restore_canvas_edit(world, entity, &component, added),
        InverseOp::RestorePhysicsMaterial2D(entity, tilemap, material, path) => super::physics_material_2d::restore(world, entity, tilemap, material, path),
        InverseOp::RestoreLightingComponent(entity, before) => before.restore(world, entity),
        InverseOp::RestoreSpriteLightMode(entity, light_mode) => {
            if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.light_mode = light_mode; }
        }
        InverseOp::RestoreAudioSource(entity, value) => audio_transaction::restore_source(world, entity, value.as_ref()),
        InverseOp::RestoreAudioListener(entity, value) => audio_transaction::restore_listener(world, entity, value),
        InverseOp::RestoreSharedSpriteSkeleton2D(entity, value) => sprite_skin_2d_transaction::restore_shared(world, entity, value.as_ref()),
        InverseOp::RestoreSpriteIk2D(entity, value) => super::sprite_ik_transaction::restore(world, entity, value.as_ref()),
        InverseOp::RestoreRig3D(entity, value) => restore_legacy_component(world, entity, value.map(|value| *value)),
        InverseOp::RemoveCreatedSpriteIkTarget(created) => {
            let entity = created.restore_slot(world);
            return apply_inverse_op(world, InverseOp::DespawnSpawned(entity), rollback);
        }
        InverseOp::RestoreSpriteSkin2D(entity, value) => sprite_skin_2d_transaction::restore(world, entity, value.as_ref()),
        InverseOp::RestorePhysicsSettings2D(settings) => set_physics_settings_2d(world, settings),
        InverseOp::RestorePhysics3D(before) => before.restore(world),
        InverseOp::RestoreJoint3D(before) => before.restore(world),
        InverseOp::RestoreComposite2D(before) => before.restore(world),
        InverseOp::RestoreControlBinding(entity, slot, binding) => slot.set(world, entity, binding),
        InverseOp::RestoreScripts(entity, scripts) => script_transaction::restore(world, entity, scripts, rollback),
        InverseOp::RestoreSkinBinding(entity, binding) => {
            if let Ok(mut entity) = world.get_entity_mut(entity) { entity.insert(*binding); }
        }
        InverseOp::RestoreAnimatorMotion3D(entity, state, motion) => { replace_animator_motion(world, entity, &state, motion); }
        InverseOp::RestoreTimelinePlayer(entity, previous) => restore_legacy_component(world, entity, previous.map(|player| *player)),
        InverseOp::RestoreAnimatorController(entity, previous) => {
            restore_legacy_component(world, entity, previous.map(|controller| *controller));
            crate::skinning_3d::invalidate_skinning_instance(world, entity);
        }
        InverseOp::DespawnSpawned(e) => {
            let sync = joint_bindings::mark_targets_removed(world, &[e]);
            crate::format::composite_2d::DetachedMembers::detach(world, e);
            let _ = world.despawn(e);
            if sync { joint_bindings::sync_runtime_3d(world); }
        }
        InverseOp::RespawnRemoved(removed) => return Some(removed.restore(world)),
        InverseOp::RestoreName(e, prev) => {
            if let Ok(mut em) = world.get_entity_mut(e) {
                em.insert(SceneName(prev));
            }
        }
        InverseOp::RestoreTransform(e, prev) => {
            if let Ok(mut em) = world.get_entity_mut(e) {
                em.insert(prev);
            }
        }
        InverseOp::RestoreParent(e, prev) => {
            if let Ok(mut em) = world.get_entity_mut(e) {
                if let Some(p) = prev {
                    em.insert(ParentEntity(p));
                } else {
                    em.remove::<ParentEntity>();
                }
            }
        }
        InverseOp::RestoreSortingGroup(entity, previous) => restore_group(world, entity, previous),
        InverseOp::RemoveSortingGroupWithTransforms(entity, local, world_transform) => {
            restore_group(world, entity, None);
            if let Ok(mut entity) = world.get_entity_mut(entity) {
                if local { entity.remove::<LocalTransform>(); }
                if let Some(transform) = world_transform { entity.insert(transform); } else { entity.remove::<WorldTransform>(); }
            }
        }
        InverseOp::RestoreHierarchyPlacement { entity, old_parent, old_local, peer_siblings, parent_changed, local_changed } => {
            if let Ok(mut entity) = world.get_entity_mut(entity) {
                if parent_changed { set_parent(&mut entity, old_parent); }
                if local_changed && let Some(local) = old_local { entity.insert(local); }
            }
            restore_peers(world, peer_siblings);
        }
        InverseOp::RestoreMesh(e, prev) => {
            if let Ok(mut em) = world.get_entity_mut(e) {
                if let Some(mesh) = prev { em.insert(mesh); } else { em.remove::<MeshRenderer>(); }
            }
        }
        InverseOp::RestoreMeshMaterial(entity, material, textures) => {
            if let Ok(mut live) = world.get_entity_mut(entity)
                && let Some(current) = live.get::<MeshRenderer>().copied()
            {
                let mut next = mesh_textures::material_on(current, *material);
                mesh_textures::keep_unchanged_bindings(
                    &mut next, &current, textures.as_ref(), live.get::<crate::MeshTextureRefs>(),
                );
                if next != current { live.insert(next); }
                mesh_textures::write(&mut live, textures.as_ref());
            }
        }
    }
    None
}
