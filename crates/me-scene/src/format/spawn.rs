//! Construct scene entities and resolve bindings after all handles are allocated.

use super::{EntityRecord, JointComponents, JointComponents3D, SceneActive, SceneFormatError, SceneLayer, SceneName, SceneStatic, SceneTag, camera_follow, camera_stack, canvas_bindings, composite_2d, font, joints_3d, lod_group, particle_record_errors, tilemap};
use crate::{RuntimeAnimationTarget2D, UiButton, UiTextOverflow};
use crate::record_keys::{SceneRecordId, record_id};
use bevy_ecs::prelude::*;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, WorldTransform, tilemap::{Grid2D, Tilemap}};
use me_physics::{RuntimeBodyBinding, SerializedBodyBinding};
use me_render::{MeshRenderer, PointLight, ShadowCastingMode};
use me_render::sprite_skin::SpriteSkin2D;
use me_script::model::ScriptEntityRef;
use std::collections::{HashMap, HashSet};

pub(super) fn validate_record_ids(records: &[EntityRecord]) -> Result<(), SceneFormatError> {
    let mut keys = HashSet::with_capacity(records.len());
    let mut documents = records.iter().any(|row| row.snapshot_record_id.is_some()).then(|| HashSet::with_capacity(records.len()));
    for row in records {
        if !keys.insert(row.stable_id) { return Err(SceneFormatError::DuplicateEntityId(row.stable_id)); }
        let id = row.snapshot_record_id.unwrap_or(row.stable_id);
        if documents.as_mut().is_some_and(|ids| !ids.insert(id)) { return Err(SceneFormatError::DuplicateEntityId(id)); }
    }
    Ok(())
}

pub(crate) fn prepare_spawn_records(records: &[EntityRecord]) -> Result<Vec<Option<Tilemap>>, SceneFormatError> {
    validate_record_ids(records)?;
    if let Some(err) = records.iter().flat_map(particle_record_errors).next() { return Err(err); }
    super::validate_line_renderers(records)?;
    super::legacy_animation::validate_timeline_curves(records)?;
    tilemap::prepare_records(records)
}

pub(crate) fn spawn_records(
    world: &mut World,
    records: &[EntityRecord],
    schema_version: u32,
    root_offset: Option<Vec3>,
    external_targets: Option<&HashMap<u64, Entity>>,
    external_binding_ids: Option<&HashMap<u64, u64>>,
    document_ids: Option<&HashMap<u64, u64>>,
) -> Result<HashMap<u64, Entity>, SceneFormatError> {
    let tilemaps = prepare_spawn_records(records)?;
    Ok(spawn_prepared_records(world, records, schema_version, root_offset, external_targets, external_binding_ids, document_ids, tilemaps))
}

