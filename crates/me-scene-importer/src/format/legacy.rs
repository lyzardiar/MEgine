//! Archived layouts kept for reading existing `.mscene.bin` files.

use super::{EntityRecord, SceneAsset, SceneFormatError, SerializedCamera3D};
use rkyv::{Archive, Deserialize, Serialize};

mod common;
mod animator;
mod rig;
mod timeline;
mod sprite_renderer;
mod v3;
mod v4;
mod v5;
mod v6;
mod v7;
mod v8;
mod v9;
mod v10;
mod v11;
mod v12;
mod v13;
mod v14;
mod v15;
mod v16;
mod v17;
mod v18;
mod v19;
mod v20;
mod v21;
mod v22;
mod v23;
mod v24;
mod v25;
mod v26;
mod v27;
mod v28;
mod v25_audio;
mod v25_font;
mod v29;
mod v30;
mod v31;
use common::{DirLightRecord, MeshRecord, PointLightRecord};
pub(super) use v3::decode_bin_v3;
pub(super) use v4::decode_bin_v4;
pub(super) use v5::decode_bin_v5;
pub(super) use v6::decode_bin_v6;
pub(super) use v7::decode_bin_v7;
pub(super) use v8::decode_bin_v8;
pub(super) use v9::decode_bin_v9;
pub(super) use v10::decode_bin_v10;
pub(super) use v11::decode_bin_v11;
pub(super) use v12::decode_bin_v12;
pub(super) use v13::decode_bin_v13;
pub(super) use v14::decode_bin_v14;
pub(super) use v15::decode_bin_v15;
pub(super) use v16::decode_bin_v16;
pub(super) use v17::decode_bin_v17;
pub(super) use v18::decode_bin_v18;
pub(super) use v19::decode_bin_v19;
pub(super) use v20::decode_bin_v20;
pub(super) use v21::decode_bin_v21;
pub(super) use v22::decode_bin_v22;
pub(super) use v23::decode_bin_v23;
pub(super) use v24::decode_bin_v24;
pub(super) use v25::decode_bin_v25;
pub(super) use v26::decode_bin_v26;
pub(super) use v27::decode_bin_v27;
pub(super) use v28::decode_bin_v28;
pub(super) use v25_audio::decode_bin_v25_audio;
pub(super) use v25_font::decode_bin_v25_font;
pub(super) use v29::decode_bin_v29;
pub(super) use v30::{decode_bin_v30, decode_bin_v31_particles};
pub(super) use v31::{decode_bin_v31_canvas, decode_bin_v32, decode_bin_v33};
mod v33;
pub(super) use v33::{decode_bin_v34, decode_bin_v35, decode_bin_v36, decode_bin_v37, decode_bin_v38};
mod v39;
pub(super) use v39::decode_bin_v39;
mod v40;
pub(super) use v40::decode_bin_v40;
mod v41;
pub(super) use v41::decode_bin_v41;
mod v42;
pub(super) use v42::decode_bin_v42;
mod v43;
pub(super) use v43::decode_bin_v43;
mod particle_v44;
mod v44;
pub(super) use v44::decode_bin_v44;
mod v45;
pub(super) use v45::decode_bin_v45;
mod v46;
#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
struct SpriteSkinV49 {
    enabled: bool,
    rig_guid: Option<me_base::AssetGuid>,
    rig_path: String,
}

#[cfg(test)]
impl Default for SpriteSkinV49 {
    fn default() -> Self { Self { enabled: true, rig_guid: None, rig_path: String::new() } }
}

impl From<SpriteSkinV49> for super::SerializedSpriteSkin2D {
    fn from(skin: SpriteSkinV49) -> Self {
        Self { enabled: skin.enabled, rig_guid: skin.rig_guid, rig_path: skin.rig_path, shared_member: None }
    }
}

