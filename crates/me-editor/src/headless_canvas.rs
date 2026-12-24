//! Native editor Canvas smoke test using offscreen rendering and editor input events.

use crate::compositor::EditorCompositor;
use crate::controls::EditorInputController;
use crate::controls_ctx::find_named_rect;
use crate::scene_document::CANVAS_SAMPLE;
use crate::state::{EditorLayout, EditorState, GameAspect};
use crate::{build_editor_app, overlay_cfg, workspace};
use me_app::App;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{Camera3D, CameraProjection, ExtractedScene, SpriteRenderer};
use me_scene::{RectTransform, SceneActive, SceneName, UiText, capture_scene_snapshot};
use me_ui::{UiRect, UiTree};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use winit::event::{ElementState, MouseButton};

#[cfg(test)]
mod component_inspectors;
#[cfg(test)]
mod component_inspectors_extended;
mod animated_tiles;
mod physics_one_way;
mod atlas;
#[path = "headless_anim2d.rs"]
pub(crate) mod anim2d;
#[path = "headless_anim2d_blend.rs"]
pub(crate) mod anim2d_blend;
#[path = "headless_ik_2d.rs"]
mod ik_2d;
#[path = "headless_skinning_2d.rs"]
mod skinning_2d;
#[path = "headless_skinning_2d/swap.rs"]
mod skinning_2d_swap;
mod auto_layout;
pub(crate) use auto_layout::{click as author_click, key as author_key, label as author_label, node as author_node, reveal as author_reveal, select as author_select};
mod authoring_input;
mod aspect_ratio_fitter_authoring;
pub(crate) use aspect_ratio_fitter_authoring::verify as verify_aspect_ratio_fitter_authoring;
mod canvas_group;
mod content_fit;
pub(crate) use content_fit::set_narrow_inspector;
#[cfg(test)]
#[path = "headless_rigidbody_2d_interpolation/author.rs"]
mod rigidbody_2d_interpolation_author;
mod image_fill;
#[path = "headless_canvas_pixel_snap.rs"]
pub(crate) mod pixel_snap;
mod image_alpha_hit_authoring;
pub(crate) use image_alpha_hit_authoring::verify as verify_canvas_image_alpha_hit_authoring;
mod inline_sprite_game;
mod inline_sprite_authoring;
mod text_overflow_authoring;
mod rect_mask_softness_authoring;
pub(crate) use rect_mask_softness_authoring::verify as verify_rect_mask_softness_authoring;
mod scrollbar_authoring;
pub(crate) use scrollbar_authoring::verify as verify_scrollbar_authoring;
#[path = "headless_canvas_controls.rs"]
mod controls;
pub(crate) use controls::verify as verify_mask_scroll_input;
pub(crate) use content_fit::verify as verify_content_fit;
#[path = "headless_canvas_standard_controls.rs"]
mod standard_controls;
mod narrow;
mod sprite_swap;
mod focus_nav;
mod drag_drop;
mod event_trigger;
mod sibling_order;
mod legacy_composite;
mod modes;
mod physics;
mod physics_joints;
mod rule_tile;
#[path = "headless_scene_list.rs"]
mod scene_list;
#[path = "headless_sorting_group_evidence.rs"]
mod sorting_group;
mod rule_tile_variant;
mod tilemap;
mod tilemap_verification;

