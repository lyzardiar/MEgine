//! Frozen entity layouts from Canvas effects through polygon colliders (MSCENE31–35).

use super::common::AudioSourceV51;
use super::v9::GridV9;
#[cfg(test)]
use super::particle_v44::ParticleV44;
use super::v22::ImageV22;
use super::v14::particle_v23::{ParticleCollisionV31, ParticleV23};

use super::v33::TextV33;
use super::v6::{ColliderV6, RigidBodyV6};
use crate::format::*;
use super::v11::SlotV11;
use rkyv::{Archive, Deserialize, Serialize, rancor::Error};

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(Default))]
struct EntityV31<M, P, C> {
    stable_id: u64,
    name: String,
    tag: String,
    active: bool,
    layer: u8,
    is_static: bool,
    parent_id: Option<u64>,
    sibling_index: u32,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    mesh: Option<SerializedMeshRenderer>,
    camera: Option<SerializedCamera3D>,
    dir_light: Option<super::common::DirLightRecord>,
    point_light: Option<SerializedPointLight>,
    sprite: Option<super::v25::SpriteV25>,
    rect_transform: Option<SerializedRectTransform>,
    ui_canvas: Option<SerializedUiCanvas>,
    /// Standalone scaler. Scalers on Canvas roots are stored in `ui_canvas`.
    canvas_scaler: Option<CanvasScaler>,
    ui_image: Option<ImageV22>,
    ui_text: Option<TextV33>,
    ui_shadow: Option<super::v107_types::UiShadowV107>,
    ui_outline: Option<UiOutline>,
    ui_button: Option<super::canvas_sprite_swap::ButtonV52>,
    rigid_body_2d: Option<RigidBodyV6>,
    collider_2d: C,
    tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    animation_player_2d: Option<SerializedAnimationPlayer2D>,
    layout_group: Option<UiLayoutGroup>,
    layout_element: Option<UiLayoutElement>,
    grid_2d: Option<GridV9>,
    tilemap: Option<SerializedTilemap>,
    ui_rect_mask_2d: Option<SerializedRectMask2D>,
    ui_scroll_rect: Option<SerializedScrollRect>,
    ui_input_field: Option<crate::format::legacy::input_field_v84::InputFieldV84>,
    ui_navigation: Option<SerializedUiNavigation>,
    scripts: Vec<SlotV11>,
    /// Omitted if the next ID can be inferred from the surviving slots.
    scripts_next_slot_id: Option<u32>,
    light_2d: Option<super::v107_types::Light2DV107>,
    shadow_caster_2d: Option<SerializedShadowCaster2D>,
    particle_system_2d: Option<P>,
    content_size_fitter: Option<ContentSizeFitter>,
    ui_slider: Option<SerializedUiSlider>,
    ui_toggle: Option<super::canvas_sprite_swap::ToggleV52>,
    ui_toggle_group: Option<UiToggleGroup>,
    ui_dropdown: Option<super::DropdownBeforeLocalization>,
    ui_canvas_group: Option<SerializedCanvasGroup>,
    fixed_joint_2d: Option<SerializedFixedJoint2D>,
    hinge_joint_2d: Option<SerializedHingeJoint2D>,
    skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
    sprite_skin_2d: Option<super::SpriteSkinV49>,
    camera_follow_2d: Option<crate::format::legacy::CameraFollowV72>,
    rigid_body_3d: Option<RigidBody3D>,
    collider_3d: Option<Collider3D>,
    fixed_joint_3d: Option<SerializedFixedJoint3D>,
    hinge_joint_3d: Option<SerializedHingeJoint3D>,
    audio_source: Option<AudioSourceV51>,
    audio_listener: Option<super::common::AudioListenerUnit>,
    /// Authored ID for an in-memory snapshot keyed by ECS handles.
    #[doc(hidden)]
    #[rkyv(with = rkyv::with::Skip)]
    snapshot_record_id: Option<u64>,
    prefab_link: Option<crate::SerializedPrefabLink>,
    // MSCENE31 had no mask field. Unit adds no archived bytes.
    ui_mask: M,
}

#[derive(Archive, Deserialize, Serialize)]
struct SceneV31<M, P = ParticleV23, C = Option<ColliderV6>> {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<EntityV31<M, P, C>>,
}

pub(in crate::format) fn decode_bin_v31_canvas(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV31<()>, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if scene.schema_version != 31 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    let encoded = rkyv::to_bytes::<Error>(&scene).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if encoded.as_slice() != payload { return Err(SceneFormatError::Binary("invalid MSCENE31 Canvas layout".into())); }
    Ok(into_current(scene, |()| None))
}