mod v48;
pub(super) use v48::decode_bin_v48;
mod v49;
pub(super) use v49::decode_bin_v49;
#[cfg(test)]
pub(super) use v49::encode_v49_for_test;
mod v50;
pub(super) use v50::decode_bin_v50;
mod canvas_sprite_swap;
#[cfg(test)]
pub(super) use v50::encode_v50_for_test;
mod v51;
pub(super) use v51::decode_bin_v51;
#[cfg(test)]
pub(super) use v51::encode_v51_for_test;
#[cfg(test)]
pub(super) use v51::encode_v51_audio_for_test;
mod v52;
pub(super) use v52::decode_bin_v52;
mod v53;
pub(super) use v53::decode_bin_v53;
mod ui_image_before_rt;
use ui_image_before_rt::UiImageBeforeRenderTexture;
mod v56;
pub(super) use v56::decode_bin_v56;
mod v57;
pub(super) use v57::{decode_bin_v57, decode_bin_v58, decode_bin_v59};
mod v58;
mod v60;
pub(super) use v60::decode_bin_v60;
mod v61;
pub(super) use v61::decode_bin_v61;
mod v62;
pub(super) use v62::decode_bin_v62;
mod v63;
pub(super) use v63::decode_bin_v63;
mod ui_image_before_gradient;
mod image_v82;
use ui_image_before_gradient::UiImageBeforeGradient;
mod v64;
pub(super) use v64::decode_bin_v64;
mod v65;
pub(super) use v65::{decode_bin_v65, decode_bin_v66};
mod particle_v69;
mod particle_v71;
mod particle_v72;
mod v72;
pub(super) use v72::decode_bin_v72;
mod input_field_v84;
mod v109;
pub(crate) use v109::preview_v109;
pub(super) use v109::decode_bin_v109;
mod v110;
pub(crate) use v110::preview_v110;
pub(super) use v110::decode_bin_v110;
mod v111;
pub(crate) use v111::preview_v111;
pub(super) use v111::decode_bin_v111;
mod v112;
pub(crate) use v112::preview_v112;
pub(super) use v112::decode_bin_v112;
mod v113;
pub(crate) use v113::preview_v113;
pub(super) use v113::decode_bin_v113;
mod v108_types;
mod v108;
pub(crate) use v108::preview_v108;
pub(super) use v108::decode_bin_v108;
mod v107_types;
mod v107;
pub(crate) use v107::preview_v107;
pub(super) use v107::decode_bin_v107;
mod v106;
pub(crate) use v106::preview_v106;
pub(super) use v106::decode_bin_v106;
mod v105;
pub(crate) use v105::preview_v105;
pub(super) use v105::decode_bin_v105;
mod v104;
pub(crate) use v104::preview_v104;
pub(super) use v104::decode_bin_v104;
mod v94;
pub(crate) use v94::{preview_v94, preview_v95, preview_v96, preview_v97, preview_v98, preview_v99, preview_v100, preview_v101, preview_v102, preview_v103};
pub(super) use v94::{decode_bin_v94, decode_bin_v95, decode_bin_v96, decode_bin_v97, decode_bin_v98, decode_bin_v99, decode_bin_v100, decode_bin_v101, decode_bin_v102, decode_bin_v103};
mod v93;
pub(super) use v93::decode_bin_v93;
pub(crate) use v93::preview_v93;
mod v92;
pub(super) use v92::decode_bin_v92;
pub(crate) use v92::preview_v92;
mod v91;
pub(super) use v91::decode_bin_v91;
pub(crate) use v91::preview_v91;
mod v90;
pub(super) use v90::decode_bin_v90;
pub(crate) use v90::preview_v90;
mod v89;
pub(super) use v89::decode_bin_v89;
pub(crate) use v89::preview_v89;
mod v73;
pub(crate) use v73::preview_v88;
pub(super) use v73::{decode_bin_v73, decode_bin_v74, decode_bin_v75, decode_bin_v76, decode_bin_v77, decode_bin_v78, decode_bin_v79, decode_bin_v80, decode_bin_v81, decode_bin_v82, decode_bin_v83, decode_bin_v84, decode_bin_v85, decode_bin_v86, decode_bin_v87, decode_bin_v88};
#[cfg(test)]
pub(super) use v73::encode_particle_limit_legacy_fixture;
#[cfg(test)]
pub(super) use v72::encode_sprite_shape_legacy_fixture;
mod v68;
pub(super) use v68::decode_bin_v68;
mod v69;
pub use v69::encode_ppw_v70;
pub(super) use v69::{decode_bin_v69, decode_bin_v70, decode_bin_v71};
mod v67;
pub(super) use v67::decode_bin_v67;
mod dropdown;
use dropdown::DropdownBeforeLocalization;
mod v54;
pub(super) use v54::decode_bin_v54;
mod v55;
pub(super) use v55::decode_bin_v55;
pub(super) use v46::{decode_bin_v46, decode_bin_v47};

