//! Windowless animated tile acceptance using the Editor's input and capture paths.

mod frames;
mod stability;
mod trajectory;
mod ui;

use super::{Verification, VerifyResult, copy_fixture};
use crate::state::{EditorLayout, GameAspect};
use me_asset::{AssetMeta, ImporterKind};
use me_render::{CanvasDraw, ExtractedCamera, ExtractedScene, tilemap::TilemapStats};
use me_ui::{UiRect, paint::{PaintOutput, ViewportSlotRect}};
use serde::Serialize;
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::{Path, PathBuf}, sync::Arc};

const PACK: &str = "assets/tilemap-animated-tiles";
const RULE_PACK: &str = "assets/tilemap-rule-tile";
const MAIN: &str = "assets/tilemap-animated-tiles/scenes/Main.mscene.ron";
const SHEET: &str = "assets/tilemap-animated-tiles/Textures/AnimSwatches.png";
const WAVE: &str = "assets/tilemap-animated-tiles/Tiles/WaveLoop.tile.ron";
const LEGACY: &str = "assets/tilemap-animated-tiles/Tiles/LegacyStone.tile.ron";
const BEACON: &str = "assets/tilemap-animated-tiles/Tiles/BeaconPingPong.tile.ron";
const WALL: &str = "assets/tilemap-rule-tile/Tiles/Wall.ruletile.ron";
const SIZE: [u32; 2] = [320, 180];
const CHECKPOINTS: [u32; 4] = [0, 10, 25, 30];
const FAULT_STEPS: [u32; 4] = [0, 5, 25, 30];

#[derive(Serialize)]
struct Case {
    id: &'static str,
    check: &'static str,
    status: &'static str,
    detail: String,
}

#[derive(Default, Serialize)]
struct Evidence {
    cases: Vec<Case>,
}

impl Evidence {
    fn case(&mut self, id: &'static str, check: &'static str, body: impl FnOnce() -> VerifyResult) {
        let (status, detail) = match catch_unwind(AssertUnwindSafe(body)) {
            Ok(Ok(())) => ("passed", String::new()),
            Ok(Err(error)) => ("failed", error.to_string()),
            Err(error) => ("failed", error.downcast_ref::<String>().map(String::as_str)
                .or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("assertion panicked").to_owned()),
        };
        println!("{id} Editor {check}: {status}");
        if status == "failed" { eprintln!("{id} {check}: {detail}"); }
        self.cases.push(Case { id, check, status, detail });
    }

    fn finish(&self, output: &Path) -> VerifyResult {
        write_json(output.join("editor-cases.json"), self)?;
        if self.cases.iter().any(|case| case.status == "failed") { return Err("one or more Editor checks failed (see editor-cases.json)".into()); }
        Ok(())
    }
}

pub(super) fn verify(output: &Path, args: &[String]) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    println!("Animated Tiles Editor GPU {} / {:?}", adapter.name, adapter.backend);
    let mut evidence = Evidence::default();
    if let Some(index) = args.iter().position(|arg| arg == "--animated-tiles-project") {
        let project = Path::new(args.get(index + 1).ok_or("missing --animated-tiles-project path")?).canonicalize()?;
        let route = args.get(index + 2).ok_or("expected atlas, rebake or fallback after project path")?;
        assert!(matches!(route.as_str(), "atlas" | "rebake" | "fallback"), "unexpected sampling route {route}");
        evidence.case("AT-11", "editor-atlas-route", || Replay::open(&project, gpu, [1600, 900])?.atlas(&output, route));
        return evidence.finish(&output);
    }

    let checkout = std::env::current_dir()?;
    let source = make_project(&checkout, &output.join("project"))?;
    let edit = make_project(&checkout, &output.join("edit/project"))?;
    let missing_frame = make_project(&checkout, &output.join("missing-frame/project"))?;
    let missing_base = make_project(&checkout, &output.join("missing-base/project"))?;
    delete_slice(&missing_frame, 3)?;
    delete_slice(&missing_base, 1)?;

    evidence.case("AT-06", "editor-playback", || Replay::open(&source, gpu.clone(), [1600, 900])?.playback(&output));
    evidence.case("AT-09", "editor-hot-frames", || Replay::open(&source, gpu.clone(), [1600, 900])?.hot_frames(&output));
    evidence.case("AT-09", "editor-repeat", || Replay::open(&source, gpu.clone(), [1600, 900])?.repeat_frames(&output));
    evidence.case("AT-09", "editor-offscreen", || Replay::open(&source, gpu.clone(), [1600, 900])?.offscreen_entry(&output));
    evidence.case("AT-09", "editor-chunk-diagnostics", || Replay::open(&source, gpu.clone(), [1600, 900])?.chunk_diagnostics(&output));
    evidence.case("AT-08", "editor-scene-roundtrip", || Replay::open(&edit, gpu.clone(), [1600, 900])?.save_reopen(&output));
    let ui_checks: [(&str, &str, fn(Replay) -> VerifyResult); 7] = [
        ("AT-01", "editor-hit-and-style", Replay::hit_and_style),
        ("AT-02", "editor-creation", Replay::creation),
        ("AT-03", "editor-frame-table", Replay::frame_table),
        ("AT-04", "editor-inspector-preview", Replay::inspector_preview),
        ("AT-05", "editor-palette", Replay::palette),
        ("AT-07", "editor-brush", Replay::brush),
        ("AT-08", "editor-asset-history", Replay::asset_history),
    ];
    for (id, name, check) in ui_checks {
        evidence.case(id, name, || {
            let project = make_project(&checkout, &output.join(name).join("project"))?;
            Replay::open(&project, gpu.clone(), [1600, 900]).and_then(check)
        });
    }
    evidence.case("AT-10", "editor-missing-assets", || {
        Replay::open(&missing_frame, gpu.clone(), [1600, 900])?.fault(&output, "missing-frame")?;
        Replay::open(&missing_base, gpu.clone(), [1600, 900])?.fault(&output, "missing-base")
    });
    evidence.case("AT-10", "editor-rebind-apply", || {
        let project = make_project(&checkout, &output.join("rebind/project"))?;
        delete_slice(&project, 3)?;
        Replay::open(&project, gpu.clone(), [1600, 900])?.rebind(&output)
    });
    for dimensions in [[1600, 900], [1024, 720], [880, 640]] {
        evidence.case("AT-12", match dimensions[0] { 1600 => "editor-layout-1600", 1024 => "editor-layout-1024", _ => "editor-layout-880" },
            || {
                Replay::open(&source, gpu.clone(), dimensions)?.narrow()?;
                Replay::open(&missing_frame, gpu.clone(), dimensions)?.narrow_fault()
            });
    }
    evidence.finish(&output)
}

