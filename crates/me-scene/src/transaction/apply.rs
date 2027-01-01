//! Single-op dispatch and shared mutation/validation helpers for `SceneOp`.

use super::{
    CanvasComponentEdit, CanvasEntityTarget, Grid2D, InverseOp, LightingOp, LocalTransform,
    MeshRenderer, ParentEntity, PatchEffects, PointLight, Quat, SceneName, SceneOp, SceneTag,
    Tilemap, TilemapStyle, TxError, Vec3, WorldTransform, apply_canvas_edit, apply_control_binding,
    audio_transaction, camera_follow_transaction, camera_stack_transaction, canvas_transaction,
    composite_2d_transaction, decals, reflection_probes, entity_from_bits, get_grid, get_tilemap, joint_3d_transaction,
    light3d, lighting_transaction, lod_group_transaction, mesh_textures, nav_3d,
    particle_2d_transaction, particle_3d, physics_3d_transaction, physics_material_2d,
    post_process_volume, prefab_transaction, ragdoll_3d, script_transaction, sorting_group_transaction, spot_light,
    sprite_ik_transaction, sprite_shape_transaction, sprite_skin_2d_transaction,
    tilemap_transaction, trail_2d_transaction, wave8_transaction, wave9_transaction, wave10_transaction, wave11_transaction, wave12_transaction, wave13_transaction,
};
use bevy_ecs::prelude::*;

pub fn validate_mesh_material(m: &MeshRenderer) -> Result<(), TxError> {
    if !m.base_color.iter().chain(&m.emissive).chain(&m.uv_tiling).chain(&m.uv_offset).all(|v| v.is_finite()) {
        return Err(TxError::InvalidMeshMaterial("color, emission and UV values must be finite"));
    }
    if ![m.metallic, m.roughness, m.alpha_cutoff, m.base_color[3]].into_iter().all(|v| (0.0..=1.0).contains(&v)) {
        return Err(TxError::InvalidMeshMaterial("metallic, roughness, alpha and cutoff must be in 0..=1"));
    }
    if !m.normal_scale.is_finite() || m.normal_scale < 0.0 || !me_asset::ShadingModel::is_valid_id(m.shading_model) {
        return Err(TxError::InvalidMeshMaterial("invalid normal scale or shading model"));
    }
    Ok(())
}

pub(super) fn material_target(world: &World, bits: u64, material: &MeshRenderer) -> Result<(Entity, MeshRenderer), TxError> {
    validate_mesh_material(material)?;
    let entity = entity_from_bits(bits)?;
    let previous = world.get::<MeshRenderer>(entity).copied().ok_or(TxError::MissingMeshRenderer(bits))?;
    Ok((entity, previous))
}

pub(super) enum RigWrite {
    Authoring,
    History,
}

pub(super) fn set_rig_3d(world: &mut World, bits: u64, next: Option<&crate::SerializedRig3D>, write: RigWrite) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    let owner = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(bits))?;
    let before = owner.get::<crate::SerializedRig3D>();
    let skin = owner.get::<me_render::SkinnedMesh3D>();
    match write {
        RigWrite::Authoring => crate::rig_3d::validate_rig_changes(world, entity, before, next, skin)?,
        // A model reimport may invalidate saved references. Assembly reports them after replay.
        RigWrite::History => crate::rig_3d::validate_rig_value(before, next, skin.is_some())?,
    }
    if before == next { return Ok(InverseOp::Noop); }
    let before = before.cloned().map(Box::new);
    restore_legacy_component(world, entity, next.cloned());
    Ok(InverseOp::RestoreRig3D(entity, before))
}