const DIMENSIONS: [u32; 2] = [1600, 900];
const BUTTON: &str = "BottomCenter_SwapBtn";
const TEXT: &str = "Status_CounterText";
const CRATE: &str = "Sprite_Crate";

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    if let Some(result) = scene_list::run_if_requested(args).or_else(|| sorting_group::run_if_requested(args)) {
        if let Err(error) = result {
            eprintln!("Editor verification: {error}");
            std::process::exit(1);
        }
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-physics-2d-one-way") { return physics_one_way::run(args, index); }
    if args.iter().any(|arg| arg == "--verify-canvas-raycast-all") {
        me_ui_bridge::verify_canvas_raycast_all(2, crate::game_input::layout_game_canvas, |_, _, _, _| {});
        println!("Editor Play CRA-01..10 passed");
        return true;
    }
    if raw_image::dispatch(args) { return true; }
    if event_trigger::dispatch(args) { return true; }
    if sibling_order::dispatch(args) { return true; }
    if drag_drop::dispatch(args) { return true; }
    if skinning_2d_swap::dispatch(args) { return true; }
    if let Some(index) = args.iter().position(|arg| arg == scrollbar_authoring::FLAG) {
        let result = (|| -> VerifyResult {
            if !args.iter().any(|arg| arg == "--nographics") { return Err("--verify-canvas-scrollbar-authoring requires --nographics".into()); }
            let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("--verify-canvas-scrollbar-authoring requires an output directory")?;
            if let Some(index) = args.iter().position(|arg| arg == "--scrollbar-inspector-states") {
                let fixtures = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("--scrollbar-inspector-states requires a fixture directory")?;
                return scrollbar_authoring::verify_states(Path::new(output), Path::new(fixtures));
            }
            verify_scrollbar_authoring(Path::new(output))
        })();
        if let Err(error) = result {
            eprintln!("Canvas Scrollbar authoring: {error}");
            std::process::exit(1);
        }
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-text-links") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-text-links requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-text-links requires an output path");
        if let Err(error) = me_ui_bridge::verify_canvas_text_links(Path::new(output)) {
            eprintln!("Canvas text links: {error}");
            std::process::exit(1);
        }
        return true;
    }
    if ik_2d::run_if_requested(args) { return true; }
    if skinning_2d::run_if_requested(args) { return true; }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-group") { return canvas_group::run(args, index); }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-image-fill") { return image_fill::run(args, index); }
    if let Some(index) = args.iter().position(|arg| arg == image_alpha_hit_authoring::FLAG) {
        let result = (|| -> VerifyResult {
            if !args.iter().any(|arg| arg == "--nographics") { return Err("Image Alpha authoring requires --nographics".into()); }
            let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("Image Alpha authoring requires an output directory")?;
            verify_canvas_image_alpha_hit_authoring(Path::new(output), args.iter().any(|arg| arg == "--canvas-image-alpha-hit-capture"))
        })();
        if let Err(error) = result { eprintln!("Canvas Image Alpha authoring: {error}"); std::process::exit(1); }
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-inline-sprite-inspector") { return inline_sprite_authoring::run(args, index); }
    if let Some(index) = args.iter().position(|arg| arg == text_overflow_authoring::FLAG) { return text_overflow_authoring::run(args, index); }
    if let Some(index) = args.iter().position(|arg| arg == rect_mask_softness_authoring::FLAG) {
        let result = (|| -> VerifyResult {
            if !args.iter().any(|arg| arg == "--nographics") { return Err("--verify-canvas-rect-mask-softness-authoring requires --nographics".into()); }
            let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected an authoring output directory")?;
            if args.iter().any(|arg| arg == "--authoring-only") {
                rect_mask_softness_authoring::verify_authoring_only(Path::new(output))
            } else {
                verify_rect_mask_softness_authoring(Path::new(output))
            }
        })();
        if let Err(error) = result { eprintln!("RectMask2D Softness authoring: {error}"); std::process::exit(1); }
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-inline-sprite-game") { return inline_sprite_game::run(args, index); }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-aspect-ratio-fitter-authoring") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-aspect-ratio-fitter-authoring requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-aspect-ratio-fitter-authoring requires an output directory");
        if let Err(error) = verify_aspect_ratio_fitter_authoring(Path::new(output)) {
            eprintln!("Aspect Ratio Fitter authoring: {error}");
            std::process::exit(1);
        }
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-content-fit") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-content-fit requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-content-fit requires an output directory");
        if let Err(err) = content_fit::verify(Path::new(output)) {
            eprintln!("Canvas Content Fit Editor: {err}");
            std::process::exit(1);
        }
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-sprite-swap") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-sprite-swap requires --nographics");
        let paths = args.get(index + 1..index + 5).expect("SpriteSwap replay requires project, scene, replay and output paths");
        let size = args.iter().position(|arg| arg == "--canvas-sprite-swap-size").map_or([320, 180], |pos| {
            let dimensions = args.get(pos + 1..pos + 3).expect("SpriteSwap replay size requires width and height");
            [dimensions[0].parse().expect("SpriteSwap replay width"), dimensions[1].parse().expect("SpriteSwap replay height")]
        });
        standard_controls::sprite_swap_with_worker(paths, size).expect("Canvas SpriteSwap Editor replay");
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-standard-controls") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-standard-controls requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-standard-controls requires an output directory");
        standard_controls::verify_with_worker(Path::new(output));
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-focus") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-focus requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-focus requires an output directory");
        focus_nav::verify(Path::new(output)).expect("Canvas focus verification");
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-sprite-swap-inspector") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-sprite-swap-inspector requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("expected an output directory");
        std::thread::Builder::new().name("ss-04".into()).stack_size(8 * 1024 * 1024)
            .spawn({ let output = PathBuf::from(output); move || sprite_swap::verify(&output).expect("SS-04 Inspector replay") })
            .expect("spawn SS-04 Inspector replay").join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        return true;
    }
    if tilemap_verification::run_if_requested(args) { return true; }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-controls") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-controls requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-controls requires an output directory");
        controls::verify(Path::new(output)).unwrap_or_else(|err| panic!("Canvas controls verification: {err}"));
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-auto-layout") {
        assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-auto-layout requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-auto-layout requires an output directory");
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new().name("canvas-layout-verification".into()).stack_size(8 * 1024 * 1024);
            let job = worker.spawn_scoped(scope, || auto_layout::verify(Path::new(output)).unwrap_or_else(|err| panic!("Canvas auto layout: {err}")))
                .expect("spawn Canvas auto layout verification");
            if let Err(panic) = job.join() { std::panic::resume_unwind(panic); }
        });
        return true;
    }
    if physics::run_if_requested(args) { return true; }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-render-modes") {
        assert!(args.iter().any(|a| a == "--nographics"), "--verify-canvas-render-modes requires --nographics");
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-render-modes requires an output directory");
        modes::verify(Path::new(output)).expect("Canvas render modes editor verification");
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-sprite-atlas-editor") {
        let output = args.get(index + 1).map_or("tmp/docs-artifacts/sprite-atlas-editor", String::as_str);
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new().name("sprite-atlas-editor-verification".into()).stack_size(8 * 1024 * 1024);
            let job = worker.spawn_scoped(scope, || atlas::verify(Path::new(output)).expect("Sprite Atlas editor verification"))
                .expect("spawn Sprite Atlas editor verification");
            if let Err(panic) = job.join() { std::panic::resume_unwind(panic); }
        });
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-project-sprite-slices") {
        let output = args.get(index + 1).map_or("tmp/docs-artifacts/project-sprite-slices", String::as_str);
        atlas::project_slices::verify(Path::new(output)).expect("Project Sprite slice verification");
        return true;
    }
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-narrow") {
        let output = args.get(index + 1).map_or("tmp/docs-artifacts/canvas-narrow", String::as_str);
        narrow::verify(Path::new(output)).expect("Canvas narrow editor verification");
        return true;
    }
    let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-editor") else { return false };
    let output = args.get(index + 1).map_or("tmp/docs-artifacts/canvas-editor", String::as_str);
    verify(Path::new(output)).expect("Canvas editor verification");
    true
}

