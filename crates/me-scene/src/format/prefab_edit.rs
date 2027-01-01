//! Apply authored record changes to live entities while retaining their handles.

use super::{EntityRecord, SceneActive, SceneLayer, SceneName, SceneStatic, SceneTag, SceneFormatError, camera_follow, camera_stack, canvas_bindings, composite_2d, lod_group, snapshot_record, spawn::materialize_mesh};
use crate::{CanvasScaler, MeshTextureRefs, PhysicsMaterial2DPaths, PrefabInstanceNode, PrefabSourceRegistry, PrefabSourceState, RuntimeAnimationTarget2D, UiCanvas, prefab_diff::mesh_texture_identity};
use crate::record_keys::record_id;
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, tilemap::{CellCoord, Grid2D, TileCellEdit, Tilemap}};
use me_physics::{RigidBody2D, RigidBody3D, RuntimeBodyBinding, SerializedBodyBinding};
use me_render::{DirectionalLight, LightMode2D, MeshRenderer, PointLight};
use me_script::model::{ScriptComponents, ScriptEntityRef};
use std::collections::HashMap;

pub fn capture_document_record(world: &World, entity: Entity) -> Option<EntityRecord> {
    // A dry-run cannot register components. An optional component may never have existed in this World.
    let e = world.get_entity(entity).ok()?;
    let row = (entity, e.get::<SceneName>(), e.get::<SceneTag>(), e.get::<SceneActive>(), e.get::<SceneLayer>(), e.get::<SceneStatic>(),
        e.get::<ParentEntity>(), e.get::<LocalTransform>(), e.get::<MeshRenderer>(), e.get::<super::Camera3D>(), e.get::<DirectionalLight>(),
        e.get::<PointLight>(), e.get::<SiblingIndex>(), e.get::<super::SiblingOrdinal>(),
        (e.get::<super::SpriteRenderer>(), e.get::<super::RectTransform>(), e.get::<UiCanvas>(), e.get::<CanvasScaler>(), e.get::<super::UiImage>(),
            e.get::<super::UiText>(), e.get::<super::UiButton>(), e.get::<super::AnimationPlayer2D>(), e.get::<super::UiLayoutGroup>(),
            e.get::<super::UiLayoutElement>(), e.get::<super::RectMask2D>(), e.get::<super::ScrollRect>(), e.get::<super::UiInputField>()));
    Some(snapshot_record(world, row, &record_id, |parent| world.get::<LocalTransform>(parent).map(|_| record_id(world, parent))).1)
}

pub(super) fn put<T: Component>(owner: &mut EntityWorldMut<'_>, value: Option<T>) {
    if let Some(value) = value { owner.insert(value); } else { owner.remove::<T>(); }
}

pub(crate) fn prepare_map_patch(world: &World, entity: Entity, before: &EntityRecord, after: &EntityRecord) -> Result<Option<Option<Tilemap>>, SceneFormatError> {
    if before.tilemap == after.tilemap { return Ok(None); }
    let convert_error = |reason: String| SceneFormatError::InvalidTilemap { entity: after.stable_id, reason };
    let Some(record) = &after.tilemap else { return Ok(Some(None)); };
    let target = record.to_component().map_err(convert_error)?;
    let Some(existing) = world.get::<Tilemap>(entity) else { return Ok(Some(Some(target))); };
    let mut edits = Vec::new();
    for (chunk_coord, existing_chunk) in existing.chunks() {
        let target_chunk = target.chunk(chunk_coord);
        for index in 0..=u8::MAX {
            let before = existing_chunk.tile_at(index);
            let after = target_chunk.and_then(|c| c.tile_at(index));
            if before != after && let Some(coord) = CellCoord::from_chunk_index(chunk_coord, index) {
                edits.push(TileCellEdit { coord, before: before.cloned(), after: after.cloned() });
            }
        }
    }
    for (chunk_coord, target_chunk) in target.chunks() {
        if existing.chunk(chunk_coord).is_some() { continue; }
        for (index, tile) in target_chunk.cells() {
            if let Some(coord) = CellCoord::from_chunk_index(chunk_coord, index) {
                edits.push(TileCellEdit { coord, before: None, after: Some(tile.clone()) });
            }
        }
    }
    let style_unchanged = existing.enabled == target.enabled
        && existing.sorting_layer == target.sorting_layer
        && existing.order_in_layer == target.order_in_layer
        && existing.color == target.color;
    if edits.is_empty() && style_unchanged { return Ok(None); }
    let mut map = existing.clone();
    if !edits.is_empty() {
        map.apply_patch(&edits).map_err(|error| convert_error(error.to_string()))?;
    }
    map.enabled = target.enabled;
    map.sorting_layer = target.sorting_layer;
    map.order_in_layer = target.order_in_layer;
    map.color = target.color;
    Ok(Some(Some(map)))
}

