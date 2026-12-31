use super::*;
use me_base::{Mat4, Vec3};
use me_render::reflection_probe::{BakedReflectionProbes, ReflectionProbe, encode_reflection_probe};
use std::fs;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const MAP: &str = "assets/scenes/Main.mscene.7.lightmap.png";

fn project() -> me_project::StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let work = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = work.path();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    fs::write(root.join(me_project::PROJECT_FILE), format!(r#"(name:"Lighting",engine_version:"2.0.0-alpha.0",startup_scene:"{SCENE}")"#)).unwrap();
    fs::write(root.join(SCENE), format!(r#"(schema_version:{},name:"Main",entities:[(
        stable_id:7,name:"Wall",tag:"",is_static:true,translation:(0.,0.,-3.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.),
        mesh:Some((mesh_id:5,base_color:(1.,1.,1.,1.),metallic:0.,roughness:0.5,emissive:(0.,0.,0.),shading_model:0))
    )])"#, me_scene::SCENE_SCHEMA_VERSION)).unwrap();
    AssetMeta::for_path(SCENE, ImporterKind::Scene).write(&root.join(SCENE)).unwrap();
    let probe = ReflectionProbe { position: [0.0, 0.0, -3.0], radius: 2.0 };
    let pair = encode_reflection_probe(probe, 32, &vec![[0.5, 0.0, 0.0]; 128 * 64]).unwrap();
    for (file, bytes) in reflection_probe_paths(&root.join(SCENE)).into_iter().zip(pair) { fs::write(file, bytes).unwrap(); }
    work
}

fn run(root: &Path, extra: &[&str]) -> Result<(), String> {
    let mut args = vec![root.to_str().unwrap(), "--scene", SCENE, "--lightmap", "7"];
    args.extend_from_slice(extra);
    super::super::run(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

#[test]
fn cli_binds_only_on_request_and_retains_guid_across_rebakes_and_packaging() {
    let work = project();
    let root = work.path();
    let scene = root.join(SCENE);
    let before = fs::read(&scene).unwrap();
    for invalid in [&["--slot", "0"][..], &["--bind", "--bind"], &["--bad"]] { assert!(run(root, invalid).is_err()); }
    assert!(!root.join(MAP).exists());
    run(root, &[]).unwrap();
    assert_eq!(fs::read(&scene).unwrap(), before);
    let png = fs::read(root.join(MAP)).unwrap();
    assert!(irradiance::is_lightmap(&png));
    let meta_path = AssetMeta::sidecar_path(&root.join(MAP));
    let meta = fs::read(&meta_path).unwrap();
    let guid = AssetMeta::parse_bytes(&meta).unwrap().guid;
    run(root, &["--bind"]).unwrap();
    let loaded = format::load_scene_ron(&scene).unwrap();
    let mut expected = format::decode_scene_ron(std::str::from_utf8(&before).unwrap()).unwrap();
    expected.entities[0].mesh_textures.get_or_insert_default().emission = Some(MeshTextureRef { path: MAP.into(), guid: Some(guid) });
    assert_eq!(loaded, expected);
    let pack = crate::mesh_texture_pkg::MeshTexturePack::collect(root, [(Path::new(SCENE), &loaded)]).unwrap();
    let package = root.join("package");
    pack.stage(root, &package).unwrap();
    assert_eq!(fs::read(package.join(MAP)).unwrap(), png);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&package.join(MAP))).unwrap(), meta);

    let probe = ReflectionProbe { position: [0.0, 0.0, -3.0], radius: 2.0 };
    let pair = encode_reflection_probe(probe, 32, &vec![[0.0, 0.0, 1.0]; 128 * 64]).unwrap();
    for (path, bytes) in reflection_probe_paths(&scene).into_iter().zip(pair) { fs::write(path, bytes).unwrap(); }
    run(root, &["--bind"]).unwrap();
    assert_ne!(fs::read(root.join(MAP)).unwrap(), png);
    assert_eq!(fs::read(meta_path).unwrap(), meta);
    assert_eq!(format::load_scene_ron(&scene).unwrap(), expected);
}