pub(super) fn apply_single_op(
    world: &mut World,
    op: &SceneOp,
    spawned: &mut Vec<Entity>,
    effects: &mut PatchEffects,
) -> Result<InverseOp, TxError> {
    match op {
        SceneOp::PatchTileCells { entity_bits, edits } => effects.apply(world, entity_from_bits(*entity_bits)?, edits),
        SceneOp::SpawnTilemap { grid, layout } => {
            let created = tilemap_transaction::spawn(world, *grid, *layout)?;
            spawned.extend(&created);
            Ok(InverseOp::DespawnCanvas(created))
        }
        SceneOp::SetGridCellSize { entity_bits, .. } | SceneOp::SetGridLayout { entity_bits, .. } => {
            let entity = entity_from_bits(*entity_bits)?;
            let previous = get_grid(world, entity)?;
            let next = tilemap_transaction::edit_grid(previous, entity, op)?;
            if next == previous { return Ok(InverseOp::Noop); }
            *world.get_mut::<Grid2D>(entity).expect("validated Grid2D") = next;
            Ok(InverseOp::RestoreGrid2D(entity, previous))
        }
        SceneOp::SetTilemapStyle { entity_bits, style } => {
            let entity = entity_from_bits(*entity_bits)?;
            let previous = TilemapStyle::from(get_tilemap(world, entity)?);
            tilemap_transaction::validate_style(entity, style)?;
            if style == &previous { return Ok(InverseOp::Noop); }
            style.apply_to(&mut world.get_mut::<Tilemap>(entity).expect("validated Tilemap"));
            Ok(InverseOp::RestoreTilemapStyle(entity, previous))
        }
        SceneOp::SpawnCanvas(records) => canvas_transaction::spawn_records(world, records, spawned),
        SceneOp::InstantiatePrefab { prefab, source, root_offset, canvas_parent } => {
            if let Some(parent) = canvas_parent { CanvasEntityTarget::Existing(*parent).validate(world, spawned.len())?; }
            let created = crate::instantiate_linked_prefab(world, prefab, source.clone(), me_base::Vec3::from_array(*root_offset))?;
            if let Some(parent) = canvas_parent {
                world.entity_mut(created[0]).insert((ParentEntity(*parent), crate::SceneActive(false)));
            }
            spawned.extend(&created);
            Ok(InverseOp::DespawnCanvas(created))
        }
        SceneOp::PasteSubtree { subtree, parent, root_offset } => {
            let created = subtree.spawn(world, *parent, *root_offset)?;
            spawned.extend(&created);
            Ok(InverseOp::DespawnCanvas(created))
        }
        SceneOp::AddCameraFollow2D { .. } | SceneOp::UpdateCameraFollow2D { .. } | SceneOp::RemoveCameraFollow2D { .. }
        | SceneOp::SwitchCameraFollow2DToOrthographic { .. } | SceneOp::SpawnCameraFollow2D { .. } | SceneOp::RemoveCamera3D { .. } =>
            camera_follow_transaction::apply(world, op, spawned),
        SceneOp::SetCameraActive { entity_bits, active } => camera_follow_transaction::set_active(world, *entity_bits, *active),
        SceneOp::SetVirtualCamera2D { entity_bits, camera, rig } => {
            let (entity, before) = crate::virtual_camera_2d::validate_author(world, *entity_bits, *camera, *rig)?;
            if before == (*camera, *rig) { return Ok(InverseOp::Noop); }
            crate::virtual_camera_2d::restore_author(world, entity, *camera, *rig);
            Ok(InverseOp::RestoreVirtualCamera(entity, before.0, before.1))
        }
        SceneOp::SetCameraStack2D { entity_bits, stack } => camera_stack_transaction::apply(world, *entity_bits, stack.as_ref()),
        SceneOp::SetLodGroup { entity_bits, group } => lod_group_transaction::apply(world, *entity_bits, group),
        SceneOp::RemoveLodGroup { entity_bits } => lod_group_transaction::remove(world, *entity_bits),
        SceneOp::SetPrefabLinks(_) | SceneOp::SetPrefabField { .. } | SceneOp::RevertPrefabField { .. } | SceneOp::RevertPrefabComponent { .. }
        | SceneOp::RevertPrefabInstance { .. } | SceneOp::RevertPrefabInstanceWithOrigin { .. } | SceneOp::UnpackPrefabInstance { .. } =>
            prefab_transaction::apply_command(world, op, spawned),
        SceneOp::SpawnSpotLight { name, translation } => Ok(spot_light::spawn(world, name, *translation, spawned)),
        SceneOp::SetSpotLight { entity_bits, light } => spot_light::set(world, *entity_bits, *light),
        SceneOp::SetLight3D { entity_bits, value } => light3d::set(world, *entity_bits, *value),
        SceneOp::SpawnParticle2D { local, sibling_index } => Ok(particle_2d_transaction::spawn(world, *local, *sibling_index, spawned)),
        SceneOp::EditParticle2D { entity_bits, edit } => {
            let inverse = particle_2d_transaction::apply(world, *entity_bits, edit)?;
            if let InverseOp::RestoreParticle(entity, Some(_)) = &inverse {
                effects.track_particle_edit(world, *entity);
            }
            Ok(inverse)
        }
        SceneOp::SetParticle3D { entity_bits, settings } => particle_3d::apply(world, *entity_bits, settings.as_deref()),
        SceneOp::SetParticleModules3D { entity_bits, settings } => particle_3d::apply_modules(world, *entity_bits, settings.as_deref()),
        SceneOp::SetNavMeshSurface3D { entity_bits, surface } => nav_3d::apply_surface(world, *entity_bits, surface),
        SceneOp::SetNavMeshLink3D { entity_bits, link } => nav_3d::apply_link(world, *entity_bits, *link),
        SceneOp::SetNavMeshObstacle3D { entity_bits, obstacle } => nav_3d::apply_obstacle(world, *entity_bits, *obstacle),
        SceneOp::SetNavAgent3D { entity_bits, agent } => nav_3d::apply_agent(world, *entity_bits, *agent),
        SceneOp::SetRagdoll3D { entity_bits, ragdoll } => ragdoll_3d::apply(world, *entity_bits, ragdoll.as_deref()),
        SceneOp::SetDecalProjector { entity_bits, decal } => decals::apply(world, *entity_bits, decal.as_deref()),
        SceneOp::SetReflectionProbe { entity_bits, probe } => reflection_probes::apply(world, *entity_bits, probe.as_deref()),
        SceneOp::SetWaterSurface3D { entity_bits, water } => wave8_transaction::apply_water(world, *entity_bits, water.as_deref()),
        SceneOp::SetFoliageSway3D { entity_bits, sway } => wave8_transaction::apply_foliage_sway(world, *entity_bits, sway.as_deref()),
        SceneOp::SetInstancedFoliage3D { entity_bits, foliage } => wave8_transaction::apply_instanced_foliage(world, *entity_bits, foliage.as_deref()),
        SceneOp::SetAdvancedPbr3D { entity_bits, pbr } => wave9_transaction::apply_advanced_pbr(world, *entity_bits, pbr.as_deref()),
        SceneOp::SetMorphTargets3D { entity_bits, morph } => wave10_transaction::apply_morph_targets(world, *entity_bits, morph.as_deref()),
        SceneOp::SetHumanoidAvatar3D { entity_bits, avatar } => wave10_transaction::apply_humanoid_avatar(world, *entity_bits, avatar.as_deref()),
        SceneOp::SetTimelineDirector { entity_bits, director } => wave10_transaction::apply_timeline_director(world, *entity_bits, director.as_deref()),
        SceneOp::SetTerrain3D { entity_bits, value } => wave11_transaction::apply_terrain(world, *entity_bits, value.as_deref()),
        SceneOp::SetBakedLightmap3D { entity_bits, value } => wave11_transaction::apply_baked_lightmap(world, *entity_bits, *value),
        SceneOp::SetBehaviorTreeAgent3D { entity_bits, value } => wave12_transaction::apply_behavior_tree(world, *entity_bits, value.as_deref()),
        SceneOp::SetAiPerception3D { entity_bits, value } => wave12_transaction::apply_ai_perception(world, *entity_bits, value.as_deref()),
        SceneOp::SetAiStimulusSource3D { entity_bits, value } => wave12_transaction::apply_ai_stimulus(world, *entity_bits, value.as_deref()),
        SceneOp::SetVehicle3D { entity_bits, value } => wave12_transaction::apply_vehicle(world, *entity_bits, value.as_deref()),
        SceneOp::SetCloth3D { entity_bits, value } => wave12_transaction::apply_cloth(world, *entity_bits, value.as_deref()),
        SceneOp::SetSoftBody3D { entity_bits, value } => wave12_transaction::apply_soft_body(world, *entity_bits, value.as_deref()),
        SceneOp::SetNetworkObject3D { entity_bits, value } => wave13_transaction::apply_network_object(world, *entity_bits, value.as_deref()),
        SceneOp::SetNetworkTransform3D { entity_bits, value } => wave13_transaction::apply_network_transform(world, *entity_bits, value.as_deref()),
        SceneOp::SetPostProcessVolume3D { entity_bits, volume } => post_process_volume::apply(world, *entity_bits, volume.as_deref()),
        SceneOp::EditTrail2D { entity_bits, edit } => trail_2d_transaction::apply(world, *entity_bits, edit),
        SceneOp::SpawnSpriteShape2D { local, sibling_index } => Ok(sprite_shape_transaction::spawn(world, *local, *sibling_index, spawned)),
        SceneOp::AddSpriteShape2D { entity_bits } => sprite_shape_transaction::Edit::Add.apply(world, *entity_bits),
        SceneOp::UpdateSpriteShape2D { entity_bits, shape } => sprite_shape_transaction::Edit::Update(shape).apply(world, *entity_bits),
        SceneOp::RemoveSpriteShape2D { entity_bits } => sprite_shape_transaction::Edit::Remove.apply(world, *entity_bits),
        SceneOp::SetLineRenderer2D { entity_bits, value } => {
            let entity = validate_line_renderer_2d(world, *entity_bits, value.as_deref())?;
            let previous = world.get::<me_render::LineRenderer2D>(entity);
            if previous == value.as_deref() { return Ok(InverseOp::Noop); }
            let inverse = InverseOp::RestoreLineRenderer2D(entity, previous.cloned().map(Box::new));
            restore_line_renderer_2d(world, entity, value.as_deref().cloned());
            Ok(inverse)
        }
        SceneOp::SetCanvasComponent { entity_bits, component } => {
            if matches!(component.as_ref(), CanvasComponentEdit::Light2D(_) | CanvasComponentEdit::ShadowCaster2D(_) | CanvasComponentEdit::Sprite(_)) {
                let live = world.get_entity_mut(entity_from_bits(*entity_bits)?).map_err(|_| TxError::UnknownEntity(*entity_bits))?;
                return lighting_transaction::exchange_component(live, component);
            }
            let inverse = apply_canvas_edit(world, *entity_bits, component)?;
            if matches!(component.as_ref(), CanvasComponentEdit::Active(Some(crate::SceneActive(false))))
                && !matches!(inverse, InverseOp::Noop) {
                effects.track_particle_hierarchy(world, entity_from_bits(*entity_bits)?);
            }
            Ok(inverse)
        }
        SceneOp::BindCanvasControl { owner, slot, target } => apply_control_binding(world, *owner, *slot, *target, spawned),
        SceneOp::AddLight2D { .. } | SceneOp::UpdateLight2D { .. } | SceneOp::RemoveLight2D { .. }
        | SceneOp::AddShadowCaster2D { .. } | SceneOp::UpdateShadowCaster2D { .. } | SceneOp::RemoveShadowCaster2D { .. }
        | SceneOp::SetSpriteLightMode { .. } => LightingOp::from_scene_op(op).apply(world),
        SceneOp::SetSharedSpriteSkeleton2D { entity_bits, value } => sprite_skin_2d_transaction::apply_shared(world, *entity_bits, value.as_ref()),
        SceneOp::SetSpriteIk2D { entity_bits, value } => sprite_ik_transaction::apply(world, *entity_bits, value.as_ref()),
        SceneOp::CreateSpriteIkTarget2D { host_bits, solver_id, name, local } => sprite_ik_transaction::create_target(world, *host_bits, *solver_id, name, *local, None, spawned),
        SceneOp::SetSpriteSkin2D { entity_bits, value } => sprite_skin_2d_transaction::apply(world, *entity_bits, value.as_ref()),
        SceneOp::SetAudioSource { entity_bits, value } => audio_transaction::apply_source(world, *entity_bits, value.as_ref()),
        SceneOp::SetAudioListener { entity_bits, present } => audio_transaction::apply_listener(world, *entity_bits, *present),
        SceneOp::SetAudioListenerState { entity_bits, value } => audio_transaction::apply_listener_state(world, *entity_bits, *value),
        SceneOp::SetPhysicsSettings2D(settings) => canvas_transaction::apply_physics_settings_2d(world, *settings),
        SceneOp::SetPhysicsMaterial2D { entity_bits, tilemap, material, path } => physics_material_2d::apply(world, *entity_bits, *tilemap, *material, path),
        SceneOp::SpawnPhysics3D { preset, local, sibling_index } => Ok(physics_3d_transaction::spawn(world, *preset, *local, *sibling_index, spawned)),
        SceneOp::EditJoint3D { entity_bits, edit } => joint_3d_transaction::apply(world, Entity::from_bits(*entity_bits), *edit),
        SceneOp::SetCompositeCollider2D { entity_bits, value } => composite_2d_transaction::set_group(world, *entity_bits, *value),
        SceneOp::SetCompositeMembers2D { group_bits, members } => composite_2d_transaction::set_members(world, *group_bits, members),
        SceneOp::SetPhysicsSettings3D(_) | SceneOp::SetRigidBody3D { .. } | SceneOp::SetCollider3D { .. } | SceneOp::SetColliderMaterial3D { .. } | SceneOp::SetPhysicsCombine3D { .. }
        | SceneOp::SetColliderGeometry3D { .. } | SceneOp::SetCharacterController3D { .. }
        | SceneOp::SetSceneLayer { .. } | SceneOp::SetCollisionMasks3D { .. } => physics_3d_transaction::apply(world, op),
        SceneOp::SetScripts { entity_bits, before, after } => script_transaction::apply(world, *entity_bits, before, after),
        SceneOp::SpawnGltfModel { name, mesh, parent, triangle_count, translation, .. }
        | SceneOp::SpawnStaticGltfModel { name, mesh, parent, triangle_count, translation, .. } => {
            if let Some(parent) = parent && world.get_entity(*parent).is_err() { return Err(TxError::UnknownEntity(parent.to_bits())); }
            let info = crate::skinning_3d::ImportedGltfMesh { source_file: name.clone(), triangle_count: *triangle_count };
            let mut mesh = *mesh;
            if !matches!(op, SceneOp::SpawnGltfModel { skin: None, .. }) { mesh.mesh_id = crate::skinning_3d::UNRESOLVED_MESH; }
            let mut entity = world.spawn((SceneName(name.clone()), SceneTag("ImportedGLB".into()), mesh, info,
                LocalTransform::from_translation(Vec3::from_array(*translation)), WorldTransform::IDENTITY));
            if let SceneOp::SpawnGltfModel { skin: Some(skin), .. } = op { entity.insert(me_render::SkinnedMesh3D::from(skin.as_ref())); }
            if let SceneOp::SpawnStaticGltfModel { binding, .. } = op { entity.insert(binding.clone()); }
            if let Some(parent) = parent { entity.insert(ParentEntity(*parent)); }
            let entity = entity.id();
            spawned.push(entity);
            Ok(InverseOp::DespawnSpawned(entity))
        }
        SceneOp::SetRig3D { entity_bits, value } => set_rig_3d(world, *entity_bits, value.as_deref(), RigWrite::Authoring),
        SceneOp::SetSkinnedMesh3D { entity_bits, binding } => {
            let entity = entity_from_bits(*entity_bits)?;
            let mut skin = world.get_mut::<me_render::SkinnedMesh3D>(entity).ok_or(TxError::MissingSkinnedMesh3D(*entity_bits))?;
            let next = me_render::SkinnedMesh3D::from(binding.as_ref());
            if *skin == next { return Ok(InverseOp::Noop); }
            Ok(InverseOp::RestoreSkinBinding(entity, Box::new(std::mem::replace(&mut *skin, next))))
        }
        SceneOp::SpawnTimelineDirector { name, translation, parent } => {
            if let Some(parent) = parent && world.get_entity(*parent).is_err() {
                return Err(TxError::UnknownEntity(parent.to_bits()));
            }
            let mut director = world.spawn((
                SceneName(name.clone()),
                SceneTag("EditorCreated".into()),
                LocalTransform { translation: *translation, ..LocalTransform::IDENTITY },
                WorldTransform::IDENTITY,
                me_anim::TimelinePlayer { duration: 5.0, looping: true, ..Default::default() },
            ));
            if let Some(parent) = parent { director.insert(ParentEntity(*parent)); }
            let entity = director.id();
            spawned.push(entity);
            Ok(InverseOp::DespawnSpawned(entity))
        }
        SceneOp::SetTimelinePlayer { entity_bits, player } => {
            use crate::format::SerializedTimelinePlayer;
            let entity = entity_from_bits(*entity_bits)?;
            if world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(*entity_bits)); }
            let previous = world.get::<me_anim::TimelinePlayer>(entity);
            if previous.map(SerializedTimelinePlayer::from).as_ref() == player.as_deref() {
                return Ok(InverseOp::Noop);
            }
            if let Some(player) = player { player.validate_key_curves().map_err(|reason| TxError::InvalidTimelineCurves(*entity_bits, reason))?; }
            let mut next = player.as_deref().map(SerializedTimelinePlayer::resolve);
            if let Some(next) = &mut next && let Some(previous) = previous {
                next.time = previous.time.clamp(0.0, next.duration.max(0.5));
            }
            let inverse = InverseOp::RestoreTimelinePlayer(entity, previous.cloned().map(Box::new));
            restore_legacy_component(world, entity, next);
            Ok(inverse)
        }
        SceneOp::SetAnimatorController { entity_bits, controller } => {
            use crate::format::SerializedAnimatorController;
            let entity = entity_from_bits(*entity_bits)?;
            if world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(*entity_bits)); }
            let previous = world.get::<me_anim::AnimatorController>(entity);
            if previous.map(SerializedAnimatorController::from).as_ref() == controller.as_deref() {
                return Ok(InverseOp::Noop);
            }
            if let Some(controller) = controller {
                controller.validate_motion_3d().map_err(|reason| TxError::InvalidAnimatorMotion(*entity_bits, reason))?;
            }
            let inverse = InverseOp::RestoreAnimatorController(entity, previous.cloned().map(Box::new));
            restore_legacy_component(world, entity, controller.as_deref().map(SerializedAnimatorController::resolve));
            crate::skinning_3d::invalidate_skinning_instance(world, entity);
            Ok(inverse)
        }
        SceneOp::SetAnimatorMotion3D { entity_bits, state, motion } => {
            let entity = entity_from_bits(*entity_bits)?;
            let before = replace_animator_motion(world, entity, state, motion.clone())
                .ok_or_else(|| TxError::MissingAnimatorState(*entity_bits, state.clone()))?;
            Ok(InverseOp::RestoreAnimatorMotion3D(entity, state.clone(), before))
        }
        SceneOp::Spawn {
            name, tag, translation, rotation, scale, mesh, point_light,
        } => {
            let mut ec = world.spawn((
                SceneName(name.clone()),
                SceneTag(tag.clone()),
                LocalTransform::from_trs(
                    Vec3::from_array(*translation),
                    Quat::from_array(*rotation),
                    Vec3::from_array(*scale),
                ),
                WorldTransform::IDENTITY,
            ));
            if let Some((mesh_id, base_color, metallic, roughness, shading_model)) = *mesh {
                ec.insert(MeshRenderer {
                    mesh_id,
                    base_color,
                    metallic,
                    roughness,
                    emissive: [0.0; 3],
                    shading_model,
                    ..Default::default()
                });
            }
            if let Some((color, intensity, range)) = *point_light {
                ec.insert(PointLight {
                    color,
                    intensity,
                    range,
                });
            }
            let e = ec.id();
            spawned.push(e);
            Ok(InverseOp::DespawnSpawned(e))
        }
        SceneOp::Despawn { entity_bits } => {
            let entity = entity_from_bits(*entity_bits)?;
            let affected = particle_2d_transaction::emitters_under(world, entity);
            let inverse = prefab_transaction::despawn(world, entity)?;
            effects.removed_particle_emitters(world, affected);
            Ok(inverse)
        }
        SceneOp::SetName { entity_bits, name } => {
            let e = Entity::from_bits(*entity_bits);
            let Ok(mut em) = world.get_entity_mut(e) else {
                return Err(TxError::UnknownEntity(*entity_bits));
            };
            let prev = em.get::<SceneName>().map(|s| s.0.clone()).unwrap_or_default();
            em.insert(SceneName(name.clone()));
            Ok(InverseOp::RestoreName(e, prev))
        }
        SceneOp::SetTransform {
            entity_bits,
            translation,
            rotation,
            scale,
        } => {
            let e = Entity::from_bits(*entity_bits);
            let local = LocalTransform { translation: *translation, rotation: *rotation, scale: *scale, ..LocalTransform::IDENTITY };
            tilemap_transaction::validate_transform_edit(world, e, local)?;
            let Ok(mut em) = world.get_entity_mut(e) else {
                return Err(TxError::UnknownEntity(*entity_bits));
            };
            let prev = em.get::<LocalTransform>().copied().unwrap_or_default();
            em.insert(local);
            Ok(InverseOp::RestoreTransform(e, prev))
        }
        SceneOp::WrapWithSpawnedParent { entity_bits, parent_index, new_local } => {
            let parent = CanvasEntityTarget::Spawned(*parent_index).resolve(world, spawned)?;
            sorting_group_transaction::wrap(world, *entity_bits, parent, *new_local, effects)
        }
        SceneOp::AddSortingGroup { .. } | SceneOp::UpdateSortingGroup { .. } | SceneOp::RemoveSortingGroup { .. }
        | SceneOp::ReparentToSpawned { .. } | SceneOp::ReorderSpawned { .. }
        | SceneOp::ReparentEntity { .. } | SceneOp::ReorderSibling { .. } | SceneOp::SetParent { .. } => sorting_group_transaction::apply(world, op, spawned, effects),
        SceneOp::SetMeshMaterial { entity_bits, material, textures } => {
            let (entity, previous) = material_target(world, *entity_bits, material)?;
            let mut live = world.entity_mut(entity);
            let before = mesh_textures::nonempty(live.get::<crate::MeshTextureRefs>());
            let textures = mesh_textures::nonempty(textures.as_ref());
            let mut next = mesh_textures::material_on(previous, **material);
            mesh_textures::keep_unchanged_bindings(&mut next, &previous, textures, before);
            if next == previous && textures == before { return Ok(InverseOp::Noop); }
            let before = before.cloned();
            if next != previous { live.insert(next); }
            mesh_textures::write(&mut live, textures);
            Ok(InverseOp::RestoreMeshMaterial(entity, Box::new(previous), before))
        }
        SceneOp::SetMeshColor {
            entity_bits,
            base_color,
            metallic,
            roughness,
        } => {
            let e = Entity::from_bits(*entity_bits);
            let Ok(mut em) = world.get_entity_mut(e) else {
                return Err(TxError::UnknownEntity(*entity_bits));
            };
            let prev = em.get::<MeshRenderer>().copied();
            let mut next = prev.unwrap_or_default();
            next.base_color = *base_color;
            if let Some(m) = *metallic {
                next.metallic = m;
            }
            if let Some(r) = *roughness {
                next.roughness = r;
            }
            em.insert(next);
            Ok(InverseOp::RestoreMesh(e, prev))
        }
    }
}

