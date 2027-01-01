//! Generic single-component transaction validation, staging, apply, and rollback helpers.

use super::{InverseOp, TxError, entity_from_bits};
use bevy_ecs::prelude::{Bundle, Component};
use me_ecs::{Entity, World};
use std::collections::{HashMap, HashSet};

pub(super) fn check_authored(world: &World, bits: u64) -> Result<Entity, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    Ok(entity)
}

#[inline]
pub(super) fn validate_if_some<T: PartialEq>(
    previous: Option<&T>,
    next: Option<&T>,
    valid: impl FnOnce(&T) -> bool,
    err: TxError,
) -> Result<bool, TxError> {
    if next.is_some_and(|v| !valid(v)) {
        return Err(err);
    }
    Ok(previous != next)
}

#[inline]
pub(super) fn validate_if_changed<T: PartialEq>(
    previous: Option<&T>,
    next: Option<&T>,
    valid: impl FnOnce(&T) -> bool,
    err: TxError,
) -> Result<bool, TxError> {
    if previous == next {
        return Ok(false);
    }
    if next.is_some_and(|v| !valid(v)) {
        return Err(err);
    }
    Ok(true)
}

pub(super) fn dry_component<T: Component + Clone>(
    world: &World,
    despawned: &HashSet<Entity>,
    staged: &mut HashMap<Entity, Option<T>>,
    bits: u64,
    next: Option<&T>,
    changed: impl FnOnce(Option<&T>, Option<&T>) -> Result<bool, TxError>,
) -> Result<bool, TxError> {
    let entity = check_authored(world, bits)?;
    if despawned.contains(&entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let prev = staged
        .entry(entity)
        .or_insert_with(|| world.get::<T>(entity).cloned());
    let is_changed = changed(prev.as_ref(), next)?;
    *prev = next.cloned();
    Ok(is_changed)
}

pub(super) fn apply_component<T: Component + Clone>(
    world: &mut World,
    bits: u64,
    next: Option<&T>,
    changed: impl FnOnce(Option<&T>, Option<&T>) -> Result<bool, TxError>,
    restore: impl FnOnce(&mut World, Entity, Option<T>),
    wrap: impl FnOnce(Entity, Option<T>) -> InverseOp,
) -> Result<InverseOp, TxError> {
    let entity = check_authored(world, bits)?;
    let prev = world.get::<T>(entity).cloned();
    if !changed(prev.as_ref(), next)? {
        return Ok(InverseOp::Noop);
    }
    restore(world, entity, next.cloned());
    Ok(wrap(entity, prev))
}

pub(super) fn restore_component<T: Component>(world: &mut World, entity: Entity, value: Option<T>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(value) = value {
            owner.insert(value);
        } else {
            owner.remove::<T>();
        }
    }
}

pub(super) fn restore_component_and<T: Component, R: Bundle>(
    world: &mut World,
    entity: Entity,
    value: Option<T>,
) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        owner.remove::<R>();
        if let Some(value) = value {
            owner.insert(value);
        } else {
            owner.remove::<T>();
        }
    }
}

