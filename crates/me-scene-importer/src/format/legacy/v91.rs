//! Final layout before Image tiling options and Text colors (MSCENE91).

use super::animator::SerializedAnimatorControllerV98;
use super::timeline::SerializedTimelinePlayerV103;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v93::decode_scene_layout_v93;
use super::v73::archive_scene;
use crate::format::*;
use crate::mesh_textures::MeshTextureRefsV93;
use crate::{UiTextAlignH, UiTextAlignV, UiTextAutoSize};
use me_base::{AssetGuid, FontAssetRef};

/// Inline layout shared by MSCENE83 through MSCENE91.
#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(super) struct ImageV91 {
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    draw_mode: me_base::SpriteDrawMode,
    color: [f32; 4],
    preserve_aspect: bool,
    corner_radius: f32,
    clip_children: bool,
    raycast_target: bool,
    raycast_padding: [f32; 4],
    fill: me_base::ImageFillConfig,
    alpha_hit_threshold: Option<f32>,
    render_texture_guid: Option<AssetGuid>,
    render_texture_path: String,
    linear_gradient: Option<crate::UiImageLinearGradient>,
}

impl From<ImageV91> for UiImage {
    fn from(value: ImageV91) -> Self {
        Self {
            sprite_guid: value.sprite_guid,
            sprite_path: value.sprite_path,
            sprite_slice_id: value.sprite_slice_id,
            draw_mode: value.draw_mode,
            color: value.color,
            preserve_aspect: value.preserve_aspect,
            corner_radius: value.corner_radius,
            clip_children: value.clip_children,
            raycast_target: value.raycast_target,
            raycast_padding: value.raycast_padding,
            fill: value.fill,
            alpha_hit_threshold: value.alpha_hit_threshold,
            render_texture_guid: value.render_texture_guid,
            render_texture_path: value.render_texture_path,
            linear_gradient: value.linear_gradient,
            fill_center: true,
            pixels_per_unit_multiplier: 1.0,
        }
    }
}

#[cfg(test)]
impl From<UiImage> for ImageV91 {
    fn from(value: UiImage) -> Self {
        Self {
            sprite_guid: value.sprite_guid,
            sprite_path: value.sprite_path,
            sprite_slice_id: value.sprite_slice_id,
            draw_mode: value.draw_mode,
            color: value.color,
            preserve_aspect: value.preserve_aspect,
            corner_radius: value.corner_radius,
            clip_children: value.clip_children,
            raycast_target: value.raycast_target,
            raycast_padding: value.raycast_padding,
            fill: value.fill,
            alpha_hit_threshold: value.alpha_hit_threshold,
            render_texture_guid: value.render_texture_guid,
            render_texture_path: value.render_texture_path,
            linear_gradient: value.linear_gradient,
        }
    }
}

/// Inline layout shared by MSCENE86 through MSCENE91.
#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(super) struct TextV91 {
    text: String,
    font: Option<FontAssetRef>,
    fallback_fonts: Vec<FontAssetRef>,
    font_size: f32,
    auto_size: UiTextAutoSize,
    line_height_scale: f32,
    color: [f32; 4],
    h_align: UiTextAlignH,
    v_align: UiTextAlignV,
    wrap: bool,
    raycast_target: bool,
    raycast_padding: [f32; 4],
    rich_text: bool,
    underline: bool,
    strikethrough: bool,
    inline_sprites_enabled: bool,
    inline_sprite_bindings: Vec<crate::InlineSpriteBinding>,
}

impl From<TextV91> for UiText {
    fn from(value: TextV91) -> Self {
        Self {
            text: value.text,
            font: value.font,
            fallback_fonts: value.fallback_fonts,
            font_size: value.font_size,
            auto_size: value.auto_size,
            line_height_scale: value.line_height_scale,
            color: value.color,
            h_align: value.h_align,
            v_align: value.v_align,
            wrap: value.wrap,
            raycast_target: value.raycast_target,
            raycast_padding: value.raycast_padding,
            rich_text: value.rich_text,
            underline: value.underline,
            strikethrough: value.strikethrough,
            inline_sprites_enabled: value.inline_sprites_enabled,
            inline_sprite_bindings: value.inline_sprite_bindings,
            linear_gradient: None,
            override_color_tags: false,
            ..Default::default()
        }
    }
}

