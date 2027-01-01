//! Frozen v104 scene layout and pre-v105 LOD / navigation structs.

use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use super::v73::archive_scene;
use crate::MeshTextureRefs;
use crate::format::*;

/// Pre-v105 LOD level layout before `fade_transition_width`.
#[derive(Clone, Debug, PartialEq, Archive, RkyvDeserialize, RkyvSerialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct SerializedLodLevelV104 {
    pub(super) min_screen_height: f32,
    pub(super) members: Vec<SerializedLodMemberRef>,
}

impl From<SerializedLodLevelV104> for SerializedLodLevel {
    fn from(level: SerializedLodLevelV104) -> Self {
        Self {
            min_screen_height: level.min_screen_height,
            members: level.members,
            fade_transition_width: 0.0,
        }
    }
}

#[cfg(test)]
impl From<SerializedLodLevel> for SerializedLodLevelV104 {
    fn from(level: SerializedLodLevel) -> Self {
        Self {
            min_screen_height: level.min_screen_height,
            members: level.members,
        }
    }
}

/// Pre-v105 LOD group layout before `fade_mode`.
#[derive(Clone, Debug, PartialEq, Archive, RkyvDeserialize, RkyvSerialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct SerializedLodGroupV104 {
    pub(super) local_center: [f32; 3],
    pub(super) local_diameter: f32,
    pub(super) levels: Vec<SerializedLodLevelV104>,
}

impl From<SerializedLodGroupV104> for SerializedLodGroup {
    fn from(group: SerializedLodGroupV104) -> Self {
        Self {
            local_center: group.local_center,
            local_diameter: group.local_diameter,
            levels: group.levels.into_iter().map(Into::into).collect(),
            fade_mode: SerializedLodFadeMode::None,
        }
    }
}

#[cfg(test)]
impl From<SerializedLodGroup> for SerializedLodGroupV104 {
    fn from(group: SerializedLodGroup) -> Self {
        Self {
            local_center: group.local_center,
            local_diameter: group.local_diameter,
            levels: group.levels.into_iter().map(Into::into).collect(),
        }
    }
}

/// Pre-v105 navigation surface layout before `agent_type_id`.
#[derive(Clone, Debug, PartialEq, Archive, RkyvDeserialize, RkyvSerialize)]
pub(super) struct NavMeshSurface3DV104 {
    pub(super) enabled: bool,
    pub(super) settings: me_scene::NavBakeSettings3D,
    pub(super) asset_guid: Option<me_base::AssetGuid>,
    pub(super) asset_path: String,
}

impl From<NavMeshSurface3DV104> for crate::SerializedNavMeshSurface3D {
    fn from(surface: NavMeshSurface3DV104) -> Self {
        Self {
            enabled: surface.enabled,
            settings: surface.settings,
            asset_guid: surface.asset_guid,
            asset_path: surface.asset_path,
            agent_type_id: 0,
        }
    }
}

#[cfg(test)]
impl From<crate::SerializedNavMeshSurface3D> for NavMeshSurface3DV104 {
    fn from(surface: crate::SerializedNavMeshSurface3D) -> Self {
        Self {
            enabled: surface.enabled,
            settings: surface.settings,
            asset_guid: surface.asset_guid,
            asset_path: surface.asset_path,
        }
    }
}

/// Pre-v105 navigation agent layout before `agent_type_id`.
#[derive(Clone, Copy, Debug, PartialEq, Archive, RkyvDeserialize, RkyvSerialize)]
pub(super) struct NavAgent3DV104 {
    pub(super) enabled: bool,
    pub(super) speed: f32,
    pub(super) acceleration: f32,
    pub(super) angular_speed_deg: f32,
    pub(super) stopping_distance: f32,
    pub(super) auto_braking: bool,
    pub(super) base_offset: f32,
}

impl From<NavAgent3DV104> for crate::SerializedNavAgent3D {
    fn from(agent: NavAgent3DV104) -> Self {
        Self {
            enabled: agent.enabled,
            speed: agent.speed,
            acceleration: agent.acceleration,
            angular_speed_deg: agent.angular_speed_deg,
            stopping_distance: agent.stopping_distance,
            auto_braking: agent.auto_braking,
            base_offset: agent.base_offset,
            agent_type_id: 0,
        }
    }
}

