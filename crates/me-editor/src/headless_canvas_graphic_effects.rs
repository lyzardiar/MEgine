//! Production Scene and Game capture for the Canvas graphic effects fixture.

mod input;

use crate::{compositor::EditorCompositor, state::{EditorState, GameAspect}};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlasCatalog};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{CanvasDraw, CaptureStats, RenderPipelineAsset};
use me_ui::{UiRect, paint::{PaintOutput, ViewportSlotRect}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

const PACK: &str = "assets/canvas-graphic-effects";
const EVIDENCE: &str = "tmp/docs-artifacts/testing-batches/canvas-graphic-effects";
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Manifest { jobs: BTreeMap<String, Job> }

#[derive(Deserialize)]
struct Job {
    scene: PathBuf,
    sizes: Vec<[u32; 2]>,
    #[serde(default)]
    without: Vec<PathBuf>,
    atlas: Option<PathBuf>,
}

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let i = args.iter().position(|arg| arg == "--capture-canvas-graphic-effects")?;
    Some((|| {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("this capture requires --nographics".into()); }
        let out = args.get(i + 1).filter(|value| !value.is_empty() && !value.starts_with("--")).ok_or("capture needs an output directory")?;
        let case = args.iter().position(|arg| arg == "--case").map(|i| args.get(i + 1).ok_or("--case needs a fixture ID")).transpose()?;
        let out = Path::new(out).to_owned();
        let case = case.cloned();
        std::thread::Builder::new().name("canvas-graphic-effects-capture".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || capture(&out, case.as_deref()).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Canvas graphic effects capture panicked")??;
        Ok(())
    })())
}

