//! World-to-`SceneAsset` / `EntityRecord` snapshot capture and fingerprinting.

use super::{
    AnimationPlayer2D, AnimationRuntime2D, AspectRatioFitter, Camera3D, CanvasGroup, CanvasRendererSettings,
    CanvasScaler, Collider2D, Collider3D, CompositeCollider2D, CompositeMember2D, ConstantForce2D,
    ContentSizeFitter, DirectionalLight, EntityRecord, Grid2D, JointComponents, JointComponents3D,
    LineRenderer2D, LocalTransform, MeshRenderer, OneWayPlatform2D, ParentEntity, PhysicsMaterial2DPaths,
    PhysicsSettings2D, PhysicsSettings3D, PointLight, RectMask2D, RectTransform, RigidBody2D, RigidBody3D,
    RuntimeCanvasEntityBinding, SCENE_SCHEMA_VERSION, SceneActive, SceneAsset, SceneLayer, SceneName,
    SceneStatic, SceneTag, ScriptComponents, ScrollRect, SerializedDistanceJoint2D, SerializedFixedJoint2D, SerializedHingeJoint2D,
    SerializedLight2D, SerializedMeshRenderer, SerializedParticleSystem2D, SerializedParticleSystem3D,
    SerializedPointLight, SerializedPrismaticJoint2D, SerializedRelativeJoint2D, SerializedShadowCaster2D, SerializedSpringJoint2D, SerializedSpriteMask2D,
    SerializedSpriteShape2D, SerializedSpriteSkin2D, SerializedTilemap, SerializedTilemapCollider2D,
    SerializedUiCanvas, SharedSpriteSkeleton2D, SiblingIndex, SiblingOrdinal, SpriteRenderer, SpriteSkin2D,
    SurfaceEffector2D, Tilemap, UiButton, UiCanvas, UiDropdown, UiImage, UiInputField, UiLayoutElement,
    UiLayoutGroup, UiMask, UiNavigation, UiOutline, UiShadow, UiSlider, UiText, UiTextLinks, UiTextOverflow,
    UiToggle, UiToggleGroup, AreaDirectionalForce2D, BuoyancyEffector2D, assign_document_ids, camera_follow,
    camera_stack, canvas_bindings, composite_2d, drag_drop, font, joints_3d, lod_group, physics_material,
    record_id, sibling_sort_key, sprite_ik, virtual_camera, virtual_list,
};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;