mod raw_image;

fn verify(output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::current_dir()?;
    std::fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let fixture = output.join("project");
    copy_sample(&root, &fixture)?;
    let scene_path = fixture.join(CANVAS_SAMPLE);
    let meta_path = me_asset::AssetMeta::sidecar_path(&scene_path);
    let original_meta = std::fs::read(&meta_path)?;

    let mut editor = Verification::new(&fixture)?;
    verify_creation(&mut editor);
    editor.click("Menu_File");
    editor.click("MenuSub_file-samples");
    editor.click("LoadCanvas2DMvpBtn");
    editor.click("SceneLeaveDiscard");
    assert!(editor.state.scene_is_2d);
    assert_eq!(editor.state.active_scene_path.as_deref(), Some(scene_path.as_path()));
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.game_aspect = GameAspect::Ratio16x9;
    editor.state.select_by_name(&mut editor.app, CRATE);
    editor.click("OrderIncBtn");
    assert_eq!(editor.sprite_order(), 2);

    // Drag the actual Scene RectTool using the selected button's computed rectangle.
    editor.state.select_by_name(&mut editor.app, BUTTON);
    let button = editor.entity(BUTTON);
    let original_rect = *editor.app.world.get::<RectTransform>(button).unwrap();
    let start = editor.button_position("scene_view");
    editor.pointer(start, ElementState::Pressed);
    editor.move_cursor([start[0] + 10.0, start[1] - 5.0]);
    editor.pointer([start[0] + 10.0, start[1] - 5.0], ElementState::Released);
    let edited_rect = *editor.app.world.get::<RectTransform>(button).unwrap();
    assert_ne!(edited_rect.anchored_position, original_rect.anchored_position);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Rect Tool"));
    assert_eq!(editor.app.world.get::<RectTransform>(button), Some(&original_rect));
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Rect Tool"));

    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    assert!(!editor.state.scene_dirty);
    assert_eq!(std::fs::read(&meta_path)?, original_meta);
    let saved_bytes = std::fs::read(&scene_path)?;
    editor.click("Menu_File");
    editor.click("MenuSub_file-samples");
    editor.click("LoadCanvas2DMvpBtn");
    assert_eq!(editor.sprite_order(), 2);
    let button = editor.entity(BUTTON);
    assert_eq!(editor.app.world.get::<RectTransform>(button), Some(&edited_rect));
    editor.state.select_by_name(&mut editor.app, CRATE);
    editor.click("OrderIncBtn");
    editor.click("OrderDecBtn");
    editor.state.select_by_name(&mut editor.app, BUTTON);
    let edit_pose = editor.snapshot();
    let edit_view = editor.capture_legacy_composite(&output.join("01-edit.png"))?;
    let initial_text = editor.counter();
    let pixel = editor.button_position("game_view");
    editor.click_position(pixel);
    assert_eq!(editor.counter(), initial_text);

    editor.click("PlayButton");
    assert!(editor.state.is_playing);
    let first_play_text = "Clicks: 0 | Crate Order: 2 (Behind)";
    assert_eq!(editor.counter(), first_play_text);
    editor.capture_legacy_composite(&output.join("00-play-initial.png"))?;
    let pixel = editor.button_position("game_view");
    editor.pointer(pixel, ElementState::Pressed);
    editor.pointer([0.0, 0.0], ElementState::Released);
    assert_eq!(editor.counter(), first_play_text);
    assert_eq!(editor.sprite_order(), 2);
    editor.click_position(pixel);
    assert!(editor.state.game_input.captured);
    let one_click_text = "Clicks: 1 | Crate Order: 10 (Front)";
    assert_eq!(editor.counter(), one_click_text);
    assert_eq!(editor.sprite_order(), 10);
    let play_view = editor.capture_legacy_composite(&output.join("02-play-after-click.png"))?;
    let stage = find_named_rect(&editor.tree(), "game_view").unwrap();
    let x = (stage.x + stage.width * 0.5) as u32;
    let y = (stage.y + stage.height * 0.5) as u32;
    let changed = (x - 12..x + 12).flat_map(|px| (y - 12..y + 12).map(move |py| (px, py)))
        .filter(|&(px, py)| edit_view.get_pixel(px, py) != play_view.get_pixel(px, py)).count();
    assert!(changed > 100, "world sprite overlap must change in the GPU capture, got {changed} pixels");
    editor.state.save_current_scene(&mut editor.app);
    assert_eq!(std::fs::read(&scene_path)?, saved_bytes);
    editor.click("PauseButton");
    editor.click_position(pixel);
    assert_eq!(editor.sprite_order(), 10);
    editor.click("PauseButton");
    editor.click_position(pixel);
    assert_eq!(editor.sprite_order(), 2);
    let two_click_text = "Clicks: 2 | Crate Order: 2 (Behind)";
    assert_eq!(editor.counter(), two_click_text);
    editor.click("PlayButton");
    let restored_button = editor.entity(BUTTON);
    assert_eq!(editor.state.selected, Some(restored_button));
    assert!(!editor.state.is_playing);
    assert_eq!(editor.snapshot(), edit_pose);
    assert_eq!(editor.counter(), initial_text);
    println!("Canvas HUD: {first_play_text} -> {one_click_text} -> {two_click_text}; Stop restored {initial_text:?}");
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.sprite_order(), 3);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(editor.sprite_order(), 2);
    editor.capture_legacy_composite(&output.join("03-stop.png"))?;
    editor.state.game_aspect = GameAspect::Ratio9x16;
    editor.capture_legacy_composite(&output.join("04-portrait.png"))?;
    verify_importer(&mut editor, &fixture, &output)?;
    println!("Canvas 2D: File menu, Sprite order edit, RectTool undo/redo, Save/reopen, drag-off cancellation, Play/Pause and Stop passed ({changed} changed overlap pixels)");
    verify_camera_recovery(&mut editor, &output)?;
    verify_sprite_recovery(&mut editor, &output)?;

    editor.state.project_root = root.clone();
    editor.state.open_project_assets_dir(root.join("assets"));
    editor.state.load_sample_preset("assets/pbr-showcase/scenes/Calibration.mscene", &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.click("PlayButton");
    editor.app.tick(1.0 / 60.0);
    let scene = editor.app.world.resource::<ExtractedScene>();
    assert!(editor.state.is_playing && !scene.draws.is_empty());
    assert_eq!(scene.camera.projection, CameraProjection::Perspective);
    editor.state.game_aspect = GameAspect::Ratio16x9;
    editor.capture_legacy_composite(&output.join("05-legacy-3d-play.png"))?;
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
    println!("Legacy 3D: PBR Showcase Calibration JSON scene entered Play and retained perspective rendering");
    println!("Offscreen evidence: {}", output.display());
    Ok(())
}

