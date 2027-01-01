//! Frozen scene layouts for v94 through v103.

use super::animator::{SerializedAnimatorControllerV98, SerializedAnimatorControllerV99, SerializedAnimatorControllerV101};
use super::timeline::SerializedTimelinePlayerV103;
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
            simulation_backend: Default::default(),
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

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Clone, RkyvSerialize))]
enum ParticleShapeV95 {
    Point,
    Sphere { radius: f32 },
    Box { half_extents: [f32; 3] },
}

/// Shaped emitter layout shared by v95 through v101.
#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Clone, RkyvSerialize))]
struct ParticleSystem3DV95 {
    enabled: bool,
    play_on_awake: bool,
    looping: bool,
    duration: f64,
    seed: u32,
    rate_per_second: f64,
    bursts: Vec<ParticleBurst>,
    shape: ParticleShapeV95,
    simulation_space: ParticleSimulationSpace,
    direction: [f32; 3],
    spread_degrees: f32,
    start_speed: [f32; 2],
    gravity: [f32; 3],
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

impl From<ParticleSystem3DV95> for SerializedParticleSystem3D {
    fn from(row: ParticleSystem3DV95) -> Self {
        Self {
            enabled: row.enabled,
            play_on_awake: row.play_on_awake,
            looping: row.looping,
            duration: row.duration,
            seed: row.seed,
            rate_per_second: row.rate_per_second,
            bursts: row.bursts,
            shape: match row.shape {
                ParticleShapeV95::Point => ParticleShape3D::Point,
                ParticleShapeV95::Sphere { radius } => ParticleShape3D::Sphere { radius },
                ParticleShapeV95::Box { half_extents } => ParticleShape3D::Box { half_extents },
            },
            simulation_space: row.simulation_space,
            direction: row.direction,
            spread_degrees: row.spread_degrees,
            start_speed: row.start_speed,
            gravity: row.gravity,
            lifetime: row.lifetime,
            start_size: row.start_size,
            color_gradient: row.color_gradient,
            size_curve: row.size_curve,
            sprite_guid: row.sprite_guid,
            sprite_path: row.sprite_path,
            sprite_slice_id: row.sprite_slice_id,
            blend_mode: row.blend_mode,
            max_particles: row.max_particles,
            simulation_backend: Default::default(),
        }
    }
}

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(RkyvSerialize))]
struct DirLightV96 {
    color: [f32; 3],
    intensity: f32,
    cast_shadows: bool,
    shadow_strength: Option<f32>,
    shadow_distance: Option<f32>,
    shadow_bias: Option<f32>,
    shadow_normal_bias: Option<f32>,
}

impl From<DirLightV96> for SerializedDirLight {
    fn from(light: DirLightV96) -> Self {
        Self {
            color: light.color, intensity: light.intensity, cast_shadows: light.cast_shadows,
            shadow_strength: light.shadow_strength, shadow_distance: light.shadow_distance,
            shadow_bias: light.shadow_bias, shadow_normal_bias: light.shadow_normal_bias,
        }
    }
}

/// Navigation obstacle stored before carving and shape were authored.
#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Clone, Copy, RkyvSerialize))]
struct NavMeshObstacle3DV100 {
    enabled: bool,
    center: [f32; 3],
    size: [f32; 3],
}

impl From<NavMeshObstacle3DV100> for me_scene::NavMeshObstacle3D {
    fn from(obstacle: NavMeshObstacle3DV100) -> Self {
        Self { enabled: obstacle.enabled, center: obstacle.center, size: obstacle.size, ..Self::default() }
    }
}