#[cfg(test)]
impl From<UiText> for TextV91 {
    fn from(value: UiText) -> Self {
        Self {
            text: value.text,
            font: value.font,
            fallback_fonts: value.fallback_fonts,
            font_size: value.font_size,
            auto_size: value.auto_size,
            line_height_scale: value.line_height_scale,
            color: value.color,
            h_align: value.h_align,
            v_align: value.v_align,
            wrap: value.wrap,
            raycast_target: value.raycast_target,
            raycast_padding: value.raycast_padding,
            rich_text: value.rich_text,
            underline: value.underline,
            strikethrough: value.strikethrough,
            inline_sprites_enabled: value.inline_sprites_enabled,
            inline_sprite_bindings: value.inline_sprite_bindings,
        }
    }
}

archive_scene!(@controls @material [super::v108_types::WithMaterialV108]
    [super::input_field_v84::InputFieldV92] [ImageV91] [TextV91]
    SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D,
    [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV91, SceneV91,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>,
    navmesh_link_3d: Option<crate::NavMeshLink3D>,
    one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>,
    animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>,
    static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
    prefab_audio_tracked: bool,
    mesh_textures: Option<MeshTextureRefsV93>,
    collider_2d_material_path: String,
    tilemap_collider_2d_material_path: String,
    canvas_renderer: Option<CanvasRendererSettings>);

pub(in crate::format) fn decode_bin_v91(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout_v93!(
        payload,
        91,
        ArchivedSceneV91,
        SceneV91,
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
        collider_2d_material_path,
        tilemap_collider_2d_material_path,
        canvas_renderer
    );
    Err(SceneFormatError::Binary(
        "unrecognized MSCENE91 entity layout".into(),
    ))
}

#[test]
fn canvas_style_mscene91_preserves_existing_graphics_and_renderer_presence() {
    let image = UiImage {
        sprite_path: "assets/Frame.png".into(),
        raycast_padding: [1.0, 2.0, 3.0, 4.0],
        alpha_hit_threshold: Some(0.5),
        linear_gradient: Some(crate::UiImageLinearGradient::DEFAULT),
        ..Default::default()
    };
    let text = UiText {
        text: "<color=#00ff00>Green</color>".into(),
        rich_text: true,
        underline: true,
        strikethrough: true,
        auto_size: UiTextAutoSize {
            enabled: true,
            min: 9.0,
            max: 40.0,
        },
        inline_sprites_enabled: true,
        ..Default::default()
    };
    let renderer = CanvasRendererSettings {
        cull_transparent_mesh: false,
        maskable: true,
    };
    let old = SceneV91 {
        schema_version: 91,
        name: "Graphics".into(),
        entities: vec![
            EntityV91 {
                stable_id: 1,
                ui_image: Some(image.clone().into()),
                canvas_renderer: Some(renderer),
                ..Default::default()
            },
            EntityV91 {
                stable_id: 2,
                ui_text: Some(text.clone().into()),
                canvas_renderer: Some(Default::default()),
                ..Default::default()
            },
            EntityV91 {
                stable_id: 3,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut bytes = b"MSCENE91".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].ui_image.as_ref(), Some(&image));
    assert_eq!(scene.entities[1].ui_text.as_ref(), Some(&text));
    assert_eq!(scene.entities[0].canvas_renderer, Some(renderer));
    assert_eq!(scene.entities[1].canvas_renderer, Some(Default::default()));
    assert_eq!(scene.entities[2].canvas_renderer, None);

    // Omitted v92 fields must also round-trip through v91 RON.
    scene.schema_version = 91;
    let ron = ron::to_string(&scene).unwrap();
    assert!(!ron.contains("fill_center:"));
    assert!(!ron.contains("pixels_per_unit_multiplier:"));
    assert!(!ron.contains("override_color_tags:"));
    assert_eq!(ron.matches("linear_gradient:").count(), 1);
    scene.schema_version = SCENE_SCHEMA_VERSION;
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);

    let graphic = scene.entities[0].ui_image.as_mut().unwrap();
    graphic.fill_center = false;
    graphic.pixels_per_unit_multiplier = 2.5;
    let label = scene.entities[1].ui_text.as_mut().unwrap();
    label.linear_gradient = Some(crate::UiImageLinearGradient {
        direction: crate::UiImageGradientDirection::Vertical,
        reverse: true,
        ..Default::default()
    });
    label.override_color_tags = true;
    let saved = encode_scene_bin(&scene).unwrap();
    assert!(saved.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    assert_eq!(
        decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(),
        scene
    );
    bytes[..8].copy_from_slice(SCENE_BIN_MAGIC);
    assert!(decode_scene_bin(&bytes).is_err());
}

#[test]
fn canvas_style_pixels_per_unit_multiplier_preserves_source_and_guards_rendering() {
    for value in [0.01, 0.25, 1.0, 2.5, 100.0] {
        let image = UiImage {
            pixels_per_unit_multiplier: value,
            ..Default::default()
        };
        assert_eq!(image.effective_pixels_per_unit_multiplier(), value);
    }
    for value in [
        f32::NEG_INFINITY,
        -1.0,
        0.0,
        0.009,
        100.01,
        f32::INFINITY,
        f32::NAN,
    ] {
        let image = UiImage {
            pixels_per_unit_multiplier: value,
            ..Default::default()
        }
        .normalized();
        assert_eq!(image.effective_pixels_per_unit_multiplier(), 1.0);
        assert_eq!(image.pixels_per_unit_multiplier.to_bits(), value.to_bits());
    }
}

#[test]
fn mscene91_original_upgrades_canvas() {
    // Written by the scene writer at bbd10335bf3e0175670857f7645f80bdca15ca44.
    let scene = assert_original_mscene91(include_bytes!("fixtures/mscene91-original.bin"));
    assert_eq!(scene.entities.len(), 3);
    assert!(scene.entities.iter().any(|row| row.ui_canvas.is_some()));
    assert!(scene.entities.iter().any(|row| row.ui_image.is_some()));
    assert!(scene.entities.iter().any(|row| row.ui_text.as_ref().is_some_and(|text| text.text == "Historical Canvas label")));
}

#[test]
#[ignore = "set ME_MSCENE91_PROBE to a Canvas scene saved by the v91 writer"]
fn canvas_style_load_original_mscene91_probe() {
    let path = std::env::var_os("ME_MSCENE91_PROBE").expect("a v91 scene path");
    let bytes = std::fs::read(path).unwrap();
    assert_original_mscene91(&bytes);
}

#[cfg(test)]
fn assert_original_mscene91(bytes: &[u8]) -> SceneAsset {
    assert!(bytes.starts_with(b"MSCENE91"));
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_bin_with_diagnostics(bytes, &mut diagnostics).unwrap();
    assert_eq!((diagnostics.source_schema_version, scene.schema_version), (91, SCENE_SCHEMA_VERSION));
    assert!(diagnostics.upgraded_from_legacy());
    let images = scene
        .entities
        .iter()
        .filter_map(|row| row.ui_image.as_ref());
    let labels = scene.entities.iter().filter_map(|row| row.ui_text.as_ref());
    for image in images {
        assert!(image.fill_center);
        assert_eq!(image.pixels_per_unit_multiplier, 1.0);
    }
    for label in labels {
        assert!(label.linear_gradient.is_none());
        assert!(!label.override_color_tags);
    }
    assert!(scene.entities.iter().any(|row| row.ui_image.is_some()
        && row.canvas_renderer
            == Some(CanvasRendererSettings {
                cull_transparent_mesh: false,
                maskable: true
            })));
    assert!(scene.entities.iter().any(|row| row.ui_text.is_some()
        && row.canvas_renderer
            == Some(CanvasRendererSettings {
                cull_transparent_mesh: true,
                maskable: false
            })));
    assert!(
        scene
            .entities
            .iter()
            .any(|row| row.canvas_renderer.is_none())
    );
    let upgraded = encode_scene_bin(&scene).unwrap();
    assert!(upgraded.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(me_scene::format::decode_scene_bin(&upgraded).unwrap(), scene);
    scene
}

crate::format::binary::preview::preview_reader!(preview_v91, ArchivedSceneV91, 91, ImageV91, row =>
    crate::format::binary::preview::read_option::<MeshTextureRefsV93>(&row.mesh_textures)?.map(Into::into));