pub(crate) type SceneRecordData = (
    Entity,
    Option<&'static SceneName>,
    Option<&'static SceneTag>,
    Option<&'static SceneActive>,
    Option<&'static SceneLayer>,
    Option<&'static SceneStatic>,
    Option<&'static ParentEntity>,
    Option<&'static LocalTransform>,
    Option<&'static MeshRenderer>,
    Option<&'static Camera3D>,
    Option<&'static DirectionalLight>,
    Option<&'static PointLight>,
    Option<&'static SiblingIndex>,
    Option<&'static SiblingOrdinal>,
    (Option<&'static SpriteRenderer>, Option<&'static RectTransform>, Option<&'static UiCanvas>, Option<&'static CanvasScaler>,
     Option<&'static UiImage>, Option<&'static UiText>, Option<&'static UiButton>, Option<&'static AnimationPlayer2D>, Option<&'static UiLayoutGroup>, Option<&'static UiLayoutElement>,
     Option<&'static RectMask2D>, Option<&'static ScrollRect>, Option<&'static UiInputField>),
);

/// Snapshot all live scene entities from `World` into a deterministic `SceneAsset`.
/// Uses ECS handle bits for Play/Stop and existing callers that rebind by those bits.
pub fn capture_scene_snapshot(world: &mut World, name: impl Into<String>) -> SceneAsset {
    let mut snapshot = capture_scene(world, name.into(), |_, entity| entity.to_bits());
    let has_id_bindings = snapshot.entities.iter().any(|record| record.prefab_link.is_some() || record.audio_source.is_some() || record.audio_listener.is_some() || joints_3d::has_joint(record) || record.fixed_joint_2d.is_some() || record.hinge_joint_2d.is_some() || record.distance_joint_2d.is_some() || record.spring_joint_2d.is_some() || record.prismatic_joint_2d.is_some() || record.relative_joint_2d.is_some() || record.sprite_skin_2d.is_some() || record.sprite_ik_2d.is_some() || record.camera_follow_2d.is_some() || record.camera_stack_2d.is_some() || record.virtual_camera_rig_2d.is_some()
        || record.particle_system_2d.as_ref().is_some_and(|particle| particle.trigger_only || !particle.sub_emitters.is_empty()));
    let has_id_bindings = has_id_bindings || snapshot.entities.iter().any(|record| record.ui_event_trigger.is_some() || record.ui_virtual_list.is_some() || record.ui_scrollbar.is_some() || record.ui_progress_bar.is_some() || drag_drop::has_components(record) || record.lod_group.is_some() || record.composite_collider_2d.is_some() || record.composite_member_2d.is_some() || record.navmesh_link_3d.is_some());
    let preserve_document_ids = has_id_bindings || snapshot.entities.iter().any(|record| record.has_scripts() || record.buoyancy_effector_2d.is_some() || record.one_way_platform_2d.is_some());
    if preserve_document_ids { assign_document_ids(world); }
    if preserve_document_ids || snapshot.physics_3d != PhysicsSettings3D::default()
        || snapshot.entities.iter().any(|record| record.rigid_body_3d.is_some() || record.collider_3d.is_some() || record.ui_mask.is_some()
            || record.sprite_mask_2d.is_some() || record.sprite.as_ref().is_some_and(|sprite| sprite.mask_interaction != me_render::SpriteMaskInteraction::None))
    {
        for record in &mut snapshot.entities {
            let entity = Entity::from_bits(record.stable_id);
            record.snapshot_record_id = crate::record_keys::scene_record_id(world, entity).filter(|&id| id != record.stable_id);
        }
    }
    snapshot
}

/// Capture a document for saving. Retains IDs from the loaded file and assigns IDs to new records.
pub fn capture_scene_document(world: &mut World, name: impl Into<String>) -> SceneAsset {
    assign_document_ids(world);
    capture_scene(world, name.into(), record_id)
}

/// Compare authored state within this process, including sparse script slot IDs.
/// Do not apply save-time migrations or path canonicalization to either side.
/// This is not a disk revision and need not be stable across engine versions.
pub fn document_fingerprint(scene: &SceneAsset) -> Option<blake3::Hash> {
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(scene).ok()?;
    Some(blake3::hash(&bytes))
}

/// A history check must never allocate IDs or rebind live references. A new,
/// unidentified entity cannot match a document that was loaded or saved.
pub fn live_document_fingerprint(world: &mut World, name: &str) -> Option<blake3::Hash> {
    let mut missing = world.query_filtered::<(), (With<LocalTransform>, Without<me_ecs::SceneRecordId>, Without<crate::TransientSceneEntity>)>();
    if missing.iter(world).next().is_some() { return None; }
    document_fingerprint(&capture_scene(world, name.to_owned(), record_id))
}

pub(crate) fn capture_scene(world: &mut World, name: String, id_of: impl Fn(&World, Entity) -> u64) -> SceneAsset {
    let mut order: Vec<_> = world.query_filtered::<(Entity, Option<&SiblingIndex>, Option<&SiblingOrdinal>), (With<LocalTransform>, Without<crate::TransientSceneEntity>)>()
        .iter(world).map(|(e, s, o)| (sibling_sort_key(e, s, o), e)).collect();
    me_base::sort::sort_unstable_by_key(&mut order, |(key, _)| *key);
    let mut query = world.query_filtered::<SceneRecordData, (With<LocalTransform>, Without<crate::TransientSceneEntity>)>();
    let live_parent = |parent| authored_scene_entity(world, parent).then(|| id_of(world, parent));
    let mut entities: Vec<_> = order.into_iter().filter_map(|(_, e)| query.get(world, e).ok().map(|row| snapshot_record(world, row, &id_of, live_parent).1)).collect();
    let mirrors: std::collections::HashSet<_> = canvas_bindings::password_text_mirrors(&entities).collect();
    if !mirrors.is_empty() {
        for record in &mut entities {
            if mirrors.contains(&record.stable_id) && let Some(text) = record.ui_text.as_mut() {
                text.text.clear();
            }
        }
    }
    SceneAsset {
        schema_version: SCENE_SCHEMA_VERSION,
        name,
        physics_2d: world.get_resource::<PhysicsSettings2D>().copied().unwrap_or_default(),
        physics_3d: world.get_resource::<PhysicsSettings3D>().copied().unwrap_or_default(),
        audio_startup_snapshot: world.get_resource::<crate::SceneStartupSnapshot>().map(|snapshot| snapshot.0),
        entities,
    }
}

pub(crate) fn authored_scene_entity(world: &World, entity: Entity) -> bool {
    world.get::<LocalTransform>(entity).is_some() && world.get::<crate::TransientSceneEntity>(entity).is_none()
}

pub fn capture_entity_record(world: &mut World, entity: Entity) -> Option<EntityRecord> {
    let mut query = world.query_filtered::<SceneRecordData, Without<crate::TransientSceneEntity>>();
    let row = query.get(world, entity).ok()?;
    // Delete transactions retain the raw parent handle so Undo can rebind a removed hierarchy.
    Some(snapshot_record(world, row, &|_, entity| entity.to_bits(), |parent| Some(parent.to_bits())).1)
}

/// Capture only the selected records. Keep snapshot handles for references and document IDs for prefab links.
pub(crate) fn capture_selection_records(world: &mut World, order: &[Entity]) -> Option<Vec<EntityRecord>> {
    assign_document_ids(world);
    let mut query = world.query_filtered::<SceneRecordData, Without<crate::TransientSceneEntity>>();
    order.iter().map(|&entity| {
        let row = query.get(world, entity).ok()?;
        let mut record = snapshot_record(world, row, &|_, e| e.to_bits(), |p| authored_scene_entity(world, p).then(|| p.to_bits())).1;
        record.snapshot_record_id = Some(record_id(world, entity)).filter(|&id| id != record.stable_id);
        Some(record)
    }).collect()
}

pub(crate) fn snapshot_record(world: &World, row: <SceneRecordData as QueryData>::Item<'_, '_>, id_of: &impl Fn(&World, Entity) -> u64,
    parent_id_of: impl Fn(Entity) -> Option<u64>) -> ((u32, usize, u32), EntityRecord) {
    let (e, sname, stag, sact, slay, sstat, parent, local, mesh, cam, dlight, plight, sibling, ordinal, canvas_components) = row;
    let (sprite, rect, canvas, scaler, image, text, button, animation, layout_group, layout_element, mask, scroll, input) = canvas_components;
    let key = sibling_sort_key(e, sibling, ordinal);
    let local = local.copied().unwrap_or_default();
    let target_id = |entity| authored_scene_entity(world, entity).then(|| id_of(world, entity));
    let control_binding = |binding: RuntimeCanvasEntityBinding| binding.serialize_with(target_id);
    let joints = JointComponents::capture(world, e);
    let joints_3d = JointComponents3D::capture(world, e);
    let skinned_mesh_3d = world.get::<me_render::SkinnedMesh3D>(e).map(Into::into);
    let mesh_textures = mesh.and_then(|_| world.get::<crate::MeshTextureRefs>(e)).filter(|refs| !refs.is_empty());
    let static_mesh_3d = mesh.filter(|_| skinned_mesh_3d.is_none()).and_then(|_| world.get::<crate::skinning_3d::StaticMesh3D>(e)).cloned();
    let material_paths = world.get::<PhysicsMaterial2DPaths>(e);
    let mut record = EntityRecord {
        trail_renderer_2d: world.get::<me_render::TrailRenderer2D>(e).cloned(),
        line_renderer_2d: world.get::<LineRenderer2D>(e).cloned(),
        sorting_group: world.get::<me_render::SortingGroup>(e).cloned(),
        shared_sprite_skeleton_2d: world.get::<SharedSpriteSkeleton2D>(e).cloned(),
        stable_id: id_of(world, e),
        name: sname.map(|s| s.0.clone()).unwrap_or_else(|| format!("Entity_{}", e.index_u32())),
        tag: stag.map(|t| t.0.clone()).unwrap_or_default(),
        active: sact.map(|a| a.0).unwrap_or(true),
        layer: slay.map(|l| l.0).unwrap_or(0),
        is_static: sstat.map(|s| s.0).unwrap_or(false),
        parent_id: parent.and_then(|p| parent_id_of(p.0)),
        sibling_index: key.0,
        translation: local.translation,
        rotation: local.rotation,
        scale: local.scale,
        mesh: mesh.map(|mesh| {
            let mut record = SerializedMeshRenderer::from(mesh);
            if let Some(rt) = world.get::<crate::lightmap_bake::BakedLightmapRuntimeMesh3D>(e) {
                record.mesh_id = rt.original_mesh_id;
            }
            if let Some(refs) = mesh_textures {
                refs.clear_serialized_layers(&mut record);
            }
            if skinned_mesh_3d.is_some() || static_mesh_3d.is_some()
                || (record.mesh_id >= 6 && stag.is_some_and(|tag| tag.0 == "ImportedGLB")) {
                record.mesh_id = crate::skinning_3d::UNRESOLVED_MESH;
            }
            record
        }),
        camera: cam.copied(),
        camera_follow_2d: world.get::<me_render::CameraFollow2D>(e).cloned().map(|follow| camera_follow::capture(follow, target_id)),
        audio_source: world.get::<me_audio::AudioSource>(e).map(Into::into),
        audio_listener: world.get::<me_audio::AudioListener>(e).copied().map(Into::into),
        dir_light: dlight.copied().map(DirectionalLight::normalized_shadows),
        spot_light: world.get::<me_render::SpotLight>(e).copied(),
        point_light: plight.map(|l| SerializedPointLight {
            color: l.color,
            intensity: l.intensity,
            range: l.range,
        }),
        sprite: sprite.cloned(),
        rect_transform: rect.copied().map(RectTransform::normalized),
        ui_canvas: canvas.map(|c| SerializedUiCanvas::from_components(*c, scaler.copied().unwrap_or_default(), target_id)),
        canvas_scaler: scaler.copied().filter(|_| canvas.is_none()),
        canvas_renderer: world.get::<CanvasRendererSettings>(e).copied(),
        ui_image: image.cloned().map(UiImage::normalized),
        ui_raw_image: world.get::<crate::UiRawImage>(e).cloned(),
        relative_joint_2d: joints.relative.map(|joint| SerializedRelativeJoint2D::capture(joint, target_id)),
        ui_text: text.cloned().map(|text| font::normalize_ui_text_fonts(text).normalized_sdf()),
        ui_text_overflow: UiTextOverflow::canonical(world.get::<UiTextOverflow>(e).copied()),
        ui_shadow: world.get::<UiShadow>(e).copied(),
        ui_outline: world.get::<UiOutline>(e).copied(),
        ui_button: button.cloned(),
        rigid_body_2d: world.get::<RigidBody2D>(e).copied(),
        collider_2d: world.get::<Collider2D>(e).cloned(),
        area_directional_force_2d: world.get::<AreaDirectionalForce2D>(e).map(|value| value.normalized()),
        tilemap_collider_2d: world.get::<SerializedTilemapCollider2D>(e).copied(),
        animation_player_2d: animation.map(|player| player.serialize_with(target_id)),
        timeline_player: world.get::<me_anim::TimelinePlayer>(e).map(Into::into),
        animator_controller: world.get::<me_anim::AnimatorController>(e).map(Into::into),
        layout_group: layout_group.copied(),
        layout_element: layout_element.copied(),
        content_size_fitter: world.get::<ContentSizeFitter>(e).copied(),
        aspect_ratio_fitter: world.get::<AspectRatioFitter>(e).copied(),
        grid_2d: world.get::<Grid2D>(e).copied().map(Into::into),
        tilemap: world.get::<Tilemap>(e).map(|map| SerializedTilemap {
            light_mode: world.get::<me_render::LightMode2D>(e).copied().unwrap_or_default(), ..map.into()
        }),
        ui_rect_mask_2d: mask.copied(),
        ui_virtual_list: virtual_list::capture(world, e, control_binding),
        ui_event_trigger: world.get::<crate::UiEventTrigger>(e).cloned().map(|trigger| trigger.map_targets(control_binding)),
        navmesh_surface_3d: world.get::<crate::NavMeshSurface3D>(e).cloned(),
        navmesh_link_3d: world.get::<crate::NavMeshLink3D>(e).copied(),
        navmesh_obstacle_3d: world.get::<crate::NavMeshObstacle3D>(e).copied(),
        decal_projector: world.get::<me_render::DecalProjector>(e).map(super::decals::normalized),
        reflection_probe: world.get::<me_render::ReflectionProbe3D>(e).map(me_render::ReflectionProbe3D::normalized),
        water_surface_3d: world.get::<me_render::WaterSurface3D>(e).copied(),
        foliage_sway_3d: world.get::<me_render::FoliageSway3D>(e).copied(),
        instanced_foliage_3d: world.get::<me_render::InstancedFoliage3D>(e).cloned(),
        advanced_pbr_3d: world.get::<me_render::AdvancedPbr3D>(e).copied(),
        morph_targets_3d: world.get::<me_anim::MorphTargets3D>(e).cloned(),
        humanoid_avatar_3d: world.get::<crate::HumanoidAvatar3D>(e).cloned(),
        timeline_director: world.get::<crate::TimelineDirector>(e).map(|d| d.serialize_with(target_id)),
        terrain_3d: world.get::<me_render::Terrain3D>(e).cloned(),
        baked_lightmap_3d: world.get::<me_render::BakedLightmap3D>(e).copied(),
        behavior_tree_3d: world.get::<crate::BehaviorTreeAgent3D>(e).cloned(),
        ai_perception_3d: world.get::<crate::AiPerception3D>(e).cloned(),
        ai_stimulus_3d: world.get::<crate::AiStimulusSource3D>(e).cloned(),
        vehicle_3d: world.get::<me_physics::Vehicle3D>(e).cloned(),
        cloth_3d: world.get::<me_physics::Cloth3D>(e).cloned(),
        soft_body_3d: world.get::<me_physics::SoftBody3D>(e).cloned(),
        network_object_3d: world.get::<crate::NetworkObject3D>(e).cloned(),
        network_transform_3d: world.get::<crate::NetworkTransform3D>(e).cloned(),
        render_target_layers_3d: world.get::<me_render::RenderTargetLayers3D>(e).copied(),
        post_process_volume_3d: world.get::<me_render::PostProcessVolume3D>(e).map(super::SerializedPostProcessVolume3D::from),
        one_way_platform_2d: world.get::<OneWayPlatform2D>(e).copied(),
        one_way_platform_2d_source: None,
        nav_agent_3d: world.get::<crate::NavAgent3D>(e).copied(),
        surface_effector_2d: world.get::<SurfaceEffector2D>(e).map(|value| value.normalized()),
        constant_force_2d: world.get::<ConstantForce2D>(e).map(|value| value.normalized()),
        buoyancy_effector_2d: world.get::<BuoyancyEffector2D>(e).map(|value| value.normalized()),
        ui_scroll_rect: scroll.copied().map(|scroll| scroll.map_bindings(control_binding)),
        ui_scrollbar: world.get::<crate::UiScrollbar>(e).copied().map(|bar| bar.map_bindings(control_binding)),
        ui_progress_bar: world.get::<crate::UiProgressBar>(e).cloned().map(|bar| bar.map_bindings(control_binding)),
        ui_input_field: input.cloned().map(|input| input.map_bindings(control_binding)),
        ui_navigation: world.get::<UiNavigation>(e).map(|nav| nav.map_bindings(control_binding)),
        scripts: Vec::new(),
        scripts_next_slot_id: None,
        light_2d: world.get::<SerializedLight2D>(e).cloned(),
        shadow_caster_2d: world.get::<SerializedShadowCaster2D>(e).cloned(),
        particle_system_2d: world.get::<SerializedParticleSystem2D>(e).cloned(),
        particle_system_3d: world.get::<SerializedParticleSystem3D>(e).cloned(),
        particle_modules_3d: world.get::<me_vfx::SerializedParticleModules3D>(e).cloned(),
        rig_3d: world.get::<crate::SerializedRig3D>(e).cloned(),
        ragdoll_3d: super::ragdoll_3d::capture(world, e),
        ui_slider: world.get::<UiSlider>(e).cloned().map(|slider| slider.map_bindings(control_binding)),
        ui_toggle: world.get::<UiToggle>(e).cloned().map(|toggle| toggle.map_bindings(control_binding)),
        ui_toggle_group: world.get::<UiToggleGroup>(e).copied(),
        ui_safe_area: world.get::<crate::UiSafeArea>(e).copied(),
        ui_tooltip: world.get::<crate::UiTooltipTrigger>(e).cloned(),
        ui_drag_source: world.get::<crate::UiDragSource>(e).cloned().map(|source| source.map_bindings(control_binding)),
        ui_drop_zone: world.get::<crate::UiDropZone>(e).cloned().map(|zone| zone.map_bindings(control_binding)),
        ui_dropdown: world.get::<UiDropdown>(e).cloned().map(|dropdown| dropdown.map_bindings(control_binding)),
        ui_canvas_group: world.get::<CanvasGroup>(e).copied().map(CanvasGroup::normalized),
        fixed_joint_2d: joints.fixed.map(|joint| SerializedFixedJoint2D::capture(joint, target_id)),
        hinge_joint_2d: joints.hinge.map(|joint| SerializedHingeJoint2D::capture(joint, target_id)),
        distance_joint_2d: joints.distance.map(|joint| SerializedDistanceJoint2D::capture(joint, target_id)),
        spring_joint_2d: joints.spring.map(|joint| SerializedSpringJoint2D::capture(joint, target_id)),
        prismatic_joint_2d: joints.prismatic.map(|joint| SerializedPrismaticJoint2D::capture(joint, target_id)),
        skinned_mesh_3d,
        static_mesh_3d,
        sprite_skin_2d: world.get::<SpriteSkin2D>(e).map(SerializedSpriteSkin2D::from),
        sprite_ik_2d: sprite_ik::capture(world, e, target_id),
        rigid_body_3d: world.get::<RigidBody3D>(e).copied(),
        collider_3d: world.get::<Collider3D>(e).copied(),
        collider_geometry_3d: world.get::<me_physics::ColliderGeometry3D>(e).cloned(),
        character_controller_3d: world.get::<me_physics::CharacterController3D>(e).copied(),
        collider_material_3d: world.get::<Collider3D>(e).and_then(|_| world.get::<me_physics::ColliderMaterial3D>(e)).cloned(),
        physics_combine_3d: world.get::<Collider3D>(e).and_then(|_| world.get::<me_physics::PhysicsCombine3D>(e)).copied(),
        fixed_joint_3d: joints_3d.fixed.map(|joint| joints_3d::capture_fixed(joint, target_id)),
        hinge_joint_3d: joints_3d.hinge.map(|joint| joints_3d::capture_hinge(joint, target_id)),
        distance_joint_3d: joints_3d.distance.map(|joint| joints_3d::capture_distance(joint, target_id)),
        spring_joint_3d: joints_3d.spring.map(|joint| joints_3d::capture_spring(joint, target_id)),
        prismatic_joint_3d: joints_3d.prismatic.map(|joint| joints_3d::capture_prismatic(joint, target_id)),
        configurable_joint_3d: joints_3d.configurable.map(|joint| joints_3d::capture_configurable(joint, target_id)),
        sprite_shape_2d: world.get::<SerializedSpriteShape2D>(e).cloned(),
        snapshot_record_id: None,
        prefab_link: world.get::<crate::PrefabInstanceNode>(e).map(crate::PrefabInstanceNode::serialized_link),
        mesh_textures: mesh_textures.cloned(),
        mesh_surface_shader: world.get::<crate::MeshSurfaceShaderRef>(e).cloned(),
        collider_2d_material_path: material_paths.map(|paths| paths.collider.clone()).unwrap_or_default(),
        tilemap_collider_2d_material_path: material_paths.map(|paths| paths.tilemap.clone()).unwrap_or_default(),
        prefab_audio_tracked: world.get::<crate::PrefabInstanceNode>(e).is_some_and(|node| node.audio_tracked),
        ui_mask: world.get::<UiMask>(e).copied(),
        sprite_mask_2d: world.get::<SerializedSpriteMask2D>(e).cloned(),
        ui_text_links: world.get::<UiTextLinks>(e).cloned(),
        localized_text: world.get::<crate::LocalizedTextBinding>(e).cloned(),
        camera_target_texture: world.get::<crate::CameraTargetTexture>(e).cloned(),
        lod_group: world.get::<me_render::LodGroup>(e).map(|group| lod_group::capture(world, group, target_id)),
        composite_collider_2d: world.get::<CompositeCollider2D>(e).copied(),
        composite_member_2d: world.get::<CompositeMember2D>(e).map(|member| composite_2d::capture(world, *member, target_id)),
        virtual_camera_2d: world.get::<me_render::VirtualCamera2D>(e).copied(),
        virtual_camera_rig_2d: world.get::<me_render::VirtualCameraRig2D>(e).map(|rig| virtual_camera::capture(world, rig, target_id)),
        camera_stack_2d: world.get::<me_render::CameraStack2D>(e).map(|stack| camera_stack::capture(world, stack, target_id)),
    };
    physics_material::normalize(&mut record);
    if let Some(scripts) = world.get::<ScriptComponents>(e) { record.capture_scripts(scripts, target_id); }
    if let Some(runtime) = world.get_resource::<AnimationRuntime2D>() { runtime.capture_authored_channels(e, &mut record); }
    (key, record)
}
