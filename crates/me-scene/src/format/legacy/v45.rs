//! MSCENE45/46 layouts with rigid body interpolation, before particle noise.

use super::v11::SlotV11;
use super::{super::*, particle_v44::ParticleV44};
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize, rancor::Error};

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct EntityV45<Slot = SlotV11> {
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
    dir_light: Option<SerializedDirLight>,
    point_light: Option<SerializedPointLight>,
    sprite: Option<SerializedSpriteRenderer>,
    rect_transform: Option<SerializedRectTransform>,
    ui_canvas: Option<SerializedUiCanvas>,
    canvas_scaler: Option<CanvasScaler>,
    ui_image: Option<SerializedUiImage>,
    ui_text: Option<SerializedUiText>,
    ui_shadow: Option<UiShadow>,
    ui_outline: Option<UiOutline>,
    ui_button: Option<SerializedUiButton>,
    rigid_body_2d: Option<RigidBody2D>,
    collider_2d: Option<Collider2D>,
    tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    animation_player_2d: Option<SerializedAnimationPlayer2D>,
    layout_group: Option<UiLayoutGroup>,
    layout_element: Option<UiLayoutElement>,
    grid_2d: Option<SerializedGrid2D>,
    tilemap: Option<SerializedTilemap>,
    ui_rect_mask_2d: Option<SerializedRectMask2D>,
    ui_scroll_rect: Option<SerializedScrollRect>,
    ui_scrollbar: Option<crate::SerializedUiScrollbar>,
    ui_input_field: Option<SerializedUiInputField>,
    ui_navigation: Option<SerializedUiNavigation>,
    scripts: Vec<Slot>,
    scripts_next_slot_id: Option<u32>,
    light_2d: Option<SerializedLight2D>,
    shadow_caster_2d: Option<SerializedShadowCaster2D>,
    particle_system_2d: Option<ParticleV44>,
    content_size_fitter: Option<ContentSizeFitter>,
    ui_slider: Option<SerializedUiSlider>,
    ui_toggle: Option<SerializedUiToggle>,
    ui_toggle_group: Option<UiToggleGroup>,
    ui_dropdown: Option<SerializedUiDropdown>,
    ui_canvas_group: Option<SerializedCanvasGroup>,
    fixed_joint_2d: Option<SerializedFixedJoint2D>,
    hinge_joint_2d: Option<SerializedHingeJoint2D>,
    skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
    sprite_skin_2d: Option<SerializedSpriteSkin2D>,
    camera_follow_2d: Option<SerializedCameraFollow2D>,
    rigid_body_3d: Option<RigidBody3D>,
    collider_3d: Option<Collider3D>,
    fixed_joint_3d: Option<SerializedFixedJoint3D>,
    hinge_joint_3d: Option<SerializedHingeJoint3D>,
    audio_source: Option<SerializedAudioSource>,
    audio_listener: Option<SerializedAudioListener>,
    #[rkyv(with = rkyv::with::Skip)]
    snapshot_record_id: Option<u64>,
    prefab_link: Option<crate::SerializedPrefabLink>,
    ui_mask: Option<SerializedUiMask>,
    sprite_mask_2d: Option<SerializedSpriteMask2D>,
    ui_text_links: Option<UiTextLinks>,
    camera_stack_2d: Option<SerializedCameraStack2D>,
    aspect_ratio_fitter: Option<AspectRatioFitter>,
    lod_group: Option<SerializedLodGroup>,
    ui_text_overflow: Option<UiTextOverflow>,
    composite_collider_2d: Option<CompositeCollider2D>,
    composite_member_2d: Option<SerializedCompositeMember2D>,
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct SceneV45<Slot = SlotV11> {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettings2D,
    physics_3d: PhysicsSettings3D,
    entities: Vec<EntityV45<Slot>>,
}

#[derive(Archive, Deserialize)]
struct SlotV46 {
    slot_id: u32,
    enabled: bool,
    execution_priority: i32,
    script_guid: Option<AssetGuid>,
    script_path: String,
    fields: Vec<me_script::ScriptFieldEntry>,
}

impl From<SlotV46> for ScriptSlot {
    fn from(slot: SlotV46) -> Self {
        Self { slot_id: slot.slot_id, enabled: slot.enabled, execution_priority: slot.execution_priority, script_guid: slot.script_guid,
            script_path: slot.script_path, fields: slot.fields }
    }
}

pub(in crate::format) fn decode_bin_v45(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let old = rkyv::from_bytes::<SceneV45<SlotV11>, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    into_current(old, 45)
}

pub(in crate::format) fn decode_bin_v46(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let old = rkyv::from_bytes::<SceneV45<SlotV46>, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    into_current(old, 46)
}

fn into_current(old: SceneV45<impl Into<ScriptSlot>>, version: u32) -> Result<SceneAsset, SceneFormatError> {
    if old.schema_version != version { return Err(SceneFormatError::UnsupportedVersion(old.schema_version)); }
    Ok(SceneAsset {
        schema_version: old.schema_version,
        name: old.name,
        physics_2d: old.physics_2d,
        physics_3d: old.physics_3d,
        entities: old.entities.into_iter().map(|row| EntityRecord {
                stable_id: row.stable_id, name: row.name, tag: row.tag,
                active: row.active, layer: row.layer, is_static: row.is_static,
                parent_id: row.parent_id, sibling_index: row.sibling_index, translation: row.translation,
                rotation: row.rotation, scale: row.scale, mesh: row.mesh,
                camera: row.camera, dir_light: row.dir_light, point_light: row.point_light,
                sprite: row.sprite, rect_transform: row.rect_transform, ui_canvas: row.ui_canvas,
                canvas_scaler: row.canvas_scaler, ui_image: row.ui_image, ui_text: row.ui_text,
                ui_shadow: row.ui_shadow, ui_outline: row.ui_outline, ui_button: row.ui_button,
                rigid_body_2d: row.rigid_body_2d, collider_2d: row.collider_2d, tilemap_collider_2d: row.tilemap_collider_2d,
                animation_player_2d: row.animation_player_2d, layout_group: row.layout_group, layout_element: row.layout_element,
                grid_2d: row.grid_2d, tilemap: row.tilemap, ui_rect_mask_2d: row.ui_rect_mask_2d,
                ui_scroll_rect: row.ui_scroll_rect, ui_input_field: row.ui_input_field, ui_navigation: row.ui_navigation,
                scripts: row.scripts.into_iter().map(Into::into).collect(), scripts_next_slot_id: row.scripts_next_slot_id, light_2d: row.light_2d,
                shadow_caster_2d: row.shadow_caster_2d, particle_system_2d: row.particle_system_2d.map(Into::into), content_size_fitter: row.content_size_fitter,
                ui_slider: row.ui_slider, ui_toggle: row.ui_toggle, ui_toggle_group: row.ui_toggle_group,
                ui_dropdown: row.ui_dropdown, ui_canvas_group: row.ui_canvas_group, fixed_joint_2d: row.fixed_joint_2d,
                hinge_joint_2d: row.hinge_joint_2d, skinned_mesh_3d: row.skinned_mesh_3d, sprite_skin_2d: row.sprite_skin_2d,
                camera_follow_2d: row.camera_follow_2d, rigid_body_3d: row.rigid_body_3d, collider_3d: row.collider_3d,
                fixed_joint_3d: row.fixed_joint_3d, hinge_joint_3d: row.hinge_joint_3d, audio_source: row.audio_source,
                audio_listener: row.audio_listener, snapshot_record_id: row.snapshot_record_id, prefab_link: row.prefab_link,
                ui_mask: row.ui_mask, sprite_mask_2d: row.sprite_mask_2d, ui_text_links: row.ui_text_links,
                camera_stack_2d: row.camera_stack_2d,
                ui_scrollbar: row.ui_scrollbar,
                aspect_ratio_fitter: row.aspect_ratio_fitter,
                lod_group: row.lod_group, ui_text_overflow: row.ui_text_overflow, composite_collider_2d: row.composite_collider_2d,
                composite_member_2d: row.composite_member_2d,
        }).collect(),
    })
}

#[test]
fn script_priority_migrates_v45_slots_and_keeps_interpolation() {
    use me_physics::RigidBodyInterpolation2D;
    let body = RigidBody2D { interpolation: RigidBodyInterpolation2D::Interpolate, linear_velocity: [2.0, -1.0], ..Default::default() };
    let mask = SerializedRectMask2D { softness: [7, 11], ..Default::default() };
    let row = EntityV45 { stable_id: 501, name: "Interpolated slots".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
        rigid_body_2d: Some(body), ui_rect_mask_2d: Some(mask), scripts: super::v11::priority_fixture_slots(), scripts_next_slot_id: Some(51), ..Default::default() };
    let scene = SceneV45 { schema_version: 45, name: "V45 slots".into(), physics_2d: Default::default(),
        physics_3d: Default::default(), entities: vec![row] };
    let mut bytes = b"MSCENE45".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<Error>(&scene).unwrap());
    let loaded = super::assert_priority_migration(&bytes);
    assert_eq!(loaded.entities[0].rigid_body_2d, Some(body));
    assert_eq!(loaded.entities[0].ui_rect_mask_2d, Some(mask));
}