pub(crate) fn spawn_prepared_records(
    world: &mut World,
    records: &[EntityRecord],
    schema_version: u32,
    root_offset: Option<Vec3>,
    external_targets: Option<&HashMap<u64, Entity>>,
    external_binding_ids: Option<&HashMap<u64, u64>>,
    document_ids: Option<&HashMap<u64, u64>>,
    tilemaps: Vec<Option<Tilemap>>,
) -> HashMap<u64, Entity> {
    let mut id_map = HashMap::with_capacity(records.len());
    let mut legacy_siblings: HashMap<Option<u64>, u32> = HashMap::new();
    let restoring_scene = root_offset.is_none() && external_binding_ids.is_none();
    let restoring_snapshot = restoring_scene && records.iter().any(|rec| rec.snapshot_record_id.is_some());
    for (ordinal, (rec, tilemap)) in records.iter().zip(tilemaps).enumerate() {
        let sibling_index = if schema_version == 2 {
            let next = legacy_siblings.entry(rec.parent_id).or_default();
            let index = *next;
            *next = index.saturating_add(1);
            index
        } else {
            rec.sibling_index
        };
        // Clipboard Tilemap layers must retain their authored local TRS under a Grid, even in a mixed selection.
        let offset = root_offset.filter(|_| rec.parent_id.is_none() && (external_binding_ids.is_none() || rec.tilemap.is_none()));
        let record_id = if let Some(ids) = document_ids {
            Some(SceneRecordId(ids[&rec.stable_id]))
        } else if restoring_scene {
            Some(SceneRecordId(rec.snapshot_record_id.unwrap_or(rec.stable_id)))
        } else {
            None
        };
        let entity = spawn_record_with_id(world, rec, sibling_index, Some(ordinal), offset, tilemap, record_id);
        if schema_version < 13 && let Some(mut button) = world.get_mut::<UiButton>(entity) {
            canvas_bindings::upgrade_legacy_button(&mut button);
        }
        id_map.insert(rec.stable_id, entity);
    }
    for id in canvas_bindings::password_text_mirrors(records) {
        if let Some(mut text) = world.get_mut::<crate::UiText>(id_map[&id]) {
            text.text.clear();
        }
    }
    resolve_record_bindings(world, records, &id_map, external_targets, external_binding_ids, document_ids, restoring_snapshot, true);
    if restoring_scene { crate::prefab_instance::restore_prefab_links(world, records, &id_map); }
    crate::hierarchy::update_hierarchy_order(world);
    id_map
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_record_bindings<'a>(
    world: &mut World,
    records: impl IntoIterator<Item = &'a EntityRecord> + Clone,
    id_map: &HashMap<u64, Entity>,
    external_targets: Option<&HashMap<u64, Entity>>,
    external_binding_ids: Option<&HashMap<u64, u64>>,
    document_ids: Option<&HashMap<u64, u64>>,
    restoring_snapshot: bool,
    attach_parents: bool,
) {
    let mut authored_targets = HashMap::new();
    let has_ik = records.clone().into_iter().any(|rec| rec.sprite_ik_2d.is_some());
    if has_ik { crate::record_keys::assign_document_ids(world); }
    if external_targets.is_some_and(|targets| targets.values().any(|&entity| world.get::<LocalTransform>(entity).is_none()))
        && (has_ik || records.clone().into_iter().any(|rec| rec.fixed_joint_2d.is_some() || rec.hinge_joint_2d.is_some() || rec.distance_joint_2d.is_some() || rec.spring_joint_2d.is_some() || rec.prismatic_joint_2d.is_some() || rec.relative_joint_2d.is_some() || joints_3d::has_joint(rec)))
    {
        authored_targets.extend(world.query_filtered::<(Entity, &SceneRecordId), With<LocalTransform>>()
            .iter(world).map(|(entity, id)| (id.0, entity)));
    }
    for rec in records {
        let entity = id_map[&rec.stable_id];
        let lookup = |id| id_map.get(&id).copied().or_else(|| external_targets?.get(&id).copied());
        if attach_parents && let Some(parent) = rec.parent_id.and_then(lookup).filter(|&parent| world.get::<LocalTransform>(parent).is_some()) {
            world.entity_mut(entity).insert(ParentEntity(parent));
        }
        let resolve_target = |id| lookup(id).filter(|&target| world.get::<LocalTransform>(target).is_some());
        let player = rec.animation_player_2d.as_ref().map(|animation| {
            let mut player = animation.resolve(resolve_target);
            if restoring_snapshot || document_ids.is_some() || external_binding_ids.is_some() {
                for binding in &animation.bindings {
                    if let Some(&RuntimeAnimationTarget2D::Entity { entity, .. }) = player.bindings().get(&binding.slot) {
                        player.set_binding(binding.slot, Some(RuntimeAnimationTarget2D::Entity { entity, stable_id: record_id(world, entity) }));
                    } else if let crate::AnimationTarget2D::Entity(id) = binding.target
                        && let Some(&stable_id) = external_binding_ids.and_then(|ids| ids.get(&id))
                    {
                        player.set_binding(binding.slot, Some(RuntimeAnimationTarget2D::Missing(stable_id)));
                    }
                }
            }
            player
        });
        let director = rec.timeline_director.as_ref().map(|cfg| {
            let mut director = cfg.resolve(resolve_target);
            if restoring_snapshot || document_ids.is_some() || external_binding_ids.is_some() {
                for &(slot, id) in &cfg.bindings {
                    if let Some(&RuntimeAnimationTarget2D::Entity { entity, .. }) = director.bindings.get(&slot) {
                        director.set_binding(slot, Some(RuntimeAnimationTarget2D::Entity { entity, stable_id: record_id(world, entity) }));
                    } else if let Some(&stable_id) = external_binding_ids.and_then(|ids| ids.get(&id)) {
                        director.set_binding(slot, Some(RuntimeAnimationTarget2D::Missing(stable_id)));
                    }
                }
            }
            director
        });
        let stable_target = |id| resolve_target(id).map(|target| (target, record_id(world, target)));
        let missing_id = |id| external_binding_ids.and_then(|ids| ids.get(&id)).copied().unwrap_or(id);
        let canvas = canvas_bindings::resolve(rec, stable_target, missing_id);
        let follow = rec.camera_follow_2d.clone().map(|follow| camera_follow::resolve(follow, stable_target, missing_id));
        let stable_copy_target = |id| stable_target(id).filter(|&(_, stable_id)| id_map.contains_key(&id) || stable_id == missing_id(id));
        let sprite_ik = rec.sprite_ik_2d.as_ref().map(|ik| ik.resolve(|id| stable_copy_target(id).or_else(|| {
            let original = external_targets?.get(&id)?;
            if world.get::<LocalTransform>(*original).is_some() { return None; }
            let stable_id = *external_binding_ids?.get(&id)?;
            authored_targets.get(&stable_id).map(|&target| (target, stable_id))
        }), missing_id));
        let drag_drop = super::drag_drop::resolve(rec, stable_copy_target, missing_id);
        let virtual_rig = rec.virtual_camera_rig_2d.map(|rig| super::virtual_camera::resolve(rig, stable_copy_target, missing_id));
        let stack = rec.camera_stack_2d.as_ref().map(|stack| camera_stack::resolve(stack, stable_copy_target, missing_id));
        let lod = rec.lod_group.as_ref().map(|group| lod_group::resolve(group, stable_copy_target, missing_id));
        let composite_target = |id| stable_copy_target(id).filter(|&(target, _)| world.get::<me_physics::CompositeCollider2D>(target).is_some());
        let composite_member = rec.composite_member_2d.map(|member| composite_2d::resolve(member, composite_target, missing_id));
        let scripts = rec.resolve_scripts(|id| stable_target(id).map_or_else(
            || ScriptEntityRef::Missing(missing_id(id)),
            |(target, stable_id)| ScriptEntityRef::bind_stable(target, stable_id),
        ));
        let resolve_body = |binding| {
            let (id, target) = match binding {
                SerializedBodyBinding::Unassigned => return RuntimeBodyBinding::Unassigned,
                SerializedBodyBinding::Entity(id) => (missing_id(id), resolve_target(id).or_else(|| {
                    // A same-world clipboard target may have been restored under a new handle.
                    let stable_id = external_binding_ids?.get(&id)?;
                    authored_targets.get(stable_id).copied()
                })),
                SerializedBodyBinding::Missing(id) => return RuntimeBodyBinding::Missing(id),
            };
            target.map_or(RuntimeBodyBinding::Missing(id), |entity| RuntimeBodyBinding::Entity { entity, stable_id: record_id(world, entity) })
        };
        let joints = JointComponents::resolve(rec, &resolve_body);
        let joints_3d = JointComponents3D::resolve(rec, resolve_body);
        let mut owner = world.entity_mut(entity);
        canvas.insert(&mut owner);
        drag_drop.insert(&mut owner);
        if let Some(value) = rec.ui_safe_area { owner.insert(value); }
        if let Some(value) = &rec.ui_tooltip { owner.insert(value.clone()); }
        joints.insert(&mut owner);
        joints_3d.insert(&mut owner);
        if let Some(follow) = follow { owner.insert(follow); }
        if let Some(ik) = sprite_ik { owner.insert(ik); }
        if let Some(rig) = virtual_rig { owner.insert(rig); }
        if let Some(stack) = stack { owner.insert(stack); }
        if let Some(lod) = lod { owner.insert(lod); }
        if let Some(member) = composite_member { owner.insert(member); }
        if let Some(director) = director { owner.insert(director); }
        if let Some(player) = player { owner.insert(player); }
        if let Some(scripts) = scripts { owner.insert(scripts); }
    }
}

