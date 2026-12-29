//! Editor transaction, layout and Game replay for the shared Canvas render modes.

use super::{Verification, VerifyResult};
use crate::canvas_binding_ui::issue;
use crate::canvas_ops::edit_components;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::game_input::GameViewportMetrics;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, FocusPanel};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::{Camera3D, RenderPipelineAsset};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{CanvasRenderMode as Mode, RectTransform, RuntimeCanvasCameraBinding as Binding, SceneName, UiCanvas, load_scene_ron};
use me_ui::{UiRect, UiTree};
use me_ui_bridge::{CanvasIssue, CanvasRuntime};
use std::fs;
use std::path::Path;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, ModifiersState};

#[path = "modes_game.rs"]
mod game;
#[path = "modes_observations.rs"]
mod observations;

const SCENE: &str = "assets/canvas-render-modes/scenes/Main.mscene.ron";
const MISSING: &str = "assets/canvas-render-modes/scenes/MissingCamera.mscene.ron";

pub(super) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    let source = std::env::current_dir()?.join(SCENE);
    let main = project.join(SCENE);
    let missing = project.join(MISSING);
    fs::create_dir_all(main.parent().unwrap())?;
    let sidecar = me_asset::AssetMeta::sidecar_path;
    let original_meta = fs::read(sidecar(&source))?;
    fs::copy(&source, &main)?;
    fs::write(sidecar(&main), &original_meta)?;

    let mut editor = Verification::new(&project)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    editor.state.open_scene_document(&main, &mut editor.app)?;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.console_auto_clear.play = false;
    let slot = game::slot([1280, 720]);
    editor.state.sync_game_slot(&mut editor.app, slot);
    println!("Canvas modes adapter={} format={:?}", editor.gpu.adapter.get_info().name, editor.target.format);

    authoring(&mut editor, &output, slot)?;
    camera_diagnostics(&mut editor, slot);
    editor.state.save_current_scene(&mut editor.app);
    assert!(!editor.state.scene_dirty);
    assert_eq!(fs::read(sidecar(&main))?, original_meta);
    let authored = load_scene_ron(&source)?;
    let saved: me_scene::SceneAsset = ron::de::from_bytes(&fs::read(&main)?)?;
    assert_eq!(saved.schema_version, me_scene::SCENE_SCHEMA_VERSION);
    for asset in &authored.entities {
        let record = saved.entities.iter().find(|e| e.name == asset.name).unwrap();
        assert_eq!((record.sibling_index, record.translation, record.rotation, record.scale), (asset.sibling_index, asset.translation, asset.rotation, asset.scale), "{}", asset.name);
        let expected_rect = asset.rect_transform.or_else(|| asset.ui_canvas.as_ref().map(|_| RectTransform::default()));
        assert_eq!(record.rect_transform, expected_rect, "{}", asset.name);
        if let (Some(saved), Some(authored)) = (&record.ui_canvas, &asset.ui_canvas) {
            assert_eq!((saved.render_mode, saved.plane_distance, saved.world_pixels_per_unit), (authored.render_mode, authored.plane_distance, authored.world_pixels_per_unit));
        }
    }
    editor.state.open_scene_document(&main, &mut editor.app)?;
    observations::labels(&mut editor, &output)?;
    let camera = editor.entity("MainCamera");
    for name in ["CameraCanvas", "WorldBack", "WorldNear"] {
        assert_eq!(canvas(&mut editor, name).camera_binding.target(), Some(camera));
    }
    assert_eq!(fs::read(sidecar(&main))?, original_meta);
    println!("Save/reopen schema={} records={} sidecar={} bytes identical", saved.schema_version, saved.entities.len(), original_meta.len());

    game::verify(&mut editor, &output)?;
    let entity = editor.entity("CameraCanvas");
    let mut bound = canvas(&mut editor, "CameraCanvas");
    bound.camera_binding = Binding::Missing(999);
    edit_components(&mut editor.state, &mut editor.app, entity, "Create MissingCamera Fixture", [Edit::Canvas(Some(bound))]);
    editor.state.active_scene_path = Some(missing.clone());
    editor.state.save_current_scene(&mut editor.app);
    editor.state.open_scene_document(&missing, &mut editor.app)?;
    game::verify_missing(&mut editor, &output)?;
    narrow(&mut editor, &output)?;
    observations::toolbar(&mut editor, &output)?;
    observations::clip_hints(&mut editor, &output)?;

    fs::write(output.join("result.txt"), format!(
        "Editor Canvas M1-M15 passed\nAdapter: {}\nFormat: {:?}\nScene records: {}\nSidecar bytes preserved: {}\nGame samples: 14 at 1280x720 and 1024x768\nDPI: physical (672,454), target (690,480), local x=20\nFixture: project/{SCENE}\nMissing copy: project/{MISSING}\n",
        editor.gpu.adapter.get_info().name, editor.target.format, saved.entities.len(), original_meta.len()))?;
    println!("Canvas Editor M1–M15 complete");
    Ok(())
}