#[test]
fn particle_noise_legacy_v44_and_current_roundtrip() {
    use me_physics::RigidBodyInterpolation2D;
    use me_vfx::{ParticleBurst, ParticleNoise2D, ParticleSeed, ParticleShape, ParticleSimulationSpace};

    let particle = ParticleV44 {
        duration: 1.0, looping: false, rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }],
        shape: ParticleShape::Point, direction_degrees: [0.0; 2], start_speed: [1.0; 2], lifetime: [1.0; 2],
        acceleration: [0.0, -8.0], seed: ParticleSeed::Fixed(1), simulation_space: ParticleSimulationSpace::World,
        max_particles: 4, ..Default::default()
    };
    let witness44 = super::v44::particle_noise_witness(particle.clone());
    let body = RigidBody2D { enabled: false, interpolation: RigidBodyInterpolation2D::Interpolate, ..Default::default() };
    let scene45 = SceneV45::<SlotV11> {
        schema_version: 45, name: "Particle Noise and Interpolation Legacy".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        entities: vec![EntityV45 {
            stable_id: 1, name: "Legacy45".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
            rigid_body_2d: Some(body), particle_system_2d: Some(particle.clone()), ..Default::default()
        }],
    };
    let mut witness45 = b"MSCENE45".to_vec();
    witness45.extend_from_slice(&rkyv::to_bytes::<Error>(&scene45).unwrap());
    let slot = ScriptSlot { slot_id: 1, enabled: false, execution_priority: -11, script_path: "assets/scripts/Legacy.js".into(), ..Default::default() };
    let scene46 = SceneV45 {
        schema_version: 46, name: "Particle Noise and Priority Legacy".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        entities: vec![EntityV45 {
            stable_id: 1, name: "Legacy46".into(), active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], rigid_body_2d: Some(body),
            scripts: vec![slot.clone()], scripts_next_slot_id: Some(51), particle_system_2d: Some(particle.clone()), ..Default::default()
        }],
    };
    let mut witness46 = b"MSCENE46".to_vec();
    witness46.extend_from_slice(&rkyv::to_bytes::<Error>(&scene46).unwrap());
    let expected = SerializedParticleSystem2D::from(particle);
    for (witness, expected_body) in [(&witness44, None), (&witness45, Some(body)), (&witness46, Some(body))] {
        let mut current = decode_scene_bin(witness).unwrap();
        assert_eq!(current.schema_version, SCENE_SCHEMA_VERSION);
        let row = &mut current.entities[0];
        assert_eq!(row.rigid_body_2d, expected_body);
        let imported = row.particle_system_2d.as_mut().unwrap();
        assert_eq!(*imported, expected);
        assert_eq!(imported.noise, ParticleNoise2D::default());
        if witness.starts_with(b"MSCENE46") {
            assert_eq!(row.scripts, [slot.clone()]);
            assert_eq!(row.scripts_next_slot_id, Some(51));
        }
        imported.noise = ParticleNoise2D { enabled: true, strength: 16.0, frequency: 2.0, seed: u32::MAX };
        let cooked = encode_scene_bin(&current).unwrap();
        assert!(cooked.starts_with(super::super::binary::SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&cooked).unwrap(), current);
        assert_eq!(decode_scene_ron(&ron::to_string(&current).unwrap()).unwrap(), current);
    }
    let partial: SerializedParticleSystem2D = ron::from_str("(noise:(seed:4294967295))").unwrap();
    assert_eq!(partial.noise, ParticleNoise2D { seed: u32::MAX, ..Default::default() });
    for (variable, witness) in [("ME_PARTICLE_NOISE_LEGACY_WITNESS", witness44), ("ME_PARTICLE_NOISE_INTERPOLATION_WITNESS", witness45)] {
        if let Some(path) = std::env::var_os(variable) { std::fs::write(path, witness).unwrap(); }
    }
}