fn write_json(path: PathBuf, value: &impl Serialize) -> VerifyResult {
    fs::write(path, serde_json::to_vec(value)?)?;
    Ok(())
}

fn make_project(checkout: &Path, project: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    fs::create_dir_all(project.parent().ok_or("missing project parent")?)?;
    fs::create_dir(project)?;
    copy_fixture(&checkout.join(PACK), &project.join(PACK))?;
    // Reuse the existing source and RuleTile GUIDs verbatim for mixed Palette coverage.
    for directory in ["Textures", "Tiles"] {
        copy_fixture(&checkout.join(RULE_PACK).join(directory), &project.join(RULE_PACK).join(directory))?;
    }
    Ok(project.to_owned())
}

fn delete_slice(project: &Path, id: u32) -> VerifyResult {
    let sheet = project.join(SHEET);
    let mut meta = AssetMeta::read(&sheet, SHEET, ImporterKind::Sprite)?;
    let before = meta.sprite.slices.len();
    meta.sprite.slices.retain(|slice| slice.id != id);
    assert_eq!(before, meta.sprite.slices.len() + 1, "missing fixture slice {id}");
    meta.write(&sheet)?;
    Ok(())
}

struct Replay {
    editor: Verification,
}

impl Replay {
    fn open(project: &Path, gpu: Arc<me_gpu::GpuDevice>, dimensions: [u32; 2]) -> Result<Self, Box<dyn std::error::Error>> {
        let mut editor = Verification::with_gpu(project, dimensions, gpu);
        editor.state.apply_layout(EditorLayout::TwoByThree);
        editor.state.open_scene_document(&project.join(MAIN), &mut editor.app)?;
        editor.state.game_aspect = GameAspect::Ratio16x9;
        editor.state.cam_target = me_base::Vec3::ZERO;
        editor.state.cam_distance = 46.0;
        editor.state.show_grid = false;
        editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        assert!(editor.state.scene_is_2d);
        Ok(Self { editor })
    }

    fn root(&self) -> &Path { &self.editor.state.project_root }

    fn scene(&mut self, view: u32) -> Result<ExtractedScene, Box<dyn std::error::Error>> {
        let [w, h] = SIZE;
        let rect = UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 };
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id: view, rect });
        let e = &mut self.editor;
        let (scene, _, game) = e.compositor.prepare_views(&mut e.app, &mut e.state, &paint);
        let (scene, w, h) = if view == 0 { scene } else { game }.ok_or("missing animated tile viewport")?;
        assert_eq!([w, h], SIZE);
        Ok(scene)
    }

    fn capture(&mut self, scene: &ExtractedScene, view: u32, size: [u32; 2]) -> Result<(image::RgbaImage, TilemapStats), Box<dyn std::error::Error>> {
        let [w, h] = size;
        let c = &mut self.editor.compositor;
        let canvas = CanvasDraw { primitives: c.canvas.primitives(view), glyph_atlas: Some(&c.glyph_atlas) };
        let (bytes, stats) = c.scene_renderer.render_headless_capture_with_draws(scene, w, h, canvas)?;
        Ok((image::RgbaImage::from_raw(w, h, bytes).ok_or("invalid animated tile GPU readback")?, stats.frame_2d.tilemap))
    }

    fn game_frame(&mut self) -> Result<(image::RgbaImage, TilemapStats), Box<dyn std::error::Error>> {
        let scene = self.scene(2)?;
        self.capture(&scene, 2, SIZE)
    }

    fn start(&mut self) { self.editor.state.enter_play_mode(&mut self.editor.app); }

    fn step(&mut self) { self.editor.state.step_play_frame(&mut self.editor.app); }

    fn stop(&mut self) { self.editor.state.exit_play_mode(&mut self.editor.app); }
}