#[derive(Default)]
pub(super) struct StagedComponents {
    pub(super) trails: HashMap<Entity, Option<me_render::TrailRenderer2D>>,
    pub(super) obstacles: HashMap<Entity, Option<crate::NavMeshObstacle3D>>,
    pub(super) agents: HashMap<Entity, Option<crate::NavAgent3D>>,
    pub(super) ragdolls: HashMap<Entity, Option<crate::Ragdoll3D>>,
    pub(super) decals: HashMap<Entity, Option<me_render::DecalProjector>>,
    pub(super) probes: HashMap<Entity, Option<me_render::ReflectionProbe3D>>,
    pub(super) water: HashMap<Entity, Option<me_render::WaterSurface3D>>,
    pub(super) foliage_sway: HashMap<Entity, Option<me_render::FoliageSway3D>>,
    pub(super) instanced_foliage: HashMap<Entity, Option<me_render::InstancedFoliage3D>>,
    pub(super) advanced_pbr: HashMap<Entity, Option<me_render::AdvancedPbr3D>>,
    pub(super) morph_targets: HashMap<Entity, Option<me_anim::MorphTargets3D>>,
    pub(super) humanoid_avatars: HashMap<Entity, Option<crate::HumanoidAvatar3D>>,
    pub(super) directors: HashMap<Entity, Option<crate::SerializedTimelineDirector>>,
    pub(super) terrains: HashMap<Entity, Option<me_render::Terrain3D>>,
    pub(super) lightmaps: HashMap<Entity, Option<me_render::BakedLightmap3D>>,
    pub(super) bt: HashMap<Entity, Option<crate::BehaviorTreeAgent3D>>,
    pub(super) perception: HashMap<Entity, Option<crate::AiPerception3D>>,
    pub(super) stimulus: HashMap<Entity, Option<crate::AiStimulusSource3D>>,
    pub(super) vehicles: HashMap<Entity, Option<me_physics::Vehicle3D>>,
    pub(super) clothes: HashMap<Entity, Option<me_physics::Cloth3D>>,
    pub(super) soft_bodies: HashMap<Entity, Option<me_physics::SoftBody3D>>,
    pub(super) net_objects: HashMap<Entity, Option<crate::NetworkObject3D>>,
    pub(super) net_transforms: HashMap<Entity, Option<crate::NetworkTransform3D>>,
    pub(super) post_volumes: HashMap<Entity, Option<me_render::PostProcessVolume3D>>,
    pub(super) ik: HashMap<Entity, Option<crate::SerializedSpriteIk2D>>,
    pub(super) skin_bindings: HashMap<Entity, me_render::SkinnedMesh3D>,
    pub(super) skins: HashMap<Entity, Option<crate::SerializedSpriteSkin2D>>,
    pub(super) libraries: HashMap<Entity, Option<me_render::SharedSpriteSkeleton2D>>,
    pub(super) platforms: HashMap<Entity, Option<me_physics::OneWayPlatform2D>>,
    pub(super) particles: HashMap<Entity, Option<me_vfx::ParticleSystem2D>>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dry_anim_prefab<'a>(
    world: &World,
    despawned: &HashSet<Entity>,
    staged: &StagedComponents,
    staged_rigs: &mut HashMap<Entity, Option<std::borrow::Cow<'a, crate::SerializedRig3D>>>,
    staged_animators: &mut HashMap<Entity, Option<std::borrow::Cow<'a, crate::format::SerializedAnimatorController>>>,
    staged_timelines: &mut HashMap<Entity, Option<std::borrow::Cow<'a, crate::format::SerializedTimelinePlayer>>>,
    op: &super::SceneOp,
    entity_bits: u64,
    field_key: &str,
) -> Result<bool, TxError> {
    use std::borrow::Cow;
    super::prefab_transaction::validate_command(world, op)?;
    let entity = entity_from_bits(entity_bits)?;
    if despawned.contains(&entity) { return Err(TxError::UnknownEntity(entity_bits)); }
    let mut before = crate::format::capture_document_record(world, entity).ok_or(TxError::UnknownEntity(entity_bits))?;
    if let Some(rig) = staged_rigs.get(&entity) { before.rig_3d = rig.as_deref().cloned(); }
    if let Some(graph) = staged_animators.get(&entity) { before.animator_controller = graph.as_deref().cloned(); }
    if let Some(timeline) = staged_timelines.get(&entity) { before.timeline_player = timeline.as_deref().cloned(); }
    let skin = staged.skin_bindings.get(&entity).or_else(|| world.get::<me_render::SkinnedMesh3D>(entity));
    let key = field_key.parse::<crate::prefab_diff::PrefabFieldId>()?;
    let after = if let super::SceneOp::SetPrefabField { value, .. } = op {
        let after = crate::prefab_diff::staged_field(&before, &key, value.as_ref(), true)?;
        crate::rig_3d::validate_rig_changes(world, entity, before.rig_3d.as_ref(), after.rig_3d.as_ref(), skin)?;
        after
    } else {
        super::prefab_transaction::staged_revert_node(world, entity_bits, &key, matches!(op, super::SceneOp::RevertPrefabComponent { .. }), &before)?
    };
    let changed = before.rig_3d != after.rig_3d || before.animator_controller != after.animator_controller || before.timeline_player != after.timeline_player || before.prefab_link != after.prefab_link;
    match key.component_key() {
        Some("animator_controller") => { staged_animators.insert(entity, after.animator_controller.map(Cow::Owned)); }
        Some("timeline_player") => { staged_timelines.insert(entity, after.timeline_player.map(Cow::Owned)); }
        _ => { staged_rigs.insert(entity, after.rig_3d.map(Cow::Owned)); }
    }
    Ok(changed)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dry_2d_prefab<'a>(
    world: &World,
    despawned: &HashSet<Entity>,
    staged: &mut StagedComponents,
    lighting: &mut super::lighting_transaction::LightingDryRun,
    staged_lines: &mut HashMap<Entity, Option<std::borrow::Cow<'a, me_render::LineRenderer2D>>>,
    op: &super::SceneOp,
    entity_bits: u64,
    field_key: &str,
    value: Option<&crate::prefab_diff::PrefabFieldValue>,
) -> Result<bool, TxError> {
    super::prefab_transaction::validate_command(world, op)?;
    let entity = entity_from_bits(entity_bits)?;
    if despawned.contains(&entity) { return Err(TxError::UnknownEntity(entity_bits)); }
    let mut before = crate::format::capture_document_record(world, entity).ok_or(TxError::UnknownEntity(entity_bits))?;
    if let Some(platform) = staged.platforms.get(&entity) {
        before.one_way_platform_2d = *platform;
        before.one_way_platform_2d_source = None;
    }
    if let Some(ik) = staged.ik.get(&entity) { before.sprite_ik_2d.clone_from(ik); }
    if let Some(skin) = staged.skins.get(&entity) { before.sprite_skin_2d.clone_from(skin); }
    if let Some(library) = staged.libraries.get(&entity) { before.shared_sprite_skeleton_2d.clone_from(library); }
    before.light_2d = lighting.light(world, entity).cloned();
    if let Some(line) = staged_lines.get(&entity) { before.line_renderer_2d = line.as_deref().cloned(); }
    if let Some(particle) = staged.particles.get(&entity) { before.particle_system_2d.clone_from(particle); }
    let key = field_key.parse::<crate::prefab_diff::PrefabFieldId>()?;
    let after = crate::prefab_diff::staged_field(&before, &key, value, true)?;
    let changed = crate::prefab_diff::track_prefab_edits(&before, &after, None, &HashMap::new())?.has_effective_change || crate::prefab_diff::asset_paths_changed(&before, &after);
    match key.component_key() {
        Some("sprite_ik_2d") => { staged.ik.insert(entity, after.sprite_ik_2d); }
        Some("sprite_skin_2d") => { staged.skins.insert(entity, after.sprite_skin_2d); }
        Some("shared_sprite_skeleton_2d") => { staged.libraries.insert(entity, after.shared_sprite_skeleton_2d); }
        Some("one_way_platform_2d") => { staged.platforms.insert(entity, crate::format::one_way::authoring_value(&after)); }
        Some("light_2d") => lighting.set_light(entity, after.light_2d),
        Some("line_renderer_2d") => { staged_lines.insert(entity, after.line_renderer_2d.map(std::borrow::Cow::Owned)); }
        Some("particle_system_2d") => {
            if let Some(next) = &after.particle_system_2d {
                next.validate().map_err(|source| TxError::InvalidParticleSettings { entity: entity_bits, source })?;
                crate::particle_references::validate_edit(world, entity, before.particle_system_2d.as_ref(), next,
                    |target| staged.particles.get(&target).map_or_else(|| world.get::<me_vfx::ParticleSystem2D>(target), Option::as_ref))?;
            }
            staged.particles.insert(entity, after.particle_system_2d);
        }
        _ => {}
    }
    Ok(changed)
}