pub(super) fn restore_legacy_component<T: bevy_ecs::component::Component>(world: &mut World, entity: Entity, value: Option<T>) {
    let Ok(mut owner) = world.get_entity_mut(entity) else { return };
    if let Some(value) = value { owner.insert(value); } else { owner.remove::<T>(); }
}

pub(super) fn replace_animator_motion(world: &mut World, entity: Entity, state: &str, motion: String) -> Option<String> {
    let mut controller = world.get_mut::<me_anim::AnimatorController>(entity)?;
    let node = controller.states.iter_mut().find(|node| node.name == state)?;
    let before = std::mem::replace(&mut node.motion, motion);
    crate::skinning_3d::invalidate_skinning_instance(world, entity);
    Some(before)
}

pub(super) fn validate_line_renderer_2d(world: &World, bits: u64, value: Option<&me_render::LineRenderer2D>) -> Result<Entity, TxError> {
    let entity = entity_from_bits(bits)?;
    if world.get::<LocalTransform>(entity).is_none() { return Err(TxError::UnknownEntity(bits)); }
    if let Some(value) = value {
        value.validate().map_err(|field| TxError::InvalidLineRenderer2D { entity: bits, field: field.to_string() })?;
    }
    Ok(entity)
}

pub(super) fn restore_line_renderer_2d(world: &mut World, entity: Entity, value: Option<me_render::LineRenderer2D>) {
    if let Ok(mut target) = world.get_entity_mut(entity) {
        if let Some(value) = value { target.insert(value); } else { target.remove::<me_render::LineRenderer2D>(); }
    }
}