fn verify_creation(editor: &mut Verification) {
    editor.click("Menu_File");
    editor.click("New2DSceneBtn");
    assert!(editor.state.scene_is_2d);
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-ui");
    editor.click("CreateUiButtonBtn");
    let button = editor.entity("Button");
    let canvas = editor.entity("Canvas");
    let label = editor.entity("Label");
    assert_eq!(editor.app.world.get::<me_ecs::ParentEntity>(button).unwrap().0, canvas);
    assert_eq!(editor.app.world.get::<me_ecs::ParentEntity>(label).unwrap().0, button);
    assert!(!editor.app.world.get::<UiText>(label).unwrap().raycast_target);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Button"));
    assert!(editor.app.world.get_entity(canvas).is_err() && editor.app.world.get_entity(label).is_err());
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Create Button"));
    let button = editor.entity("Button");
    let canvas = editor.entity("Canvas");
    editor.state.select_by_name(&mut editor.app, "Canvas");
    editor.click("Hier_Create");
    editor.click("MenuSub_go-ui");
    editor.click("CreateUiImageBtn");
    let image = editor.entity("Image");
    assert_eq!(editor.app.world.get::<me_ecs::ParentEntity>(image).unwrap().0, canvas);
    assert!(crate::canvas_ops::order_key(&editor.app.world, image) > crate::canvas_ops::order_key(&editor.app.world, button));
    let button_rect = find_named_rect(&editor.tree(), &format!("EntityRow_{}", button.to_bits())).unwrap();
    let image_rect = find_named_rect(&editor.tree(), &format!("EntityRow_{}", image.to_bits())).unwrap();
    let point = |r: UiRect, from_top: f32| [r.x + r.width * 0.65, r.y + from_top];
    editor.pointer(point(image_rect, image_rect.height * 0.5), ElementState::Pressed);
    editor.pointer(point(button_rect, 2.0), ElementState::Released);
    assert_eq!(editor.app.world.get::<me_ecs::ParentEntity>(image).unwrap().0, canvas);
    assert!(crate::canvas_ops::order_key(&editor.app.world, image) < crate::canvas_ops::order_key(&editor.app.world, button));
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-2d");
    editor.click("CreateSpriteBtn");
    assert!(editor.state.selected.is_some_and(|e| editor.app.world.get::<SpriteRenderer>(e).is_some()));
    println!("Canvas authoring: 2D scene creation, UI auto-parenting, compound undo/redo, sibling insert and Sprite menu passed");
}

