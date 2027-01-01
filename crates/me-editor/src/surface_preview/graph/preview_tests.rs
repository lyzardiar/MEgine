use super::{Document, EditorState};
use crate::surface_preview::{EDGE, graph::{action, preview::{Preview, PreviewMode, preview_state}, tests::fixture}};
use me_asset::surface_shader::graph::{Kind, Link, Node, compile_graph};
use me_gpu::{GpuDevice, wgpu};
use std::time::{Duration, Instant};

fn doc(state: &mut EditorState) -> &mut Document { state.surface_preview.graph.as_mut().unwrap() }

fn pulsing_graph(draft: &mut Document) {
    draft.graph.nodes[1].kind = Kind::Pbr;
    draft.graph.nodes.push(Node { id: 3, at: [40.0, 176.0], kind: Kind::Time });
    draft.graph.nodes.push(Node { id: 4, at: [232.0, 176.0], kind: Kind::Scale });
    for (from, to, input) in [(1, 4, 0), (3, 4, 1), (4, 2, 0), (4, 2, 4)] {
        draft.graph.connect(Link { from, to, input }).unwrap();
    }
    draft.queue();
}

#[test]
fn surface_graph_clock_throttles_pauses_and_stops_after_failed_frames() {
    let (_stage, mut state, _) = fixture();
    let draft = doc(&mut state);
    pulsing_graph(draft);
    draft.refresh(false, |_, _| Ok(()));
    assert!(draft.animated());
    let start = Instant::now();
    draft.playing_since = Some(start);
    draft.advance_preview(start + Duration::from_millis(5));
    assert!(!draft.busy());
    draft.advance_preview(start + Duration::from_millis(125));
    assert_eq!(draft.seconds, 0.125);
    assert!(draft.busy() && !draft.pending);
    draft.refresh(false, |_, _| Err("Lost target".into()));
    draft.advance_preview(start + Duration::from_secs(1));
    assert!(draft.playing_since.is_none() && !draft.busy());
    assert_eq!(draft.published().unwrap().seconds, 0.0);
    draft.refresh(false, |_, _| panic!("retry loop"));
}

#[test]
#[ignore = "requires a headless graphics adapter"]
fn surface_graph_uv_and_lit_scrubbing_reuse_one_program_and_restore_pixels() {
    let (_stage, mut state, _) = fixture();
    let draft = doc(&mut state);
    pulsing_graph(draft);
    let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let mut preview = Preview::default();
    for mode in [PreviewMode::Uv, PreviewMode::Lit] {
        draft.set_mode(mode);
        let mut frames = Vec::new();
        for seconds in [0.0, 1.0, 0.0] {
            draft.seconds = seconds;
            draft.refresh(false, |shader, mode| preview.draw(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, shader, mode, seconds));
            assert!(draft.preview_error.is_none(), "{:?}", draft.preview_error);
            assert_eq!(preview.key, Some(draft.published().unwrap().program.key()));
            let image = preview.images[mode as usize].as_ref().unwrap();
            frames.push(image.readback_rgba8(&gpu).unwrap());
        }
        assert!(frames[0] != frames[1], "{mode:?} ignored time");
        assert!(frames[0] == frames[2], "{mode:?} failed to restore the initial frame");
        assert!(preview.spare[mode as usize].is_some());
    }
}

#[test]
#[ignore = "requires a headless graphics adapter"]
fn material_graph_math_value_noise_matches_uv_pixels_and_changes_lit_preview() {
    let (_stage, mut state, _) = fixture();
    let draft = doc(&mut state);
    draft.graph.nodes[0].kind = Kind::Rgb;
    draft.graph.nodes.extend([
        Node { id: 3, at: [0.0; 2], kind: Kind::Uv },
        Node { id: 4, at: [0.0; 2], kind: Kind::Float(4.0) },
        Node { id: 5, at: [0.0; 2], kind: Kind::ValueNoise },
    ]);
    for (from, to, input) in [(3, 5, 0), (4, 5, 1), (5, 1, 0), (5, 1, 1), (5, 1, 2)] {
        draft.graph.connect(Link { from, to, input }).unwrap();
    }
    draft.select(Some(4));
    let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let mut preview = Preview::default();
    let mut lit_frames = Vec::new();
    for (scale, expected) in [(4.0, [129u8, 100, 178, 215]), (-3.0, [66, 121, 170, 208]), (0.0, [0; 4]), (4.0, [129, 100, 178, 215])] {
        draft.set_value(0, scale);
        for mode in [PreviewMode::Uv, PreviewMode::Lit] {
            draft.set_mode(mode);
            draft.refresh(false, |shader, mode| preview.draw(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, shader, mode, 0.0));
            assert!(draft.error.is_none() && draft.preview_error.is_none(), "{:?} {:?}", draft.error, draft.preview_error);
            assert_eq!(preview.key, Some(draft.published().unwrap().program.key()));
            let pixels = preview.images[mode as usize].as_ref().unwrap().readback_rgba8(&gpu).unwrap();
            if mode == PreviewMode::Lit { lit_frames.push(pixels); continue; }
            for ((x, y), want) in [(7, 11), (33, 79), (80, 16), (119, 118)].into_iter().zip(expected) {
                let offset = ((y * EDGE + x) * 4) as usize;
                let rgba = &pixels[offset..offset + 4];
                assert!(rgba[..3].iter().all(|value| value.abs_diff(want) <= 2), "scale {scale} at ({x}, {y}) expected {want}, got {rgba:?}");
                assert_eq!(rgba[3], 255);
            }
        }
    }
    assert!(lit_frames[0] != lit_frames[1] && lit_frames[1] != lit_frames[2]);
    assert!(lit_frames[0] == lit_frames[3]);
}

