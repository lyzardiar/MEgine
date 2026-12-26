//! Opt-in native GPU regression using the original ORCA packs as read-only inputs.

use super::{load_prepared_mscene, prepare_standalone_mscene};
use crate::{build_editor_shell_app, build_viewport_scene, state::EditorState};
use me_app::App;
use me_gpu::{GpuDevice, wgpu};
use me_render::{RenderPipelineAsset, SceneRenderer};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Weak;

const SIZE: [u32; 2] = [640, 360];

#[derive(Clone, Copy)]
struct Sample { pack: &'static str, scene: &'static str, meshes: usize }

const SUN_MAIN: Sample = Sample { pack: "orca-suntemple", scene: "Main", meshes: 48 };
const SUN_EXTERIOR: Sample = Sample { scene: "Exterior", ..SUN_MAIN };
const BISTRO_DAY: Sample = Sample { pack: "orca-bistro", scene: "Main", meshes: 254 };
const BISTRO_NIGHT: Sample = Sample { scene: "Night", ..BISTRO_DAY };

struct Probe {
    assets: PathBuf,
    output: PathBuf,
    project: PathBuf,
    texture_cap: u32,
    journal: File,
}

impl Probe {
    fn record(&mut self, row: Value) {
        println!("{row}");
        writeln!(self.journal, "{row}").unwrap();
    }

    fn app(&self) -> App {
        let mut app = build_editor_shell_app(true);
        app.world.insert_resource(RenderPipelineAsset { max_texture_size: self.texture_cap, ..Default::default() });
        app
    }

    fn load(&mut self, renderer: &mut SceneRenderer, app: &mut App, sample: Sample, label: &str, expect_hit: bool) -> Vec<u8> {
        let path = self.assets.join(sample.pack).join("scenes").join(format!("{}.mscene", sample.scene));
        let prepared = prepare_standalone_mscene(&path).unwrap_or_else(|error| panic!("{label}: {error}"));
        let old = renderer.material_layer_lifetime();
        let loaded = load_prepared_mscene(&self.project, prepared, app, renderer);
        let hit = Weak::ptr_eq(&old, &renderer.material_layer_lifetime());
        let prefix = format!("{}/", loaded.assets_dir.to_string_lossy().replace('\\', "/"));
        let meshes = renderer.all_meshes().iter().filter(|mesh| !mesh.is_builtin).collect::<Vec<_>>();
        let matching_sources = meshes.iter().filter(|mesh| mesh.source_path.as_deref().is_some_and(|path| path.starts_with(&prefix))).count();
        self.record(json!({ "load": label, "scene": path, "hit": hit, "expected_hit": expect_hit,
            "previous_bank_live": old.strong_count() != 0, "load_ms": loaded.load_ms,
            "material_sizes": renderer.material_texture_sizes(), "registered_meshes": meshes.len(),
            "meshes_from_pack": matching_sources, "spawned_meshes": loaded.count, "hdr_warning": loaded.hdr_warning }));
        assert_eq!(hit, expect_hit, "{label}: GPU resource reuse");
        assert_eq!(old.strong_count() != 0, expect_hit, "{label}: prior bank lifetime");
        assert_eq!((meshes.len(), matching_sources), (sample.meshes, sample.meshes), "{label}: resident meshes must all come from the current pack");
        assert!(loaded.count >= sample.meshes && loaded.hdr_warning.is_none(), "{label}: incomplete source load");

        let mut editor = EditorState::for_project(self.project.clone(), self.project.join("assets"));
        crate::preview_lighting::set_scene_environment(&mut editor, loaded.environment, loaded.fog_alpha);
        app.tick_edit_only();
        let [width, height] = SIZE;
        let view = build_viewport_scene(app, &editor, false, width as f32 / height as f32);
        assert!(view.active_camera.is_some() && view.draws.len() >= sample.meshes, "{label}: camera or scene draws missing");
        let (rgba, stats) = renderer.render_headless_capture(&view, width, height).unwrap();
        let frame = self.output.join(format!("{label}.png"));
        image::save_buffer(&frame, &rgba, width, height, image::ColorType::Rgba8).unwrap();
        self.record(json!({ "capture": label, "file": frame, "draws": stats.draw_count, "mean_luma": stats.mean_luma,
            "white_ratio": stats.clipped_white_ratio, "dark_ratio": stats.dark_pixel_ratio }));
        assert!(stats.mean_luma > 0.01 && stats.mean_luma < 0.99, "{label}: blank readback");
        rgba
    }