pub(crate) fn spawn_record(world: &mut World, rec: &EntityRecord, sibling_index: u32, ordinal: Option<usize>, offset: Option<Vec3>, tilemap: Option<Tilemap>) -> Entity {
    spawn_record_with_id(world, rec, sibling_index, ordinal, offset, tilemap, None)
}

pub(crate) fn spawn_record_with_id(
    world: &mut World,
    rec: &EntityRecord,
    sibling_index: u32,
    ordinal: Option<usize>,
    offset: Option<Vec3>,
    tilemap: Option<Tilemap>,
    record_id: Option<SceneRecordId>,
) -> Entity {
    let mut translation = Vec3::from_array(rec.translation);
    if let Some(offset) = offset { translation += offset; }
    let name = SceneName(rec.name.clone());
    let tag = SceneTag(rec.tag.clone());
    let active = SceneActive(rec.active);
    let layer = SceneLayer(rec.layer);
    let is_static = SceneStatic(rec.is_static);
    let sibling = SiblingIndex(sibling_index);
    let local = LocalTransform::from_trs(
        translation,
        Quat::from_array(rec.rotation),
        Vec3::from_array(rec.scale),
    );
    let world_tf = WorldTransform::IDENTITY;
    let mut cmd = match (ordinal, record_id) {
        (Some(ordinal), Some(id)) => world.spawn((name, tag, active, layer, is_static, sibling, SiblingOrdinal(ordinal), id, local, world_tf)),
        (Some(ordinal), None) => world.spawn((name, tag, active, layer, is_static, sibling, SiblingOrdinal(ordinal), local, world_tf)),
        (None, Some(id)) => world.spawn((name, tag, active, layer, is_static, sibling, id, local, world_tf)),
        (None, None) => world.spawn((name, tag, active, layer, is_static, sibling, local, world_tf)),
    };
    if let Some(shader) = &rec.mesh_surface_shader { cmd.insert(shader.clone()); }
    if let Some(mesh) = &rec.mesh {
        let mut mesh = materialize_mesh(mesh);
        if let Some(refs) = rec.mesh_textures.as_ref().filter(|refs| !refs.is_empty()) {
            refs.clear_all_resident_layers(&mut mesh);
            cmd.insert(refs.clone());
        }
        if rec.skinned_mesh_3d.is_none() && let Some(binding) = &rec.static_mesh_3d {
            cmd.insert(binding.clone());
        }
        if rec.skinned_mesh_3d.is_some() || rec.static_mesh_3d.is_some() {
            mesh.mesh_id = crate::skinning_3d::UNRESOLVED_MESH;
        } else if rec.tag == "ImportedGLB" && mesh.mesh_id >= 6 {
            // Legacy ordinary imports only recorded a process-local slot. A later upload may
            // occupy it with unrelated geometry. Leave manifest-owned slots untouched.
            mesh.mesh_id = crate::skinning_3d::UNRESOLVED_MESH;
            tracing::warn!(entity = rec.stable_id, "glTF import has no persistent source. Select the model in Mesh Filter to repair it");
        }
        cmd.insert(mesh);
    }
    if let Some(timeline) = &rec.timeline_player { cmd.insert(timeline.resolve()); }
    if let Some(graph) = &rec.animator_controller { cmd.insert(graph.resolve()); }
    if let Some(binding) = &rec.skinned_mesh_3d { cmd.insert(me_render::SkinnedMesh3D::from(binding)); }
    if let Some(rig) = &rec.rig_3d { cmd.insert(rig.clone()); }
    super::ragdoll_3d::insert(rec, &mut cmd);
    if let Some(c) = &rec.camera {
        cmd.insert(*c);
    }
    if let Some(camera) = rec.virtual_camera_2d { cmd.insert(camera); }
    if let Some(light) = rec.dir_light { cmd.insert(light.normalized_shadows()); }
    if let Some(l) = rec.spot_light { cmd.insert(l.normalized()); }
    if let Some(l) = &rec.point_light {
        cmd.insert(PointLight {
            color: l.color,
            intensity: l.intensity,
            range: l.range,
        });
    }
    if let Some(sprite) = &rec.sprite { cmd.insert(sprite.clone()); }
    if let Some(trail) = &rec.trail_renderer_2d { cmd.insert(trail.clone()); }
    if let Some(line) = &rec.line_renderer_2d { cmd.insert(line.clone()); }
    if let Some(group) = &rec.sorting_group { cmd.insert(group.clone()); }
    if let Some(mask) = &rec.sprite_mask_2d { cmd.insert(mask.clone()); }
    if let Some(root) = &rec.shared_sprite_skeleton_2d { cmd.insert(root.clone()); }
    if let Some(skin) = &rec.sprite_skin_2d { cmd.insert(SpriteSkin2D::from(skin)); }
    if let Some(shape) = &rec.sprite_shape_2d { cmd.insert(shape.clone()); }
    if let Some(light) = &rec.light_2d { cmd.insert(light.clone()); }
    if let Some(caster) = &rec.shadow_caster_2d { cmd.insert(caster.clone()); }
    if let Some(source) = &rec.audio_source { cmd.insert(me_audio::AudioSource::from(source)); }
    if let Some(listener) = rec.audio_listener { cmd.insert(me_audio::AudioListener::from(listener)); }
    if let Some(particle) = &rec.particle_system_2d { cmd.insert(particle.clone()); }
    if let Some(particle) = &rec.particle_system_3d { cmd.insert(particle.clone()); }
    if let Some(modules) = &rec.particle_modules_3d { cmd.insert(modules.clone()); }
    if let Some(group) = rec.ui_toggle_group { cmd.insert(group); }
    if let Some(rect) = rec.rect_transform { cmd.insert(rect.normalized()); }
    if let Some(canvas) = rec.ui_canvas { cmd.insert(canvas.into_components()); }
    if let Some(scaler) = rec.canvas_scaler { cmd.insert(scaler); }
    if let Some(target) = &rec.camera_target_texture { cmd.insert(target.clone()); }
    if let Some(renderer) = rec.canvas_renderer { cmd.insert(renderer); }
    if let Some(raw) = &rec.ui_raw_image { cmd.insert(raw.clone()); }
    if let Some(image) = &rec.ui_image { cmd.insert(image.clone().normalized()); }
    if let Some(text) = &rec.ui_text { cmd.insert(font::normalize_ui_text_fonts(text.clone()).normalized_sdf()); }
    if let Some(mode) = UiTextOverflow::canonical(rec.ui_text_overflow) { cmd.insert(mode); }
    if let Some(binding) = &rec.localized_text { cmd.insert(binding.clone()); }
    if let Some(links) = &rec.ui_text_links { cmd.insert(links.clone()); }
    if let Some(shadow) = rec.ui_shadow { cmd.insert(shadow.normalized()); }
    if let Some(outline) = rec.ui_outline { cmd.insert(outline.normalized()); }
    if let Some(button) = &rec.ui_button { cmd.insert(button.clone()); }
    if let Some(body) = rec.rigid_body_2d { cmd.insert(body); }
    if let Some(collider) = &rec.collider_2d { cmd.insert(collider.clone()); }
    if let Some(platform) = super::one_way::authoring_value(rec) { cmd.insert(platform); }
    if let Some(area) = rec.area_directional_force_2d { cmd.insert(area.normalized()); }
    if let Some(effector) = rec.surface_effector_2d { cmd.insert(effector.normalized()); }
    if let Some(force) = rec.constant_force_2d { cmd.insert(force.normalized()); }
    if let Some(effector) = rec.buoyancy_effector_2d { cmd.insert(effector.normalized()); }
    if let Some(group) = rec.composite_collider_2d { cmd.insert(group); }
    if let Some(surface) = &rec.navmesh_surface_3d { cmd.insert(surface.clone()); }
    if let Some(link) = rec.navmesh_link_3d { cmd.insert(link); }
    if let Some(obstacle) = rec.navmesh_obstacle_3d { cmd.insert(obstacle); }
    if let Some(decal) = &rec.decal_projector { cmd.insert(super::decals::normalized(decal)); }
    if let Some(probe) = rec.reflection_probe { cmd.insert(probe.normalized()); }
    if let Some(water) = rec.water_surface_3d { cmd.insert(water); }
    if let Some(sway) = rec.foliage_sway_3d { cmd.insert(sway); }
    if let Some(foliage) = &rec.instanced_foliage_3d { cmd.insert(foliage.clone()); }
    if let Some(pbr) = rec.advanced_pbr_3d { cmd.insert(pbr); }
    if let Some(morph) = &rec.morph_targets_3d { cmd.insert(morph.sanitized()); }
    if let Some(avatar) = &rec.humanoid_avatar_3d { cmd.insert(avatar.clone()); }
    if let Some(terrain) = &rec.terrain_3d { cmd.insert(terrain.clone()); }
    if let Some(lm) = rec.baked_lightmap_3d { cmd.insert(lm); }
    if let Some(bt) = &rec.behavior_tree_3d { cmd.insert(bt.clone()); }
    if let Some(perc) = &rec.ai_perception_3d { cmd.insert(perc.clone()); }
    if let Some(stim) = &rec.ai_stimulus_3d { cmd.insert(stim.clone()); }
    if let Some(vehicle) = &rec.vehicle_3d { cmd.insert(vehicle.clone()); }
    if let Some(cloth) = &rec.cloth_3d { cmd.insert(cloth.clone()); }
    if let Some(soft) = &rec.soft_body_3d { cmd.insert(soft.clone()); }
    if let Some(net_obj) = &rec.network_object_3d { cmd.insert(net_obj.clone()); }
    if let Some(net_tf) = &rec.network_transform_3d { cmd.insert(net_tf.clone()); }
    if let Some(mask) = rec.render_target_layers_3d { cmd.insert(mask); }
    if let Some(volume) = rec.post_process_volume_3d { cmd.insert(me_render::PostProcessVolume3D::from(volume)); }
    if let Some(agent) = rec.nav_agent_3d { cmd.insert(agent); }
    if let Some(body) = rec.rigid_body_3d { cmd.insert(body); }
    if let Some(collider) = rec.collider_3d {
        cmd.insert(collider);
        if let Some(material) = &rec.collider_material_3d { cmd.insert(material.clone()); }
        if let Some(combine) = rec.physics_combine_3d { cmd.insert(combine); }
    }
    if let Some(geometry) = &rec.collider_geometry_3d { cmd.insert(geometry.clone()); }
    if let Some(controller) = rec.character_controller_3d { cmd.insert(controller); }
    if let Some(tilemap) = rec.tilemap_collider_2d { cmd.insert(tilemap); }
    if let Some(paths) = super::PhysicsMaterial2DPaths::from_record(rec) { cmd.insert(paths); }
    if let Some(group) = rec.layout_group { cmd.insert(group); }
    if let Some(element) = rec.layout_element { cmd.insert(element); }
    if let Some(fitter) = rec.content_size_fitter { cmd.insert(fitter); }
    if let Some(fitter) = rec.aspect_ratio_fitter { cmd.insert(fitter); }
    if let Some(grid) = rec.grid_2d { cmd.insert(Grid2D::from(grid)); }
    if let Some(tilemap) = tilemap {
        cmd.insert(tilemap);
        if let Some(map) = &rec.tilemap && !map.light_mode.is_lit() { cmd.insert(map.light_mode); }
    }
    if let Some(mask) = rec.ui_rect_mask_2d { cmd.insert(mask); }
    if let Some(mask) = rec.ui_mask { cmd.insert(mask); }
    if let Some(group) = rec.ui_canvas_group { cmd.insert(group.normalized()); }
    cmd.id()
}

pub(super) fn materialize_mesh(m: &super::SerializedMeshRenderer) -> MeshRenderer {
    MeshRenderer {
        mesh_id: m.mesh_id,
        enabled: m.enabled,
        base_color: m.base_color,
        metallic: m.metallic,
        roughness: m.roughness,
        emissive: m.emissive,
        shading_model: m.shading_model,
        albedo_tex: m.albedo_tex,
        normal_tex: m.normal_tex,
        orm_tex: m.orm_tex,
        emissive_tex: m.emissive_tex,
        alpha_cutoff: m.alpha_cutoff,
        double_sided: m.double_sided,
        transparent: m.transparent,
        cast_shadows: ShadowCastingMode::from_u8(m.cast_shadows),
        receive_shadows: m.receive_shadows,
        dynamic_occlusion: m.dynamic_occlusion,
        normal_scale: m.normal_scale,
        uv_tiling: m.uv_tiling,
        uv_offset: m.uv_offset,
    }
}