#[test]
#[ignore = "requires a headless graphics adapter"]
fn material_graph_fresnel_renders_uv_reference_and_lit_rim() {
    let (_stage, mut state, _) = fixture();
    let draft = doc(&mut state);
    draft.graph.nodes[0].kind = Kind::Rgb;
    draft.graph.nodes.extend([
        Node { id: 3, at: [0.0; 2], kind: Kind::Fresnel },
        Node { id: 4, at: [0.0; 2], kind: Kind::Float(2.0) },
    ]);
    for (from, to, input) in [(4, 3, 0), (3, 1, 0), (3, 1, 1), (3, 1, 2)] {
        draft.graph.connect(Link { from, to, input }).unwrap();
    }
    draft.select(Some(4));
    let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let mut preview = Preview::default();
    let mut render = |draft: &mut Document, mode| {
        draft.set_mode(mode);
        draft.refresh(false, |shader, mode| preview.draw(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, shader, mode, 0.0));
        assert!(draft.error.is_none() && draft.preview_error.is_none(), "{:?} {:?}", draft.error, draft.preview_error);
        assert_eq!(preview.key, Some(draft.published().unwrap().program.key()));
        preview.images[mode as usize].as_ref().unwrap().readback_rgba8(&gpu).unwrap()
    };

    draft.set_value(0, 1.0);
    let uv = render(draft, PreviewMode::Uv);
    let center = (((EDGE / 2) * EDGE + EDGE / 2) * 4) as usize;
    let rim = (((EDGE / 2) * EDGE + EDGE / 8) * 4) as usize;
    assert!(uv[center..center + 3].iter().all(|&value| value <= 8), "{:?}", &uv[center..center + 4]);
    assert!(uv[rim..rim + 3].iter().all(|&value| value > 80), "{:?}", &uv[rim..rim + 4]);
    let lit = render(draft, PreviewMode::Lit);
    draft.set_value(0, 4.0);
    assert_ne!(render(draft, PreviewMode::Lit), lit);
    draft.set_value(0, 1.0);
    assert_eq!(render(draft, PreviewMode::Lit), lit);
}

#[test]
fn failed_draw_keeps_the_published_program_and_retries_only_on_request() {
    let (_stage, mut state, path) = fixture();
    let original = std::fs::read(&path).unwrap();
    doc(&mut state).refresh(false, |_, _| Ok(()));
    let first = preview_state(&state).unwrap();
    assert_eq!(first.0, "uv");
    let draft = doc(&mut state);
    draft.set_value(0, 0.11);
    draft.set_mode(PreviewMode::Lit);
    let key = compile_graph(&draft.graph).unwrap().program.key();
    assert_ne!(first.1, key);
    draft.refresh(false, |shader, mode| {
        assert_eq!((shader.program.key(), mode), (key, PreviewMode::Lit));
        Err("GPU allocation failed".into())
    });
    assert_eq!(draft.mode, PreviewMode::Uv);
    assert_eq!(draft.preview_error.as_deref(), Some("GPU allocation failed"));
    draft.refresh(false, |_, _| panic!("retry loop"));
    draft.refresh(true, |shader, mode| {
        assert_eq!((shader.program.key(), mode), (first.1, PreviewMode::Uv));
        Ok(())
    });
    assert!(draft.preview_error.is_some());
    assert_eq!(preview_state(&state), Some(first));
    doc(&mut state).set_mode(PreviewMode::Lit);
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert_eq!(preview_state(&state), Some(("lit", key)));
    assert!(doc(&mut state).preview_error.is_none());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    action(&mut state, "GraphReload");
    action(&mut state, "GraphDiscard");
    assert!(preview_state(&state).is_none());
    assert_eq!(doc(&mut state).mode, PreviewMode::Uv);
}

