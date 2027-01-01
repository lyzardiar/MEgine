//! Final layout before configurable Input Field caret width (MSCENE92).

use super::animator::SerializedAnimatorControllerV98;
use super::timeline::SerializedTimelinePlayerV103;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v93::decode_scene_layout_v93;
use super::v73::archive_scene;
use crate::format::*;
use crate::mesh_textures::MeshTextureRefsV93;

archive_scene!(@controls @material [super::v108_types::WithMaterialV108]
    [super::input_field_v84::InputFieldV92] [UiImage] [super::v107_types::UiTextV107]
    SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D,
    [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV92, SceneV92,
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

pub(in crate::format) fn decode_bin_v92(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout_v93!(
        payload,
        92,
        ArchivedSceneV92,
        SceneV92,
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
        "unrecognized MSCENE92 entity layout".into(),
    ))
}

crate::format::binary::preview::preview_reader!(preview_v92, ArchivedSceneV92, 92, UiImage, row =>
    crate::format::binary::preview::read_option::<MeshTextureRefsV93>(&row.mesh_textures)?.map(Into::into));

#[test]
fn caret_width_mscene92_preserves_input_style_graphics_and_preview() {
    use crate::{CanvasEntityBinding, InputFieldEditStyle, InputTextBinding};

    let style = InputFieldEditStyle {
        caret_color: [0.8, 0.25, 0.4, 0.9],
        selection_color: [0.1, 0.3, 0.7, 0.45],
        caret_blink_interval_ms: 275,
        ..Default::default()
    };
    let input = SerializedUiInputField {
        text: "Draft".into(),
        text_entity: CanvasEntityBinding::Entity(2),
        on_submit: InputTextBinding::ScriptCallback {
            fn_name: "submitDraft".into(),
        },
        on_end_edit: InputTextBinding::ScriptCallback {
            fn_name: "endEditing".into(),
        },
        edit_style: Some(style),
        ..Default::default()
    };
    let image = UiImage {
        sprite_path: "assets/Frame.png".into(),
        fill_center: false,
        pixels_per_unit_multiplier: 2.5,
        ..Default::default()
    };
    let text = UiText {
        text: "<color=#00ff00>Draft</color>".into(),
        rich_text: true,
        linear_gradient: Some(crate::UiImageLinearGradient::DEFAULT),
        override_color_tags: true,
        ..Default::default()
    };
    let renderer = CanvasRendererSettings {
        cull_transparent_mesh: false,
        maskable: true,
    };
    let old = SceneV92 {
        schema_version: 92,
        name: "Input before caret width".into(),
        entities: vec![
            EntityV92 {
                stable_id: 1,
                ui_input_field: Some(input.clone().into()),
                ui_image: Some(image.clone()),
                canvas_renderer: Some(renderer),
                ..Default::default()
            },
            EntityV92 {
                stable_id: 2,
                parent_id: Some(1),
                ui_text: Some(text.clone().into()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut bytes = b"MSCENE92".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let check_preview = |data: &[u8]| {
        let nodes = read_binary_scene_preview(data, 2, || false).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].ui_image.as_ref(), Some(&image));
        assert_eq!(nodes[1].stable_id, 2);
        assert_eq!(nodes[1].parent_id, Some(1));
        assert!(nodes[1].unsupported_components);
    };
    check_preview(&bytes);
    let mut scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].ui_input_field.as_ref(), Some(&input));
    assert_eq!(scene.entities[0].ui_image.as_ref(), Some(&image));
    assert_eq!(scene.entities[0].canvas_renderer, Some(renderer));
    assert_eq!(scene.entities[1].ui_text.as_ref(), Some(&text));
    scene.schema_version = 92;
    let ron = ron::to_string(&scene).unwrap();
    assert!(!ron.contains("caret_width:"));
    scene.schema_version = SCENE_SCHEMA_VERSION;
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);

    let field = scene.entities[0].ui_input_field.as_mut().unwrap();
    assert_eq!(field.effective_edit_style().caret_width, 2);
    field.set_edit_style(InputFieldEditStyle {
        caret_width: 5,
        ..style
    });
    let saved = encode_scene_bin(&scene).unwrap();
    assert!(saved.starts_with(SCENE_BIN_MAGIC));
    check_preview(&saved);
    assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    assert_eq!(
        decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(),
        scene
    );
    bytes[..8].copy_from_slice(SCENE_BIN_MAGIC);
    assert!(decode_scene_bin(&bytes).is_err());
    assert!(read_binary_scene_preview(&bytes, 2, || false).is_err());
}

#[test]
fn caret_width_defaults_and_normalizes_during_edit_and_binding() {
    let mut input: SerializedUiInputField =
        ron::from_str("(edit_style:Some((caret_blink_interval_ms:0)))").unwrap();
    let legacy = input.effective_edit_style();
    assert_eq!(legacy.caret_width, 2);
    assert_eq!(legacy.caret_blink_interval_ms, 0);
    for (width, expected) in [(0, 1), (1, 1), (3, 3), (5, 5), (u32::MAX, 5)] {
        let style = crate::InputFieldEditStyle {
            caret_width: width,
            ..legacy
        };
        input.edit_style = Some(style);
        assert_eq!(input.effective_edit_style().caret_width, expected);
        let rebound = input.clone().map_bindings(std::convert::identity);
        input.set_edit_style(style);
        assert_eq!(input.edit_style.unwrap().caret_width, expected);
        assert_eq!(input, rebound);
    }
    input.set_edit_style(Default::default());
    assert!(input.edit_style.is_none());
    assert_eq!(input.effective_edit_style().caret_width, 2);
}
