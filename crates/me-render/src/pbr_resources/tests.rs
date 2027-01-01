use super::{
    FrameGlobals, GpuDrawObject, POST_BLOOM_SSAO_WGSL, ShadowPassUniform, TONEMAP_AGX_WGSL,
    pbr_forward_wgsl, shadow_wgsl, wgpu,
};
use wgpu::naga::{
    Block, Module, ShaderStage, Statement, TypeInner,
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

fn parse_and_validate(name: &str, source: &str) -> Module {
    let module = wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
    module
}

fn assert_wgsl_struct_offsets(
    module: &Module,
    shader_name: &str,
    struct_name: &str,
    expected_size: usize,
    exact_size: bool,
    fields: &[(&str, usize)],
) {
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some(struct_name))
        .unwrap_or_else(|| panic!("{shader_name}: missing {struct_name} struct"));
    let TypeInner::Struct { members, span } = &ty.inner else {
        panic!("{shader_name}: {struct_name} is not a struct");
    };
    if exact_size {
        assert_eq!(*span as usize, expected_size, "{shader_name}: {struct_name} byte size mismatch");
    } else {
        assert!(*span as usize <= expected_size, "{shader_name}: {struct_name} exceeds host buffer");
    }
    for &(field, expected) in fields {
        let actual = members
            .iter()
            .find(|m| m.name.as_deref() == Some(field))
            .unwrap_or_else(|| panic!("{shader_name}: missing {struct_name}.{field}"))
            .offset as usize;
        assert_eq!(actual, expected, "{shader_name}: {struct_name}.{field} offset mismatch");
    }
}

fn can_discard(module: &Module, block: &Block) -> bool {
    block.iter().any(|stmt| match stmt {
        Statement::Kill => true,
        Statement::Block(block) => can_discard(module, block),
        Statement::If { accept, reject, .. } => can_discard(module, accept) || can_discard(module, reject),
        Statement::Switch { cases, .. } => cases.iter().any(|case| can_discard(module, &case.body)),
        Statement::Loop { body, continuing, .. } => can_discard(module, body) || can_discard(module, continuing),
        Statement::Call { function, .. } => can_discard(module, &module.functions[*function].body),
        _ => false,
    })
}