fn verify_importer(editor: &mut Verification, fixture: &Path, output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture.join("assets/canvas-2d-mvp/Textures/prop_crate.png");
    let meta_before = crate::canvas_preview::asset_meta(&path).unwrap();
    editor.state.open_folder(path.parent().unwrap().to_owned());
    let index = editor.state.project_items().iter().position(|entry| entry.path == path).unwrap();
    editor.click(&format!("ProjItem_{index}"));
    assert_eq!(editor.state.selected_asset.as_deref(), Some(path.as_path()));
    editor.click("CanvasEdit_ImportPpu");
    editor.controls.handle_ime_commit("80", &mut editor.state);
    editor.click("SpriteImportApplyBtn");
    let meta_after = crate::canvas_preview::asset_meta(&path).unwrap();
    assert_eq!(meta_before.guid, meta_after.guid);
    assert_eq!(meta_after.sprite.pixels_per_unit, 80.0);
    editor.capture_legacy_composite(&output.join("06-sprite-importer.png"))?;
    let tree = editor.tree();
    let tile = find_named_rect(&tree, &format!("ProjItem_{index}")).unwrap();
    let scene = find_named_rect(&tree, "scene_view").unwrap();
    editor.pointer([tile.x + tile.width * 0.5, tile.y + tile.height * 0.5], ElementState::Pressed);
    editor.pointer([scene.x + scene.width * 0.72, scene.y + scene.height * 0.65], ElementState::Released);
    let placed = editor.entity("prop_crate");
    assert_eq!(editor.app.world.get::<SpriteRenderer>(placed).unwrap().sprite_guid, Some(meta_before.guid));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Sprite"));
    assert!(editor.app.world.get_entity(placed).is_err());
    println!("Sprite Importer: Project selection, PPU edit, Apply, GUID preservation and Project-to-Scene drag passed");
    Ok(())
}

type VerifyResult = Result<(), Box<dyn std::error::Error>>;

fn verify_camera_recovery(editor: &mut Verification, output: &Path) -> VerifyResult {
    editor.state.game_aspect = GameAspect::Ratio16x9;
    let original = editor.entity("Main Camera 2D");
    let world_pixel = |[red, green, blue, _]: [u8; 4]| red < 30 && green > 145 && blue > 185;
    let before = editor.capture_legacy_composite(&output.join("07-active-camera.png"))?;
    let baseline = pixel_count(&before, editor.game_center(), world_pixel);
    assert!(baseline > 100, "expected a visibly rendered world sprite, got {baseline} pixels");

    editor.app.world.get_mut::<Camera3D>(original).unwrap().active = false;
    editor.app.tick_edit_only();
    let missing = editor.capture_legacy_composite(&output.join("08-no-active-camera.png"))?;
    let tree = editor.tree();
    let game = find_named_rect(&tree, "game_view").unwrap();
    let warning = find_named_rect(&tree, "GameNoCameraWarning").unwrap();
    assert!(warning.y + warning.height <= game.y + 0.5, "camera warning overlaps the Game viewport");
    assert_eq!(pixel_count(&missing, editor.game_center(), world_pixel), 0);
    let title = editor.canvas_rect("game_view", "Header_TitleText");
    let title_pixels = pixel_count(&missing, title, |[r, g, b, _]| r > 170 && g > 170 && b > 170);
    assert!(title_pixels > 10, "the Overlay Canvas title must render without a camera");

    editor.click("GameCreateCam2DBtn");
    let created = editor.state.selected.expect("created camera selected");
    assert_ne!(original, created);
    let camera = editor.app.world.get::<Camera3D>(created).unwrap();
    assert!(camera.active && camera.projection == CameraProjection::Orthographic);
    assert!(find_named_rect(&editor.tree(), "GameNoCameraWarning").is_none());
    let recovered = editor.capture_legacy_composite(&output.join("09-camera-recovered.png"))?;
    let restored = pixel_count(&recovered, editor.game_center(), world_pixel);
    assert_eq!(restored, baseline, "the default 2D camera must restore the sample framing");
    assert!(editor.state.undo(&mut editor.app).is_some());
    editor.app.tick_edit_only();
    assert!(find_named_rect(&editor.tree(), "GameCreateCam2DBtn").is_some());

    editor.app.world.get_mut::<Camera3D>(original).unwrap().active = true;
    editor.app.world.entity_mut(original).insert(SceneActive(false));
    editor.app.tick_edit_only();
    assert!(find_named_rect(&editor.tree(), "GameCreateCam2DBtn").is_some());
    editor.app.world.entity_mut(original).insert(SceneActive(true));
    editor.app.tick_edit_only();
    println!("Canvas camera: world pixels {baseline} -> 0 -> {restored}, {title_pixels} visible HUD title pixels, warning outside Game, camera creation/Undo and disabled entity passed");
    Ok(())
}