#[test]
fn sparse_mixed_resolutions_follow_world_positions_and_fade_to_global() {
    let probe = |x| ReflectionProbe { position: [x, 0.0, 0.0], radius: 0.25 };
    let [config, hdr] = BakedReflectionProbes::default().encode_slot(1, probe(-0.18), 32, &vec![[1.0, 0.0, 0.0]; 128 * 64]).unwrap();
    let set = BakedReflectionProbes::decode(&config, &hdr).unwrap();
    let [config, hdr] = set.encode_slot(3, probe(0.18), 64, &vec![[0.0, 0.0, 1.0]; 256 * 128]).unwrap();
    let map = irradiance::rasterize(Receiver::new(5, Mat4::IDENTITY).unwrap(), &config, &hdr).unwrap();
    let [left, center, right, edge] = [46, 64, 81, 16].map(|x| map.get_pixel(x, 64).0);
    assert!(left[0] > 60 && left[2] == 0 && left[3] > 250, "{left:?}");
    assert!(right[2] > 60 && right[0] == 0 && right[3] > 250, "{right:?}");
    assert!(center[0] > 30 && center[2] > 30 && (1..200).contains(&center[3]), "{center:?}");
    assert_eq!(edge[3], 0);
    let far = Receiver::new(5, Mat4::from_translation(Vec3::X * 20.0)).unwrap();
    assert!(irradiance::rasterize(far, &config, &hdr).unwrap_err().contains("no baked probes"));
}

#[test]
fn sh9_uses_transformed_normal_and_preserves_constant_energy() {
    let pixels = (0..128 * 64).map(|i| [if i < 128 * 32 { 1.0 } else { 0.0 }, 0.5, 0.0]).collect::<Vec<_>>();
    let [config, hdr] = encode_reflection_probe(ReflectionProbe { position: [0.0; 3], radius: 40.0 }, 32, &pixels).unwrap();
    let sample = |model| irradiance::rasterize(Receiver::new(2, model).unwrap(), &config, &hdr).unwrap().get_pixel(64, 64).0;
    let up = sample(Mat4::IDENTITY);
    let down = sample(Mat4::from_rotation_x(std::f32::consts::PI));
    assert!(up[0].abs_diff(71) <= 1 && down[0] < 3 && up[1].abs_diff(49) <= 1 && up[1] == down[1], "{up:?}, {down:?}");
}

#[test]
fn rejects_ineligible_receivers_and_preserves_existing_assets_on_failure() {
    let work = project();
    let root = work.path();
    let path = root.join(SCENE);
    let mut scene = format::load_scene_ron(&path).unwrap();
    scene.entities[0].is_static = false;
    assert!(receiver(&scene, 7).is_err());
    scene.entities[0].is_static = true;
    scene.entities[0].mesh.as_mut().unwrap().uv_tiling = [2.0, 1.0];
    assert!(receiver(&scene, 7).is_err());
    assert!(Receiver::new(0, Mat4::IDENTITY).is_err());
    assert!(Receiver::new(5, Mat4::ZERO).is_err());
    let before = fs::read(&path).unwrap();
    fs::write(root.join(MAP), b"artist texture").unwrap();
    assert!(run(root, &["--bind"]).unwrap_err().contains("refusing to overwrite"));
    assert_eq!(fs::read(root.join(MAP)).unwrap(), b"artist texture");
    fs::remove_file(root.join(MAP)).unwrap();
    let [_, hdr] = reflection_probe_paths(&path);
    fs::write(&hdr, b"bad HDR").unwrap();
    assert!(run(root, &["--bind"]).unwrap_err().contains("does not match"));
    assert_eq!(fs::read(path).unwrap(), before);
    assert!(!root.join(MAP).exists() && !AssetMeta::sidecar_path(&root.join(MAP)).exists());
    fs::remove_file(hdr).unwrap();
    assert!(run(root, &[]).unwrap_err().contains("missing lightmap input"));
}

#[test]
fn publish_checks_scene_revision_before_writing() {
    let work = project();
    let input = Revision::read(work.path().join(SCENE)).unwrap();
    let output = Revision::read(work.path().join(MAP)).unwrap();
    fs::write(&input.path, b"edited").unwrap();
    assert!(publish::write(&[&input], &[(&output, vec![1])]).unwrap_err().contains("BakeConflict"));
    assert!(!output.path.exists());
}