macro_rules! archive_v94_layout {
    ($version:literal, $entity:ident, $scene:ident, $archive:ty, $decode:ident, $preview:ident, $animator:ty $(, $particle_3d:ty, $skipped:ident: $skipped_ty:ty $(, $dir_light:ty)?)?
        $(=> [$material_extra:ident: $material_extra_ty:ty])?
        $(; [$($extra:ident: $extra_ty:ty),+] $row:ident, $visible:ident => $extra_mesh:expr)?) => {
        archive_scene!(@controls @material [super::v108_types::WithMaterialV108] $(@particle_3d [$particle_3d $(, $dir_light)?])?
            [SerializedUiInputField] [UiImage] [super::v107_types::UiTextV107]
            SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D,
            [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
            [spot_light: Option<me_render::SpotLight>,], $entity, $scene,
            buoyancy_effector_2d: Option<BuoyancyEffector2D>,
            navmesh_link_3d: Option<crate::NavMeshLink3D>,
            one_way_platform_2d: Option<OneWayPlatform2D>,
            $(#[rkyv(with = rkyv::with::Skip)] $skipped: $skipped_ty,)?
            timeline_player: Option<SerializedTimelinePlayerV103>,
            animator_controller: Option<$animator>,
            collider_material_3d: Option<me_physics::ColliderMaterial3D>,
            $($material_extra: $material_extra_ty,)?
            static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
            prefab_audio_tracked: bool,
            mesh_textures: Option<MeshTextureRefs>,
            collider_2d_material_path: String,
            tilemap_collider_2d_material_path: String,
            canvas_renderer: Option<CanvasRendererSettings>
            $($(, $extra: $extra_ty)+)?);

        pub(in crate::format) fn $decode(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
            decode_scene_layout!(
                payload,
                $version,
                $archive,
                $scene,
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
                $($skipped,)?
                spot_light,
                timeline_player,
                animator_controller,
                collider_material_3d,
                $($material_extra,)?
                static_mesh_3d,
                prefab_audio_tracked,
                mesh_textures,
                collider_2d_material_path,
                tilemap_collider_2d_material_path,
                canvas_renderer
                $($(, $extra)+)?
            );
            Err(SceneFormatError::Binary(
                concat!("unrecognized MSCENE", stringify!($version), " entity layout").into(),
            ))
        }

        archive_v94_layout!(@preview_row $preview, $archive, $version, $($row, $visible => $extra_mesh)?);
    };
    (@preview_row $preview:ident, $archive:ty, $version:literal,) => {
        archive_v94_layout!(@preview_row $preview, $archive, $version, row);
    };
    (@preview_row $preview:ident, $archive:ty, $version:literal, $row:ident $(, $visible:ident => $extra_mesh:expr)?) => {
        crate::format::binary::preview::preview_reader!($preview, $archive, $version, UiImage, $row =>
            crate::format::binary::preview::read_option(&$row.mesh_textures)? $(, $visible => $extra_mesh)?);
    };
}

archive_v94_layout!(94, EntityV94, SceneV94, ArchivedSceneV94, decode_bin_v94, preview_v94, SerializedAnimatorControllerV98);
archive_v94_layout!(95, EntityV95, SceneV95, ArchivedSceneV95, decode_bin_v95, preview_v95, SerializedAnimatorControllerV98,
    ParticleSystem3DV95, one_way_platform_2d_source: Option<OneWayPlatform2D>);
archive_v94_layout!(96, EntityV96, SceneV96, ArchivedSceneV96, decode_bin_v96, preview_v96, SerializedAnimatorControllerV98,
    ParticleSystem3DV95, one_way_platform_2d_source: Option<OneWayPlatform2D>, DirLightV96);
archive_v94_layout!(97, EntityV97, SceneV97, ArchivedSceneV97, decode_bin_v97, preview_v97, SerializedAnimatorControllerV98,
    ParticleSystem3DV95, one_way_platform_2d_source: Option<OneWayPlatform2D>, DirLightV96;
    [collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>, character_controller_3d: Option<me_physics::CharacterController3D>,
        mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>, particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>]
    row, visible_mesh => row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));
archive_v94_layout!(98, EntityV98, SceneV98, ArchivedSceneV98, decode_bin_v98, preview_v98, SerializedAnimatorControllerV98,
    ParticleSystem3DV95, one_way_platform_2d_source: Option<OneWayPlatform2D>, SerializedDirLight;
    [collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>, character_controller_3d: Option<me_physics::CharacterController3D>,
        mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>, particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
        rig_3d: Option<super::rig::SerializedRig3DV106>]
    row, visible_mesh => row.rig_3d.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));
archive_v94_layout!(99, EntityV99, SceneV99, ArchivedSceneV99, decode_bin_v99, preview_v99, SerializedAnimatorControllerV99,
    ParticleSystem3DV95, one_way_platform_2d_source: Option<OneWayPlatform2D>, SerializedDirLight;
    [collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>, character_controller_3d: Option<me_physics::CharacterController3D>,
        mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>, particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
        rig_3d: Option<super::rig::SerializedRig3DV106>]
    row, visible_mesh => row.rig_3d.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));
