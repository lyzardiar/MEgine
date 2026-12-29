use super::*;

impl ExtractedScene {
    /// Standalone 3D PBR Material Preview Sphere scene for the Inspector `Preview` viewport.
    pub fn material_preview(mr: Option<MeshRenderer>, aspect: f32) -> Self {
        Self::interactive_preview(1, mr, 0.0, 0.18, 1.0, 0.5, Vec3::ZERO, DebugViewMode::Lit, aspect)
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
        let norm_scale = 0.58 / radius.max(0.05);
        let model = Mat4::from_scale(Vec3::splat(norm_scale))
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_rotation_x(pitch)
            * Mat4::from_translation(-center);
        let dist = (2.25 * zoom).clamp(0.9, 8.0);
        let eye = Vec3::new(0.0, 0.16, dist);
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
            uses_runtime_display: false,
            aspect: aspect.max(0.25),
            debug_mode,
            env: SceneEnvironment {
                ibl_intensity: 0.55,
                bloom_enabled: false,
                fog_enabled: false,
                ..SceneEnvironment::default()
            },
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
            lod_groups: Default::default(),
            draws: vec![ExtractedMeshDraw {
                entity: Entity::PLACEHOLDER,
                stable_id: None,
                dynamic_occlusion: mat.dynamic_occlusion,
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
            }],
        }
    }
}
