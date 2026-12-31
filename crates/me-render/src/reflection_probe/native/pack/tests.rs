use super::*;
use crate::reflection_probe::{encode_reflection_probe, validate_reflection_probe};

fn probe(x: f32) -> ReflectionProbe { ReflectionProbe { position: [x, 1.0, -2.0], radius: 6.0 } }
fn pixels(n: u32, color: [f32; 3]) -> Vec<[f32; 3]> { vec![color; (8 * n * n) as usize] }

fn update(set: &BakedReflectionProbes, slot: usize, n: u32, color: [f32; 3]) -> BakedReflectionProbes {
    let [config, hdr] = set.encode_slot(slot, probe(slot as f32), n, &pixels(n, color)).unwrap();
    BakedReflectionProbes::decode(&config, &hdr).unwrap()
}

#[test]
fn legacy_pair_upgrades_to_sparse_slots_and_rebaking_preserves_other_pixels() {
    let mut source = pixels(32, [2.5, 0.125, 1.0]);
    source[127] = [0.25, 1.5, 0.0];
    source[128] = [0.0, 0.5, 8.0];
    let [config, hdr] = encode_reflection_probe(probe(0.0), 32, &source).unwrap();
    assert!(ron::de::from_bytes::<LightingFile>(&config).is_ok());
    let original = BakedReflectionProbes::decode(&config, &hdr).unwrap();
    let sparse = update(&original, 3, 128, [1.0; 3]);
    assert_eq!(sparse.iter().map(|(slot, _, n)| (slot, n)).collect::<Vec<_>>(), [(0, 32), (3, 128)]);
    let full = update(&update(&sparse, 2, 64, [3.0; 3]), 1, 32, [2.0; 3]);
    let replaced = update(&full, 3, 32, [4.0; 3]);
    assert_eq!(replaced.iter().map(|(slot, p, n)| (slot, p.position[0], n)).collect::<Vec<_>>(), [(0, 0.0, 32), (1, 1.0, 32), (2, 2.0, 64), (3, 3.0, 32)]);
    assert_eq!(replaced.bands[0].as_ref().unwrap().1, original.bands[0].as_ref().unwrap().1);
    for slot in 0..3 { assert_eq!(replaced.bands[slot].as_ref().unwrap().1, full.bands[slot].as_ref().unwrap().1); }
    assert_eq!(&replaced.bands[3].as_ref().unwrap().1[..3], &[4.0; 3]);
}

#[test]
fn preflight_rejects_a_bad_secondary_slot_even_when_the_digest_matches() {
    let set = update(&BakedReflectionProbes::default(), 0, 32, [1.0; 3]);
    let data = pixels(32, [2.0; 3]);
    assert!(set.encode_slot(MAX_REFLECTION_PROBES, probe(0.0), 32, &data).is_err());
    assert!(set.encode_slot(3, probe(f32::NAN), 32, &data).is_err());
    assert!(set.encode_slot(3, probe(2.0), 64, &data).is_err());
    let [config, hdr] = set.encode_slot(3, probe(2.0), 32, &data).unwrap();
    let mut file: LightingSet = ron::de::from_bytes(&config).unwrap();
    let reject = |file: &LightingSet| validate_reflection_probe(ron::to_string(file).unwrap().as_bytes(), &hdr).unwrap_err();
    assert!(validate_reflection_probe(&config, &hdr[..hdr.len() - 1]).unwrap_err().contains("does not match"));
    file.slots[3].as_mut().unwrap().probe.radius = 0.0;
    assert!(reject(&file).contains("positive radius"));
    file.slots[3] = Some(Band { probe: probe(2.0), resolution: 48 });
    assert!(reject(&file).contains("resolution"));
    file.slots[3].as_mut().unwrap().resolution = 64;
    assert!(reject(&file).contains("dimensions"));
    file.slots = [None; MAX_REFLECTION_PROBES];
    assert!(reject(&file).contains("empty"));
    file.version += 1;
    assert!(reject(&file).contains("version"));
}

#[test]
fn sparse_bands_use_the_matching_spheres_and_never_share_filter_taps() {
    let blue = update(&BakedReflectionProbes::default(), 3, 32, [0.0, 0.0, 4.0]);
    let red = update(&blue, 1, 32, [2.0, 0.0, 0.0]);
    let atlas = red.prepare().unwrap();
    assert_eq!((atlas.count, atlas.mips), (2, 8));
    assert_eq!(atlas.bounds[..2], [[1.0, 1.0, -2.0, 6.0], [3.0, 1.0, -2.0, 6.0]]);
    let mut offset = 0;
    for level in 0..atlas.mips {
        let bytes = ((WIDTH >> level) * (HEIGHT >> level) * 8) as usize;
        for (lit, dark) in [(0, 4), (4, 0)] {
            for texel in atlas.blob[offset..offset + bytes].chunks_exact(8) {
                assert_ne!(&texel[lit..lit + 2], &[0, 0]);
                assert_eq!(&texel[dark..dark + 2], &[0, 0]);
            }
            offset += bytes;
        }
    }
    assert_eq!(offset, atlas.blob.len());
}