pub(in crate::format) fn decode_bin_v32(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV31<Option<SerializedUiMask>>, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if scene.schema_version != 32 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(into_current(scene, |mask| mask))
}

pub(in crate::format) fn decode_bin_v33(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV31<Option<SerializedUiMask>, ParticleV23<ParticleCollisionV31>>, Error>(payload)
        .map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    if scene.schema_version != 33 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(into_current(scene, |mask| mask))
}

#[cfg(test)]
#[test]
fn pre_polygon_v34_preserves_collider_fields_and_subemitter_ids() {
    use me_vfx::{ParticleSubEmitterSlot2D as Slot, ParticleSubEmitterTarget2D as Target};
    let bytes = include_bytes!("../../../../me-scene/tests/fixtures/polygon-collider-fields-v33.mscene.bin");
    let bytes = &bytes[8..];
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    aligned.extend_from_slice(bytes);
    let old = rkyv::from_bytes::<SceneV31<Option<SerializedUiMask>, ParticleV23<ParticleCollisionV31>>, Error>(&aligned).unwrap();
    let expected = crate::format::decode_scene_bin(include_bytes!("../../../../me-scene/tests/fixtures/polygon-collider-fields-v33.mscene.bin")).unwrap();
    let mut particle = ParticleV44::default();
    particle.sub_emitters.on_collision = Some(Slot { target: Target::Entity(2), count: 5 });
    let entities = old.entities.into_iter().enumerate().map(|(index, entity)| EntityV31 {
        stable_id: entity.stable_id, collider_2d: entity.collider_2d,
        particle_system_2d: match index { 0 => Some(particle.clone()), 1 => Some(ParticleV44 { trigger_only: true, ..Default::default() }), _ => None },
        ..Default::default()
    }).collect();
    let old = SceneV31::<Option<SerializedUiMask>, _> { schema_version: 34, entities, name: "pre-polygon".into(), physics_2d: old.physics_2d, physics_3d: old.physics_3d };
    let mut bytes = b"MSCENE34".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<Error>(&old).unwrap());
    let upgraded = crate::format::decode_scene_bin(&bytes).unwrap();
    assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
    for (actual, expected) in upgraded.entities.iter().zip(expected.entities) { assert_eq!(actual.collider_2d, expected.collider_2d); }
    assert_eq!(upgraded.entities[0].particle_system_2d.as_ref(), Some(&SerializedParticleSystem2D::from(particle)));
    assert!(upgraded.entities[1].particle_system_2d.as_ref().unwrap().trigger_only);
    assert!(upgraded.entities.iter().all(|record| record.sprite_mask_2d.is_none()));
}

fn into_current<M, P: Into<SerializedParticleSystem2D>>(scene: SceneV31<M, P>, mask: impl Fn(M) -> Option<SerializedUiMask>) -> SceneAsset {
    into_current_with_colliders(scene, mask, |collider| collider.map(Into::into))
}