/// Follow component embedded in the rectangle-only scene archives through v75.
#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(Default, serde::Deserialize), serde(from = "me_render::SerializedCameraFollow2D"))]
struct CameraFollowV72 {
    enabled: bool,
    target: me_render::SceneEntityBinding,
    offset: [f32; 2],
    dead_zone: [f32; 2],
    damping: [f32; 2],
    snap_on_start: bool,
    on_target_changed: me_base::FollowTransitionMode,
    teleport_distance: f32,
    bounds_enabled: bool,
    bounds_min: [f32; 2],
    bounds_max: [f32; 2],
}

impl From<CameraFollowV72> for me_render::SerializedCameraFollow2D {
    fn from(follow: CameraFollowV72) -> Self {
        Self {
            enabled: follow.enabled, target: follow.target, offset: follow.offset, dead_zone: follow.dead_zone,
            damping: follow.damping, snap_on_start: follow.snap_on_start, on_target_changed: follow.on_target_changed,
            teleport_distance: follow.teleport_distance, bounds_enabled: follow.bounds_enabled,
            bounds_min: follow.bounds_min, bounds_max: follow.bounds_max, ..Default::default()
        }
    }
}

#[cfg(test)]
impl From<me_render::SerializedCameraFollow2D> for CameraFollowV72 {
    fn from(follow: me_render::SerializedCameraFollow2D) -> Self {
        Self {
            enabled: follow.enabled, target: follow.target, offset: follow.offset, dead_zone: follow.dead_zone,
            damping: follow.damping, snap_on_start: follow.snap_on_start, on_target_changed: follow.on_target_changed,
            teleport_distance: follow.teleport_distance, bounds_enabled: follow.bounds_enabled,
            bounds_min: follow.bounds_min, bounds_max: follow.bounds_max,
        }
    }
}

#[cfg(test)]
fn assert_priority_migration(bytes: &[u8]) -> SceneAsset {
    let scene = super::decode_scene_bin(bytes).unwrap();
    let row = &scene.entities[0];
    let expected: Vec<_> = v11::priority_fixture_slots().into_iter().map(Into::into).collect();
    assert_eq!(row.scripts, expected);
    assert_eq!(row.scripts_next_slot_id, Some(51));
    assert!(row.scripts.iter().all(|slot| slot.execution_priority == 0));
    let encoded = super::encode_scene_bin(&scene).unwrap();
    assert!(encoded.starts_with(super::SCENE_BIN_MAGIC));
    assert_eq!(super::decode_scene_bin(&encoded).unwrap(), scene);
    scene
}

#[derive(Archive, Deserialize, Serialize)]
struct CameraV2 {
    fov_y_degrees: f32,
    near: f32,
    far: f32,
    clear_color: [f32; 4],
    active: bool,
}

#[derive(Archive, Deserialize, Serialize)]
struct EntityV2 {
    stable_id: u64,
    name: String,
    tag: String,
    active: bool,
    layer: u8,
    is_static: bool,
    parent_id: Option<u64>,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    mesh: Option<MeshRecord>,
    camera: Option<CameraV2>,
    dir_light: Option<DirLightRecord>,
    point_light: Option<PointLightRecord>,
}

#[derive(Archive, Deserialize, Serialize)]
struct SceneV2 {
    schema_version: u32,
    name: String,
    entities: Vec<EntityV2>,
}