fn verify_sprite_recovery(editor: &mut Verification, output: &Path) -> VerifyResult {
    const ABSENT: &str = "assets/canvas-2d-mvp/Textures/absent.png";
    let entity = editor.entity(CRATE);
    let original = editor.app.world.get::<SpriteRenderer>(entity).unwrap().clone();
    editor.state.focus_panel = crate::state::FocusPanel::Hierarchy;
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.open_dock_panel("console", "Console", &["project"]);
    let valid = editor.capture_legacy_composite(&output.join("10-sprite-valid.png"))?;
    let magenta = |[r, g, b, _]: [u8; 4]| r > 125 && b > 125 && g.saturating_add(30) < r.min(b);
    assert_eq!(pixel_count(&valid, editor.game_center(), magenta), 0);
    check_sprite_picker(editor, "prop_crate.png", false);

    {
        let mut sprite = editor.app.world.get_mut::<SpriteRenderer>(entity).unwrap();
        sprite.sprite_guid = Some(me_base::AssetGuid::from_hash(ABSENT.as_bytes()));
        sprite.sprite_path = ABSENT.into();
    }
    editor.capture_legacy_composite(&output.join("11-sprite-missing-first.png"))?;
    let missing = editor.capture_legacy_composite(&output.join("12-sprite-missing-console.png"))?;
    let missing_pixels = pixel_count(&missing, editor.game_center(), magenta);
    assert!(missing_pixels > 25, "missing sprite must be rendered in magenta, got {missing_pixels} pixels");
    check_sprite_picker(editor, "Missing (absent.png)", true);
    let warning_count = |state: &EditorState| state.console_logs.iter().filter(|entry| {
        entry.level == "WARN" && entry.message.contains("Could not load Sprite reference") && entry.message.contains("absent.png")
    }).count();
    assert_eq!(warning_count(&editor.state), 1);
    editor.click("SpriteAssetPickBtn");
    editor.click("CanvasPick_SpriteAssetPickBtn_none");
    let empty = editor.capture_legacy_composite(&output.join("13-sprite-empty.png"))?;
    let sprite = editor.app.world.get::<SpriteRenderer>(entity).unwrap();
    assert!(sprite.sprite_guid.is_none() && sprite.sprite_path.is_empty());
    assert_eq!(pixel_count(&empty, editor.game_center(), magenta), 0);
    let white = |[r, g, b, _]: [u8; 4]| r > 245 && g > 245 && b > 245;
    assert!(pixel_count(&empty, editor.game_center(), white) > pixel_count(&valid, editor.game_center(), white), "an empty source must render a solid white quad");
    check_sprite_picker(editor, "None (Solid Quad)", false);
    assert_eq!(warning_count(&editor.state), 1);

    assert!(editor.state.undo(&mut editor.app).is_some());
    editor.capture_legacy_composite(&output.join("14-sprite-missing-undo.png"))?;
    assert_eq!(warning_count(&editor.state), 1, "the missing reference must warn once across frames and reassignment");
    let path = editor.state.project_root.join(&original.sprite_path);
    let index = editor.state.asset_index.iter().position(|entry| entry.path == path).unwrap();
    editor.click("SpriteAssetPickBtn");
    editor.click(&format!("CanvasPick_SpriteAssetPickBtn_{index}"));
    let sprite = editor.app.world.get::<SpriteRenderer>(entity).unwrap();
    assert_eq!((&sprite.sprite_guid, &sprite.sprite_path), (&original.sprite_guid, &original.sprite_path));
    let recovered = editor.capture_legacy_composite(&output.join("15-sprite-rebound.png"))?;
    check_sprite_picker(editor, "prop_crate.png", false);
    let center = editor.game_center();
    assert_eq!(pixel_count(&recovered, center, magenta), 0);
    let bounds = pixel_bounds(&recovered, center);
    assert_eq!(image::imageops::crop_imm(&valid, bounds[0], bounds[1], bounds[2] - bounds[0], bounds[3] - bounds[1]).to_image(),
        image::imageops::crop_imm(&recovered, bounds[0], bounds[1], bounds[2] - bounds[0], bounds[3] - bounds[1]).to_image());
    assert_eq!(warning_count(&editor.state), 1);
    println!("Canvas Sprite: valid -> missing ({missing_pixels} magenta pixels) -> None -> missing -> rebound to matching Game pixels; one Console WARN");
    Ok(())
}