fn into_current_with_colliders<M, P: Into<SerializedParticleSystem2D>, C>(scene: SceneV31<M, P, C>, mask: impl Fn(M) -> Option<SerializedUiMask>,
    collider: impl Fn(C) -> Option<Collider2D>) -> SceneAsset {
    SceneAsset {
        schema_version: scene.schema_version, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d, audio_startup_snapshot: None,
        entities: scene.entities.into_iter().map(|row| EntityRecord { line_renderer_2d: None, trail_renderer_2d: None, particle_system_3d: None, sorting_group: None, shared_sprite_skeleton_2d: None, virtual_camera_2d: None, virtual_camera_rig_2d: None, area_directional_force_2d: None,
            stable_id: row.stable_id,
            name: row.name,
            tag: row.tag,
            active: row.active,
            layer: row.layer,
            is_static: row.is_static,
            parent_id: row.parent_id,
            sibling_index: row.sibling_index,
            translation: row.translation,
            rotation: row.rotation,
            scale: row.scale,
            mesh: row.mesh,
            camera: row.camera,
            dir_light: row.dir_light.map(Into::into),
            spot_light: None, point_light: row.point_light,
            sprite: row.sprite.map(Into::into),
            rect_transform: row.rect_transform,
            ui_canvas: row.ui_canvas,
            canvas_scaler: row.canvas_scaler,
            ui_image: row.ui_image.map(Into::into),
            ui_text: row.ui_text.map(Into::into),
            ui_button: row.ui_button.map(Into::into),
            rigid_body_2d: row.rigid_body_2d.map(Into::into),
            collider_2d: collider(row.collider_2d),
            tilemap_collider_2d: row.tilemap_collider_2d,
            animation_player_2d: row.animation_player_2d,
            layout_group: row.layout_group,
            layout_element: row.layout_element,
            grid_2d: row.grid_2d.map(Into::into),
            tilemap: row.tilemap,
            ui_rect_mask_2d: row.ui_rect_mask_2d,
            ui_scroll_rect: row.ui_scroll_rect,
            ui_scrollbar: None, aspect_ratio_fitter: None, lod_group: None, ui_text_overflow: None, composite_collider_2d: None, composite_member_2d: None,
            ui_input_field: row.ui_input_field.map(Into::into),
            ui_navigation: row.ui_navigation,
            scripts: row.scripts.into_iter().map(Into::into).collect(),
            scripts_next_slot_id: row.scripts_next_slot_id,
            light_2d: row.light_2d.map(Into::into),
            shadow_caster_2d: row.shadow_caster_2d,
            particle_system_2d: row.particle_system_2d.map(Into::into),
            content_size_fitter: row.content_size_fitter,
            ui_slider: row.ui_slider,
            ui_toggle: row.ui_toggle.map(Into::into),
            ui_toggle_group: row.ui_toggle_group,
            ui_dropdown: row.ui_dropdown.map(Into::into),
            ui_canvas_group: row.ui_canvas_group,
            fixed_joint_2d: row.fixed_joint_2d,
            hinge_joint_2d: row.hinge_joint_2d,
            skinned_mesh_3d: row.skinned_mesh_3d,
            sprite_skin_2d: row.sprite_skin_2d.map(Into::into),
            camera_follow_2d: row.camera_follow_2d.map(Into::into),
            rigid_body_3d: row.rigid_body_3d,
            collider_3d: row.collider_3d,
            fixed_joint_3d: row.fixed_joint_3d,
            hinge_joint_3d: row.hinge_joint_3d,
            audio_source: row.audio_source.map(Into::into),
            audio_listener: row.audio_listener.map(Into::into),
            snapshot_record_id: row.snapshot_record_id,
            prefab_link: row.prefab_link,
            ui_shadow: row.ui_shadow.map(Into::into),
            ui_outline: row.ui_outline,
            ui_mask: mask(row.ui_mask),
            sprite_mask_2d: None,
            ui_text_links: None, localized_text: None, camera_target_texture: None, ui_drag_source: None, ui_drop_zone: None, ui_virtual_list: None,
            sprite_ik_2d: None, navmesh_surface_3d: None, nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None, constant_force_2d: None, relative_joint_2d: None, buoyancy_effector_2d: None, sprite_shape_2d: None, navmesh_link_3d: None, one_way_platform_2d: None, one_way_platform_2d_source: None,
            timeline_player: None, animator_controller: None, collider_material_3d: None, static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
            collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None, rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None, water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None, ui_safe_area: None, ui_tooltip: None, physics_combine_3d: None, render_target_layers_3d: None, post_process_volume_3d: None, distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None, distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None, configurable_joint_3d: None,
            collider_2d_material_path: String::new(), tilemap_collider_2d_material_path: String::new(),
            canvas_renderer: None,
            camera_stack_2d: None,
        }).collect(),
    }
}

#[test]
fn mscene35_preserves_polygon_and_subemitters() {
    use me_vfx::{ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D};
    let mut particle = ParticleV44::default();
    particle.sub_emitters.on_collision = Some(ParticleSubEmitterSlot2D { target: ParticleSubEmitterTarget2D::Entity(2), count: 3 });
    let polygon = Collider2D { shape: me_physics::ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]] }, ..Default::default() };
    let legacy = SceneV31::<Option<SerializedUiMask>, ParticleV44, Option<super::v33::ColliderV35>> {
        schema_version: 35, name: "Legacy polygon".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        entities: vec![
            EntityV31 { stable_id: 1, particle_system_2d: Some(particle.clone()), collider_2d: Some(polygon.clone().into()), ..Default::default() },
            EntityV31 { stable_id: 2, particle_system_2d: Some(ParticleV44 { trigger_only: true, ..Default::default() }), ..Default::default() },
        ],
    };
    let payload = rkyv::to_bytes::<Error>(&legacy).unwrap();
    let mut bytes = b"MSCENE35".to_vec();
    bytes.extend_from_slice(&payload);
    let scene = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&SerializedParticleSystem2D::from(particle)));
    assert_eq!(scene.entities[0].collider_2d.as_ref(), Some(&polygon));
    assert!(scene.entities[1].particle_system_2d.as_ref().unwrap().trigger_only);
    assert!(scene.entities.iter().all(|record| record.sprite_mask_2d.is_none()));
}