pub(super) fn decode_bin_v2(bytes: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV2, rkyv::rancor::Error>(bytes).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 2 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        schema_version: 2,
        name: scene.name,
        physics_2d: Default::default(),
        physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: scene.entities.into_iter().map(|entity| EntityRecord { line_renderer_2d: None, trail_renderer_2d: None, particle_system_3d: None, sorting_group: None, shared_sprite_skeleton_2d: None, virtual_camera_2d: None, virtual_camera_rig_2d: None, area_directional_force_2d: None,
            stable_id: entity.stable_id,
            name: entity.name,
            tag: entity.tag,
            active: entity.active,
            layer: entity.layer,
            is_static: entity.is_static,
            parent_id: entity.parent_id,
            sibling_index: 0,
            translation: entity.translation,
            rotation: entity.rotation,
            scale: entity.scale,
            mesh: entity.mesh.map(Into::into),
            camera: entity.camera.map(|camera| SerializedCamera3D {
                fov_y_degrees: camera.fov_y_degrees,
                near: camera.near,
                far: camera.far,
                clear_color: camera.clear_color,
                active: camera.active,
                ..SerializedCamera3D::default()
            }),
            camera_follow_2d: None,
            dir_light: entity.dir_light.map(Into::into),
            spot_light: None, point_light: entity.point_light.map(Into::into),
            sprite: None,
            rect_transform: None,
            ui_canvas: None,
            canvas_scaler: None,
            ui_image: None,
            ui_text: None,
            ui_button: None,
            rigid_body_2d: None,
            collider_2d: None,
            tilemap_collider_2d: None,
            animation_player_2d: None,
            layout_group: None,
            layout_element: None,
            grid_2d: None,
            tilemap: None,
            ui_rect_mask_2d: None, ui_scroll_rect: None, ui_scrollbar: None, aspect_ratio_fitter: None, lod_group: None, ui_text_overflow: None, composite_collider_2d: None, composite_member_2d: None, ui_input_field: None,
            scripts: Vec::new(), scripts_next_slot_id: None,
            ui_navigation: None, particle_system_2d: None, content_size_fitter: None, light_2d: None, shadow_caster_2d: None,
            ui_slider: None, ui_toggle: None, ui_toggle_group: None, ui_dropdown: None,
            ui_canvas_group: None,
            ui_shadow: None,
            ui_outline: None,
            ui_mask: None,
            sprite_mask_2d: None,
            ui_text_links: None, localized_text: None, camera_target_texture: None,
            ui_drag_source: None, ui_drop_zone: None, ui_virtual_list: None,
            sprite_ik_2d: None, navmesh_surface_3d: None, nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None, constant_force_2d: None, relative_joint_2d: None, buoyancy_effector_2d: None, sprite_shape_2d: None, navmesh_link_3d: None, one_way_platform_2d: None, one_way_platform_2d_source: None,
            timeline_player: None, animator_controller: None, collider_material_3d: None, static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
            collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None, rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None, water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None, ui_safe_area: None, ui_tooltip: None, physics_combine_3d: None, render_target_layers_3d: None, post_process_volume_3d: None, distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None, distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None, configurable_joint_3d: None,
            collider_2d_material_path: String::new(), tilemap_collider_2d_material_path: String::new(),
            canvas_renderer: None,
            camera_stack_2d: None,
            fixed_joint_2d: None,
            hinge_joint_2d: None,
            skinned_mesh_3d: None,
            sprite_skin_2d: None,
            audio_source: None, audio_listener: None, rigid_body_3d: None, collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, snapshot_record_id: None, prefab_link: None,
        }).collect(),
    })
}

#[cfg(test)]
#[test]
fn loads_unprefixed_v2_archive() {
    let record = EntityV2 {
        stable_id: 51, name: "Classic camera".into(), tag: "MainCamera".into(), active: false, layer: 2, is_static: true,
        parent_id: None, translation: [1.0, 2.0, 3.0], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], mesh: None,
        camera: Some(CameraV2 { fov_y_degrees: 65.0, near: 0.3, far: 500.0, clear_color: [0.2, 0.3, 0.4, 1.0], active: true }),
        dir_light: None, point_light: None,
    };
    let scene = SceneV2 { schema_version: 2, name: "Legacy archive".into(), entities: vec![record] };
    let path = std::env::temp_dir().join(format!("mengine-legacy-v2-{}.mscene.bin", std::process::id()));
    std::fs::write(&path, rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap()).unwrap();
    let upgraded = super::load_scene_bin(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let record = &upgraded.entities[0];
    assert_eq!(upgraded.schema_version, super::SCENE_SCHEMA_VERSION);
    assert_eq!(record.stable_id, 51);
    assert_eq!(record.translation, [1.0, 2.0, 3.0]);
    assert_eq!((record.active, record.layer, record.is_static), (false, 2, true));
    assert_eq!(record.camera.unwrap().fov_y_degrees, 65.0);
    assert_eq!(record.camera.unwrap().projection, me_render::CameraProjection::Perspective);
    assert!(record.sprite.is_none());
}