fn check_sprite_picker(editor: &mut Verification, expected: &str, error: bool) {
    let tree = editor.tree();
    let picker = tree.iter().find(|(_, node)| node.name == "SpriteAssetPickBtn").unwrap().1;
    assert_eq!(picker.style.border_color == crate::theme_ext::pk::ERR, error);
    let label = tree.iter().find(|(_, node)| node.name == "SpriteAssetPickBtn::lbl").unwrap().1;
    assert!(matches!(&label.kind, me_ui::WidgetKind::Label { text, .. } if text.contains(expected)), "unexpected Sprite asset label: {:?}", label.kind);
}

fn pixel_bounds(image: &image::RgbaImage, rect: UiRect) -> [u32; 4] {
    [rect.x as u32, rect.y as u32, ((rect.x + rect.width) as u32).min(image.width()), ((rect.y + rect.height) as u32).min(image.height())]
}

fn pixel_count(image: &image::RgbaImage, rect: UiRect, predicate: impl Fn([u8; 4]) -> bool) -> usize {
    let [x0, y0, x1, y1] = pixel_bounds(image, rect);
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| image.get_pixel(x, y).0)).filter(|&pixel| predicate(pixel)).count()
}

pub(crate) struct Verification {
    pub(crate) app: App,
    pub(crate) state: EditorState,
    pub(crate) controls: EditorInputController,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    target: OffscreenCaptureTarget,
    dimensions: [u32; 2],
}

impl Verification {
    fn new(root: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        Self::with_dimensions(root, DIMENSIONS)
    }

    pub(crate) fn with_dimensions(root: &Path, dimensions: [u32; 2]) -> Result<Self, Box<dyn std::error::Error>> {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
        Ok(Self::with_gpu(root, dimensions, gpu))
    }

    fn with_gpu(root: &Path, dimensions: [u32; 2], gpu: Arc<GpuDevice>) -> Self {
        let mut state = EditorState::default();
        state.project_root = root.to_owned();
        state.open_project_assets_dir(root.join("assets"));
        state.apply_layout(EditorLayout::Default);
        let mut app = build_editor_app(true);
        app.tick_edit_only();
        Self::with_editor(app, state, dimensions, gpu)
    }

    fn with_editor(app: App, state: EditorState, dimensions: [u32; 2], gpu: Arc<GpuDevice>) -> Self {
        let target = OffscreenCaptureTarget::new(&gpu, dimensions[0], dimensions[1]);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        Self { app, state, controls: EditorInputController::default(), compositor, gpu, target, dimensions }
    }

    pub(crate) fn tree(&mut self) -> UiTree {
        self.refresh_tree_inputs();
        self.build_tree()
    }

    fn refresh_tree_inputs(&mut self) {
        crate::timeline_2d_actions::sync(&mut self.state, &self.app);
        crate::timeline_2d_actions::refresh_diagnostics(&mut self.state, &mut self.app);
        self.compositor.canvas.sync_swap_inspector(&mut self.app, &mut self.state, &mut self.compositor.scene_renderer);
    }

    fn build_tree(&mut self) -> UiTree {
        let [w, h] = self.dimensions;
        let scale = self.state.ui_scale_factor.max(0.5);
        let theme = crate::theme_ext::build_ide_theme();
        let mut tree = workspace::layout_inspector_focus(&mut self.app, &mut self.state, |app, state| {
            workspace::build_editor_ui_tree(&theme, app, state, w as f32 / scale, h as f32 / scale)
        });
        tree.set_scale_factor(scale);
        tree
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let rect = find_named_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let position = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        self.click_position(position);
    }

    pub(crate) fn click_position(&mut self, position: [f32; 2]) {
        self.pointer(position, ElementState::Pressed);
        self.pointer(position, ElementState::Released);
    }

    pub(crate) fn move_cursor(&mut self, position: [f32; 2]) {
        let tree = self.tree();
        self.controls.handle_cursor_moved(position[0], position[1], Some(&tree), &mut self.state, &mut self.app);
        // The native window publishes the hovered widget from the presented tree after routing motion.
        self.state.hovered = crate::controls_ctx::hover_name(&tree, position[0], position[1]);
    }

