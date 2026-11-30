//! Native editor Canvas smoke test using offscreen rendering and editor input events.

use crate::compositor::EditorCompositor;
use crate::controls::EditorInputController;
use crate::controls_ctx::find_named_rect;
use crate::game_input::canvas_viewport;
use crate::scene_document::CANVAS_SAMPLE;
use crate::state::{EditorLayout, EditorState, GameAspect};
use crate::{build_editor_app, collect_active_views, overlay_cfg, viewport_dimensions, workspace};
use me_app::App;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{CameraProjection, ExtractedScene, SpriteRenderer};
use me_scene::{RectTransform, SceneName, UiText, capture_scene_snapshot};
use me_ui::{UiRect, UiTree};
use me_ui_bridge::CanvasRuntime;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use winit::event::{ElementState, MouseButton};

const DIMENSIONS: [u32; 2] = [1600, 900];
const BUTTON: &str = "BottomCenter_SwapBtn";
const TEXT: &str = "Status_CounterText";
const CRATE: &str = "Sprite_Crate";

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-editor") else { return false };
    let output = args.get(index + 1).map_or("tmp/docs-artifacts/canvas-editor", String::as_str);
    verify(Path::new(output)).expect("Canvas editor verification");
    true
}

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
    let edit_view = editor.capture(&output.join("01-edit.png"))?;
    let initial_text = editor.counter();
    let pixel = editor.button_position("game_view");
    editor.click_position(pixel);
    assert_eq!(editor.counter(), initial_text);

    editor.click("PlayButton");
    assert!(editor.state.is_playing);
    let first_play_text = "Clicks: 0 | Crate Order: 2 (Behind)";
    assert_eq!(editor.counter(), first_play_text);
    editor.capture(&output.join("00-play-initial.png"))?;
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
    let play_view = editor.capture(&output.join("02-play-after-click.png"))?;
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
    editor.capture(&output.join("03-stop.png"))?;
    editor.state.game_aspect = GameAspect::Ratio9x16;
    editor.capture(&output.join("04-portrait.png"))?;
    verify_importer(&mut editor, &fixture, &output)?;
    println!("Canvas 2D: File menu, Sprite order edit, RectTool undo/redo, Save/reopen, drag-off cancellation, Play/Pause and Stop passed ({changed} changed overlap pixels)");

    editor.state.project_root = root.clone();
    editor.state.open_project_assets_dir(root.join("assets"));
    editor.state.load_sample_preset("assets/pbr-showcase/scenes/Calibration.mscene", &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.click("PlayButton");
    editor.app.tick(1.0 / 60.0);
    let scene = editor.app.world.resource::<ExtractedScene>();
    assert!(editor.state.is_playing && !scene.draws.is_empty());
    assert_eq!(scene.camera.projection, CameraProjection::Perspective);
    editor.state.game_aspect = GameAspect::Ratio16x9;
    editor.capture(&output.join("05-legacy-3d-play.png"))?;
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
    editor.capture(&output.join("06-sprite-importer.png"))?;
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

struct Verification {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    target: OffscreenCaptureTarget,
}

impl Verification {
    fn new(root: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
        let target = OffscreenCaptureTarget::new(&gpu, DIMENSIONS[0], DIMENSIONS[1]);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        let mut state = EditorState::default();
        state.project_root = root.to_owned();
        state.open_project_assets_dir(root.join("assets"));
        state.apply_layout(EditorLayout::Default);
        let mut app = build_editor_app(true);
        app.tick_edit_only();
        Ok(Self { app, state, controls: EditorInputController::default(), compositor, gpu, target })
    }

    fn tree(&mut self) -> UiTree {
        let [w, h] = DIMENSIONS;
        workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, w as f32, h as f32)
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let rect = find_named_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let position = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        self.click_position(position);
    }

    fn click_position(&mut self, position: [f32; 2]) {
        self.pointer(position, ElementState::Pressed);
        self.pointer(position, ElementState::Released);
    }

    fn move_cursor(&mut self, position: [f32; 2]) {
        let tree = self.tree();
        self.controls.handle_cursor_moved(position[0], position[1], Some(&tree), &mut self.state, &mut self.app);
    }

    fn pointer(&mut self, position: [f32; 2], action: ElementState) {
        self.move_cursor(position);
        let tree = self.tree();
        self.controls.handle_mouse_button(MouseButton::Left, action, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        self.state.flush_game_input(&mut self.app);
        self.app.tick_edit_only();
    }

    fn entity(&mut self, name: &str) -> Entity {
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
        let entity = self.entity(BUTTON);
        let slot = find_named_rect(&self.tree(), view).unwrap_or_else(|| panic!("missing viewport {view}"));
        let size = [slot.width, slot.height];
        let target_size = viewport_dimensions(&self.app.world, size);
        let (slot, viewport) = if view == "scene_view" {
            crate::rect_tool::scene_canvas_viewport(&self.state, slot, target_size)
        } else { (slot, canvas_viewport(size, target_size)) };
        let target_size = viewport.target_size;
        let mut canvas = CanvasRuntime::default();
        let frame = canvas.layout_frame(&mut self.app.world, viewport);
        let UiRect { x, y, width, height } = frame.node(entity).unwrap().target_rect;
        [slot.x + (x + width * 0.5) * slot.width / target_size[0] as f32, slot.y + (y + height * 0.5) * slot.height / target_size[1] as f32]
    }

    fn capture(&mut self, path: &Path) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        let tree = self.tree();
        let paint = self.compositor.collect_ui_paint(&tree);
        let (mut scene, preview, mut game) = collect_active_views(&mut self.app, &self.state, &paint);
        self.compositor.prepare_canvas(&mut self.app, &self.state, &paint, &mut scene, &mut game);
        let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        self.compositor.render_frame(&views, overlay_cfg(&self.app, &self.state), false, &paint, &self.target.view, DIMENSIONS);
        let rgba = self.target.readback_rgba8(&self.gpu)?;
        let image = image::RgbaImage::from_raw(DIMENSIONS[0], DIMENSIONS[1], rgba).unwrap();
        image.save(path)?;
        Ok(image)
    }
}

fn copy_sample(from: &Path, to: &Path) -> std::io::Result<()> {
    let pack = PathBuf::from("assets/canvas-2d-mvp");
    for dir in ["scenes", "Textures"] {
        let source = from.join(&pack).join(dir);
        let target = to.join(&pack).join(dir);
        std::fs::create_dir_all(&target)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            if entry.file_type()?.is_file() { std::fs::copy(entry.path(), target.join(entry.file_name()))?; }
        }
    }
    Ok(())
}
