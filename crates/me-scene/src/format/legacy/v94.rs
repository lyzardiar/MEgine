//! Frozen MSCENE94 layout before 3D emitter shapes and simulation settings.

use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use super::v73::archive_scene;
use crate::MeshTextureRefs;
use crate::format::*;
use me_base::AssetGuid;
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleColorKey, ParticleShape3D, ParticleSimulationSpace, ParticleSizeKey};

// The production MSCENE70 replay writer also embeds this frozen type.
#[derive(Archive, RkyvSerialize, RkyvDeserialize)]
pub(in crate::format) struct ParticleSystem3DV94 {
    enabled: bool,
    play_on_awake: bool,
    looping: bool,
    duration: f64,
    seed: u32,
    rate_per_second: f64,
    bursts: Vec<ParticleBurst>,
    direction: [f32; 3],
    start_speed: [f32; 2],
    lifetime: [f64; 2],
    start_size: [f32; 2],
    color_gradient: Vec<ParticleColorKey>,
    size_curve: Vec<ParticleSizeKey>,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    blend_mode: ParticleBlendMode,
    max_particles: u32,
}

impl From<ParticleSystem3DV94> for SerializedParticleSystem3D {
    fn from(old: ParticleSystem3DV94) -> Self {
        Self {
            enabled: old.enabled,
            play_on_awake: old.play_on_awake,
            looping: old.looping,
            duration: old.duration,
            seed: old.seed,
            rate_per_second: old.rate_per_second,
            bursts: old.bursts,
            direction: old.direction,
            start_speed: old.start_speed,
            lifetime: old.lifetime,
            start_size: old.start_size,
            color_gradient: old.color_gradient,
            size_curve: old.size_curve,
            sprite_guid: old.sprite_guid,
            sprite_path: old.sprite_path,
            sprite_slice_id: old.sprite_slice_id,
            blend_mode: old.blend_mode,
            max_particles: old.max_particles,
            shape: ParticleShape3D::Point,
            spread_degrees: 0.0,
            simulation_space: ParticleSimulationSpace::World,
            gravity: [0.0; 3],
        }
    }
}

#[cfg(test)]
impl From<SerializedParticleSystem3D> for ParticleSystem3DV94 {
    fn from(particle: SerializedParticleSystem3D) -> Self {
        Self {
            enabled: particle.enabled,
            play_on_awake: particle.play_on_awake,
            looping: particle.looping,
            duration: particle.duration,
            seed: particle.seed,
            rate_per_second: particle.rate_per_second,
            bursts: particle.bursts,
            direction: particle.direction,
            start_speed: particle.start_speed,
            lifetime: particle.lifetime,
            start_size: particle.start_size,
            color_gradient: particle.color_gradient,
            size_curve: particle.size_curve,
            sprite_guid: particle.sprite_guid,
            sprite_path: particle.sprite_path,
            sprite_slice_id: particle.sprite_slice_id,
            blend_mode: particle.blend_mode,
            max_particles: particle.max_particles,
        }
    }
}