archive_v94_layout!(100, EntityV100, SceneV100, ArchivedSceneV100, decode_bin_v100, preview_v100, SerializedAnimatorControllerV99,
    ParticleSystem3DV95, one_way_platform_2d_source: Option<OneWayPlatform2D>, SerializedDirLight;
    [collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>, character_controller_3d: Option<me_physics::CharacterController3D>,
        mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>, particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
        rig_3d: Option<super::rig::SerializedRig3DV106>, navmesh_obstacle_3d: Option<NavMeshObstacle3DV100>]
    row, visible_mesh => row.rig_3d.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));
archive_v94_layout!(101, EntityV101, SceneV101, ArchivedSceneV101, decode_bin_v101, preview_v101, SerializedAnimatorControllerV101,
    ParticleSystem3DV95, one_way_platform_2d_source: Option<OneWayPlatform2D>, SerializedDirLight;
    [collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>, character_controller_3d: Option<me_physics::CharacterController3D>,
        mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>, particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
        rig_3d: Option<super::rig::SerializedRig3DV106>, navmesh_obstacle_3d: Option<NavMeshObstacle3DV100>]
    row, visible_mesh => row.rig_3d.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));

archive_v94_layout!(102, EntityV102, SceneV102, ArchivedSceneV102, decode_bin_v102, preview_v102, SerializedAnimatorControllerV101,
    SerializedParticleSystem3D, one_way_platform_2d_source: Option<OneWayPlatform2D>, SerializedDirLight;
    [collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>, character_controller_3d: Option<me_physics::CharacterController3D>,
        mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>, particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
        rig_3d: Option<super::rig::SerializedRig3DV106>, ragdoll_3d: Option<me_scene::Ragdoll3D>,
        navmesh_obstacle_3d: Option<me_scene::NavMeshObstacle3D>, decal_projector: Option<super::v107_types::DecalProjectorV107>]
    row, visible_mesh => row.rig_3d.is_some() || row.ragdoll_3d.is_some() || row.decal_projector.is_some()
        || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));

archive_v94_layout!(103, EntityV103, SceneV103, ArchivedSceneV103, decode_bin_v103, preview_v103, SerializedAnimatorControllerV101,
    SerializedParticleSystem3D, one_way_platform_2d_source: Option<OneWayPlatform2D>, SerializedDirLight
    => [physics_combine_3d: Option<me_physics::PhysicsCombine3D>];
    [collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>, character_controller_3d: Option<me_physics::CharacterController3D>,
        mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>, particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
        rig_3d: Option<super::rig::SerializedRig3DV106>, ragdoll_3d: Option<me_scene::Ragdoll3D>,
        navmesh_obstacle_3d: Option<me_scene::NavMeshObstacle3D>, decal_projector: Option<super::v107_types::DecalProjectorV107>,
        ui_safe_area: Option<me_scene::UiSafeArea>, ui_tooltip: Option<me_scene::UiTooltipTrigger>,
        render_target_layers_3d: Option<me_render::RenderTargetLayers3D>]
    row, visible_mesh => row.rig_3d.is_some() || row.ragdoll_3d.is_some() || row.render_target_layers_3d.is_some()
        || row.decal_projector.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));

#[cfg(test)]
#[test]
fn mscene102_preserves_decal_and_defaults_new_components() {
    let decal = me_render::DecalProjector { opacity: 0.5, ..Default::default() };
    let old = SceneV102 {
        schema_version: 102,
        entities: vec![EntityV102 { stable_id: 1, decal_projector: Some(decal.clone().into()), ..Default::default() }],
        ..Default::default()
    };
    let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
    let bytes = [binary::SCENE_BIN_MAGIC_V102.as_slice(), payload.as_slice()].concat();
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].decal_projector.as_ref(), Some(&decal));
    assert!(scene.entities[0].ui_safe_area.is_none());
    assert!(scene.entities[0].ui_tooltip.is_none());
    assert!(scene.entities[0].physics_combine_3d.is_none());
    assert!(scene.entities[0].render_target_layers_3d.is_none());
    let preview = read_binary_scene_preview(&bytes, 1, || false).unwrap();
    assert_eq!(preview[0].stable_id, 1);
    assert!(preview[0].unsupported_mesh_components);
}