fn canvas(editor: &mut Verification, name: &str) -> UiCanvas {
    let entity = editor.entity(name);
    *editor.app.world.get::<UiCanvas>(entity).unwrap()
}

fn rect(editor: &Verification, entity: Entity) -> RectTransform {
    *editor.app.world.get::<RectTransform>(entity).unwrap()
}

fn select(editor: &mut Verification, name: &str) -> Entity {
    let entity = editor.entity(name);
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.focus_panel = FocusPanel::Hierarchy;
    entity
}

fn key(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
    }
    editor.controls.modifiers = ModifiersState::empty();
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn scroll_into_view(editor: &mut Verification, id: &str) -> UiRect {
    let tree = editor.tree();
    let control = find_named_rect(&tree, id).unwrap_or_else(|| panic!("Missing {id}"));
    let body = find_named_rect(&tree, "InspectorBody").unwrap();
    let offset = if control.y < body.y { control.y - body.y - 4.0 } else { (control.y + control.height + 4.0 - body.y - body.height).max(0.0) };
    if offset != 0.0 {
        editor.move_cursor(center(body));
        let tree = editor.tree();
        editor.controls.handle_wheel(winit::event::MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, -f64::from(offset))),
            Some(&tree), &mut editor.state, &mut editor.app);
    }
    let tree = editor.tree();
    let control = find_named_rect(&tree, id).unwrap();
    assert_eq!(hover_name(&tree, center(control)[0], center(control)[1]), id, "Inspector control {id} should receive pointer");
    control
}

fn inspector_click(editor: &mut Verification, id: &str) {
    let control = scroll_into_view(editor, id);
    editor.click_position(center(control));
}