    fn compare(&mut self, label: &str, hot: &[u8], single: &[u8], same: bool) {
        let pixels = (SIZE[0] * SIZE[1]) as usize;
        assert_eq!((hot.len(), single.len()), (pixels * 4, pixels * 4));
        let (mut total, mut over_three, mut maximum) = (0u64, 0usize, 0u8);
        for (a, b) in hot.chunks_exact(4).zip(single.chunks_exact(4)) {
            let delta = [a[0].abs_diff(b[0]), a[1].abs_diff(b[1]), a[2].abs_diff(b[2])];
            let max_channel = delta.into_iter().max().unwrap();
            total += delta.into_iter().map(u64::from).sum::<u64>();
            over_three += usize::from(max_channel > 3);
            maximum = maximum.max(max_channel);
        }
        let mean_rgb_delta = total as f64 / (pixels * 3) as f64;
        let pixel_ratio_over_three = over_three as f64 / pixels as f64;
        self.record(json!({ "compare": label, "expected_same": same, "mean_rgb_delta": mean_rgb_delta,
            "pixel_ratio_over_three": pixel_ratio_over_three, "maximum_rgb_delta": maximum }));
        if same {
            assert!(mean_rgb_delta <= 0.25 && pixel_ratio_over_three <= 0.005, "{label}: hot and single-load images differ");
        } else {
            assert!(pixel_ratio_over_three > 0.01, "{label}: distinct scenes produced nearly identical images");
        }
    }
}

