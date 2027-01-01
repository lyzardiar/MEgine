use super::*;

const EYE_HEIGHT: f32 = 0.16;
const ORBIT_DISTANCE: f32 = 2.25;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PreviewLightPreset {
    #[default]
    Studio,
    Outdoor,
    RimDark,
    Neutral,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialPreviewOptions {
    pub mesh_id: u32,
    pub light_preset: PreviewLightPreset,
    pub light_yaw: f32,
    pub light_pitch: f32,
    pub debug_mode: DebugViewMode,
    pub ibl_intensity: f32,
}

impl Default for MaterialPreviewOptions {
    fn default() -> Self {
        Self {
            mesh_id: 1,
            light_preset: PreviewLightPreset::Studio,
            light_yaw: 0.0,
            light_pitch: 0.0,
            debug_mode: DebugViewMode::Lit,
            ibl_intensity: 0.85,
        }
    }
}

impl ExtractedScene {
    /// Standalone 3D PBR Material Preview Sphere scene for the Inspector `Preview` viewport.
    pub fn material_preview(mr: Option<MeshRenderer>, aspect: f32) -> Self {
        Self::interactive_preview(1, mr, 0.0, 0.18, 1.0, 0.5, Vec3::ZERO, DebugViewMode::Lit, aspect)
    }

    /// Configurable material preview scene supporting geometry selection, lighting presets,
    /// light rig rotation, and PBR channel debug views.
    pub fn material_preview_with_options(
        mr: Option<MeshRenderer>,
        options: MaterialPreviewOptions,
        aspect: f32,
    ) -> Self {
        let mut scene = Self::interactive_preview(
            options.mesh_id,
            mr,
            0.0,
            0.18,
            1.0,
            0.5,
            Vec3::ZERO,
            options.debug_mode,
            aspect,
        );
        let rot = Mat4::from_rotation_y(options.light_yaw) * Mat4::from_rotation_x(options.light_pitch);
        let (clear, ibl, dir_dir, dir_col, dir_int, points) = match options.light_preset {
            PreviewLightPreset::Studio => (
                [49.0 / 255.0, 49.0 / 255.0, 49.0 / 255.0, 1.0],
                options.ibl_intensity,
                Vec3::new(-0.55, -0.72, -0.42).normalize(),
                Vec3::new(1.0, 0.97, 0.92),
                3.4,
                vec![
                    ExtractedPointLight { position: Vec3::new(-2.2, 1.2, 1.8), range: 10.0, color: Vec3::new(0.45, 0.68, 1.0), intensity: 5.5 },
                    ExtractedPointLight { position: Vec3::new(2.0, -0.8, 1.5), range: 10.0, color: Vec3::new(1.0, 0.72, 0.52), intensity: 4.2 },
                ],
            ),
            PreviewLightPreset::Outdoor => (
                [0.42, 0.58, 0.78, 1.0],
                options.ibl_intensity.max(1.0),
                Vec3::new(-0.38, -0.86, -0.34).normalize(),
                Vec3::new(1.0, 0.96, 0.88),
                4.8,
                vec![
                    ExtractedPointLight { position: Vec3::new(0.0, 4.0, 1.2), range: 12.0, color: Vec3::new(0.62, 0.78, 1.0), intensity: 3.5 },
                    ExtractedPointLight { position: Vec3::new(0.0, -2.5, 0.8), range: 10.0, color: Vec3::new(0.55, 0.48, 0.38), intensity: 2.2 },
                ],
            ),
            PreviewLightPreset::RimDark => (
                [0.05, 0.055, 0.07, 1.0],
                (options.ibl_intensity * 0.25).min(0.25),
                Vec3::new(0.35, -0.25, 0.90).normalize(),
                Vec3::new(0.85, 0.92, 1.0),
                4.5,
                vec![
                    ExtractedPointLight { position: Vec3::new(-2.4, 1.4, -1.6), range: 10.0, color: Vec3::new(0.35, 0.65, 1.0), intensity: 8.0 },
                    ExtractedPointLight { position: Vec3::new(1.8, 0.4, 2.0), range: 8.0, color: Vec3::new(1.0, 0.65, 0.40), intensity: 1.8 },
                ],
            ),
            PreviewLightPreset::Neutral => (
                [0.24, 0.24, 0.24, 1.0],
                options.ibl_intensity,
                Vec3::new(-0.45, -0.65, -0.60).normalize(),
                Vec3::ONE,
                2.8,
                vec![
                    ExtractedPointLight { position: Vec3::new(-2.2, 0.8, 2.0), range: 10.0, color: Vec3::ONE, intensity: 3.0 },
                    ExtractedPointLight { position: Vec3::new(2.2, 0.8, 2.0), range: 10.0, color: Vec3::ONE, intensity: 3.0 },
                ],
            ),
        };
        scene.camera.clear_color = clear;
        scene.env.ibl_intensity = ibl;
        scene.dir_light = Some(ExtractedDirLight {
            source: None,
            cast_shadows: true,
            direction: rot.transform_vector3(dir_dir).normalize_or_zero(),
            color: dir_col,
            intensity: dir_int,
            ..Default::default()
        });
        scene.point_lights = points
            .into_iter()
            .map(|p| ExtractedPointLight { position: rot.transform_point3(p.position), ..p })
            .collect();
        scene
    }

    /// Fit the centered mesh to this viewport at the reset zoom. A cylinder enclosing
    /// the local box gives the same scale at every yaw, including during an orbit.
    pub fn fit_preview_bounds(&mut self, size: Vec3) {
        let Some(draw) = self.draws.first_mut() else { return };
        let half = size.abs() * 0.5;
        let radius = half.x.hypot(half.z);
        let local = me_base::Mat3::from_mat4(self.camera.view * draw.model).transpose();
        let extent = |plane: Vec3| {
            let n = local * plane;
            n.y.abs() * half.y + n.x.hypot(n.z) * radius
        };
        // In view space a point fits when z + |x| * proj.x / margin <= distance (likewise y).
        let x = self.camera.proj.x_axis.x / 0.9;
        let y = self.camera.proj.y_axis.y / 0.9;
        let required = extent(Vec3::new(x, 0.0, 1.0))
            .max(extent(Vec3::new(0.0, y, 1.0))).max(extent(Vec3::new(0.0, -y, 1.0)));
        let scaled_radius = half.length() * draw.model.x_axis.truncate().length();
        if required > 0.0 && scaled_radius > 0.0 {
            // Keep geometry behind the near plane even at the closest wheel setting.
            let scale = (ORBIT_DISTANCE.hypot(EYE_HEIGHT) / required).min(0.82 / scaled_radius);
            draw.model = Mat4::from_scale(Vec3::splat(scale)) * draw.model;
        }
    }

    /// Interactive orbitable 3D Mesh / Material Preview scene auto-framed to `(center, radius)`.
    #[allow(clippy::too_many_arguments)]
    pub fn interactive_preview(
        mesh_id: u32,
        mr: Option<MeshRenderer>,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        radius: f32,
        center: Vec3,
        debug_mode: DebugViewMode,
        aspect: f32,
    ) -> Self {
        let mat = mr.unwrap_or(MeshRenderer {
            mesh_id,
            base_color: [0.85, 0.84, 0.80, 1.0],
            metallic: 0.15,
            roughness: 0.42,
            ..Default::default()
        });
        let norm_scale = 0.58 * aspect.clamp(0.25, 1.0) / radius.max(0.05);
        let model = Mat4::from_scale(Vec3::splat(norm_scale))
            * Mat4::from_rotation_x(pitch)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_translation(-center);
        let dist = (ORBIT_DISTANCE * zoom).clamp(0.9, 8.0);
        let eye = Vec3::new(0.0, EYE_HEIGHT, dist);
        let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(
            34.0f32.to_radians(),
            aspect.max(0.25),
            0.05,
            50.0,
        );
        Self {
            camera: ExtractedCamera {
                view,
                proj,
                position: eye,
                clear_color: [49.0 / 255.0, 49.0 / 255.0, 49.0 / 255.0, 1.0],
                projection: CameraProjection::Perspective,
                clear_flags: CameraClearFlags::SolidColor,
                pixel_perfect_2d: None,
                camera_follow_bounds: None,
            },
            active_camera: None,
            camera_cut: false,
            decals: Vec::new(),
            water_surfaces: Vec::new(),
            terrains: Vec::new(),
            dynamic_meshes: Vec::new(),
            reflection_probes: Vec::new(),
            lightmaps: Default::default(),
            render_target_layers_3d: Default::default(),
            render_receiver_layers_3d: Default::default(),
            uses_runtime_display: false,
            aspect: aspect.max(0.25),
            debug_mode,
            env: SceneEnvironment {
                ibl_intensity: 0.55,
                bloom_enabled: false,
                fog_enabled: false,
                ..SceneEnvironment::default()
            },
            post_process_volumes: Vec::new(),
            pipeline: RenderPipelineAsset {
                render_scale: 1.0,
                anti_aliasing: crate::pipeline_asset::AntiAliasingMode::FxaaQuality,
                main_light_shadow_resolution: crate::pipeline_asset::ShadowResolution::Res1024,
                additional_light_shadows: false,
                ssao_full_resolution: false,
                ..RenderPipelineAsset::default()
            },
            dir_light: Some(ExtractedDirLight {
                source: None,
                cast_shadows: true,
                direction: Vec3::new(-0.55, -0.72, -0.42).normalize(),
                color: Vec3::new(1.0, 0.97, 0.92),
                intensity: 3.4,
                ..Default::default()
            }),
            point_light_sources: Vec::new(), spot_lights: Vec::new(),
            point_lights: vec![
                ExtractedPointLight {
                    position: Vec3::new(-2.2, 1.2, 1.8),
                    range: 10.0,
                    color: Vec3::new(0.45, 0.68, 1.0),
                    intensity: 5.5,
                },
                ExtractedPointLight {
                    position: Vec3::new(2.0, -0.8, 1.5),
                    range: 10.0,
                    color: Vec3::new(1.0, 0.72, 0.52),
                    intensity: 4.2,
                },
            ],
            sprites: Vec::new(),
            #[cfg(feature = "assets")]
            sprite_masks: Vec::new(),
            sprite_mask_receivers: Default::default(),
            #[cfg(feature = "assets")]
            sprite_shapes_2d: Vec::new(),
            trails_2d: Vec::new(), lines_2d: Vec::new(), line_diagnostics_2d: Vec::new(), sorting_groups_2d: Default::default(),
            #[cfg(feature = "vfx")]
            particle_draws_2d: Default::default(),
            #[cfg(feature = "vfx")]
            particle_draws_3d: Default::default(),
            #[cfg(feature = "assets")]
            tilemaps: ExtractedTilemaps::default(),
            lighting_2d: ExtractedLighting2D::default(),
            #[cfg(feature = "anim")]
            skin_matrices: vec![SkinMatrixGpu::IDENTITY],
            #[cfg(feature = "assets")]
            preview_model_sections: None,
            #[cfg(feature = "surface-shader")]
            surface_shaders: None,
            property_blocks: HashMap::new(),
            surface_time: 0.0,
            lod_groups: Default::default(),
            draws: vec![ExtractedMeshDraw {
                entity: Entity::PLACEHOLDER,
                stable_id: None,
                dynamic_occlusion: mat.dynamic_occlusion,
                static_occlusion: false,
                mesh_id,
                #[cfg(all(feature = "anim", feature = "assets"))]
                skin: None,
                model,
                base_color: mat.base_color,
                metallic_roughness_model: [
                    mat.metallic.clamp(0.0, 1.0),
                    mat.roughness.clamp(0.04, 1.0),
                    mat.shading_model as f32,
                    mat.albedo_tex as f32,
                ],
                emissive: [mat.emissive[0], mat.emissive[1], mat.emissive[2], mat.normal_tex as f32],
                uv_scale_offset: [mat.uv_tiling[0], mat.uv_tiling[1], mat.uv_offset[0], mat.uv_offset[1]],
                render_flags: [
                    if mat.receive_shadows { 1.0 } else { 0.0 },
                    mat.normal_scale,
                    ShadowCastingMode::On as u8 as f32,
                    if mat.transparent { 1.0 } else { 0.0 },
                ],
                tex_extra: [
                    mat.orm_tex as f32,
                    mat.emissive_tex as f32,
                    mat.alpha_cutoff,
                    if mat.double_sided { 1.0 } else { 0.0 },
                ],
                wind_sway: [0.0; 4],
                clearcoat_aniso: [0.0; 4],
                subsurface_color: [0.0; 4],
                subsurface_params: [0.0; 4],
                morph_weights: Vec::new(),
                custom_params: [[0.0; 4]; 4],
            }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_preview_orbit_keeps_the_top_visible_and_fits_every_corner() {
        let center = Vec3::new(3.0, 4.0, -1.0);
        for size in [Vec3::new(32.0, 7.91, 32.0), Vec3::new(1.0, 20.0, 1.0), Vec3::new(2.0, 0.0, 7.0)] {
            for aspect in [0.25, 0.7, 1.0, 2.5] {
                let mut first = None;
                for yaw in [0.0, 0.42, 1.2, 2.5, std::f32::consts::PI, 4.6, 5.3] {
                    let mut scene = ExtractedScene::interactive_preview(6, None, yaw, 0.4, 1.0, size.length() * 0.5, center, DebugViewMode::Lit, aspect);
                    scene.fit_preview_bounds(size);
                    let model = scene.draws[0].model;
                    let scale = model.transform_vector3(Vec3::X).length();
                    assert!((scale - *first.get_or_insert(scale)).abs() < 1e-5);
                    assert!(model.transform_point3(center).length() < 1e-5);
                    assert!(model.transform_vector3(Vec3::Y).normalize().dot(scene.camera.position.normalize()) > 0.4);
                    let mvp = scene.camera.proj * scene.camera.view * model;
                    for i in 0..8 {
                        let sign = |bit| if i & bit == 0 { -1.0 } else { 1.0 };
                        let corner = center + 0.5 * size * Vec3::new(sign(1), sign(2), sign(4));
                        let point = mvp.project_point3(corner);
                        assert!(point.x.abs().max(point.y.abs()) <= 0.901 && (0.0..=1.0).contains(&point.z), "{point:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn mesh_preview_orbit_preserves_zoom_and_handles_empty_bounds() {
        for zoom in [0.45, 1.0, 3.0] {
            let mut scene = ExtractedScene::interactive_preview(2, None, 0.42, 0.4, zoom, 1.0, Vec3::ZERO, DebugViewMode::Lit, 2.5);
            let unframed = scene.draws[0].model;
            scene.fit_preview_bounds(Vec3::ZERO);
            assert_eq!(scene.draws[0].model, unframed);
            scene.fit_preview_bounds(Vec3::new(1.0, 0.0, 1.0));
            assert_eq!(scene.camera.position.z, ORBIT_DISTANCE * zoom);
            assert!(scene.draws[0].model.is_finite());
        }
    }
}