#[cfg(test)]
impl From<crate::SerializedNavAgent3D> for NavAgent3DV104 {
    fn from(agent: crate::SerializedNavAgent3D) -> Self {
        Self {
            enabled: agent.enabled,
            speed: agent.speed,
            acceleration: agent.acceleration,
            angular_speed_deg: agent.angular_speed_deg,
            stopping_distance: agent.stopping_distance,
            auto_braking: agent.auto_braking,
            base_offset: agent.base_offset,
        }
    }
}

archive_scene!(@controls @material [super::v108_types::WithMaterialV108]
    @particle_3d [SerializedParticleSystem3D, SerializedDirLight]
    [SerializedUiInputField] [UiImage] [super::v107_types::UiTextV107]
    SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D,
    [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV104, SceneV104,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>,
    navmesh_link_3d: Option<crate::NavMeshLink3D>,
    one_way_platform_2d: Option<OneWayPlatform2D>,
    #[rkyv(with = rkyv::with::Skip)] one_way_platform_2d_source: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayer>,
    animator_controller: Option<super::animator::SerializedAnimatorControllerV106>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>,
    physics_combine_3d: Option<me_physics::PhysicsCombine3D>,
    static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
    prefab_audio_tracked: bool,
    mesh_textures: Option<MeshTextureRefs>,
    collider_2d_material_path: String,
    tilemap_collider_2d_material_path: String,
    canvas_renderer: Option<CanvasRendererSettings>,
    collider_geometry_3d: Option<super::v111::ColliderGeometry3DV111>,
    character_controller_3d: Option<me_physics::CharacterController3D>,
    mesh_surface_shader: Option<me_scene::MeshSurfaceShaderRef>,
    particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
    rig_3d: Option<super::rig::SerializedRig3DV106>,
    ragdoll_3d: Option<me_scene::Ragdoll3D>,
    navmesh_obstacle_3d: Option<me_scene::NavMeshObstacle3D>,
    decal_projector: Option<super::v107_types::DecalProjectorV107>,
    ui_safe_area: Option<me_scene::UiSafeArea>,
    ui_tooltip: Option<me_scene::UiTooltipTrigger>,
    render_target_layers_3d: Option<me_render::RenderTargetLayers3D>);

pub(in crate::format) fn decode_bin_v104(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(
        payload,
        104,
        ArchivedSceneV104,
        SceneV104,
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
        one_way_platform_2d_source,
        spot_light,
        timeline_player,
        animator_controller,
        collider_material_3d,
        physics_combine_3d,
        static_mesh_3d,
        prefab_audio_tracked,
        mesh_textures,
        collider_2d_material_path,
        tilemap_collider_2d_material_path,
        canvas_renderer,
        collider_geometry_3d,
        character_controller_3d,
        mesh_surface_shader,
        particle_modules_3d,
        rig_3d,
        ragdoll_3d,
        navmesh_obstacle_3d,
        decal_projector,
        ui_safe_area,
        ui_tooltip,
        render_target_layers_3d
    );
    Err(SceneFormatError::Binary("unrecognized MSCEN104 entity layout".into()))
}

crate::format::binary::preview::preview_reader!(preview_v104, ArchivedSceneV104, 104, UiImage, row =>
    crate::format::binary::preview::read_option(&row.mesh_textures)?,
    visible_mesh => row.rig_3d.is_some() || row.ragdoll_3d.is_some() || row.render_target_layers_3d.is_some()
        || row.decal_projector.is_some() || row.particle_modules_3d.is_some() || (visible_mesh && row.mesh_surface_shader.is_some()));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mscene104_upgrades_lod_nav_and_defaults_post_process_volume() {
        let lod = SerializedLodGroupV104 {
            local_center: [1.0, 2.0, 3.0],
            local_diameter: 8.0,
            levels: vec![SerializedLodLevelV104 {
                min_screen_height: 0.4,
                members: vec![SerializedLodMemberRef::Entity(2)],
            }],
        };
        let surface = NavMeshSurface3DV104 {
            enabled: true,
            settings: me_scene::NavBakeSettings3D::default(),
            asset_guid: None,
            asset_path: "assets/Nav/main.navmesh.bin".into(),
        };
        let agent = NavAgent3DV104 {
            enabled: true,
            speed: 5.5,
            acceleration: 12.0,
            angular_speed_deg: 240.0,
            stopping_distance: 0.25,
            auto_braking: true,
            base_offset: 0.1,
        };
        let old = SceneV104 {
            schema_version: 104,
            name: "Legacy v104".into(),
            entities: vec![
                EntityV104 {
                    stable_id: 1,
                    name: "Root".into(),
                    active: true,
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [1.0; 3],
                    lod_group: Some(lod),
                    navmesh_surface_3d: Some(surface.clone()),
                    nav_agent_3d: Some(agent),
                    ..Default::default()
                },
                EntityV104 {
                    stable_id: 2,
                    name: "Member".into(),
                    active: true,
                    parent_id: Some(1),
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [1.0; 3],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
        let bytes = [binary::SCENE_BIN_MAGIC_V104.as_slice(), payload.as_slice()].concat();
        let mut diagnostics = SceneLoadDiagnostics::default();
        let scene = decode_scene_bin_with_diagnostics(&bytes, &mut diagnostics).unwrap();
        assert_eq!((diagnostics.source_schema_version, scene.schema_version), (104, SCENE_SCHEMA_VERSION));
        assert!(diagnostics.upgraded_from_legacy());
        let root = &scene.entities[0];
        let upgraded_lod = root.lod_group.as_ref().unwrap();
        assert_eq!(upgraded_lod.fade_mode, SerializedLodFadeMode::None);
        assert_eq!(upgraded_lod.levels[0].fade_transition_width, 0.0);
        assert_eq!(upgraded_lod.levels[0].min_screen_height, 0.4);
        assert_eq!(upgraded_lod.levels[0].members, [SerializedLodMemberRef::Entity(2)]);
        assert_eq!(root.navmesh_surface_3d.as_ref().map(|s| (s.asset_path.as_str(), s.agent_type_id)), Some((surface.asset_path.as_str(), 0)));
        assert_eq!(root.nav_agent_3d.as_ref().map(|a| (a.speed, a.agent_type_id)), Some((5.5, 0)));
        assert!(root.post_process_volume_3d.is_none());
        let preview = read_binary_scene_preview(&bytes, 2, || false).unwrap();
        assert_eq!(preview.iter().map(|node| node.stable_id).collect::<Vec<_>>(), [1, 2]);
        assert!(preview[0].unsupported_mesh_components);
    }

    #[test]
    fn v105_round_trips_lod_fade_nav_agent_type_and_post_process_volume() {
        let mut scene = decode_scene_ron(r#"(
            schema_version: 105,
            name: "Current v105",
            entities: [(
                stable_id: 1,
                name: "VolumeHost",
                tag: "",
                parent_id: None,
                translation: (0.0, 0.0, 0.0),
                rotation: (0.0, 0.0, 0.0, 1.0),
                scale: (1.0, 1.0, 1.0),
            )],
        )"#).unwrap();
        let row = &mut scene.entities[0];
        row.lod_group = Some(SerializedLodGroup {
            local_center: [0.0; 3],
            local_diameter: 4.0,
            fade_mode: SerializedLodFadeMode::CrossFade,
            levels: vec![SerializedLodLevel {
                min_screen_height: 0.5,
                members: Vec::new(),
                fade_transition_width: 0.25,
            }],
        });
        row.navmesh_surface_3d = Some(crate::SerializedNavMeshSurface3D { agent_type_id: 2, ..Default::default() });
        row.nav_agent_3d = Some(crate::SerializedNavAgent3D { agent_type_id: 2, ..Default::default() });
        row.post_process_volume_3d = Some(SerializedPostProcessVolume3D {
            enabled: true,
            is_global: false,
            shape: SerializedPostProcessVolumeShape::Sphere { radius: 6.0 },
            blend_distance: 1.5,
            weight: 0.8,
            priority: 3,
            exposure_ev: Some(0.5),
            bloom_intensity: Some(0.75),
            color_grading: Some(SerializedColorGradingSettings { enabled: true, saturation: 0.2, ..Default::default() }),
            vignette: Some(SerializedVignetteSettings { enabled: true, intensity: 0.35, ..Default::default() }),
        });

        let bin = encode_scene_bin(&scene).unwrap();
        assert!(bin.starts_with(SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&bin).unwrap(), scene);

        let dir = std::env::temp_dir().join(format!("mengine-v105-roundtrip-{}", std::process::id()));
        let path = dir.join("scene.mscene.ron");
        save_scene_ron(&path, &scene).unwrap();
        let loaded = load_scene_ron(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(loaded, scene);
    }
}