fn run() {
    let env_path = |name: &str| PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("set {name}")));
    let assets = env_path("ME_ORCA_GPU_REUSE_ASSETS").canonicalize().unwrap();
    let output = env_path("ME_ORCA_GPU_REUSE_OUTPUT");
    fs::create_dir_all(&output).unwrap();
    let output = output.canonicalize().unwrap();
    assert!(!output.starts_with(&assets) && !assets.starts_with(&output), "use a separate output directory for Library/Cache and captures");
    for sample in [SUN_MAIN, SUN_EXTERIOR, BISTRO_DAY, BISTRO_NIGHT] {
        let pack = assets.join(sample.pack);
        assert!(pack.join("scenes").join(format!("{}.mscene", sample.scene)).is_file() && pack.join("Models").is_dir() && pack.join("Textures").is_dir(),
            "missing source pack: {}", pack.display());
    }
    let texture_cap = std::env::var("ME_ORCA_GPU_REUSE_TEXTURE_CAP").map_or(256, |value| value.parse::<u32>().expect("texture cap must be an integer"));
    assert!((128..=2048).contains(&texture_cap));
    let journal = File::create_new(output.join("events.jsonl")).expect("use a new output directory for each run");
    let stage = me_project::StagingDir::new(&output).expect("create GPU reuse staging directory");
    let mut probe = Probe { assets, output, project: stage.path().to_owned(), texture_cap, journal };
    let gpu = GpuDevice::new_headless(Default::default()).unwrap();
    probe.record(json!({ "adapter": crate::gpu_label(&gpu), "software": gpu.caps.is_software, "dimensions": SIZE, "texture_cap": texture_cap }));
    assert!(!gpu.caps.is_software, "this verification requires a native GPU");
    let renderer = || SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut primary = renderer();
    let mut app = probe.app();
    let sun_main = probe.load(&mut primary, &mut app, SUN_MAIN, "sun-main-single", false);
    let sun_exterior = probe.load(&mut primary, &mut app, SUN_EXTERIOR, "sun-exterior-hot", true);
    let sun_main_hot = probe.load(&mut primary, &mut app, SUN_MAIN, "sun-main-hot-return", true);
    probe.compare("sun-main-hot-vs-single", &sun_main_hot, &sun_main, true);
    probe.compare("sun-main-vs-exterior", &sun_main, &sun_exterior, false);

    let sun_bank = primary.material_layer_lifetime();
    let mesh_count = primary.all_meshes().len();
    primary.upload_named_mesh("external model", None, &me_render::create_cube_mesh(0.5)).unwrap();
    assert_eq!(primary.all_meshes().len(), mesh_count + 1);
    assert!(Weak::ptr_eq(&sun_bank, &primary.material_layer_lifetime()), "external mesh upload keeps the material bank");
    let sun_rebuilt = probe.load(&mut primary, &mut app, SUN_MAIN, "sun-main-after-mesh-append", false);
    probe.compare("sun-main-rebuilt-vs-single", &sun_rebuilt, &sun_main, true);
    let sun_reused = probe.load(&mut primary, &mut app, SUN_EXTERIOR, "sun-exterior-hot-after-rebuild", true);
    probe.compare("sun-exterior-hot-after-rebuild-vs-hot", &sun_reused, &sun_exterior, true);

    let bistro_after_sun = probe.load(&mut primary, &mut app, BISTRO_DAY, "bistro-day-after-sun", false);
    let bistro_night = probe.load(&mut primary, &mut app, BISTRO_NIGHT, "bistro-night-hot", true);
    let bistro_day = probe.load(&mut primary, &mut app, BISTRO_DAY, "bistro-day-hot-return", true);
    probe.compare("bistro-day-vs-night", &bistro_day, &bistro_night, false);

    let old = primary.material_layer_lifetime();
    let sizes = primary.material_texture_sizes();
    primary.configure_textures_for_scene([0; 4], sizes);
    assert!(old.strong_count() == 0 && primary.material_texture_sizes() == sizes, "same-size texture reconfiguration must retire the old bank");
    let bistro_reconfigured = probe.load(&mut primary, &mut app, BISTRO_DAY, "bistro-day-after-reconfigure", false);

    let mut other = renderer();
    let mut other_app = probe.app();
    let bistro_day_single = probe.load(&mut other, &mut other_app, BISTRO_DAY, "bistro-day-single", false);
    assert_eq!((primary.all_meshes().len(), primary.material_texture_sizes()), (other.all_meshes().len(), other.material_texture_sizes()));
    assert_eq!(primary.all_meshes().iter().find(|mesh| !mesh.is_builtin).unwrap().source_path,
        other.all_meshes().iter().find(|mesh| !mesh.is_builtin).unwrap().source_path);
    let other_bank = other.material_layer_lifetime();
    let bistro_other = probe.load(&mut primary, &mut app, BISTRO_DAY, "bistro-day-other-renderer-resident", false);
    assert!(Weak::ptr_eq(&other_bank, &other.material_layer_lifetime()) && other_bank.strong_count() != 0, "loading the primary must leave the other bank alive");
    drop(other);
    drop(primary);
    probe.compare("bistro-day-after-sun-vs-single", &bistro_after_sun, &bistro_day_single, true);
    probe.compare("bistro-day-hot-vs-single", &bistro_day, &bistro_day_single, true);
    probe.compare("bistro-day-reconfigured-vs-single", &bistro_reconfigured, &bistro_day_single, true);
    probe.compare("bistro-day-other-renderer-vs-single", &bistro_other, &bistro_day_single, true);

    let bistro_night_single = probe.load(&mut renderer(), &mut probe.app(), BISTRO_NIGHT, "bistro-night-single", false);
    probe.compare("bistro-night-hot-vs-single", &bistro_night, &bistro_night_single, true);
    let sun_exterior_single = probe.load(&mut renderer(), &mut probe.app(), SUN_EXTERIOR, "sun-exterior-single", false);
    probe.compare("sun-exterior-hot-vs-single", &sun_exterior, &sun_exterior_single, true);
    drop(stage);
    assert!(!probe.project.try_exists().expect("inspect GPU reuse staging directory after cleanup"), "GPU reuse staging directory survived cleanup: {}", probe.project.display());
    probe.record(json!({ "status": "passed" }));
}

#[test]
#[ignore = "requires a native GPU, original ORCA sample assets, and an isolated output directory"]
fn orca_gpu_reuse_matches_single_load_offscreen() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(run).unwrap().join().unwrap();
}