#[cfg(feature = "surface-shader")]
#[test]
fn custom_surface_hook_validates_for_both_forward_backends() {
    use me_asset::surface_shader::graph::{Graph, compile_graph};
    let program = me_asset::surface_shader::Program::compile(
        "const RED = 0.7; @fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> { return vec4<f32>(RED, uv.x, 0.0, 0.0); }",
    )
    .unwrap();
    for program in [program, compile_graph(&Graph::default()).unwrap().program] {
        for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
            let source = super::pbr_forward_with_surface(backend, &program, false);
            parse_and_validate(&format!("{backend:?}"), &source);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn pbr_forward_translates_to_gles() {
    use wgpu::naga::back::{glsl, pipeline_constants::process_overrides};

    let module = wgsl::parse_str(&pbr_forward_wgsl(wgpu::Backend::Gl)).unwrap();
    let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap();
    let options = glsl::Options { version: glsl::Version::Embedded { version: 310, is_webgl: false }, ..Default::default() };
    for entry in ["fs_main", "fs_opaque_msaa", "fs_main_a2c"] {
        let (module, info) = process_overrides(&module, &info, Some((ShaderStage::Fragment, entry)), &Default::default()).unwrap();
        let pipeline = glsl::PipelineOptions { shader_stage: ShaderStage::Fragment, entry_point: entry.into(), multiview: None };
        glsl::Writer::new(String::new(), &module, &info, &options, &pipeline, Default::default())
            .unwrap()
            .write()
            .unwrap_or_else(|error| panic!("{entry}: {error}"));
    }
}

#[test]
fn directional_pcf_uses_one_static_sample_per_disk_ring() {
    use wgpu::naga::{Expression, Literal};

    let module = wgsl::parse_str(&pbr_forward_wgsl(wgpu::Backend::Vulkan)).unwrap();
    let cascade = module.functions.iter().find(|(_, f)| f.name.as_deref() == Some("sample_shadow_cascade")).unwrap().1;
    let mut taps = 0;
    // Each equal-area ring must have one constant offset. Keep the taps outside a dynamically indexed loop.
    for statement in cascade.body.iter() {
        let Statement::Call { function, arguments, .. } = statement else { continue };
        if module.functions[*function].name.as_deref() != Some("sample_directional_pcf_tap") { continue; }
        let Expression::Compose { components, .. } = &cascade.expressions[arguments[2]] else { panic!("expected a constant PCF offset") };
        let radius_squared = components.iter().map(|&h| match cascade.expressions[h] {
            Expression::Literal(Literal::F32(v)) => v * v,
            _ => panic!("expected a literal PCF coordinate"),
        }).sum::<f32>();
        assert_eq!((radius_squared * 16.0) as usize, taps);
        taps += 1;
    }
    assert_eq!(taps, 16);
}

#[test]
fn tonemap_agx_and_frame_globals_shaders_validate() {
    let common_fields = [
        ("dof_params", std::mem::offset_of!(FrameGlobals, dof_params)),
        ("prev_view_proj", std::mem::offset_of!(FrameGlobals, prev_view_proj)),
        ("motion_blur_params", std::mem::offset_of!(FrameGlobals, motion_blur_params)),
        ("light_layer_masks", std::mem::offset_of!(FrameGlobals, light_layer_masks)),
        ("color_grading_params", std::mem::offset_of!(FrameGlobals, color_grading_params)),
        ("color_grading_lift", std::mem::offset_of!(FrameGlobals, color_grading_lift)),
        ("color_grading_gamma", std::mem::offset_of!(FrameGlobals, color_grading_gamma)),
        ("color_grading_gain", std::mem::offset_of!(FrameGlobals, color_grading_gain)),
        ("vignette_params", std::mem::offset_of!(FrameGlobals, vignette_params)),
        ("vignette_color", std::mem::offset_of!(FrameGlobals, vignette_color)),
    ];
    let sky_wind_fields = [
        ("sky_params", std::mem::offset_of!(FrameGlobals, sky_params)),
        ("sky_zenith", std::mem::offset_of!(FrameGlobals, sky_zenith)),
        ("sky_horizon", std::mem::offset_of!(FrameGlobals, sky_horizon)),
        ("sky_ground", std::mem::offset_of!(FrameGlobals, sky_ground)),
        ("wind_params", std::mem::offset_of!(FrameGlobals, wind_params)),
        ("wind_extra", std::mem::offset_of!(FrameGlobals, wind_extra)),
    ];
    let fg_size = std::mem::size_of::<FrameGlobals>();
    let sources = [
        ("tonemap_agx", TONEMAP_AGX_WGSL, true),
        ("post_bloom_ssao", POST_BLOOM_SSAO_WGSL, false),
        ("post_dof", crate::passes::POST_DOF_WGSL, false),
        ("post_motion_blur", crate::passes::POST_MOTION_BLUR_WGSL, false),
        ("decal_box", crate::passes::DECAL_BOX_WGSL, false),
        ("water_surface", crate::passes::WATER_SURFACE_WGSL, true),
    ];
    for (name, source, check_full) in sources {
        let module = parse_and_validate(name, source);
        assert_wgsl_struct_offsets(&module, name, "FrameGlobals", fg_size, check_full, &common_fields);
        if check_full {
            assert_wgsl_struct_offsets(&module, name, "FrameGlobals", fg_size, true, &sky_wind_fields);
        }
    }
    let fwd_mod = parse_and_validate("pbr_forward", &pbr_forward_wgsl(wgpu::Backend::Vulkan));
    assert_wgsl_struct_offsets(&fwd_mod, "pbr_forward", "FrameGlobals", fg_size, true, &[
        ("reflection_probe_boxes_min", std::mem::offset_of!(FrameGlobals, reflection_probe_boxes_min)),
        ("reflection_probe_boxes_max", std::mem::offset_of!(FrameGlobals, reflection_probe_boxes_max)),
        ("sky_params", std::mem::offset_of!(FrameGlobals, sky_params)),
        ("wind_extra", std::mem::offset_of!(FrameGlobals, wind_extra)),
    ]);
    assert!(fwd_mod.entry_points.iter().any(|e| e.stage == ShaderStage::Fragment && e.name == "fs_wboit"));
    parse_and_validate("wboit_composite", crate::passes::WBOIT_COMPOSITE_WGSL);
    let dof_mod = wgsl::parse_str(crate::passes::POST_DOF_WGSL).unwrap();
    assert!(dof_mod.entry_points.iter().any(|e| e.stage == ShaderStage::Fragment && e.name == "fs_dof_coc_dilate"));
}

#[test]
fn decal_receiver_shader_validates_for_single_and_multisampled_depth() {
    let module = parse_and_validate("decal_box", crate::passes::DECAL_BOX_WGSL);
    for name in ["fs_decal", "fs_decal_msaa"] {
        let fragment = module.entry_points.iter().find(|entry| entry.stage == ShaderStage::Fragment && entry.name == name).unwrap();
        assert!(can_discard(&module, &fragment.function.body));
    }
}

#[test]
fn gpu_draw_object_layout_matches_forward_and_shadow_shaders() {
    let draw_fields = [
        ("lod_fade", std::mem::offset_of!(GpuDrawObject, lod_fade)),
        ("wind_sway", std::mem::offset_of!(GpuDrawObject, wind_sway)),
        ("morph_info", std::mem::offset_of!(GpuDrawObject, morph_info)),
        ("lightmap_uv_st", std::mem::offset_of!(GpuDrawObject, lightmap_uv_st)),
        ("lightmap_params", std::mem::offset_of!(GpuDrawObject, lightmap_params)),
        ("custom_params", std::mem::offset_of!(GpuDrawObject, custom_params)),
    ];
    let shadow_fields = [
        ("wind_params", std::mem::offset_of!(ShadowPassUniform, wind_params)),
        ("wind_extra", std::mem::offset_of!(ShadowPassUniform, wind_extra)),
    ];
    for (name, source) in [("pbr_forward", pbr_forward_wgsl(wgpu::Backend::Vulkan)), ("shadow", shadow_wgsl())] {
        let module = parse_and_validate(name, &source);
        assert_wgsl_struct_offsets(&module, name, "GpuDrawObject", std::mem::size_of::<GpuDrawObject>(), true, &draw_fields);
        if name == "shadow" {
            assert_wgsl_struct_offsets(&module, name, "ShadowPassUniform", std::mem::size_of::<ShadowPassUniform>(), true, &shadow_fields);
        }
    }
}

#[test]
fn pbr_fragment_discard_is_unreachable_from_opaque_msaa() {
    for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
        let module = parse_and_validate(&format!("{backend:?}"), &pbr_forward_wgsl(backend));
        for (name, expected, receiver) in [
            ("fs_opaque_msaa", false, false), ("fs_main", true, false), ("fs_main_a2c", true, false),
            ("fs_opaque_msaa_receiver", false, true), ("fs_main_receiver", true, true), ("fs_main_a2c_receiver", true, true),
        ] {
            let fragment = module.entry_points.iter().find(|entry| entry.stage == ShaderStage::Fragment && entry.name == name);
            if receiver && backend == wgpu::Backend::Gl {
                assert!(fragment.is_none(), "GLES must omit {name}");
                continue;
            }
            let fragment = fragment.unwrap_or_else(|| panic!("{backend:?}: missing fragment entry {name}"));
            assert_eq!(can_discard(&module, &fragment.function.body), expected, "{backend:?}: discard reachability from {name}");
        }
    }
}