#[cfg(windows)]
#[test]
#[ignore = "offscreen DX12 WARP pixel check"]
fn software_pixels_distinguish_baked_diffuse_moving_probes_and_global_fallback() {
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    use me_render::{AntiAliasingMode, ExtractedCamera, FrameTarget, SceneRenderer};

    let work = project();
    let root = work.path();
    run(root, &["--bind"]).unwrap();
    let path = root.join(SCENE);
    let loaded = format::load_scene_ron(&path).unwrap();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { force_software_warp: true, disable_timestamp_query: true, ..Default::default() }).unwrap();
    assert!(gpu.caps.is_software);
    let target = OffscreenCaptureTarget::new(&gpu, 64, 64);
    let mut renderer = SceneRenderer::with_project_startup(gpu.clone(), target.format, None);
    renderer.upload_environment_hdr_f16(&me_render::prepare_environment_hdr_f16(1, 1, &[0.0, 0.5, 0.0, 1.0]).unwrap());
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    format::try_restore_scene_snapshot(&mut app.world, &loaded).unwrap();
    me_scene::mesh_textures::runtime::Bindings::default().sync_startup(&mut app.world, &mut renderer, root).unwrap();
    app.tick_edit_only();
    let mut scene = app.world.resource_mut::<ExtractedScene>();
    scene.pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    scene.pipeline.cas_sharpness = 0.0;
    scene.pipeline.fallback_directional_light = false;
    scene.dir_light = None;
    scene.env.ambient_intensity = 1.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.ssao_enabled = false;
    scene.env.exposure_ev = 0.0;
    scene.env.tone_mapping = false;
    let map = scene.draws[0].tex_extra[1];
    assert!(map > 0.0);
    let ordinary = renderer.upload_emissive_rgba(1, 1, &[255, 0, 255, 77]);
    assert!(ordinary > 0);
    let mut render = |renderer: &mut SceneRenderer, x, layer| -> [u8; 3] {
        scene.camera = ExtractedCamera::from_pose_ortho(Vec3::new(x, 0.0, 0.0), Vec3::NEG_Z, Vec3::Y, 1.0, 1.0);
        scene.draws[0].model = Mat4::from_translation(Vec3::new(x, 0.0, -3.0));
        scene.draws[0].tex_extra[1] = layer;
        let frame = FrameTarget { color: &target.view, depth: None, size: [64; 2], format: target.format };
        renderer.render_urp_with_debug(&scene, frame, None);
        let center = (32 * 64 + 32) * 4;
        target.readback_rgba8(&gpu).unwrap()[center..center + 3].try_into().unwrap()
    };
    let sky = render(&mut renderer, 0.0, 0.0);
    assert_eq!(render(&mut renderer, 0.0, ordinary as f32), sky);
    let red = render(&mut renderer, 0.0, map);
    let probe = ReflectionProbe { position: [0.0, 0.0, -3.0], radius: 2.0 };
    let pair = encode_reflection_probe(probe, 32, &vec![[0.0, 0.0, 0.5]; 128 * 64]).unwrap();
    for (file, bytes) in reflection_probe_paths(&path).into_iter().zip(pair) { fs::write(file, bytes).unwrap(); }
    renderer.sync_scene_reflection_probe(Some(&path)).unwrap();
    let blue = render(&mut renderer, 0.0, 0.0);
    let blend = render(&mut renderer, 1.0, 0.0);
    println!("adapter={} sky={sky:?} static={red:?} moving={blue:?} blend={blend:?}", gpu.caps.adapter_name);
    assert!(sky[1] > 80 && sky[0] < 10 && red[0] > 80 && red[2] < 10 && blue[2] > 80 && blue[0] < 10);
    assert!(blend[1] > 40 && blend[2] > 40 && blend[1].abs_diff(blend[2]) < 12);
    assert_eq!(render(&mut renderer, 0.0, map), red);
    assert_eq!(render(&mut renderer, 3.0, 0.0), sky);
}