fn field(editor: &mut Verification, field: &str, value: &str) {
    inspector_click(editor, &format!("CanvasEdit_{field}"));
    editor.controls.handle_ime_commit(value, &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
}

fn show(tree: &UiTree, id: &str) -> bool { find_named_rect(tree, id).is_some() }

fn mode(editor: &mut Verification, index: u32) {
    inspector_click(editor, "CanvasRenderModePickBtn");
    editor.click(&format!("CanvasPick_CanvasRenderModePickBtn_{index}"));
}

fn authoring(editor: &mut Verification, output: &Path, slot: UiRect) -> VerifyResult {
    let camera_canvas = select(editor, "CameraCanvas");
    let original = canvas(editor, "CameraCanvas");
    for (index, value) in [(0, Mode::ScreenSpaceOverlay), (1, Mode::ScreenSpaceCamera), (2, Mode::WorldSpace), (1, Mode::ScreenSpaceCamera), (0, Mode::ScreenSpaceOverlay)] {
        let before = canvas(editor, "CameraCanvas");
        mode(editor, index);
        let current = canvas(editor, "CameraCanvas");
        assert_eq!(current, UiCanvas { render_mode: value, ..original });
        let tree = editor.tree();
        assert_eq!(show(&tree, "Fold_Transform"), value == Mode::WorldSpace);
        assert_eq!(show(&tree, "CanvasEdit_WorldPpu"), value == Mode::WorldSpace);
        assert_eq!(show(&tree, "CanvasEdit_PlaneDistance"), value == Mode::ScreenSpaceCamera);
        assert_eq!(show(&tree, "CanvasCameraPickBtn"), value != Mode::ScreenSpaceOverlay);
        assert_eq!(show(&tree, "CanvasScaleModePickBtn"), value != Mode::WorldSpace);
        key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!(canvas(editor, "CameraCanvas"), before);
        key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
        assert_eq!(canvas(editor, "CameraCanvas"), current);
    }
    mode(editor, 1);
    let overlay = select(editor, "OverlayCanvas");
    let original_rect = rect(editor, overlay);
    edit_components(&mut editor.state, &mut editor.app, overlay, "Set Stretch Draft", [Edit::Rect(Some(crate::canvas_ops::stretch_rect()))]);
    mode(editor, 2);
    editor.state.sync_game_slot(&mut editor.app, slot);
    assert_eq!(rect(editor, overlay).size_delta, [0.0; 2]);
    assert_eq!(issue(&editor.app.world, overlay), Some(CanvasIssue::InvalidCanvasTransform));
    inspector_click(editor, "CanvasFixWorldSizeBtn");
    editor.state.sync_game_slot(&mut editor.app, slot);
    assert_eq!(rect(editor, overlay).size_delta, [200.0, 120.0]);
    assert_eq!(issue(&editor.app.world, overlay), None);
    mode(editor, 0);
    edit_components(&mut editor.state, &mut editor.app, overlay, "Restore Fixture Rect", [Edit::Rect(Some(original_rect))]);
    println!("M1–M2 mode transactions, component visibility and world size repair");

    select(editor, "CameraCanvas");
    inspector_click(editor, "CanvasCameraPickBtn");
    editor.click("CanvasPick_CanvasCameraPickBtn_none");
    editor.state.sync_game_slot(&mut editor.app, slot);
    assert_eq!(issue(&editor.app.world, camera_canvas), Some(CanvasIssue::CameraRequired));
    inspector_click(editor, "CanvasBindActiveCamBtn");
    assert_eq!(canvas(editor, "CameraCanvas").camera_binding, original.camera_binding);
    let world_back = select(editor, "WorldBack");
    inspector_click(editor, "CanvasClearCameraBtn");
    editor.state.sync_game_slot(&mut editor.app, slot);
    assert_eq!(canvas(editor, "WorldBack").camera_binding, Binding::Unassigned);
    assert_eq!(issue(&editor.app.world, world_back), None);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    select(editor, "MainCamera");
    key(editor, KeyCode::Delete, ModifiersState::empty());
    assert_eq!(canvas(editor, "CameraCanvas").camera_binding, Binding::Missing(1));
    editor.state.sync_game_slot(&mut editor.app, slot);
    assert_eq!(issue(&editor.app.world, camera_canvas), Some(CanvasIssue::CameraMissing));
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(canvas(editor, "CameraCanvas").camera_binding.target(), Some(editor.entity("MainCamera")));
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(canvas(editor, "CameraCanvas").camera_binding, Binding::Missing(1));
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    println!("M3–M4 camera picker, world auto, delete/undo/redo and reference repair");

    let clip = select(editor, "OuterClip");
    field(editor, "RectRotZ", "0");
    assert_eq!(rect(editor, clip).rotation_degrees, 0.0);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(rect(editor, clip).rotation_degrees, 45.0);
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(rect(editor, clip).rotation_degrees, 0.0);
    field(editor, "RectRotZ", "405");
    assert_eq!(rect(editor, clip).rotation_degrees, 45.0);
    editor.state.set_rect_tool(true);
    let tree = editor.tree();
    let start = center(find_named_rect(&tree, "scene_view::rect_rotate").expect("oriented rotation handle"));
    editor.capture(&output.join("scene-oriented.png"))?;
    editor.pointer(start, ElementState::Pressed);
    assert!(matches!(editor.controls.active_drag, Some(crate::controls::ActiveDrag::Rect(_))));
    let end = [start[0] + 19.0, start[1] + 7.0];
    editor.move_cursor(end);
    editor.pointer(end, ElementState::Released);
    assert_ne!(rect(editor, clip).rotation_degrees, 45.0);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(rect(editor, clip).rotation_degrees, 45.0);
    assert_eq!(editor.state.build_scene_camera(1.0).projection, me_render::CameraProjection::Orthographic);
    assert!(editor.state.show_grid && !crate::overlay_cfg(&editor.app, &editor.state).show_grid);
    editor.click("Scene2DBtn");
    assert!(!editor.state.scene_is_2d && !editor.state.rect_tool);
    assert_eq!(editor.state.build_scene_camera(1.0).projection, me_render::CameraProjection::Perspective);
    assert!(crate::overlay_cfg(&editor.app, &editor.state).show_grid);
    editor.state.cam_target = me_base::Vec3::new(0.0, 0.0, 9.0);
    editor.state.cam_yaw = 0.32;
    editor.state.cam_pitch = -0.22;
    editor.state.cam_distance = 8.0;
    select(editor, "CameraButton");
    let tree = editor.tree();
    let scene = find_named_rect(&tree, "scene_view").unwrap();
    let image = editor.capture(&output.join("scene-camera-plane-3d.png"))?;
    let cyan = super::pixel_count(&image, scene, |p| p[0] < 10 && p[1] > 240 && p[2] > 240);
    assert!(cyan > 6, "Camera plane draw contributed {cyan} saturated pixels");
    editor.state.frame_2d_scene();
    println!("M6 / OBS-04 Scene2DBtn 2D → 3D, grid and perspective verified, Camera plane ({cyan} cyan pixels)");
    Ok(())
}

fn camera_diagnostics(editor: &mut Verification, slot: UiRect) {
    let camera = editor.entity("MainCamera");
    let binding = select(editor, "CameraCanvas");
    let main = *editor.app.world.get::<Camera3D>(camera).unwrap();
    let overlay = editor.entity("OverlayCanvas");
    let root = editor.entity("WorldCenter");
    let aux_name = "AuxEditorCamera";
    let aux = editor.app.world.spawn((SceneName(aux_name.into()), LocalTransform::default(), WorldTransform::default(), main, me_scene::SiblingIndex(100))).id();
    let check = |editor: &mut Verification, expected| {
        editor.state.sync_game_slot(&mut editor.app, slot);
        editor.state.sync_game_slot(&mut editor.app, slot);
        assert_eq!(issue(&editor.app.world, binding), Some(expected));
        assert!(editor.app.world.resource::<CanvasRuntime>().frame().root(overlay).is_some());
        let warning = format!("reason={expected:?}");
        assert_eq!(editor.state.console_logs.iter().filter(|log| log.message.contains("canvas=\"CameraCanvas\"") && log.message.contains(&warning)).count(), 1);
    };
    editor.app.world.get_mut::<Camera3D>(camera).unwrap().active = false;
    check(editor, CanvasIssue::CameraInactive);
    assert_eq!(canvas(editor, "CameraCanvas").camera_binding.target(), Some(camera));
    *editor.app.world.get_mut::<Camera3D>(camera).unwrap() = main;
    editor.state.sync_game_slot(&mut editor.app, slot);
    inspector_click(editor, "CanvasCameraPickBtn");
    editor.click(&format!("CanvasPick_CanvasCameraPickBtn_{}", aux.to_bits()));
    check(editor, CanvasIssue::CameraNotPresented);
    inspector_click(editor, "CanvasBindActiveCamBtn");
    field(editor, "PlaneDistance", "0.1");
    check(editor, CanvasIssue::InvalidPlaneDistance);
    inspector_click(editor, "CanvasClampPlaneBtn");
    assert_eq!(canvas(editor, "CameraCanvas").plane_distance, 1.0);
    editor.app.world.entity_mut(camera).remove::<Camera3D>();
    check(editor, CanvasIssue::CameraComponentMissing);
    editor.app.world.entity_mut(camera).insert(main);
    editor.app.world.despawn(aux);
    editor.app.world.get_mut::<Camera3D>(camera).unwrap().active = false;
    editor.state.sync_game_slot(&mut editor.app, slot);
    assert_eq!(issue(&editor.app.world, root), Some(CanvasIssue::NoPresentedSceneCamera));
    editor.app.world.get_mut::<Camera3D>(camera).unwrap().active = true;
    editor.state.sync_game_slot(&mut editor.app, slot);
    let inactive_parent = editor.app.world.spawn((LocalTransform::default(), WorldTransform::default(), me_scene::SceneActive(false))).id();
    editor.app.world.entity_mut(camera).insert(me_ecs::ParentEntity(inactive_parent));
    editor.state.sync_game_slot(&mut editor.app, slot);
    assert_eq!(issue(&editor.app.world, binding), Some(CanvasIssue::CameraInactive));
    editor.app.world.entity_mut(camera).remove::<me_ecs::ParentEntity>();
    editor.app.world.despawn(inactive_parent);
    let original_pose = *editor.app.world.get::<LocalTransform>(root).unwrap();
    editor.app.world.get_mut::<LocalTransform>(root).unwrap().scale[0] = 0.0;
    editor.state.sync_game_slot(&mut editor.app, slot);
    assert_eq!(issue(&editor.app.world, root), Some(CanvasIssue::InvalidCanvasTransform));
    *editor.app.world.get_mut::<LocalTransform>(root).unwrap() = original_pose;
    let outer = editor.entity("OuterClip");
    let near = editor.entity("NearButton");
    editor.app.world.get_mut::<RectTransform>(outer).unwrap().rotation_degrees = f32::NAN;
    editor.state.sync_game_slot(&mut editor.app, slot);
    let frame = editor.app.world.resource::<CanvasRuntime>().frame();
    assert!(frame.node(near).is_none() && frame.root(overlay).is_some());
    editor.app.world.get_mut::<RectTransform>(outer).unwrap().rotation_degrees = 45.0;
    editor.state.sync_game_slot(&mut editor.app, slot);
    println!("M5 camera failures, invalid root/child transforms, and per-episode logs");
}

fn narrow(editor: &mut Verification, output: &Path) -> VerifyResult {
    for (size, layout) in [([1600, 900], EditorLayout::TwoByThree), ([1024, 720], EditorLayout::Default), ([880, 640], EditorLayout::Default)] {
        editor.dimensions = size;
        editor.state.apply_layout(layout);
        editor.state.open_dock_panel("game_view", "Game", &["scene_view"]);
        select(editor, "CameraCanvas");
        editor.state.sync_game_slot(&mut editor.app, game::slot([1280, 720]));
        if size[0] == 880 {
            let _ = editor.tree();
            let split = editor.state.dock_split_rects.borrow().iter().find(|(_, axis, r)| *axis == me_ui::dock::SplitAxis::Horizontal && r.x > 480.0).map(|(path, _, _)| path.clone());
            if let Some(split) = split {
                editor.state.dock.set_split_ratio(&split, 0.77);
            }
        }
        let tree = editor.tree();
        let pane = find_named_rect(&tree, "InspectorBody").unwrap();
        assert!(pane.width >= 195.0, "Inspector width {}", pane.width);
        if size[0] == 880 { assert!(pane.width <= 225.0, "Inspector width {}", pane.width); }
        let field_rect = scroll_into_view(editor, "CanvasEdit_PlaneDistance");
        editor.click_position(center(field_rect));
        assert_eq!(editor.state.numeric_field.as_deref(), Some("PlaneDistance"));
        for (focus, control) in [
            ("CanvasBindActiveCamBtn", "CanvasBindActiveCamBtn"),
            (crate::canvas_binding_ui::PIXEL_TOGGLE, crate::canvas_binding_ui::PIXEL_TOGGLE),
            ("CanvasSortOrder", "CanvasEdit_CanvasSortOrder"),
        ] {
            key(editor, KeyCode::Tab, ModifiersState::empty());
            let tree = editor.tree();
            let actual = editor.state.numeric_field.as_deref().or(editor.state.canvas_controls.focus.as_deref());
            assert_eq!(actual, Some(focus), "M12 Tab at {}x{}", size[0], size[1]);
            let view = find_named_rect(&tree, "InspectorBody").unwrap();
            let target = find_named_rect(&tree, control).unwrap();
            assert!(target.width > 0.0 && target.height > 0.0
                && view.contains(target.x + 0.5, target.y + 0.5)
                && view.contains(target.x + target.width - 0.5, target.y + target.height - 0.5),
                "M12 {control} outside Inspector at {}x{}: {target:?} in {view:?}", size[0], size[1]);
        }
        assert_eq!(editor.state.numeric_field.as_deref(), Some("CanvasSortOrder"));
        key(editor, KeyCode::Escape, ModifiersState::empty());
        scroll_into_view(editor, "CanvasBindActiveCamBtn");
        let tree = editor.tree();
        let button = find_named_rect(&tree, "GameCanvasDiagBtn").unwrap();
        let game = find_named_rect(&tree, "game_view").unwrap();
        assert!(button.y + button.height <= game.y);
        assert!(button.x >= game.x - 200.0);
        let [w, h] = size;
        let target = me_gpu::OffscreenCaptureTarget::new(&editor.gpu, w, h);
        editor.capture_tree(&tree, Some((&target, size)), &output.join(format!("inspector-{w}x{h}.png")))?;
        println!("M12 {w}x{h} Inspector {:.1}px, Plane {:.1}px, Tab/scroll/toolbar", pane.width, field_rect.width);
    }
    Ok(())
}