#[cfg(test)]
#[path = "v103_tests.rs"]
mod v103_tests;

#[cfg(test)]
#[path = "v98_tests.rs"]
mod v98_tests;

#[cfg(test)]
#[path = "v99_tests.rs"]
mod v99_tests;

#[cfg(test)]
#[path = "v100_v101_tests.rs"]
mod v100_v101_tests;

#[cfg(test)]
#[path = "animator_v103_tests.rs"]
mod animator_v103_tests;

#[test]
fn mscene97_preview_applies_legacy_fallback_and_checks_inner_version() {
    let shader = me_scene::MeshSurfaceShaderRef { guid: None, path: "assets/Mesh.fx.wgsl".into() };
    let mesh = MeshRenderer { enabled: true, cast_shadows: me_render::ShadowCastingMode::On, ..Default::default() };
    let hidden = MeshRenderer { cast_shadows: me_render::ShadowCastingMode::ShadowsOnly, ..mesh };
    let mut scene = SceneV97 { schema_version: 97, entities: vec![
        EntityV97 { stable_id: 1, mesh: Some((&mesh).into()), mesh_surface_shader: Some(shader.clone()), ..Default::default() },
        EntityV97 { stable_id: 2, mesh: Some((&hidden).into()), mesh_surface_shader: Some(shader), ..Default::default() },
        EntityV97 { stable_id: 3, particle_modules_3d: Some(Default::default()), ..Default::default() },
    ], ..Default::default() };
    let encode = |scene: &SceneV97| {
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(scene).unwrap();
        [binary::SCENE_BIN_MAGIC_V97.as_slice(), payload.as_slice()].concat()
    };
    let preview = read_binary_scene_preview(&encode(&scene), 3, || false).unwrap();
    assert_eq!(preview.iter().map(|row| (row.stable_id, row.unsupported_mesh_components)).collect::<Vec<_>>(), [(1, true), (2, false), (3, true)]);
    scene.schema_version = 96;
    let wrong_version = encode(&scene);
    assert!(decode_scene_bin(&wrong_version).is_err());
    assert!(matches!(read_binary_scene_preview(&wrong_version, 3, || false), Err(SceneFormatError::UnsupportedVersion(96))));
}


