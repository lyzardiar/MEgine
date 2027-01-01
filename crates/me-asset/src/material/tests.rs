use super::*;

#[test]
fn property_id_fnv1a_is_const_deterministic_and_distinct() {
    const BASE_COLOR: PropertyId = PropertyId::from_name("_BaseColor");
    const METALLIC: PropertyId = PropertyId::from_name("_Metallic");
    assert_eq!(BASE_COLOR, PropertyId::from_name("_BaseColor"));
    assert_ne!(BASE_COLOR, METALLIC);
    assert_eq!(PropertyId::from_name("").raw(), 0xcbf2_9ce4_8422_2325);
    assert_eq!(
        BASE_COLOR.raw(),
        PropertyId::from_name("_BaseColor").raw()
    );
}

#[test]
fn shading_model_includes_standard_id() {
    assert_eq!(ShadingModel::Standard.id(), 3);
    assert!(ShadingModel::is_valid_id(ShadingModel::Standard.id()));
    assert_eq!(ShadingModel::id_from_legacy_shader("standard"), Some(3));
}

#[test]
fn material_property_value_conversions_work() {
    assert_eq!(MaterialPropertyValue::Float(0.5).as_f32(), Some(0.5));
    assert_eq!(MaterialPropertyValue::Float(0.5).to_vec4(), [0.5, 0.0, 0.0, 0.0]);
    assert_eq!(MaterialPropertyValue::Vec2([1.0, 2.0]).to_vec4(), [1.0, 2.0, 0.0, 0.0]);
    assert_eq!(MaterialPropertyValue::Vec3([1.0, 2.0, 3.0]).to_vec4(), [1.0, 2.0, 3.0, 0.0]);
    assert_eq!(MaterialPropertyValue::Vec4([1.0, 2.0, 3.0, 4.0]).to_vec4(), [1.0, 2.0, 3.0, 4.0]);
    assert_eq!(MaterialPropertyValue::Color([0.2, 0.4, 0.6, 0.8]).to_vec4(), [0.2, 0.4, 0.6, 0.8]);
    assert_eq!(
        MaterialPropertyValue::HdrColor { color: [1.0, 0.5, 0.25], intensity: 4.0 }.to_vec4(),
        [4.0, 2.0, 1.0, 1.0]
    );
    assert_eq!(MaterialPropertyValue::Bool(true).as_bool(), Some(true));
    assert_eq!(MaterialPropertyValue::Bool(true).as_f32(), Some(1.0));
    assert_eq!(MaterialPropertyValue::Bool(false).to_vec4(), [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(MaterialPropertyValue::Int(3).as_i32(), Some(3));
    assert_eq!(MaterialPropertyValue::Int(3).as_f32(), Some(3.0));
    assert_eq!(MaterialPropertyValue::Vec2([1.0, 2.0]).as_f32(), None);
}

#[test]
fn all_fourteen_presets_apply_cleanly() {
    assert_eq!(MaterialPreset::ALL.len(), 14);
    for &preset in MaterialPreset::ALL {
        assert!(!preset.label().is_empty());
        let mat = MaterialAsset::from_preset(preset);
        assert!(mat.render_queue >= 1000);
        match preset {
            MaterialPreset::Opaque => assert_eq!(mat.blend_mode, MaterialBlendMode::Opaque),
            MaterialPreset::Cutout => assert_eq!(mat.alpha_mode, AlphaMode::Mask),
            MaterialPreset::Transparent => {
                assert_eq!(mat.blend_mode, MaterialBlendMode::AlphaBlend);
                assert!(!mat.effective_depth_write());
            }
            MaterialPreset::Fade => {
                assert_eq!(mat.blend_mode, MaterialBlendMode::AlphaBlend);
                assert!(mat.has_keyword("_ALPHAFADE_ON"));
            }
            MaterialPreset::Additive => assert_eq!(mat.blend_mode, MaterialBlendMode::Additive),
            MaterialPreset::Multiply => assert_eq!(mat.blend_mode, MaterialBlendMode::Multiply),
            MaterialPreset::Glass => {
                assert_eq!(mat.blend_mode, MaterialBlendMode::Premultiplied);
                assert_eq!(mat.clearcoat, 1.0);
                assert_eq!(
                    mat.get_property_by_id(PropertyId::from_name("_IOR")).map(|(_, v)| *v),
                    Some(MaterialPropertyValue::Float(1.52))
                );
            }
            MaterialPreset::Foliage => {
                assert_eq!(mat.shading_model, ShadingModel::PbrFoliage);
                assert!(mat.double_sided);
            }
            MaterialPreset::CarPaint => {
                assert_eq!(mat.clearcoat, 1.0);
                assert!(mat.metallic > 0.5);
            }
            MaterialPreset::Skin => assert!(mat.subsurface_strength > 0.0),
            MaterialPreset::Cloth => assert!(mat.anisotropy > 0.0),
            MaterialPreset::EmissiveNeon => {
                assert!(mat.emissive_strength > 1.0);
                assert!(mat.has_keyword("_EMISSION"));
            }
            MaterialPreset::StylizedToon => assert_eq!(mat.shading_model, ShadingModel::Toon),
            MaterialPreset::Unlit => assert_eq!(mat.shading_model, ShadingModel::Unlit),
        }
    }
}

#[test]
fn preset_apply_preserves_existing_textures_and_parent_link() {
    let guid = AssetGuid([7; 16]);
    let parent_guid = AssetGuid([9; 16]);
    let mut mat = MaterialAsset {
        base_color_texture: Some(guid),
        parent: Some(parent_guid),
        parent_path: Some("assets/Base.mmat.ron".into()),
        ..Default::default()
    };
    MaterialPreset::CarPaint.apply(&mut mat);
    assert_eq!(mat.base_color_texture, Some(guid));
    assert_eq!(mat.parent, Some(parent_guid));
    assert_eq!(mat.parent_path.as_deref(), Some("assets/Base.mmat.ron"));
    assert_eq!(mat.clearcoat, 1.0);
}

#[test]
fn material_variant_inherits_overrides_and_reverts() {
    let parent_guid = AssetGuid([1; 16]);
    let tex_guid = AssetGuid([2; 16]);
    let mut parent = MaterialAsset {
        base_color: [0.2, 0.4, 0.8, 1.0],
        metallic: 0.9,
        roughness: 0.2,
        base_color_texture: Some(tex_guid),
        uv_tiling: [2.0, 2.0],
        render_queue: 2050,
        ..Default::default()
    };
    parent.set_keyword("_BASE_KW", true);
    parent.properties.insert("_Scale".into(), MaterialPropertyValue::Float(1.0));
    parent.properties.insert("_Shared".into(), MaterialPropertyValue::Int(7));

    let mut variant = MaterialAsset {
        parent: Some(parent_guid),
        base_color: [1.0, 0.1, 0.1, 1.0],
        metallic: 0.0,
        roughness: 0.9,
        render_queue: 3000,
        ..Default::default()
    };
    variant.mark_overridden("base_color");
    variant.mark_overridden("render_queue");
    variant.set_keyword("_CHILD_KW", true);
    variant.properties.insert("_Scale".into(), MaterialPropertyValue::Float(2.5));

    assert!(variant.is_variant());
    assert!(variant.is_overridden("base_color"));
    assert!(!variant.is_overridden("metallic"));

    let resolved = variant.resolve_with_parent(&parent);
    assert_eq!(resolved.base_color, [1.0, 0.1, 0.1, 1.0]);
    assert_eq!(resolved.render_queue, 3000);
    // Non-overridden fields come from parent.
    assert_eq!(resolved.metallic, 0.9);
    assert_eq!(resolved.roughness, 0.2);
    assert_eq!(resolved.base_color_texture, Some(tex_guid));
    assert_eq!(resolved.uv_tiling, [2.0, 2.0]);
    // Properties and keywords merge.
    assert_eq!(resolved.properties.get("_Scale"), Some(&MaterialPropertyValue::Float(2.5)));
    assert_eq!(resolved.properties.get("_Shared"), Some(&MaterialPropertyValue::Int(7)));
    assert!(resolved.has_keyword("_BASE_KW"));
    assert!(resolved.has_keyword("_CHILD_KW"));

    assert!(variant.revert_field("base_color", &parent));
    assert!(!variant.is_overridden("base_color"));
    assert_eq!(variant.base_color, parent.base_color);
    assert!(!variant.revert_field("nonexistent_field", &parent));
}

#[cfg(feature = "ron-format")]
#[test]
fn legacy_mmat_ron_deserializes_with_advanced_pbr_defaults() {
    let legacy = r#"(
        schema_version: 2,
        shading_model: Pbr,
        base_color: (1.0, 1.0, 1.0, 1.0),
        metallic: 0.0,
        roughness: 0.5,
        emissive: (0.0, 0.0, 0.0),
        emissive_strength: 1.0,
        normal_scale: 1.0,
        occlusion_strength: 1.0,
        alpha_mode: Opaque,
        alpha_cutoff: 0.5,
        double_sided: false,
        base_color_texture: None,
        normal_texture: None,
        metallic_roughness_texture: None,
        emissive_texture: None,
        surface_shader: None,
    )"#;
    let parsed = MaterialAsset::from_ron(legacy).unwrap();
    assert_eq!(parsed, MaterialAsset::default());
    assert_eq!(parsed.clearcoat, 0.0);
    assert_eq!(parsed.clearcoat_roughness, 0.1);
    assert_eq!(parsed.subsurface_color, [1.0, 0.35, 0.25]);
    assert_eq!(parsed.subsurface_strength, 0.0);
    assert_eq!(parsed.subsurface_wrap, 0.5);
    assert_eq!(parsed.subsurface_thickness, 1.0);
    assert_eq!(parsed.anisotropy, 0.0);
    assert_eq!(parsed.anisotropy_rotation, 0.0);
    assert_eq!(parsed.uv_tiling, [1.0, 1.0]);
    assert_eq!(parsed.uv_offset, [0.0, 0.0]);
    assert_eq!(parsed.detail_tiling, [1.0, 1.0]);
    assert_eq!(parsed.detail_normal_scale, 1.0);
    assert_eq!(parsed.blend_mode, MaterialBlendMode::Opaque);
    assert_eq!(parsed.cull_mode, MaterialCullMode::Back);
    assert_eq!(parsed.depth_write, None);
    assert_eq!(parsed.depth_compare, MaterialDepthCompare::LessEqual);
    assert_eq!(parsed.render_queue, 2000);
    assert!(parsed.keywords.is_empty());
    assert!(parsed.properties.is_empty());
    assert!(!parsed.is_variant());
}

#[cfg(feature = "ron-format")]
#[test]
fn advanced_pbr_fields_round_trip_ron() {
    let mut mat = MaterialAsset {
        clearcoat: 0.85,
        clearcoat_roughness: 0.22,
        subsurface_color: [0.9, 0.2, 0.15],
        subsurface_strength: 0.6,
        subsurface_wrap: 0.75,
        subsurface_thickness: 1.8,
        anisotropy: -0.6,
        anisotropy_rotation: 1.25,
        parent: Some(AssetGuid([3; 16])),
        parent_path: Some("assets/Parent.mmat.ron".into()),
        uv_tiling: [4.0, 2.0],
        uv_offset: [0.25, 0.5],
        occlusion_texture: Some(AssetGuid([4; 16])),
        height_texture: Some(AssetGuid([5; 16])),
        detail_albedo_texture: Some(AssetGuid([6; 16])),
        detail_normal_texture: Some(AssetGuid([7; 16])),
        detail_tiling: [8.0, 8.0],
        detail_normal_scale: 0.65,
        blend_mode: MaterialBlendMode::Premultiplied,
        cull_mode: MaterialCullMode::None,
        depth_write: Some(false),
        depth_compare: MaterialDepthCompare::Less,
        render_queue: 3050,
        ..Default::default()
    };
    mat.mark_overridden("clearcoat");
    mat.set_keyword("_DETAIL_MULX2", true);
    mat.properties.insert(
        "_GlowColor".into(),
        MaterialPropertyValue::HdrColor { color: [0.2, 0.8, 1.0], intensity: 3.5 },
    );
    let ron = mat.to_ron_pretty().unwrap();
    let restored = MaterialAsset::from_ron(&ron).unwrap();
    assert_eq!(restored, mat);
}