#[test]
fn moving_metal_crosses_two_probe_volumes_without_reloading_the_atlas() {
    use crate::{ExtractedCamera, ExtractedScene, FrameTarget, SceneRenderer, pipeline_asset::AntiAliasingMode};
    use crate::reflection_probe::{reflection_probe_paths, save_reflection_probe};
    use me_base::{Mat4, Vec3};
    use me_gpu::{GpuDevice, OffscreenCaptureTarget};
    use std::{fs, path::Path, time::SystemTime};

    let gpu = GpuDevice::new_headless(Default::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 64, 64);
    let mut renderer = SceneRenderer::with_project_startup(gpu.clone(), target.format, None);
    renderer.upload_environment_hdr_f16(&crate::prepare_environment_hdr_f16(1, 1, &[0.0, 0.5, 0.0, 1.0]).unwrap());
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let nonce = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
    let dir = base.join(format!("probes-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("Probe.mscene.bin");
    let sphere = |x| ReflectionProbe { position: [x, 0.0, -3.0], radius: 2.0 };
    let blue = BakedReflectionProbes::default().encode_slot(3, sphere(1.0), 32, &pixels(32, [0.0, 0.0, 0.5])).unwrap();
    for (file, bytes) in reflection_probe_paths(&path).into_iter().zip(blue) { fs::write(file, bytes).unwrap(); }
    save_reflection_probe(&path, sphere(-1.0), 32, &pixels(32, [0.5, 0.0, 0.0])).unwrap();
    let loaded = renderer.sync_scene_reflection_probe(Some(&path));
    for file in reflection_probe_paths(&path) { fs::remove_file(file).unwrap(); }
    fs::remove_dir(dir).unwrap();
    loaded.unwrap();
    let revision = renderer.environment_revision;
    let view = renderer.reflection_probe.as_ref().unwrap().view.clone();
    let mut scene = ExtractedScene::material_preview(None, 1.0);
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    scene.pipeline.cas_sharpness = 0.0;
    scene.pipeline.fallback_directional_light = false;
    scene.dir_light = None;
    scene.point_lights.clear();
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 1.0;
    scene.env.ssao_enabled = false;
    scene.env.exposure_ev = 0.0;
    scene.env.tone_mapping = false;
    let draw = &mut scene.draws[0];
    draw.mesh_id = 5;
    draw.dynamic_occlusion = false;
    draw.base_color = [1.0; 4];
    draw.metallic_roughness_model[0] = 1.0;
    let render = |renderer: &mut SceneRenderer, scene: &mut ExtractedScene, x| -> [u8; 3] {
        scene.camera = ExtractedCamera::from_pose_ortho(Vec3::new(x, 0.0, 0.0), Vec3::NEG_Z, Vec3::Y, 1.0, 1.0);
        scene.draws[0].model = Mat4::from_translation(Vec3::new(x, 0.0, -3.0));
        let frame = FrameTarget { color: &target.view, depth: None, size: [64; 2], format: target.format };
        renderer.render_urp_frame(scene, frame, None, None).unwrap().unwrap();
        let offset = (32 * 64 + 32) * 4;
        target.readback_rgba8(&gpu).unwrap()[offset..offset + 3].try_into().unwrap()
    };
    let [left, middle, right, outside] = [-1.0, 0.0, 1.0, 4.0].map(|x| {
        renderer.sync_scene_reflection_probe(Some(&path)).unwrap();
        render(&mut renderer, &mut scene, x)
    });
    assert_eq!(renderer.environment_revision, revision);
    assert_eq!(renderer.reflection_probe.as_ref().unwrap().view, view);
    assert!(left[0] > 60 && left[2] < 20 && right[2] > 60 && right[0] < 20, "{left:?}, {right:?}");
    assert!(middle[0] > 40 && middle[0].abs_diff(middle[2]) < 12 && middle[1] < 20, "{middle:?}");
    assert!(outside[1] > 60 && outside[0] < 20 && outside[2] < 20, "{outside:?}");
    #[cfg(feature = "surface-shader")]
    {
        use me_asset::surface_shader::{Program, graph::{Graph, Kind, Link, Node, compile_graph}};
        use std::sync::Arc;

        let nodes = [Kind::Color([1.0; 3]), Kind::Color([0.0, 1.0, 0.0]), Kind::Time, Kind::Scale, Kind::Pbr]
            .into_iter().enumerate().map(|(index, kind)| Node { id: index as u32 + 1, at: [0.0; 2], kind }).collect();
        let links = [(1, 5, 0), (2, 4, 0), (3, 4, 1), (4, 5, 4)]
            .into_iter().map(|(from, to, input)| Link { from, to, input }).collect();
        let source = compile_graph(&Graph { nodes, links, ..Default::default() }).unwrap().source;
        let program = Arc::new(Program::compile(&source).unwrap());
        scene.surface_shaders = Some(Arc::new(crate::extract::SurfaceShaderAssignments::from([(scene.draws[0].entity, program)])));
        scene.env.emissive_scale = 1.0;
        scene.surface_time = 0.0;
        let graph_middle = render(&mut renderer, &mut scene, 0.0);
        let graph_outside = render(&mut renderer, &mut scene, 4.0);
        let close = |actual: [u8; 3], expected: [u8; 3]| actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3);
        assert!(close(graph_middle, middle) && close(graph_outside, outside), "graph {graph_middle:?}, {graph_outside:?}; built-in {middle:?}, {outside:?}");
        scene.surface_time = 0.25;
        let animated = render(&mut renderer, &mut scene, 0.0);
        assert!(animated[1] > graph_middle[1].saturating_add(24) && animated[0].abs_diff(middle[0]) <= 3 && animated[2].abs_diff(middle[2]) <= 3, "{graph_middle:?} -> {animated:?}");
        scene.surface_shaders = None;
    }
    renderer.sync_scene_reflection_probe(None).unwrap();
    assert_eq!(render(&mut renderer, &mut scene, 4.0), outside);
}