pub fn apply_record_patch(
    world: &mut World,
    entity: Entity,
    before: &EntityRecord,
    after: &EntityRecord,
    ids: &HashMap<u64, Entity>,
    tilemap: Option<Option<Tilemap>>,
) {
    let resolve = |id| ids.get(&id).copied();
    let stable = |id| resolve(id).map(|entity| (entity, id));
    let canvas = canvas_bindings::resolve(after, stable, |id| id);
    let drag_drop = super::drag_drop::resolve(after, stable, |id| id);
    let player = after.animation_player_2d.as_ref().filter(|_| before.animation_player_2d != after.animation_player_2d).map(|animation| {
        let mut player = animation.resolve(resolve);
        for binding in &animation.bindings {
            if let Some(&RuntimeAnimationTarget2D::Entity { entity, .. }) = player.bindings().get(&binding.slot)
                && let crate::AnimationTarget2D::Entity(stable_id) = binding.target
            {
                player.set_binding(binding.slot, Some(RuntimeAnimationTarget2D::Entity { entity, stable_id }));
            }
        }
        player
    });
    let director = after.timeline_director.as_ref().filter(|_| before.timeline_director != after.timeline_director).map(|cfg| {
        let mut director = cfg.resolve(resolve);
        for &(slot, stable_id) in &cfg.bindings {
            if let Some(&RuntimeAnimationTarget2D::Entity { entity, .. }) = director.bindings.get(&slot) {
                director.set_binding(slot, Some(RuntimeAnimationTarget2D::Entity { entity, stable_id }));
            }
        }
        director
    });
    let scripts_changed = before.scripts != after.scripts || before.scripts_next_slot_id != after.scripts_next_slot_id;
    let scripts = scripts_changed.then(|| after.resolve_scripts(|id| {
        resolve(id).map_or(ScriptEntityRef::Missing(id), |target| ScriptEntityRef::bind_stable(target, id))
    })).flatten();
    let link_changed = before.prefab_link != after.prefab_link || before.prefab_audio_tracked != after.prefab_audio_tracked;
    let link = link_changed.then(|| after.prefab_link.as_ref().map(|link| {
        let current = world.get::<PrefabInstanceNode>(entity).filter(|node| node.source == link.source);
        let registered = world.get_resource::<PrefabSourceRegistry>().and_then(|registry| registry.get(&link.source));
        let state = registered.map(|source| source.state.clone()).or_else(|| current.map(|node| node.source_state.clone())).unwrap_or(PrefabSourceState::MissingAsset);
        PrefabInstanceNode::from_link(link, resolve(link.instance_root_id).unwrap_or(Entity::PLACEHOLDER), state, after.prefab_audio_tracked)
    })).flatten();
    let material = (before.collider_material_3d != after.collider_material_3d).then(|| after.collider_material_3d.as_ref()
        .map(|binding| crate::physics_material_3d::resolve_binding(world, binding)));
    let mut owner = world.entity_mut(entity);
    macro_rules! component {
        ($field:ident) => { if before.$field != after.$field { put(&mut owner, after.$field.clone()); } };
    }
    component!(mesh_surface_shader);
    if before.name != after.name { owner.insert(SceneName(after.name.clone())); }
    if before.tag != after.tag { owner.insert(SceneTag(after.tag.clone())); }
    if before.active != after.active { owner.insert(SceneActive(after.active)); }
    if before.layer != after.layer { owner.insert(SceneLayer(after.layer)); }
    if before.is_static != after.is_static { owner.insert(SceneStatic(after.is_static)); }
    if before.sibling_index != after.sibling_index { owner.insert(SiblingIndex(after.sibling_index)); }
    if before.parent_id != after.parent_id { put(&mut owner, after.parent_id.and_then(resolve).map(ParentEntity)); }
    if (before.translation, before.rotation, before.scale) != (after.translation, after.rotation, after.scale) {
        if let Some(mut local) = owner.get_mut::<LocalTransform>() {
            (local.translation, local.rotation, local.scale) = (after.translation, after.rotation, after.scale);
        }
    }
    if before.mesh != after.mesh || before.static_mesh_3d != after.static_mesh_3d
        || before.mesh_textures != after.mesh_textures
    {
        let mut mesh = after.mesh.as_ref().map(materialize_mesh);
        let textures = after.mesh_textures.as_ref().filter(|textures| mesh.is_some() && !textures.is_empty());
        if let Some(mesh) = &mut mesh {
            let live = owner.get::<MeshRenderer>();
            if after.skinned_mesh_3d.is_some() || after.static_mesh_3d.is_some() {
                mesh.mesh_id = live.filter(|_| before.static_mesh_3d == after.static_mesh_3d)
                    .map_or(crate::skinning_3d::UNRESOLVED_MESH, |live| live.mesh_id);
            }
            if let Some(textures) = textures {
                for map in crate::MaterialMap::ALL {
                    let Some(reference) = textures.get_map(map) else { continue };
                    let matches = |refs: Option<&MeshTextureRefs>| refs.and_then(|refs| refs.get_map(map))
                        .is_some_and(|current| mesh_texture_identity(current) == mesh_texture_identity(reference));
                    // Runtime texture slots are meaningful only for the same authored source.
                    let retained = live.filter(|_| matches(before.mesh_textures.as_ref()) && matches(owner.get::<MeshTextureRefs>()));
                    map.set(mesh, retained.map_or(0, |live| map.layer(live)));
                }
            }
        }
        put(&mut owner, mesh);
        if before.static_mesh_3d != after.static_mesh_3d { crate::skinning_3d::invalidate_static_mesh(&mut owner); }
        component!(static_mesh_3d);
        if owner.get::<MeshTextureRefs>() != textures { put(&mut owner, textures.cloned()); }
    }
    component!(camera);
    if before.audio_source != after.audio_source {
        put(&mut owner, after.audio_source.as_ref().map(me_audio::AudioSource::from));
    }
    if before.audio_listener != after.audio_listener {
        put(&mut owner, after.audio_listener.map(me_audio::AudioListener::from));
    }
    component!(navmesh_surface_3d);
    component!(decal_projector);
    component!(reflection_probe);
    component!(water_surface_3d);
    component!(foliage_sway_3d);
    component!(instanced_foliage_3d);
    component!(advanced_pbr_3d);
    component!(morph_targets_3d);
    component!(humanoid_avatar_3d);
    if before.timeline_director != after.timeline_director {
        put(&mut owner, director);
    }
    if before.terrain_3d != after.terrain_3d {
        owner.remove::<crate::terrain_runtime::TerrainColliderSync3D>();
        put(&mut owner, after.terrain_3d.clone());
    }
    component!(baked_lightmap_3d);
    if before.behavior_tree_3d != after.behavior_tree_3d {
        owner.remove::<crate::BehaviorTreeRuntime3D>();
        put(&mut owner, after.behavior_tree_3d.clone());
    }
    if before.ai_perception_3d != after.ai_perception_3d {
        owner.remove::<crate::AiPerceptionRuntime3D>();
        put(&mut owner, after.ai_perception_3d.clone());
    }
    component!(ai_stimulus_3d);
    if before.vehicle_3d != after.vehicle_3d {
        owner.remove::<me_physics::VehicleRuntime3D>();
        put(&mut owner, after.vehicle_3d.clone());
    }
    if before.cloth_3d != after.cloth_3d {
        owner.remove::<(me_physics::ClothRuntime3D, crate::cloth_runtime::ClothSoftBodyPreviewSync3D, me_render::DynamicMesh3D)>();
        put(&mut owner, after.cloth_3d.clone());
    }
    if before.soft_body_3d != after.soft_body_3d {
        owner.remove::<(me_physics::SoftBodyRuntime3D, crate::cloth_runtime::ClothSoftBodyPreviewSync3D, me_render::DynamicMesh3D)>();
        put(&mut owner, after.soft_body_3d.clone());
    }
    component!(network_object_3d);
    component!(network_transform_3d);
    component!(render_target_layers_3d);
    if before.post_process_volume_3d != after.post_process_volume_3d {
        put(&mut owner, after.post_process_volume_3d.map(me_render::PostProcessVolume3D::from));
    }
    if before.navmesh_obstacle_3d.map(crate::prefab_diff::nav_obstacle::bits) != after.navmesh_obstacle_3d.map(crate::prefab_diff::nav_obstacle::bits) {
        put(&mut owner, after.navmesh_obstacle_3d);
    }
    if before.navmesh_link_3d.map(crate::prefab_diff::nav_link_bits) != after.navmesh_link_3d.map(crate::prefab_diff::nav_link_bits) {
        put(&mut owner, after.navmesh_link_3d);
    }
    if before.nav_agent_3d.map(crate::prefab_diff::nav_agent::bits) != after.nav_agent_3d.map(crate::prefab_diff::nav_agent::bits) {
        put(&mut owner, after.nav_agent_3d);
    }
    if before.nav_agent_3d.is_some() && after.nav_agent_3d.is_none() { owner.remove::<crate::NavAgentRuntime3D>(); }
    if before.camera_follow_2d != after.camera_follow_2d {
        put(&mut owner, after.camera_follow_2d.clone().map(|follow| camera_follow::resolve(follow, stable, |id| id)));
    }
    if before.virtual_camera_2d != after.virtual_camera_2d { put(&mut owner, after.virtual_camera_2d); }
    if before.virtual_camera_rig_2d != after.virtual_camera_rig_2d {
        put(&mut owner, after.virtual_camera_rig_2d.map(|rig| super::virtual_camera::resolve(rig, stable, |id| id)));
    }
    if before.camera_stack_2d != after.camera_stack_2d {
        put(&mut owner, after.camera_stack_2d.as_ref().map(|stack| camera_stack::resolve(stack, stable, |id| id)));
    }
    component!(shared_sprite_skeleton_2d);
    if before.sprite_skin_2d != after.sprite_skin_2d {
        put(&mut owner, after.sprite_skin_2d.as_ref().map(me_render::SpriteSkin2D::from));
    }
    if !crate::prefab_diff::sprite_bindings::same_ik(before.sprite_ik_2d.as_ref(), after.sprite_ik_2d.as_ref()) {
        put(&mut owner, after.sprite_ik_2d.as_ref().map(|ik| ik.resolve(stable, |id| id)));
    }
    component!(composite_collider_2d);
    if before.composite_member_2d != after.composite_member_2d {
        put(&mut owner, after.composite_member_2d.map(|member| composite_2d::resolve(member, stable, |id| id)));
    }
    if before.lod_group != after.lod_group {
        put(&mut owner, after.lod_group.as_ref().map(|group| lod_group::resolve(group, stable, |id| id)));
    }
    if before.dir_light != after.dir_light {
        put(&mut owner, after.dir_light.map(DirectionalLight::normalized_shadows));
    }
    if before.spot_light != after.spot_light { put(&mut owner, after.spot_light); }
    if before.point_light != after.point_light {
        put(&mut owner, after.point_light.as_ref().map(|l| PointLight { color: l.color, intensity: l.intensity, range: l.range }));
    }
    component!(sprite);
    component!(sprite_mask_2d);
    component!(trail_renderer_2d);
    component!(sorting_group);
    component!(rect_transform);
    if before.ui_canvas != after.ui_canvas {
        if let Some(canvas) = after.ui_canvas { owner.insert(canvas.into_components()); }
        else {
            owner.remove::<UiCanvas>();
            put(&mut owner, after.canvas_scaler);
        }
    } else if after.ui_canvas.is_none() && before.canvas_scaler != after.canvas_scaler {
        put::<CanvasScaler>(&mut owner, after.canvas_scaler);
    }
    component!(ui_image);
    component!(ui_raw_image);
    component!(canvas_renderer);
    component!(camera_target_texture);
    component!(ui_text);
    component!(ui_text_overflow);
    component!(ui_text_links);
    component!(localized_text);
    component!(ui_shadow);
    component!(ui_outline);
    component!(ui_button);
    component!(rigid_body_2d);
    component!(rigid_body_3d);
    component!(collider_3d);
    component!(physics_combine_3d);
    component!(collider_geometry_3d);
    component!(character_controller_3d);
    if let Some(material) = material { put(&mut owner, material); }
    let resolve_body = |binding| match binding {
        SerializedBodyBinding::Unassigned => RuntimeBodyBinding::Unassigned,
        SerializedBodyBinding::Missing(id) => RuntimeBodyBinding::Missing(id),
        SerializedBodyBinding::Entity(id) => resolve(id).map_or(RuntimeBodyBinding::Missing(id), |entity| RuntimeBodyBinding::Entity { entity, stable_id: id }),
    };
    if before.fixed_joint_2d != after.fixed_joint_2d
        || before.hinge_joint_2d != after.hinge_joint_2d
        || before.distance_joint_2d != after.distance_joint_2d
        || before.spring_joint_2d != after.spring_joint_2d
        || before.prismatic_joint_2d != after.prismatic_joint_2d
    {
        let joints = super::JointComponents::resolve(after, resolve_body);
        if before.fixed_joint_2d != after.fixed_joint_2d { put(&mut owner, joints.fixed); }
        if before.hinge_joint_2d != after.hinge_joint_2d { put(&mut owner, joints.hinge); }
        if before.distance_joint_2d != after.distance_joint_2d { put(&mut owner, joints.distance); }
        if before.spring_joint_2d != after.spring_joint_2d { put(&mut owner, joints.spring); }
        if before.prismatic_joint_2d != after.prismatic_joint_2d { put(&mut owner, joints.prismatic); }
        // Inserting a joint must not repair an unrelated missing host body.
        if after.rigid_body_2d.is_none() { owner.remove::<RigidBody2D>(); }
    }
    if before.fixed_joint_3d != after.fixed_joint_3d
        || before.hinge_joint_3d != after.hinge_joint_3d
        || before.distance_joint_3d != after.distance_joint_3d
        || before.spring_joint_3d != after.spring_joint_3d
        || before.prismatic_joint_3d != after.prismatic_joint_3d
        || before.configurable_joint_3d != after.configurable_joint_3d
    {
        let joints = super::JointComponents3D::resolve(after, resolve_body);
        if before.fixed_joint_3d != after.fixed_joint_3d { put(&mut owner, joints.fixed); }
        if before.hinge_joint_3d != after.hinge_joint_3d { put(&mut owner, joints.hinge); }
        if before.distance_joint_3d != after.distance_joint_3d { put(&mut owner, joints.distance); }
        if before.spring_joint_3d != after.spring_joint_3d { put(&mut owner, joints.spring); }
        if before.prismatic_joint_3d != after.prismatic_joint_3d { put(&mut owner, joints.prismatic); }
        if before.configurable_joint_3d != after.configurable_joint_3d { put(&mut owner, joints.configurable); }
        if after.rigid_body_3d.is_none() { owner.remove::<RigidBody3D>(); }
    }
    component!(sprite_shape_2d);
    if before.relative_joint_2d != after.relative_joint_2d {
        put(&mut owner, after.relative_joint_2d.map(|joint| joint.resolve(|id| {
            stable(id).map_or(me_physics::RelativeBodyBinding2D::Missing(id),
                |(entity, stable_id)| me_physics::RelativeBodyBinding2D::Entity { entity, stable_id })
        })));
    }
    component!(collider_2d);
    if before.buoyancy_effector_2d != after.buoyancy_effector_2d {
        put(&mut owner, after.buoyancy_effector_2d.map(me_physics::BuoyancyEffector2D::normalized));
    }
    if before.constant_force_2d != after.constant_force_2d {
        put(&mut owner, after.constant_force_2d.map(me_physics::ConstantForce2D::normalized));
    }
    if before.surface_effector_2d != after.surface_effector_2d {
        put(&mut owner, after.surface_effector_2d.map(me_physics::SurfaceEffector2D::normalized));
    }
    if before.area_directional_force_2d != after.area_directional_force_2d {
        put(&mut owner, after.area_directional_force_2d.map(me_physics::AreaDirectionalForce2D::normalized));
    }
    component!(tilemap_collider_2d);
    let before_paths = PhysicsMaterial2DPaths::from_record(before).unwrap_or_default();
    let after_paths = PhysicsMaterial2DPaths::from_record(after).unwrap_or_default();
    if before_paths != after_paths {
        let mut paths = owner.get::<PhysicsMaterial2DPaths>().cloned().unwrap_or_default();
        if before_paths.collider != after_paths.collider { paths.collider = after_paths.collider; }
        if before_paths.tilemap != after_paths.tilemap { paths.tilemap = after_paths.tilemap; }
        put(&mut owner, (!paths.collider.is_empty() || !paths.tilemap.is_empty()).then_some(paths));
    }
    component!(layout_group);
    component!(layout_element);
    component!(content_size_fitter);
    component!(aspect_ratio_fitter);
    if before.grid_2d != after.grid_2d { put(&mut owner, after.grid_2d.map(Grid2D::from)); }
    if let Some(tilemap) = tilemap {
        put(&mut owner, tilemap);
        if before.tilemap.as_ref().map(|map| map.light_mode) != after.tilemap.as_ref().map(|map| map.light_mode) {
            put::<LightMode2D>(&mut owner, after.tilemap.as_ref().map(|map| map.light_mode).filter(|mode| !mode.is_lit()));
        }
    }
    component!(ui_rect_mask_2d);
    component!(ui_mask);
    if before.ui_canvas_group != after.ui_canvas_group {
        put(&mut owner, after.ui_canvas_group.map(crate::CanvasGroup::normalized));
    }
    component!(ui_toggle_group);
    if !crate::prefab_diff::authoring_2d::same_platform(before, after) { put(&mut owner, super::one_way::authoring_value(after)); }
    if !crate::prefab_diff::authoring_2d::same_light(before, after) { put(&mut owner, after.light_2d.clone()); }
    component!(line_renderer_2d);
    component!(shadow_caster_2d);
    component!(particle_system_2d);
    component!(particle_system_3d);
    component!(particle_modules_3d);
    component!(rig_3d);
    component!(ragdoll_3d);
    canvas.apply_changes(&mut owner, before, after);
    drag_drop.apply_changes(&mut owner, before, after);
    if before.ui_safe_area != after.ui_safe_area { put(&mut owner, after.ui_safe_area); }
    if before.ui_tooltip != after.ui_tooltip { put(&mut owner, after.ui_tooltip.clone()); }
    if before.timeline_player != after.timeline_player {
        put(&mut owner, after.timeline_player.as_ref().map(|timeline| timeline.resolve()));
    }
    if before.animator_controller != after.animator_controller {
        put(&mut owner, after.animator_controller.as_ref().map(|graph| graph.resolve()));
    }
    if before.animation_player_2d != after.animation_player_2d { put(&mut owner, player); }
    if scripts_changed { put::<ScriptComponents>(&mut owner, scripts); }
    if link_changed { put(&mut owner, link); }
    if before.animator_controller != after.animator_controller {
        crate::skinning_3d::invalidate_skinning_instance(world, entity);
    }
}