fn capture(output: &Path, case: Option<&str>) -> Result {
    let root = std::env::current_dir()?;
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    if output == evidence || !output.starts_with(&evidence) || output.components().any(|part| matches!(part, std::path::Component::ParentDir)) {
        return Err(format!("output must be a subdirectory of {EVIDENCE}").into());
    }
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    let evidence = evidence.canonicalize()?;
    if output == evidence || !output.starts_with(evidence) { return Err("output resolves outside the evidence directory".into()); }
    let project = output.join("project");
    fs::create_dir(&project)?;
    let fixture = project.join(PACK);
    crate::headless_canvas::copy_fixture(&root.join(PACK), &fixture)?;
    let manifest: Manifest = serde_json::from_slice(&fs::read(fixture.join("manifest.json"))?)?;
    if let Some(case) = case && !manifest.jobs.contains_key(case) { return Err(format!("unknown case {case}").into()); }

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    let mut compositor = EditorCompositor::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut app = crate::build_editor_app(true);
    app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
    let mut frames = BTreeMap::new();
    for (id, job) in manifest.jobs.iter().filter(|(id, _)| case.is_none_or(|case| *id == case)) {
        if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) {
            return Err(format!("invalid fixture ID {id:?}").into());
        }
        let isolated = !job.without.is_empty() || job.atlas.is_some();
        let variant = if isolated { format!("project-{id}") } else { "project".into() };
        let case_project = output.join(&variant);
        let case_fixture = case_project.join(PACK);
        if isolated {
            fs::create_dir(&case_project)?;
            crate::headless_canvas::copy_fixture(&fixture, &case_fixture)?;
            let case_root = case_fixture.canonicalize()?;
            for remove in &job.without {
                let path = case_fixture.join(remove).canonicalize()?;
                if !path.starts_with(&case_root) || !path.is_file() {
                    return Err(format!("excluded fixture path is outside the isolated asset copy: {remove:?}").into());
                }
                fs::remove_file(path)?;
            }
        }
        let atlas = job.atlas.as_ref().map(|relative| -> Result<_> {
            let path = case_fixture.join(relative).canonicalize()?;
            if !path.starts_with(case_fixture.canonicalize()?) { return Err("atlas path escapes fixture".into()); }
            let meta = AssetMeta::read(&path, &format!("{PACK}/{}", relative.display()), ImporterKind::SpriteAtlas)?;
            let manifests = me_asset::bake_sprite_atlases(&case_project, false)?;
            let manifest = manifests.into_iter().find(|manifest| manifest.atlas_guid == meta.guid).ok_or("fixture atlas was not published")?;
            Ok(manifest)
        }).transpose()?;
        let scene = case_fixture.join(&job.scene).canonicalize()?;
        if !scene.starts_with(case_fixture.join("scenes").canonicalize()?) { return Err(format!("scene path escapes fixture: {scene:?}").into()); }
        let mut state = EditorState::for_project(case_project.clone(), case_project.join("assets"));
        state.game_aspect = GameAspect::Free;
        state.game_maximize_on_play = false;
        state.show_grid = false;
        state.open_scene_document(&scene, &mut app)?;
        app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        state.select_entity(None, &app);
        state.show_gizmos = false;
        let mut scene_controls = BTreeMap::new();
        if id == "layer_order" {
            state.scene_is_2d = true;
            state.cam_target = me_base::Vec3::ZERO;
            state.scene_mask_clip = true;
            // Fit the centered authored Overlay plane, which uses 0.01 world units per reference pixel.
            let reference = state.canvas_reference(&mut app.world);
            state.cam_distance = reference.window_slot.height * (0.005 / 0.45);
            for &size in &job.sizes {
                let name = frame_name(id, size, "scene");
                capture_view(&mut compositor, &mut app, &mut state, size, 0, &output.join(&name))?;
                scene_controls.insert(size, name);
            }
        }
        state.enter_play_mode(&mut app);
        if !state.is_playing { return Err(format!("Play failed for {id}").into()); }
        for &size in &job.sizes {
            state.select_entity(None, &app);
            state.show_gizmos = true;
            let game = frame_name(id, size, "game");
            let stats = capture_view(&mut compositor, &mut app, &mut state, size, 2, &output.join(&game))?;
            let mut row = json!({ "scene": job.scene, "project": variant, "frame": 0, "editor_game": game, "stats": effect_stats(&stats) });
            if let Some(atlas) = &atlas {
                row["atlas"] = atlas_binding(&compositor, &case_project, atlas.atlas_guid)?;
            }
            if let Some(scene) = scene_controls.get(&size) {
                let host = app.world.query::<me_ecs::Entity>().iter(&app.world)
                    .find(|&entity| me_scene::scene_record_id(&app.world, entity) == Some(10)).ok_or("missing LayerOrder host")?;
                state.select_entity(Some(host), &app);
                let selected = frame_name(id, size, "selected");
                capture_view(&mut compositor, &mut app, &mut state, size, 2, &output.join(&selected))?;
                state.show_gizmos = false;
                let gizmos = frame_name(id, size, "gizmos-off");
                capture_view(&mut compositor, &mut app, &mut state, size, 2, &output.join(&gizmos))?;
                row["editor_scene"] = json!(scene);
                row["selected"] = json!(selected);
                row["gizmos_off"] = json!(gizmos);
            }
            if matches!(id.as_str(), "hit_effects" | "hit_control") {
                let script = case_fixture.join("replays").join(format!("Hit{}.ron", size[0]));
                row["input_checkpoints"] = json!(input::replay(&mut app, &mut state, size, &script)?);
                state.exit_play_mode(&mut app);
                state.enter_play_mode(&mut app);
                if !state.is_playing { return Err(format!("Play restart failed for {id}").into()); }
            }
            frames.insert(format!("{id}/{}x{}", size[0], size[1]), row);
        }
        state.exit_play_mode(&mut app);
    }
    let report = json!({ "version": 1, "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "adapter": adapter.name, "backend": format!("{:?}", adapter.backend), "frames": frames });
    fs::write(output.join("editor-captures.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("Canvas graphic effects Editor captured {} Game frames", frames.len());
    Ok(())
}

fn frame_name(id: &str, [width, height]: [u32; 2], view: &str) -> String { format!("{id}-{width}x{height}-{view}.png") }

pub(crate) fn capture_view(compositor: &mut EditorCompositor, app: &mut App, state: &mut EditorState, [width, height]: [u32; 2], view_id: u32, path: &Path) -> Result<CaptureStats> {
    let rect = UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
    let mut paint = PaintOutput::default();
    paint.viewports.push(ViewportSlotRect { view_id, rect });
    let (scene, _, game) = compositor.prepare_views(app, state, &paint);
    let (mut scene, w, h) = if view_id == 0 { scene } else { game }.ok_or("requested Canvas view unavailable")?;
    if [w, h] != [width, height] { return Err(format!("unexpected target {w}x{h}").into()); }
    if view_id == 0 {
        // LayerOrder uses Screen Space Overlay. Align the clear to its authored Game camera before taking the ROI.
        let game_camera = &app.world.resource::<me_render::ExtractedScene>().camera;
        scene.camera.clear_flags = game_camera.clear_flags;
        scene.camera.clear_color = game_camera.clear_color;
    }
    let canvas = CanvasDraw { primitives: compositor.canvas.primitives(view_id), glyph_atlas: Some(&compositor.canvas_atlas) };
    let (rgba, stats) = compositor.scene_renderer.render_headless_capture_with_draws(&scene, w, h, canvas)?;
    image::save_buffer(path, &rgba, w, h, image::ColorType::Rgba8)?;
    Ok(stats)
}

fn atlas_binding(compositor: &EditorCompositor, project: &Path, guid: me_base::AssetGuid) -> Result<Value> {
    let path = format!("{PACK}/textures/Coverage.png");
    let index = SpriteAssetIndex::scan(project)?;
    let source = index.resolve(None, &path)?;
    let catalog = SpriteAtlasCatalog::open(project, &index)?;
    let mut bindings = Vec::new();
    // Simple, Sliced/Tiled/Filled and preserve-aspect hosts use these authored slices.
    for slice_id in [1, 3, 6] {
        let reference = me_render::sprite_assets::SpriteReference { guid: Some(source.meta.guid), path: path.clone(), slice_id };
        let sprite = compositor.resolved_sprite(&reference).ok_or("fixture sprite was not bound")?;
        let (manifest, region) = catalog.lookup(sprite.key).ok_or("fixture sprite was not packed")?;
        let page = manifest.pages.get(region.page_index as usize).ok_or("missing fixture atlas page")?;
        if manifest.atlas_guid != guid || !page.srgb || sprite.texture.rect_px != region.content_rect_px
            || sprite.texture.texture_size != [page.width, page.height] {
            return Err(format!("fixture sprite slice {slice_id} did not use its published atlas region").into());
        }
        bindings.push(json!({ "slice": slice_id, "page": region.page_index, "rect_px": region.content_rect_px,
            "texture_size": [page.width, page.height], "content_key": manifest.content_key }));
    }
    Ok(json!(bindings))
}

fn effect_stats(stats: &CaptureStats) -> Value {
    let s = stats.frame_2d.canvas_effects;
    json!({ "coverage_hosts": s.coverage_hosts, "empty_hosts": s.empty_hosts, "bypassed_hosts": s.budget_bypassed_hosts,
        "samples": s.coverage_samples, "temporary_bytes": s.temporary_bytes, "effect_layers": s.color_layers, "effect_passes": s.passes })
}