#[test]
fn lost_view_cannot_report_a_published_frame_after_rebuild_failure() {
    let (_stage, mut state, _) = fixture();
    doc(&mut state).refresh(false, |_, _| Ok(()));
    let first = preview_state(&state).unwrap();
    doc(&mut state).unpublish();
    assert_eq!(preview_state(&state), None);
    doc(&mut state).refresh(true, |_, _| Err("GPU unavailable".into()));
    assert!(doc(&mut state).published().is_none());
    assert_eq!(preview_state(&state), None);
    doc(&mut state).refresh(false, |_, _| panic!("retry loop"));
    doc(&mut state).set_mode(PreviewMode::Uv);
    doc(&mut state).refresh(false, |_, _| Ok(()));
    assert_eq!(preview_state(&state), Some(first));
}

#[test]
fn disconnected_draft_can_render_an_uncached_mode_from_the_last_good_source() {
    let (_stage, mut state, _) = fixture();
    let draft = doc(&mut state);
    draft.set_value(1, 0.17);
    draft.refresh(false, |_, _| Ok(()));
    let key = draft.last.as_ref().unwrap().program.key();
    draft.graph.links.clear();
    draft.queue();
    draft.refresh(false, |shader, _| { assert_eq!(shader.program.key(), key); Ok(()) });
    assert!(draft.error.as_deref().unwrap().contains("Tint"));
    draft.set_mode(PreviewMode::Lit);
    draft.refresh(false, |shader, mode| {
        assert_eq!(mode, PreviewMode::Lit);
        assert_eq!(me_asset::surface_shader::Program::compile(&shader.source)?.key(), key);
        Ok(())
    });
    assert!(draft.error.as_deref().unwrap().contains("Tint"));
    assert_eq!(preview_state(&state), Some(("lit", key)));
}

#[test]
fn preview_wgsl_supports_blackboard_property_and_normal_from_height() {
    use me_asset::surface_shader::{GraphProperty, graph::{Graph, GraphPropertyKind}};
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};
    use crate::surface_preview::graph::preview::{PreviewChannel, PreviewShape, test_channel_fragment_wgsl, test_shape_lit_wgsl};

    let mut graph = Graph::default();
    graph.nodes[1].kind = Kind::Pbr;
    graph.properties.push(GraphProperty {
        name: "HeightStrength".into(),
        display_name: "Height Strength".into(),
        group: "Surface".into(),
        tooltip: String::new(),
        exposed: true,
        kind: GraphPropertyKind::Float(0.75),
    });
    graph.nodes.extend([
        Node { id: 3, at: [20.0, 120.0], kind: Kind::Uv },
        Node { id: 7, at: [20.0, 170.0], kind: Kind::Float(4.0) },
        Node { id: 4, at: [140.0, 120.0], kind: Kind::ValueNoise },
        Node { id: 5, at: [20.0, 220.0], kind: Kind::Property("HeightStrength".into()) },
        Node { id: 6, at: [260.0, 160.0], kind: Kind::NormalFromHeight },
    ]);
    for (from, to, input) in [(3, 4, 0), (7, 4, 1), (4, 6, 0), (5, 6, 1), (6, 2, 3), (5, 2, 2)] {
        graph.connect(Link { from, to, input }).unwrap();
    }
    let compiled = compile_graph(&graph).unwrap();
    let validate_wgsl = |label: &str, source: &str| {
        let module = wgsl::parse_str(source).unwrap_or_else(|err| panic!("{label} parse failed:\n{}\n{source}", err.emit_to_string(source)));
        let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
        validator.validate(&module).unwrap_or_else(|err| panic!("{label} validate failed:\n{}\n{source}", err.emit_to_string(source)));
    };
    for channel in [PreviewChannel::Albedo, PreviewChannel::Normal, PreviewChannel::Roughness, PreviewChannel::Metallic] {
        let source = test_channel_fragment_wgsl(&compiled.program, channel).unwrap();
        assert!(source.contains("struct GpuDrawObject"), "{channel:?} missing GpuDrawObject");
        assert!(source.contains("0.75f"), "{channel:?} missing default property value:\n{source}");
        validate_wgsl(&format!("channel {channel:?}"), &source);
    }
    for shape in [PreviewShape::Sphere, PreviewShape::Cube, PreviewShape::Torus] {
        let source = test_shape_lit_wgsl(&compiled.program, shape);
        assert!(source.contains("struct GpuDrawObject"), "{shape:?} missing GpuDrawObject");
        assert!(source.contains("0.75f"), "{shape:?} missing default property value:\n{source}");
        assert!(source.contains("select(bg, lit_color, hit)"), "{shape:?} must guard background with select");
        validate_wgsl(&format!("shape {shape:?}"), &source);
    }
}