    pub(crate) fn pointer(&mut self, position: [f32; 2], action: ElementState) {
        self.move_cursor(position);
        let tree = self.tree();
        self.controls.handle_mouse_button(MouseButton::Left, action, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        self.state.flush_game_input(&mut self.app);
        self.app.tick_edit_only();
    }

    pub(crate) fn entity(&mut self, name: &str) -> Entity {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find(|(_, n)| n.0 == name).unwrap_or_else(|| panic!("missing entity {name}")).0
    }

    fn sprite_order(&mut self) -> i32 {
        let entity = self.entity(CRATE);
        self.app.world.get::<SpriteRenderer>(entity).unwrap().order_in_layer
    }

    fn counter(&mut self) -> String {
        let entity = self.entity(TEXT);
        self.app.world.get::<UiText>(entity).unwrap().text.clone()
    }

    fn snapshot(&mut self) -> me_scene::SceneAsset {
        let mut snapshot = capture_scene_snapshot(&mut self.app.world, "Canvas Editor Verification");
        let local_ids: std::collections::HashMap<_, _> = snapshot.entities.iter().enumerate().map(|(i, record)| (record.stable_id, i as u64)).collect();
        for record in &mut snapshot.entities {
            record.stable_id = local_ids[&record.stable_id];
            record.parent_id = record.parent_id.map(|id| local_ids[&id]);
        }
        snapshot
    }

    fn button_position(&mut self, view: &str) -> [f32; 2] {
        let rect = self.canvas_rect(view, BUTTON);
        [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
    }

    fn canvas_rect(&mut self, view: &str, name: &str) -> UiRect {
        let entity = self.entity(name);
        let slot = find_named_rect(&self.tree(), view).unwrap_or_else(|| panic!("missing viewport {view}"));
        let frame = if view == "scene_view" {
            crate::rect_tool::viewport_frame(&mut self.app, slot, &self.state)
        } else {
            let view = crate::game_input::sync_game_view(&mut self.app, &self.state, slot).1;
            me_ui_bridge::layout_frame(&mut self.app.world, view)
        };
        let viewport = frame.view().unwrap().viewport;
        let UiRect { x, y, width, height } = frame.node(entity).unwrap().target_rect;
        let [right, bottom] = viewport.target_to_window([x + width, y + height]).unwrap();
        let [x, y] = viewport.target_to_window([x, y]).unwrap();
        UiRect { x, y, width: right - x, height: bottom - y }
    }

    fn game_center(&mut self) -> UiRect {
        let game = find_named_rect(&self.tree(), "game_view").unwrap();
        UiRect { x: game.x + game.width * 0.25, y: game.y + game.height * 0.25, width: game.width * 0.5, height: game.height * 0.5 }
    }

    pub(crate) fn capture(&mut self, path: &Path) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        let tree = self.tree();
        self.capture_tree(&tree, None, path)
    }

    pub(crate) fn capture_tree(&mut self, tree: &UiTree, output: Option<(&OffscreenCaptureTarget, [u32; 2])>, path: &Path) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        let (target, size) = output.unwrap_or((&self.target, self.dimensions));
        let paint = self.compositor.collect_ui_paint(tree);
        let (scene, preview, game) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        let stats = self.compositor.render_frame(&views, overlay_cfg(&self.app, &self.state), false, &paint, &target.view, size);
        self.app.world.insert_resource(self.compositor.game_frame_stats(stats));
        let rgba = target.readback_rgba8(&self.gpu)?;
        let image = image::RgbaImage::from_raw(size[0], size[1], rgba).unwrap();
        image.save(path)?;
        Ok(image)
    }
}

#[cfg(test)]
#[test]
#[ignore = "targeted SS-04 offscreen Inspector replay"]
fn canvas_sprite_swap_inspector_offscreen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = root.join("tmp/docs-artifacts/task_d69695c6").join(me_project::unique_id().unwrap());
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(move || sprite_swap::verify(&output).expect("SS-04 Inspector replay")).unwrap().join().unwrap();
}

#[cfg(test)]
#[test]
#[ignore = "targeted RI-08 offscreen Editor input replay"]
fn rigidbody_2d_interpolation_author_offscreen() {
    let output = std::env::var_os("ME_RI08_OUTPUT").map(PathBuf::from).unwrap_or_else(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        root.join("tmp/docs-artifacts/rigidbody-2d-interpolation").join(format!("ri-08-{}", me_project::unique_id().unwrap()))
    });
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(move || rigidbody_2d_interpolation_author::run(&output).unwrap()).unwrap().join().unwrap();
}

fn copy_sample(from: &Path, to: &Path) -> std::io::Result<()> {
    let pack = PathBuf::from("assets/canvas-2d-mvp");
    copy_fixture(&from.join(&pack), &to.join(&pack))
}

pub(crate) fn copy_fixture(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_fixture(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
