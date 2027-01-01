//! Validate scene operations against the current state without editing the scene.

use super::*;
use super::camera_follow_transaction::CameraFollowDryRun;
use super::canvas_transaction::validate_physics_settings_2d;
use super::sorting_group_transaction::SortingGroupDryRun;
use super::lighting_transaction::LightingDryRun;
use super::physics_3d_transaction::Physics3DDryRun;
use super::sprite_shape_transaction::{Edit as SpriteShapeEdit, Preview as SpriteShapePreview};
use crate::prefab_diff::{self, authoring_2d};
use crate::format::{SerializedAnimatorController, SerializedTimelinePlayer};
use me_physics::OneWayPlatform2D;
use std::borrow::Cow;

fn is_tile_patch(op: &SceneOp) -> bool { matches!(op, SceneOp::PatchTileCells { .. }) }

pub(super) fn preflight_mixed_patches(world: &World, ops: &[SceneOp], replay: bool) -> Result<(), TxError> {
    if ops.len() > 1 && ops.iter().any(is_tile_patch) {
        let mut preview = PatchPreview::forward(world, ops, replay);
        for op in ops { preview.step(op)?; }
    }
    Ok(())
}

impl TransactionLog {
    pub fn dry_run(&self, world: &World, batch: &TransactionBatch) -> DryRunReport {
        let mut errors = Vec::new();
        let mut spawns = 0;
        let mut spawn_ancestors = HashMap::<usize, Option<u64>>::new();
        let mut mutations = 0;
        let mut despawns = 0;
        let mut staged_trails = HashMap::<Entity, Option<me_render::TrailRenderer2D>>::new();
        let mut staged_shapes = SpriteShapePreview::default();
        let mut staged_images = HashMap::<Entity, Option<&crate::UiImage>>::new();
        let mut staged_text = HashMap::<Entity, Option<&crate::UiText>>::new();
        let mut staged_lines = HashMap::<Entity, Option<std::borrow::Cow<'_, me_render::LineRenderer2D>>>::new();
        let mut staged_obstacles = HashMap::<Entity, Option<crate::NavMeshObstacle3D>>::new();
        let mut staged_agents = HashMap::<Entity, Option<crate::NavAgent3D>>::new();
        let mut staged_ragdolls = HashMap::<Entity, Option<crate::Ragdoll3D>>::new();
        let mut staged_decals = HashMap::<Entity, Option<me_render::DecalProjector>>::new();
        let mut staged_probes = HashMap::<Entity, Option<me_render::ReflectionProbe3D>>::new();
        let mut staged_water = HashMap::<Entity, Option<me_render::WaterSurface3D>>::new();
        let mut staged_foliage_sway = HashMap::<Entity, Option<me_render::FoliageSway3D>>::new();
        let mut staged_instanced_foliage = HashMap::<Entity, Option<me_render::InstancedFoliage3D>>::new();
        let mut staged_advanced_pbr = HashMap::<Entity, Option<me_render::AdvancedPbr3D>>::new();
        let mut staged_morph_targets = HashMap::<Entity, Option<me_anim::MorphTargets3D>>::new();
        let mut staged_humanoid_avatars = HashMap::<Entity, Option<crate::HumanoidAvatar3D>>::new();
        let mut staged_directors = HashMap::<Entity, Option<crate::SerializedTimelineDirector>>::new();
        let mut staged_terrains = HashMap::<Entity, Option<me_render::Terrain3D>>::new();
        let mut staged_lightmaps = HashMap::<Entity, Option<me_render::BakedLightmap3D>>::new();
        let mut staged_bt = HashMap::<Entity, Option<crate::BehaviorTreeAgent3D>>::new();
        let mut staged_perception = HashMap::<Entity, Option<crate::AiPerception3D>>::new();
        let mut staged_stimulus = HashMap::<Entity, Option<crate::AiStimulusSource3D>>::new();
        let mut staged_vehicles = HashMap::<Entity, Option<me_physics::Vehicle3D>>::new();
        let mut staged_clothes = HashMap::<Entity, Option<me_physics::Cloth3D>>::new();
        let mut staged_soft_bodies = HashMap::<Entity, Option<me_physics::SoftBody3D>>::new();
        let mut staged_net_objects = HashMap::<Entity, Option<crate::NetworkObject3D>>::new();
        let mut staged_net_transforms = HashMap::<Entity, Option<crate::NetworkTransform3D>>::new();
        let mut staged_post_volumes = HashMap::<Entity, Option<me_render::PostProcessVolume3D>>::new();
        let mut staged_ik = HashMap::<Entity, Option<crate::SerializedSpriteIk2D>>::new();
        let mut staged_rigs = HashMap::<Entity, Option<std::borrow::Cow<'_, crate::SerializedRig3D>>>::new();
        let mut staged_animators = HashMap::<Entity, Option<Cow<'_, SerializedAnimatorController>>>::new();
        let mut staged_timelines = HashMap::<Entity, Option<Cow<'_, SerializedTimelinePlayer>>>::new();
        let mut staged_skin_bindings = HashMap::<Entity, me_render::SkinnedMesh3D>::new();
        let mut staged_skins = HashMap::<Entity, Option<crate::SerializedSpriteSkin2D>>::new();
        let mut staged_libraries = HashMap::<Entity, Option<me_render::SharedSpriteSkeleton2D>>::new();
        let mut staged_platforms = HashMap::<Entity, Option<OneWayPlatform2D>>::new();
        let mut staged_particle_modules_3d = HashMap::<Entity, Option<&me_vfx::SerializedParticleModules3D>>::new();
        let mut staged_particles_3d = HashMap::<Entity, Option<&me_vfx::ParticleSystem3D>>::new();
        let mut staged_particles = HashMap::<Entity, Option<me_vfx::ParticleSystem2D>>::new();
        let mut preview = batch.ops.iter().any(|op| is_tile_patch(op) || matches!(op, SceneOp::SpawnTilemap { .. } | SceneOp::SetGridCellSize { .. } | SceneOp::SetGridLayout { .. }))
            .then(|| PatchPreview::forward(world, &batch.ops, false));
        let mut sorting = SortingGroupDryRun::default();
        let mut lighting = LightingDryRun::default();
        let mut physics_3d = Physics3DDryRun::default();
        let mut composite_groups = HashMap::new();
        let mut materials = HashMap::new();
        let mut despawned = std::collections::HashSet::new();
        let mut camera_follow = batch.ops.iter().any(camera_follow_transaction::is_camera_op).then(CameraFollowDryRun::default);
        let mut camera_stack = batch.ops.iter().any(|op| matches!(op, SceneOp::SetCameraStack2D { .. }))
            .then(camera_stack_transaction::CameraStackDryRun::default);
        let mut unpacked = std::collections::HashSet::new();
        for (index, op) in batch.ops.iter().enumerate() {
            if let Err(error) = transient::validate(world, op) {
                errors.push(error.to_string());
                continue;
            }
            if let Some(camera_follow) = &mut camera_follow && let Err(err) = camera_follow.step(world, op) { errors.push(err.to_string()); }
            if let Some(camera_stack) = &mut camera_stack {
                match camera_stack.step(world, op) {
                    Ok(changed) => mutations += usize::from(changed),
                    Err(error) => errors.push(error.to_string()),
                }
            }
            if let Err(error) = prefab_transaction::validate_topology(world, op, &unpacked) { errors.push(error.to_string()); }
            if let Some(preview) = &mut preview {
                match preview.step(op) {
                    Ok(changed) => mutations += usize::from(changed),
                    Err(err) => errors.push(err.to_string()),
                }
            }
            match op {
                SceneOp::PatchTileCells { .. } | SceneOp::SetGridCellSize { .. } | SceneOp::SetGridLayout { .. } => {}
                SceneOp::SetCameraStack2D { .. } => {}
                SceneOp::SetLight3D { entity_bits, value } => {
                    let result = entity_from_bits(*entity_bits)
                        .and_then(|entity| if despawned.contains(&entity) { Err(TxError::UnknownEntity(*entity_bits)) } else { value.validate(world, entity) });
                    match result {
                        Ok(before) => mutations += usize::from(before != *value),
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::SetSpotLight { entity_bits, light } => match Entity::try_from_bits(*entity_bits).filter(|entity| !despawned.contains(entity)).and_then(|entity| world.get::<me_render::SpotLight>(entity)) {
                    Some(current) => mutations += usize::from(*current != light.normalized()),
                    None => errors.push(TxError::MissingLightingComponent { entity_bits: *entity_bits, component: "SpotLight" }.to_string()),
                },
                SceneOp::SetCameraActive { entity_bits, active } => match Entity::try_from_bits(*entity_bits).filter(|entity| !despawned.contains(entity)).and_then(|entity| world.get::<Camera3D>(entity)) {
                    Some(camera) => mutations += usize::from(camera.active != *active),
                    None => errors.push(TxError::CameraFollowRequiresCamera(*entity_bits).to_string()),
                },
                SceneOp::SetVirtualCamera2D { entity_bits, camera, rig } => match crate::virtual_camera_2d::validate_author(world, *entity_bits, *camera, *rig) {
                    Ok((entity, before)) if !despawned.contains(&entity) => mutations += usize::from(before != (*camera, *rig)),
                    Ok(_) => errors.push(TxError::UnknownEntity(*entity_bits).to_string()),
                    Err(error) => errors.push(error.to_string()),
                },
                SceneOp::SetLodGroup { entity_bits, group } => match lod_group_transaction::validate(world, *entity_bits, group) {
                    Ok((owner, before)) if !despawned.contains(&owner) => mutations += usize::from(before != Some(group)),
                    Ok(_) => errors.push(TxError::UnknownEntity(*entity_bits).to_string()),
                    Err(error) => errors.push(error.to_string()),
                },
                SceneOp::RemoveLodGroup { entity_bits } => match lod_group_transaction::removal_target(world, *entity_bits) {
                    Ok((owner, before)) if !despawned.contains(&owner) => mutations += usize::from(before.is_some()),
                    Ok(_) => errors.push(TxError::UnknownEntity(*entity_bits).to_string()),
                    Err(error) => errors.push(error.to_string()),
                },
                SceneOp::SpawnTilemap { grid, .. } => {
                    spawns += if grid.is_some() { 1 } else { 2 };
                }
                SceneOp::SetTilemapStyle { entity_bits, style } => {
                    mutations += 1;
                    let validate = entity_from_bits(*entity_bits).and_then(|entity| {
                        get_tilemap(world, entity)?;
                        tilemap_transaction::validate_style(entity, style)
                    });
                    if let Err(err) = validate { errors.push(err.to_string()); }
                }
                SceneOp::SetCompositeCollider2D { entity_bits, value } => {
                    match composite_2d_transaction::validate_group(world, *entity_bits, *value) {
                        Ok(entity) if !despawned.contains(&entity) => {
                            let before = composite_groups.insert(entity, *value).unwrap_or_else(|| world.get::<CompositeCollider2D>(entity).copied());
                            mutations += usize::from(before != *value);
                        }
                        Ok(_) => errors.push(TxError::UnknownEntity(*entity_bits).to_string()),
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::SetPhysicsMaterial2D { entity_bits, tilemap, material, path } => {
                    use physics_material_2d::{Binding, missing_collider, read, validate_path};
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || world.get_entity(entity).is_err() {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = materials.entry((entity, *tilemap)).or_insert_with(|| read(world, entity, *tilemap));
                        let before = previous.ok_or_else(|| missing_collider(entity, *tilemap))?;
                        validate_path(path)?;
                        let next = Binding { material: me_base::normalize_material_guid(*material), path };
                        *previous = Some(next);
                        Ok(before != next)
                    });
                    match result {
                        Ok(changed) => mutations += usize::from(changed),
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::SetCompositeMembers2D { group_bits, members } => {
                    let is_group = |entity| composite_groups.get(&entity).map_or_else(|| world.get::<CompositeCollider2D>(entity).is_some(), Option::is_some);
                    match composite_2d_transaction::validate_members(world, *group_bits, members, is_group) {
                        Ok((group, owners)) => {
                            if let Some(entity) = group.into_iter().chain(owners.iter().copied()).find(|entity| despawned.contains(entity)) {
                                errors.push(TxError::UnknownEntity(entity.to_bits()).to_string());
                            } else {
                                mutations += owners.len();
                            }
                        }
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::EditJoint3D { entity_bits, edit } => {
                    mutations += 1;
                    if let Err(err) = edit.validate(world, Entity::from_bits(*entity_bits)) { errors.push(err.to_string()); }
                }
                SceneOp::SpawnPhysics3D { preset: super::Physics3DPreset::HingePendulum, .. } => spawns += 2,
                SceneOp::Spawn { .. } | SceneOp::SpawnSpotLight { .. } | SceneOp::SpawnParticle2D { .. } | SceneOp::SpawnCameraFollow2D { .. } | SceneOp::SpawnPhysics3D { .. }
                | SceneOp::SpawnSpriteShape2D { .. } => spawns += 1,
                SceneOp::CreateSpriteIkTarget2D { host_bits, solver_id, local, .. } => match sprite_ik_transaction::preview_target(world, &batch.ops[..index], &despawned, &staged_ik, *host_bits, *solver_id, *local) {
                    Ok(()) => { spawns += 1; mutations += 1; }
                    Err(err) => errors.push(err.to_string()),
                },
                SceneOp::AddCameraFollow2D { .. } | SceneOp::UpdateCameraFollow2D { .. } | SceneOp::RemoveCameraFollow2D { .. }
                | SceneOp::SwitchCameraFollow2DToOrthographic { .. } | SceneOp::RemoveCamera3D { .. } => mutations += 1,
                SceneOp::SpawnGltfModel { parent, .. } | SceneOp::SpawnStaticGltfModel { parent, .. } | SceneOp::SpawnTimelineDirector { parent, .. } => {
                    spawns += 1;
                    if let Some(parent) = parent && world.get_entity(*parent).is_err() {
                        errors.push(TxError::UnknownEntity(parent.to_bits()).to_string());
                    }
                }
                SceneOp::SetSkinnedMesh3D { entity_bits, binding } => {
                    mutations += 1;
                    match entity_from_bits(*entity_bits) {
                        Ok(entity) if despawned.contains(&entity) => errors.push(TxError::UnknownEntity(*entity_bits).to_string()),
                        Ok(entity) if world.get::<me_render::SkinnedMesh3D>(entity).is_some() => {
                            staged_skin_bindings.insert(entity, me_render::SkinnedMesh3D::from(binding.as_ref()));
                        }
                        Ok(_) => errors.push(TxError::MissingSkinnedMesh3D(*entity_bits).to_string()),
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::SetRig3D { entity_bits, value } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let before = staged_rigs.get(&entity).map_or_else(|| world.get::<crate::SerializedRig3D>(entity), Option::as_deref);
                        let skin = staged_skin_bindings.get(&entity).or_else(|| world.get::<me_render::SkinnedMesh3D>(entity));
                        let next = value.as_deref();
                        crate::rig_3d::validate_rig_changes(world, entity, before, next, skin)?;
                        mutations += usize::from(before != next);
                        staged_rigs.insert(entity, next.map(std::borrow::Cow::Borrowed));
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetTimelinePlayer { entity_bits, player } => {
                    match Entity::try_from_bits(*entity_bits).filter(|entity| !despawned.contains(entity) && world.get_entity(*entity).is_ok()) {
                        Some(entity) => {
                            let previous = staged_timelines.entry(entity).or_insert_with(|| world.get::<me_anim::TimelinePlayer>(entity).map(|timeline| Cow::Owned(timeline.into())));
                            if previous.as_deref() == player.as_deref() { continue; }
                            if let Some(player) = player && let Err(reason) = player.validate_key_curves() {
                                errors.push(TxError::InvalidTimelineCurves(*entity_bits, reason).to_string());
                            } else {
                                *previous = player.as_deref().map(Cow::Borrowed);
                                mutations += 1;
                            }
                        }
                        None => errors.push(TxError::UnknownEntity(*entity_bits).to_string()),
                    }
                }
                SceneOp::SetAnimatorController { entity_bits, controller } => {
                    match Entity::try_from_bits(*entity_bits).filter(|entity| !despawned.contains(entity) && world.get_entity(*entity).is_ok()) {
                        Some(entity) => {
                            let previous = staged_animators.entry(entity).or_insert_with(|| world.get::<me_anim::AnimatorController>(entity).map(|graph| Cow::Owned(graph.into())));
                            if previous.as_deref() == controller.as_deref() { continue; }
                            if let Some(controller) = controller && let Err(reason) = controller.validate_motion_3d() {
                                errors.push(TxError::InvalidAnimatorMotion(*entity_bits, reason).to_string());
                            } else {
                                *previous = controller.as_deref().map(Cow::Borrowed);
                                mutations += 1;
                            }
                        }
                        None => errors.push(TxError::UnknownEntity(*entity_bits).to_string()),
                    }
                }
                SceneOp::SetAnimatorMotion3D { entity_bits, state, motion } => {
                    let validation = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let controller = staged_animators.entry(entity).or_insert_with(|| world.get::<me_anim::AnimatorController>(entity).map(|graph| Cow::Owned(graph.into())));
                        let node = controller.as_mut().and_then(|graph| graph.to_mut().states.iter_mut().find(|node| node.name == *state))
                            .ok_or_else(|| TxError::MissingAnimatorState(*entity_bits, state.clone()))?;
                        node.motion.clone_from(motion);
                        mutations += 1;
                        Ok(())
                    });
                    if let Err(error) = validation { errors.push(error.to_string()); }
                }
                SceneOp::EditTrail2D { entity_bits, edit } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let authored = trail_2d_transaction::current(world, entity)?;
                        let previous = staged_trails.get(&entity).map_or(authored, Option::as_ref);
                        let next = edit.next(entity, previous.is_some())?;
                        mutations += usize::from(previous != next.as_ref());
                        staged_trails.insert(entity, next);
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::AddSpriteShape2D { entity_bits } | SceneOp::UpdateSpriteShape2D { entity_bits, .. } | SceneOp::RemoveSpriteShape2D { entity_bits } => {
                    let edit = match op {
                        SceneOp::AddSpriteShape2D { .. } => SpriteShapeEdit::Add,
                        SceneOp::UpdateSpriteShape2D { shape, .. } => SpriteShapeEdit::Update(shape),
                        _ => SpriteShapeEdit::Remove,
                    };
                    match staged_shapes.edit(world, &despawned, *entity_bits, edit) {
                        Ok(changed) => mutations += usize::from(changed),
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::SetLineRenderer2D { entity_bits, value } => {
                    let result = validate_line_renderer_2d(world, *entity_bits, value.as_deref()).and_then(|entity| {
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let next = value.as_deref();
                        let previous = staged_lines.get(&entity).map_or_else(|| world.get::<me_render::LineRenderer2D>(entity), Option::as_deref);
                        mutations += usize::from(previous != next);
                        staged_lines.insert(entity, next.map(std::borrow::Cow::Borrowed));
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetParticle3D { entity_bits, settings } => {
                    let result = super::particle_3d::validate(world, *entity_bits, settings.as_deref()).and_then(|entity| {
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let next = settings.as_deref();
                        let previous = staged_particles_3d.insert(entity, next).unwrap_or_else(|| world.get::<me_vfx::ParticleSystem3D>(entity));
                        let removed_modules = next.is_none() && staged_particle_modules_3d.insert(entity, None)
                            .unwrap_or_else(|| world.get::<me_vfx::SerializedParticleModules3D>(entity)).is_some();
                        mutations += usize::from(previous != next || removed_modules);
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetParticleModules3D { entity_bits, settings } => {
                    let result = super::particle_3d::validate(world, *entity_bits, None).and_then(|entity| {
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let emitter = staged_particles_3d.get(&entity).copied().unwrap_or_else(|| world.get::<me_vfx::ParticleSystem3D>(entity));
                        let next = settings.as_deref();
                        super::particle_3d::validate_modules(*entity_bits, next, emitter.is_some())?;
                        let previous = staged_particle_modules_3d.insert(entity, next).unwrap_or_else(|| world.get::<me_vfx::SerializedParticleModules3D>(entity));
                        mutations += usize::from(previous != next);
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetNavAgent3D { entity_bits, agent } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let previous = staged_agents.entry(entity).or_insert_with(|| world.get::<crate::NavAgent3D>(entity).copied());
                        mutations += usize::from(nav_3d::agent_changed(*previous, *agent)?);
                        *previous = *agent;
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetRagdoll3D { entity_bits, ragdoll } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let previous = staged_ragdolls.entry(entity).or_insert_with(|| world.get::<crate::Ragdoll3D>(entity).cloned());
                        mutations += usize::from(ragdoll_3d::changed(previous.as_ref(), ragdoll.as_deref())?);
                        *previous = ragdoll.as_deref().cloned();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetDecalProjector { entity_bits, decal } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_decals.entry(entity).or_insert_with(|| world.get::<me_render::DecalProjector>(entity).cloned());
                        mutations += usize::from(decals::changed(previous.as_ref(), decal.as_deref())?);
                        *previous = decal.as_deref().cloned();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetReflectionProbe { entity_bits, probe } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_probes.entry(entity).or_insert_with(|| world.get::<me_render::ReflectionProbe3D>(entity).copied());
                        mutations += usize::from(reflection_probes::changed(previous.as_ref(), probe.as_deref())?);
                        *previous = probe.as_deref().copied();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetWaterSurface3D { entity_bits, water } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_water.entry(entity).or_insert_with(|| world.get::<me_render::WaterSurface3D>(entity).copied());
                        mutations += usize::from(wave8_transaction::changed_water(previous.as_ref(), water.as_deref()));
                        *previous = water.as_deref().copied();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetFoliageSway3D { entity_bits, sway } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_foliage_sway.entry(entity).or_insert_with(|| world.get::<me_render::FoliageSway3D>(entity).copied());
                        mutations += usize::from(wave8_transaction::changed_foliage_sway(previous.as_ref(), sway.as_deref()));
                        *previous = sway.as_deref().copied();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetInstancedFoliage3D { entity_bits, foliage } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_instanced_foliage.entry(entity).or_insert_with(|| world.get::<me_render::InstancedFoliage3D>(entity).cloned());
                        mutations += usize::from(wave8_transaction::changed_instanced_foliage(previous.as_ref(), foliage.as_deref()));
                        *previous = foliage.as_deref().cloned();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetAdvancedPbr3D { entity_bits, pbr } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_advanced_pbr.entry(entity).or_insert_with(|| world.get::<me_render::AdvancedPbr3D>(entity).copied());
                        mutations += usize::from(wave9_transaction::changed_advanced_pbr(previous.as_ref(), pbr.as_deref())?);
                        *previous = pbr.as_deref().copied();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetMorphTargets3D { entity_bits, morph } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_morph_targets.entry(entity).or_insert_with(|| world.get::<me_anim::MorphTargets3D>(entity).cloned());
                        mutations += usize::from(wave10_transaction::changed_morph_targets(previous.as_ref(), morph.as_deref())?);
                        *previous = morph.as_deref().cloned();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetHumanoidAvatar3D { entity_bits, avatar } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_humanoid_avatars.entry(entity).or_insert_with(|| world.get::<crate::HumanoidAvatar3D>(entity).cloned());
                        mutations += usize::from(wave10_transaction::changed_humanoid_avatar(previous.as_ref(), avatar.as_deref())?);
                        *previous = avatar.as_deref().cloned();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetTimelineDirector { entity_bits, director } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_directors.entry(entity).or_insert_with(|| wave10_transaction::capture_serialized_director(world, entity));
                        mutations += usize::from(wave10_transaction::changed_timeline_director(previous.as_ref(), director.as_deref())?);
                        *previous = director.as_deref().cloned();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetTerrain3D { entity_bits, value } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_terrains.entry(entity).or_insert_with(|| world.get::<me_render::Terrain3D>(entity).cloned());
                        mutations += usize::from(wave11_transaction::changed_terrain(previous.as_ref(), value.as_deref())?);
                        *previous = value.as_deref().cloned();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetBakedLightmap3D { entity_bits, value } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_lightmaps.entry(entity).or_insert_with(|| world.get::<me_render::BakedLightmap3D>(entity).copied());
                        mutations += usize::from(wave11_transaction::changed_baked_lightmap(previous.as_ref(), value.as_ref())?);
                        *previous = *value;
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetBehaviorTreeAgent3D { entity_bits, value } => match wave12_transaction::dry_behavior_tree(world, &despawned, &mut staged_bt, *entity_bits, value.as_deref()) {
                    Ok(changed) => mutations += usize::from(changed), Err(err) => errors.push(err.to_string()),
                },
                SceneOp::SetAiPerception3D { entity_bits, value } => match wave12_transaction::dry_ai_perception(world, &despawned, &mut staged_perception, *entity_bits, value.as_deref()) {
                    Ok(changed) => mutations += usize::from(changed), Err(err) => errors.push(err.to_string()),
                },
                SceneOp::SetAiStimulusSource3D { entity_bits, value } => match wave12_transaction::dry_ai_stimulus(world, &despawned, &mut staged_stimulus, *entity_bits, value.as_deref()) {
                    Ok(changed) => mutations += usize::from(changed), Err(err) => errors.push(err.to_string()),
                },
                SceneOp::SetVehicle3D { entity_bits, value } => match wave12_transaction::dry_vehicle(world, &despawned, &mut staged_vehicles, *entity_bits, value.as_deref()) {
                    Ok(changed) => mutations += usize::from(changed), Err(err) => errors.push(err.to_string()),
                },
                SceneOp::SetCloth3D { entity_bits, value } => match wave12_transaction::dry_cloth(world, &despawned, &mut staged_clothes, *entity_bits, value.as_deref()) {
                    Ok(changed) => mutations += usize::from(changed), Err(err) => errors.push(err.to_string()),
                },
                SceneOp::SetSoftBody3D { entity_bits, value } => match wave12_transaction::dry_soft_body(world, &despawned, &mut staged_soft_bodies, *entity_bits, value.as_deref()) {
                    Ok(changed) => mutations += usize::from(changed), Err(err) => errors.push(err.to_string()),
                },
                SceneOp::SetNetworkObject3D { entity_bits, value } => match wave13_transaction::dry_network_object(world, &despawned, &mut staged_net_objects, *entity_bits, value.as_deref()) {
                    Ok(changed) => mutations += usize::from(changed), Err(err) => errors.push(err.to_string()),
                },
                SceneOp::SetNetworkTransform3D { entity_bits, value } => match wave13_transaction::dry_network_transform(world, &despawned, &mut staged_net_transforms, *entity_bits, value.as_deref()) {
                    Ok(changed) => mutations += usize::from(changed), Err(err) => errors.push(err.to_string()),
                },
                SceneOp::SetPostProcessVolume3D { entity_bits, volume } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) {
                            return Err(TxError::UnknownEntity(*entity_bits));
                        }
                        let previous = staged_post_volumes.entry(entity).or_insert_with(|| world.get::<me_render::PostProcessVolume3D>(entity).copied());
                        mutations += usize::from(post_process_volume::changed(previous.as_ref(), volume.as_deref())?);
                        *previous = volume.as_deref().copied();
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetNavMeshObstacle3D { entity_bits, obstacle } => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || !crate::format::authored_scene_entity(world, entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let previous = staged_obstacles.entry(entity).or_insert_with(|| world.get::<crate::NavMeshObstacle3D>(entity).copied());
                        mutations += usize::from(nav_3d::obstacle_changed(*previous, *obstacle)?);
                        *previous = *obstacle;
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetNavMeshSurface3D { entity_bits, .. } | SceneOp::SetNavMeshLink3D { entity_bits, .. } => {
                    if Entity::try_from_bits(*entity_bits).is_some_and(|entity| !despawned.contains(&entity) && world.get_entity(entity).is_ok()) {
                        mutations += 1;
                    } else { errors.push(TxError::UnknownEntity(*entity_bits).to_string()); }
                }
                SceneOp::EditParticle2D { entity_bits, edit } => {
                    mutations += 1;
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let settings = |target| staged_particles.get(&target).map_or_else(|| world.get::<me_vfx::ParticleSystem2D>(target), Option::as_ref);
                        let previous = settings(entity);
                        edit.validate(*entity_bits, previous.is_some())?;
                        let next = match edit {
                            ParticleEdit::Replace(next) => {
                                crate::particle_references::validate_edit(world, entity, previous, next, settings)?;
                                Some(next.as_ref().clone())
                            }
                            ParticleEdit::Attach => Some(me_vfx::ParticleSystem2D::default()),
                            ParticleEdit::Remove => None,
                        };
                        staged_particles.insert(entity, next);
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SpawnCanvas(records) => {
                    if let Err(err) = validate_canvas_spawn(world, records) {
                        errors.push(err.to_string());
                    } else {
                        for (i, record) in records.iter().enumerate() {
                            let ancestor = match record.parent {
                                Some(CanvasSpawnParent::Existing(e)) => Some(e.to_bits()),
                                Some(CanvasSpawnParent::Earlier(j)) => spawn_ancestors[&(spawns + j)],
                                None => None,
                            };
                            spawn_ancestors.insert(spawns + i, ancestor);
                        }
                    }
                    spawns += records.len();
                }
                SceneOp::PasteSubtree { subtree, parent, .. } => {
                    spawns += subtree.len();
                    if let Err(err) = subtree.validate_paste(world, *parent) { errors.push(err.to_string()); }
                }
                SceneOp::InstantiatePrefab { prefab, canvas_parent, .. } => {
                    spawns += prefab.entities.len();
                    if let Some(parent) = canvas_parent && world.get_entity(*parent).is_err() {
                        errors.push(format!("unknown parent entity {}", parent.to_bits()));
                    }
                    if let Err(err) = crate::prefab_instance::upgrade_prefab(prefab.as_ref().clone()) { errors.push(err.to_string()); }
                }
                SceneOp::SetPrefabLinks(links) => {
                    mutations += links.len();
                    if let Err(err) = crate::prefab_instance::validate_live_links(world, links) { errors.push(err.to_string()); }
                }
                SceneOp::SetPrefabField { entity_bits, field_key, .. } | SceneOp::RevertPrefabField { entity_bits, field_key }
                | SceneOp::RevertPrefabComponent { entity_bits, component_key: field_key } if matches!(field_key.split('.').next(), Some("rig_3d" | "animator_controller" | "timeline_player")) => {
                    let result = prefab_transaction::validate_command(world, op).and_then(|()| {
                        let entity = entity_from_bits(*entity_bits)?;
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let mut before = crate::format::capture_document_record(world, entity).ok_or(TxError::UnknownEntity(*entity_bits))?;
                        if let Some(rig) = staged_rigs.get(&entity) { before.rig_3d = rig.as_deref().cloned(); }
                        if let Some(graph) = staged_animators.get(&entity) { before.animator_controller = graph.as_deref().cloned(); }
                        if let Some(timeline) = staged_timelines.get(&entity) { before.timeline_player = timeline.as_deref().cloned(); }
                        let skin = staged_skin_bindings.get(&entity).or_else(|| world.get::<me_render::SkinnedMesh3D>(entity));
                        let key = field_key.parse::<prefab_diff::PrefabFieldId>()?;
                        let after = if let SceneOp::SetPrefabField { value, .. } = op {
                            let after = prefab_diff::staged_field(&before, &key, value.as_ref(), true)?;
                            crate::rig_3d::validate_rig_changes(world, entity, before.rig_3d.as_ref(), after.rig_3d.as_ref(), skin)?;
                            after
                        } else {
                            prefab_transaction::staged_revert_node(world, *entity_bits, &key, matches!(op, SceneOp::RevertPrefabComponent { .. }), &before)?
                        };
                        mutations += usize::from(before.rig_3d != after.rig_3d || before.animator_controller != after.animator_controller || before.timeline_player != after.timeline_player || before.prefab_link != after.prefab_link);
                        match key.component_key() {
                            Some("animator_controller") => { staged_animators.insert(entity, after.animator_controller.map(Cow::Owned)); }
                            Some("timeline_player") => { staged_timelines.insert(entity, after.timeline_player.map(Cow::Owned)); }
                            _ => { staged_rigs.insert(entity, after.rig_3d.map(Cow::Owned)); }
                        }
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetPrefabField { entity_bits, field_key, value } if crate::prefab_diff::in_component_scope(field_key, "nav_agent_3d") => {
                    let result = prefab_transaction::validate_command(world, op).and_then(|()| {
                        let entity = entity_from_bits(*entity_bits)?;
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let previous = staged_agents.entry(entity).or_insert_with(|| world.get::<crate::NavAgent3D>(entity).copied());
                        let mut next = *previous;
                        crate::prefab_diff::nav_agent::edit(&mut next, field_key, value.as_ref())?;
                        mutations += usize::from(nav_3d::agent_changed(*previous, next)?);
                        *previous = next;
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetPrefabField { entity_bits, field_key, .. } | SceneOp::RevertPrefabField { entity_bits, field_key }
                | SceneOp::RevertPrefabComponent { entity_bits, component_key: field_key } if matches!(field_key.split('.').next(),
                    Some("rigid_body_3d" | "collider_3d" | "collider_geometry_3d" | "character_controller_3d")) => {
                    match physics_3d.check_prefab(world, op, *entity_bits, field_key) {
                        Ok(changed) => mutations += usize::from(changed),
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::SetPrefabField { entity_bits, field_key, value } if matches!(field_key.split('.').next(),
                    Some("one_way_platform_2d" | "light_2d" | "line_renderer_2d" | "particle_system_2d" | "rigid_body_2d" | "sprite_ik_2d" | "sprite_skin_2d" | "shared_sprite_skeleton_2d")) => {
                    let result = prefab_transaction::validate_command(world, op).and_then(|()| {
                        let entity = entity_from_bits(*entity_bits)?;
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let mut before = crate::format::capture_document_record(world, entity).ok_or(TxError::UnknownEntity(*entity_bits))?;
                        if let Some(platform) = staged_platforms.get(&entity) {
                            before.one_way_platform_2d = *platform;
                            before.one_way_platform_2d_source = None;
                        }
                        if let Some(ik) = staged_ik.get(&entity) { before.sprite_ik_2d.clone_from(ik); }
                        if let Some(skin) = staged_skins.get(&entity) { before.sprite_skin_2d.clone_from(skin); }
                        if let Some(library) = staged_libraries.get(&entity) { before.shared_sprite_skeleton_2d.clone_from(library); }
                        before.light_2d = lighting.light(world, entity).cloned();
                        if let Some(line) = staged_lines.get(&entity) { before.line_renderer_2d = line.as_deref().cloned(); }
                        if let Some(particle) = staged_particles.get(&entity) { before.particle_system_2d.clone_from(particle); }
                        let key = field_key.parse::<prefab_diff::PrefabFieldId>()?;
                        let after = prefab_diff::staged_field(&before, &key, value.as_ref(), true)?;
                        let changed = prefab_diff::track_prefab_edits(&before, &after, None, &HashMap::new())?.has_effective_change || prefab_diff::asset_paths_changed(&before, &after);
                        match key.component_key() {
                            Some("sprite_ik_2d") => { staged_ik.insert(entity, after.sprite_ik_2d); }
                            Some("sprite_skin_2d") => { staged_skins.insert(entity, after.sprite_skin_2d); }
                            Some("shared_sprite_skeleton_2d") => { staged_libraries.insert(entity, after.shared_sprite_skeleton_2d); }
                            Some("one_way_platform_2d") => { staged_platforms.insert(entity, crate::format::one_way::authoring_value(&after)); }
                            Some("light_2d") => lighting.set_light(entity, after.light_2d),
                            Some("line_renderer_2d") => { staged_lines.insert(entity, after.line_renderer_2d.map(std::borrow::Cow::Owned)); }
                            Some("particle_system_2d") => {
                                if let Some(next) = &after.particle_system_2d {
                                    next.validate().map_err(|source| TxError::InvalidParticleSettings { entity: *entity_bits, source })?;
                                    crate::particle_references::validate_edit(world, entity, before.particle_system_2d.as_ref(), next,
                                        |target| staged_particles.get(&target).map_or_else(|| world.get::<me_vfx::ParticleSystem2D>(target), Option::as_ref))?;
                                }
                                staged_particles.insert(entity, after.particle_system_2d);
                            }
                            _ => {}
                        }
                        Ok(changed)
                    });
                    match result {
                        Ok(changed) => mutations += usize::from(changed),
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::SetPrefabField { .. } | SceneOp::RevertPrefabField { .. } | SceneOp::RevertPrefabComponent { .. }
                | SceneOp::RevertPrefabInstance { .. } | SceneOp::RevertPrefabInstanceWithOrigin { .. } | SceneOp::UnpackPrefabInstance { .. } => {
                    mutations += 1;
                    match prefab_transaction::validate_command(world, op) {
                        Ok(()) => if let SceneOp::UnpackPrefabInstance { instance_root_bits } = op {
                            unpacked.insert(Entity::from_bits(*instance_root_bits));
                        },
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::Despawn { entity_bits } => {
                    despawns += prefab_transaction::despawn_count(world, *entity_bits, &unpacked);
                    sorting.despawn(Entity::from_bits(*entity_bits));
                    lighting.despawn(Entity::from_bits(*entity_bits));
                    physics_3d.despawn(Entity::from_bits(*entity_bits));
                    if let Some(entity) = Entity::try_from_bits(*entity_bits) { despawned.insert(entity); }
                    if world.get_entity(Entity::from_bits(*entity_bits)).is_err() {
                        errors.push(format!("unknown entity {entity_bits}"));
                    }
                }
                SceneOp::BindCanvasControl { owner, target, .. } => {
                    mutations += 1;
                    for entity in std::iter::once(*owner).chain(*target) {
                        if let Err(err) = entity.validate(world, spawns) { errors.push(err.to_string()); }
                    }
                }
                SceneOp::AddLight2D { .. } | SceneOp::UpdateLight2D { .. } | SceneOp::RemoveLight2D { .. }
                | SceneOp::AddShadowCaster2D { .. } | SceneOp::UpdateShadowCaster2D { .. } | SceneOp::RemoveShadowCaster2D { .. }
                | SceneOp::SetSpriteLightMode { .. } => {
                    match lighting.check(world, LightingOp::from_scene_op(op)) {
                        Ok(changed) => mutations += usize::from(changed),
                        Err(err) => errors.push(err.to_string()),
                    }
                }
                SceneOp::SetAudioSource { entity_bits, .. } | SceneOp::SetAudioListener { entity_bits, .. } | SceneOp::SetAudioListenerState { entity_bits, .. } => {
                    mutations += 1;
                    if let Err(err) = audio_transaction::target(world, *entity_bits) { errors.push(err.to_string()); }
                }
                SceneOp::SetSpriteIk2D { entity_bits, value } => {
                    let result = sprite_skin_2d_transaction::target(world, *entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        let previous = staged_ik.entry(entity).or_insert_with(|| world.get::<me_render::SpriteIk2D>(entity)
                            .map(|ik| crate::SerializedSpriteIk2D::capture(ik, |target| crate::scene_record_id(world, target))));
                        if !prefab_diff::sprite_bindings::same_ik(previous.as_ref(), value.as_ref()) {
                            prefab_diff::sprite_bindings::validate_ik(previous.as_ref(), value.as_ref())?;
                            mutations += 1;
                            previous.clone_from(value);
                        }
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetSpriteSkin2D { entity_bits, .. } | SceneOp::SetSharedSpriteSkeleton2D { entity_bits, .. } => {
                    let result = sprite_skin_2d_transaction::target(world, *entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) { return Err(TxError::UnknownEntity(*entity_bits)); }
                        if let SceneOp::SetSpriteSkin2D { value, .. } = op {
                            let previous = staged_skins.entry(entity).or_insert_with(|| world.get::<me_render::SpriteSkin2D>(entity).map(crate::SerializedSpriteSkin2D::from));
                            mutations += usize::from(previous != value);
                            previous.clone_from(value);
                        } else if let SceneOp::SetSharedSpriteSkeleton2D { value, .. } = op {
                            let previous = staged_libraries.entry(entity).or_insert_with(|| world.get::<me_render::SharedSpriteSkeleton2D>(entity).cloned());
                            mutations += usize::from(previous != value);
                            previous.clone_from(value);
                        }
                        Ok(())
                    });
                    if let Err(error) = result { errors.push(error.to_string()); }
                }
                SceneOp::SetCanvasComponent { entity_bits, component } if matches!(component.as_ref(), CanvasComponentEdit::OneWayPlatform2D(_) | CanvasComponentEdit::Light2D(_)) => {
                    let result = entity_from_bits(*entity_bits).and_then(|entity| {
                        if despawned.contains(&entity) || world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(*entity_bits)); }
                        match component.as_ref() {
                            CanvasComponentEdit::OneWayPlatform2D(value) => {
                                let previous = staged_platforms.entry(entity).or_insert_with(|| world.get::<OneWayPlatform2D>(entity).copied());
                                authoring_2d::validate_platform(*previous, *value)?;
                                let changed = !authoring_2d::same_platform_value(*previous, *value);
                                *previous = *value;
                                Ok(changed)
                            }
                            CanvasComponentEdit::Light2D(value) => lighting.stage_light(world, entity, value.as_ref()),
                            _ => unreachable!(),
                        }
                    });
                    match result {
                        Ok(changed) => mutations += usize::from(changed),
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                SceneOp::SetCanvasComponent { entity_bits, component } => {
                    mutations += 1;
                    if let CanvasComponentEdit::Rect(value) = component.as_ref() { staged_shapes.set_rect(*entity_bits, value.is_some()); }
                    let entity = Entity::from_bits(*entity_bits);
                    if world.get_entity(entity).is_err() { errors.push(format!("unknown entity {entity_bits}")); }
                    if let Err(err) = component.validate_joint(world, entity) { errors.push(err.to_string()); }
                    if let Some((tilemap, material)) = physics_material_2d::canvas_material(component) {
                        use physics_material_2d::{Binding, read};
                        let previous = materials.entry((entity, tilemap)).or_insert_with(|| read(world, entity, tilemap));
                        *previous = material.map(|material| Binding {
                            material,
                            path: previous.filter(|before| before.material == material).map_or("", |before| before.path),
                        });
                    }
                    match component.as_ref() {
                        CanvasComponentEdit::Animator(value) => {
                            match component.validate_author_value(None, None) {
                                Ok(()) => { staged_animators.insert(entity, value.as_deref().map(|graph| Cow::Owned(graph.into()))); }
                                Err(err) => errors.push(err.to_string()),
                            }
                        }
                        CanvasComponentEdit::Image(value) => {
                            let before = staged_images.entry(entity).or_insert_with(|| world.get::<crate::UiImage>(entity));
                            match component.validate_author_value(*before, None) {
                                Ok(()) => *before = value.as_ref(),
                                Err(err) => errors.push(err.to_string()),
                            }
                        }
                        CanvasComponentEdit::Text(value) => {
                            let before = staged_text.entry(entity).or_insert_with(|| world.get::<crate::UiText>(entity));
                            match component.validate_author_value(None, *before) {
                                Ok(()) => *before = value.as_ref(),
                                Err(err) => errors.push(err.to_string()),
                            }
                        }
                        _ => {}
                    }
                    lighting.canvas_edit(entity, component);
                }
                SceneOp::SetMeshMaterial { entity_bits, material, .. } => {
                    mutations += 1;
                    if let Err(error) = material_target(world, *entity_bits, material) { errors.push(error.to_string()); }
                }
                SceneOp::SetName { entity_bits, .. }
                | SceneOp::SetMeshColor { entity_bits, .. } => {
                    mutations += 1;
                    if world.get_entity(Entity::from_bits(*entity_bits)).is_err() {
                        errors.push(format!("unknown entity {entity_bits}"));
                    }
                }
                SceneOp::SetTransform { entity_bits, translation, rotation, scale } => {
                    mutations += 1;
                    let validate = entity_from_bits(*entity_bits).and_then(|entity| {
                        world.get_entity(entity).map_err(|_| TxError::UnknownEntity(*entity_bits))?;
                        let local = LocalTransform { translation: *translation, rotation: *rotation, scale: *scale, ..LocalTransform::IDENTITY };
                        tilemap_transaction::validate_transform_edit(world, entity, local)?;
                        sorting.set_local(*entity_bits, local);
                        Ok(())
                    });
                    if let Err(err) = validate { errors.push(err.to_string()); }
                }
                SceneOp::SetPhysicsSettings3D(_) | SceneOp::SetRigidBody3D { .. } | SceneOp::SetCollider3D { .. } | SceneOp::SetColliderMaterial3D { .. } | SceneOp::SetPhysicsCombine3D { .. }
                | SceneOp::SetColliderGeometry3D { .. } | SceneOp::SetCharacterController3D { .. }
                | SceneOp::SetSceneLayer { .. } | SceneOp::SetCollisionMasks3D { .. } => {
                    match physics_3d.check(world, op) {
                        Ok(changed) => mutations += usize::from(changed),
                        Err(err) => errors.push(err.to_string()),
                    }
                }
                SceneOp::SetPhysicsSettings2D(settings) => {
                    mutations += 1;
                    if let Err(err) = validate_physics_settings_2d(*settings) { errors.push(err.to_string()); }
                }
                SceneOp::SetScripts { entity_bits, after, .. } => {
                    mutations += 1;
                    if let Err(err) = script_transaction::validate(world, *entity_bits, after) { errors.push(err.to_string()); }
                }
                SceneOp::SetParent { entity_bits, parent_bits } => {
                    mutations += 1;
                    if let Err(err) = sorting.parent(world, *entity_bits, *parent_bits, None) { errors.push(err.to_string()); }
                }
                SceneOp::WrapWithSpawnedParent { entity_bits, parent_index, .. } => {
                    mutations += 1;
                    if let Err(err) = CanvasEntityTarget::Spawned(*parent_index).validate(world, spawns)
                        .and_then(|()| sorting.reorder(world, *entity_bits)) {
                        errors.push(err.to_string());
                    }
                }
                SceneOp::ReparentEntity { entity_bits, new_parent_bits, new_local, .. } => {
                    mutations += 1;
                    if let Err(err) = sorting.parent(world, *entity_bits, *new_parent_bits, Some(*new_local)) { errors.push(err.to_string()); }
                }
                SceneOp::ReparentToSpawned { entity_bits, parent_index, new_local, .. } => {
                    mutations += 1;
                    let parent = spawn_ancestors.get(parent_index).copied().flatten();
                    if let Err(err) = CanvasEntityTarget::Spawned(*parent_index).validate(world, spawns)
                        .and_then(|_| sorting.parent(world, *entity_bits, parent, Some(*new_local))) { errors.push(err.to_string()); }
                }
                SceneOp::ReorderSpawned { index, .. } => {
                    mutations += 1;
                    if let Err(err) = CanvasEntityTarget::Spawned(*index).validate(world, spawns) { errors.push(err.to_string()); }
                }
                SceneOp::ReorderSibling { entity_bits, .. } => {
                    mutations += 1;
                    if let Err(err) = sorting.reorder(world, *entity_bits) { errors.push(err.to_string()); }
                }
                SceneOp::AddSortingGroup { entity_bits, group } | SceneOp::UpdateSortingGroup { entity_bits, group } => {
                    mutations += 1;
                    let adding = matches!(op, SceneOp::AddSortingGroup { .. });
                    if let Err(err) = sorting.group(world, *entity_bits, Some(group), adding) { errors.push(err.to_string()); }
                }
                SceneOp::RemoveSortingGroup { entity_bits } => {
                    mutations += 1;
                    if let Err(err) = sorting.group(world, *entity_bits, None, false) { errors.push(err.to_string()); }
                }
            }
        }
        DryRunReport {
            valid: errors.is_empty(),
            op_count: batch.ops.len(),
            spawns,
            mutations,
            despawns,
            errors,
        }
    }

}