archive_scene!(@controls @material [physics_material::WithMaterial]
    [SerializedUiInputField] [UiImage] [UiText]
    SerializedSpriteRenderer, SerializedParticleSystem2D, SerializedCameraFollow2D,
    [sprite_shape_2d: Option<SerializedSpriteShape2D>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV94, SceneV94,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>,
    navmesh_link_3d: Option<crate::NavMeshLink3D>,
    one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayer>,
    animator_controller: Option<SerializedAnimatorController>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>,
    static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
    prefab_audio_tracked: bool,
    mesh_textures: Option<MeshTextureRefs>,
    collider_2d_material_path: String,
    tilemap_collider_2d_material_path: String,
    canvas_renderer: Option<CanvasRendererSettings>);

pub(in crate::format) fn decode_bin_v94(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(
        payload,
        94,
        ArchivedSceneV94,
        SceneV94,
        navmesh_surface_3d,
        nav_agent_3d,
        ui_event_trigger,
        surface_effector_2d,
        ui_raw_image,
        constant_force_2d,
        relative_joint_2d,
        sprite_shape_2d,
        buoyancy_effector_2d,
        navmesh_link_3d,
        one_way_platform_2d,
        spot_light,
        timeline_player,
        animator_controller,
        collider_material_3d,
        static_mesh_3d,
        prefab_audio_tracked,
        mesh_textures,
        collider_2d_material_path,
        tilemap_collider_2d_material_path,
        canvas_renderer
    );
    Err(SceneFormatError::Binary(
        "unrecognized MSCENE94 entity layout".into(),
    ))
}

crate::format::binary::preview::preview_reader!(preview_v94, ArchivedSceneV94, 94, UiImage, row =>
    crate::format::binary::preview::read_option(&row.mesh_textures)?);

#[test]
fn prefab_v94_preserves_untracked_agent_until_the_source_is_available() {
    use crate::{NavAgent3D, PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, SerializedPrefabLink, prefab_diff};
    let source = PrefabSourceRef { guid: None, path: "assets/Agent.prefab.ron".into() };
    let link = SerializedPrefabLink { source: source.clone(), instance_root_id: 8, source_entity_id: 1, overridden_fields: Default::default() };
    let local = NavAgent3D { speed: 7.0, acceleration: 2.0, ..Default::default() };
    let old = SceneV94 { schema_version: 94, entities: vec![EntityV94 {
        stable_id: 8, active: true, nav_agent_3d: Some(local), prefab_link: Some(link), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE94".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = decode_scene_bin(&bytes).unwrap();
    let mut registry = PrefabSourceRegistry::default();
    assert_eq!(prefab_diff::reconcile_scene_prefabs(&mut scene, &mut registry).unwrap().unresolved_instances, 1);
    let keys = &scene.entities[0].prefab_link.as_ref().unwrap().overridden_fields;
    assert_eq!(keys.len(), 1);
    assert!(keys.iter().all(|key| prefab_diff::is_override_metadata(key)));
    scene = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
    let mut root = scene.entities[0].clone();
    root.prefab_link = None;
    root.stable_id = 1;
    let state = PrefabSourceState::Resolved { resolved_guid: None, resolved_path: source.path.clone(), source_schema_version: 94 };
    for acceleration in [2.0, 5.0] {
        root.nav_agent_3d = Some(NavAgent3D { speed: 4.0, acceleration, ..local });
        registry.remember(source.clone(), state.clone(), PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Agent".into(), entities: vec![root.clone()] });
        let report = prefab_diff::reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
        assert_eq!(report.resolved_instances, 1);
        let member = &scene.entities[0];
        assert_eq!(member.nav_agent_3d, Some(NavAgent3D { acceleration, ..local }));
        assert_eq!(member.prefab_link.as_ref().unwrap().overridden_fields, ["nav_agent_3d.speed".into()].into());
    }
}

#[test]
fn particle_3d_mscene94_upgrades_with_legacy_defaults_and_four_mesh_textures() {
    use crate::MeshTextureRef;

    let particle = SerializedParticleSystem3D {
        rate_per_second: 37.0, direction: [0.0, 0.6, 0.8], seed: 317, max_particles: 95,
        bursts: vec![ParticleBurst { time_seconds: 0.5, count: 7 }],
        sprite_guid: Some(AssetGuid::from_bytes([0x94; 16])), sprite_path: "assets/Spark.png".into(), sprite_slice_id: 9,
        shape: ParticleShape3D::Point, spread_degrees: 0.0, simulation_space: ParticleSimulationSpace::World, gravity: [0.0; 3],
        ..Default::default()
    };
    let [base, normal, orm, emission] = ["base", "normal", "orm", "emission"].map(|slot| {
        Some(MeshTextureRef { guid: None, path: format!("assets/{slot}.png") })
    });
    let textures = MeshTextureRefs { base, normal, orm, emission };
    let old = SceneV94 {
        schema_version: 94,
        name: "3D particles and four textures".into(),
        entities: vec![
            EntityV94 {
                stable_id: 3, name: "Emitter".into(), active: true, particle_system_3d: Some(particle.clone().into()),
                mesh: Some(SerializedMeshRenderer::from(&MeshRenderer { albedo_tex: 9, normal_tex: 8, orm_tex: 7, emissive_tex: 6, ..Default::default() })),
                mesh_textures: Some(textures.clone()),
                ..Default::default()
            },
            EntityV94 { stable_id: 4, name: "Child".into(), parent_id: Some(3), sibling_index: 2, ..Default::default() },
        ],
        ..Default::default()
    };
    let mut bytes = b"MSCENE94".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
    assert_eq!(preview[0].mesh_textures.as_ref(), Some(&textures));
    assert!(preview[0].unsupported_mesh_components);
    assert_eq!((preview[1].stable_id, preview[1].parent_id, preview[1].sibling_index), (4, Some(3), 2));
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let row = &scene.entities[0];
    assert_eq!(row.particle_system_3d.as_ref(), Some(&particle));
    assert_eq!(row.mesh_textures.as_ref(), Some(&textures));
    assert!(scene.entities[1].particle_system_3d.is_none());
    let saved = encode_scene_bin(&scene).unwrap();
    assert!(saved.starts_with(b"MSCENE95"));
    assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    assert_eq!(read_binary_scene_preview(&saved, 2, || false).unwrap()[0].mesh_textures.as_ref(), Some(&textures));
    bytes[..8].copy_from_slice(SCENE_BIN_MAGIC);
    assert!(decode_scene_bin(&bytes).is_err());
    assert!(read_binary_scene_preview(&bytes, 2, || false).is_err());
}