#[test]
fn prefab_v94_preserves_untracked_agent_until_the_source_is_available() {
    use crate::{NavAgent3D, PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, SerializedPrefabLink, prefab_diff};
    let source = PrefabSourceRef { guid: None, path: "assets/Agent.prefab.ron".into() };
    let link = SerializedPrefabLink { source: source.clone(), instance_root_id: 8, source_entity_id: 1, overridden_fields: Default::default() };
    let local = NavAgent3D { speed: 7.0, acceleration: 2.0, ..Default::default() };
    let old = SceneV94 { schema_version: 94, entities: vec![EntityV94 {
        stable_id: 8, active: true, nav_agent_3d: Some(local.into()), prefab_link: Some(link), ..Default::default()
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
    let light = SerializedDirLight { color: [0.5, 0.75, 1.0], intensity: 2.0, cast_shadows: true, ..Default::default() };
    let old = SceneV94 {
        schema_version: 94,
        name: "3D particles and four textures".into(),
        entities: vec![
            EntityV94 {
                stable_id: 3, name: "Emitter".into(), active: true, particle_system_3d: Some(particle.clone().into()),
                mesh: Some(SerializedMeshRenderer::from(&MeshRenderer { albedo_tex: 9, normal_tex: 8, orm_tex: 7, emissive_tex: 6, ..Default::default() })),
                mesh_textures: Some(textures.clone()),
                dir_light: Some(light.clone().into()),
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
    assert_eq!(row.dir_light.as_ref(), Some(&light));
    assert_eq!(row.mesh_textures.as_ref(), Some(&textures));
    assert!(scene.entities[1].particle_system_3d.is_none());
    let saved = encode_scene_bin(&scene).unwrap();
    assert!(saved.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    assert_eq!(read_binary_scene_preview(&saved, 2, || false).unwrap()[0].mesh_textures.as_ref(), Some(&textures));
    bytes[..8].copy_from_slice(SCENE_BIN_MAGIC);
    assert!(decode_scene_bin(&bytes).is_err());
    assert!(read_binary_scene_preview(&bytes, 2, || false).is_err());
}

#[cfg(test)]
fn shaped_emitter_fixture() -> ParticleSystem3DV95 {
    ParticleSystem3DV95 {
        enabled: true, play_on_awake: true, looping: true, duration: 3.0, seed: 17, rate_per_second: 12.0,
        bursts: vec![ParticleBurst { time_seconds: 0.5, count: 7 }], shape: ParticleShapeV95::Box { half_extents: [1.0, 2.0, 3.0] },
        simulation_space: ParticleSimulationSpace::Local, direction: [0.0, 1.0, 0.0], spread_degrees: 17.0,
        start_speed: [1.0, 2.0], gravity: [0.0, -9.5, 0.0], lifetime: [0.5, 1.0], start_size: [0.25, 0.5],
        color_gradient: [0.0, 1.0].map(|t| ParticleColorKey { t, value: [1.0; 4] }).to_vec(),
        size_curve: [0.0, 1.0].map(|t| ParticleSizeKey { t, value: 1.0 }).to_vec(),
        sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, blend_mode: ParticleBlendMode::Alpha, max_particles: 80,
    }
}

#[test]
fn mscene95_keeps_legacy_light_and_authored_3d_emitter_in_full_and_preview_reads() {
    let light = SerializedDirLight { color: [0.5, 0.75, 1.0], intensity: 2.0, cast_shadows: true, ..Default::default() };
    let particle = shaped_emitter_fixture();
    let old = SceneV95 {
        schema_version: 95, name: "Sun and emitter".into(),
        entities: vec![
            EntityV95 { stable_id: 11, active: true, dir_light: Some(light.clone().into()), particle_system_3d: Some(particle.clone()), ..Default::default() },
            EntityV95 { stable_id: 12, active: true, parent_id: Some(11), sibling_index: 2, ..Default::default() },
        ],
        ..Default::default()
    };
    let mut bytes = b"MSCENE95".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].dir_light.as_ref(), Some(&light));
    let restored = scene.entities[0].particle_system_3d.as_ref().unwrap();
    assert_eq!(restored.shape, ParticleShape3D::Box { half_extents: [1.0, 2.0, 3.0] });
    assert_eq!(restored.simulation_space, ParticleSimulationSpace::Local);
    assert_eq!((restored.spread_degrees, restored.gravity, restored.max_particles), (17.0, [0.0, -9.5, 0.0], 80));
    assert!(scene.entities[1].dir_light.is_none());

    let authored = SerializedDirLight {
        shadow_strength: Some(0.0), shadow_distance: Some(48.0), shadow_bias: Some(0.003), shadow_normal_bias: Some(0.2), ..light
    };
    scene.entities[0].dir_light = Some(authored.clone());
    let old = SceneV96 {
        schema_version: 96, name: scene.name.clone(),
        entities: vec![
            EntityV96 { stable_id: 11, active: true, dir_light: Some(DirLightV96 {
                color: authored.color, intensity: authored.intensity, cast_shadows: authored.cast_shadows,
                shadow_strength: authored.shadow_strength, shadow_distance: authored.shadow_distance,
                shadow_bias: authored.shadow_bias, shadow_normal_bias: authored.shadow_normal_bias,
            }), particle_system_3d: Some(particle), ..Default::default() },
            EntityV96 { stable_id: 12, active: true, parent_id: Some(11), sibling_index: 2, ..Default::default() },
        ],
        ..Default::default()
    };
    let mut v96 = b"MSCENE96".to_vec();
    v96.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    assert_eq!(decode_scene_bin(&v96).unwrap(), scene);
    let saved = encode_scene_bin(&scene).unwrap();
    assert!(saved.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&saved).unwrap().entities[0].dir_light.as_ref(), Some(&authored));
    for file in [&bytes, &v96, &saved] {
        let nodes = read_binary_scene_preview(file, 2, || false).unwrap();
        assert_eq!((nodes[0].stable_id, nodes[1].parent_id, nodes[1].sibling_index), (11, Some(11), 2));
    }
}
