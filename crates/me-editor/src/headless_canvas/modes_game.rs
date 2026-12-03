//! Offscreen Game captures and Canvas input replay through the Editor host.

use super::{Verification, VerifyResult, canvas, center, edit_components, key, rect, select};
use crate::game_input::GameViewportMetrics;
use crate::state::{EditorLayout, FocusPanel};
use me_ecs::LocalTransform;
use me_platform::MouseButton;
use me_render::{Camera3D, CameraProjection, PixelPerfectCamera2D, RenderPipelineAsset};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{RectTransform, RuntimeCanvasCameraBinding as Binding, SceneActive, SceneName, UiButton, UiImage, UiText, capture_scene_snapshot};
use me_ui::UiRect;
use me_ui::pointer::PointerAction;
use me_ui_bridge::{CanvasIssue, CanvasPointerEvent, CanvasRuntime};
use std::path::Path;
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn slot([w, h]: [u32; 2]) -> UiRect { UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 } }

fn capture(editor: &mut Verification, view: UiRect, output: &Path, name: &str) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, view)?;
    image.save(output.join(format!("{name}.png")))?;
    Ok(image)
}

fn sample(editor: &mut Verification, view: UiRect, point: [f32; 2], action: PointerAction) -> CanvasPointerEvent {
    assert!(editor.state.is_playing && !editor.state.is_paused);
    editor.state.focus_panel = FocusPanel::Game;
    if action == PointerAction::Press(MouseButton::Left) && me_ui::rect_layout::contains_pixel(view, point) {
        editor.state.game_input.captured = true;
    }
    editor.state.route_game_pointer(&mut editor.app, view, Some(point), action)
}

fn click(editor: &mut Verification, view: UiRect, point: [f32; 2], name: Option<&str>) {
    let expected = name.map(|name| editor.entity(name));
    let marker = name.map(|name| {
        let state = editor.entity(&name.replace("Button", "Marker"));
        (state, editor.app.world.get::<SceneActive>(state).is_none_or(|active| active.0))
    });
    let press = sample(editor, view, point, PointerAction::Press(MouseButton::Left));
    let release = sample(editor, view, point, PointerAction::Release(MouseButton::Left));
    assert!(press.click.is_none());
    assert_eq!(release.click.map(|click| click.button), expected, "click at {point:?}, expected {name:?}");
    if let Some((marker, prior)) = marker {
        assert_ne!(editor.app.world.get::<SceneActive>(marker).unwrap().0, prior);
    }
}

fn pixel(image: &image::RgbaImage, [x, y]: [u32; 2], rgb: [u8; 3]) {
    assert_eq!(image.get_pixel(x, y).0, [rgb[0], rgb[1], rgb[2], 255], "pixel at [{x},{y}]");
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const CYAN: [u8; 3] = [0, 255, 255];
const YELLOW: [u8; 3] = [255, 255, 0];
const MAGENTA: [u8; 3] = [255, 0, 255];

pub(super) fn verify(editor: &mut Verification, output: &Path) -> VerifyResult {
    select(editor, "OuterClip");
    let edit_snapshot = capture_scene_snapshot(&mut editor.app.world, "");
    let dirty = editor.state.scene_dirty;
    editor.click("PlayButton");
    assert!(editor.state.is_playing);
    let wide = slot([1280, 720]);
    let tall = slot([1024, 768]);
    let cases = [
        ([640, 360], [512, 384], MAGENTA, Some("OverlayButton")),
        ([680, 360], [552, 384], CYAN, Some("CameraButton")),
        ([720, 360], [592, 384], YELLOW, Some("CenterButton")),
        ([800, 360], [672, 384], RED, None),
        ([340, 360], [192, 384], GREEN, Some("NearButton")),
        ([370, 320], [224, 341], BLUE, Some("BackButton")),
        ([340, 330], [192, 352], BLUE, Some("BackButton")),
    ];
    let wide_frame = capture(editor, wide, output, "game-1280x720")?;
    let tall_frame = capture(editor, tall, output, "game-1024x768")?;
    for (view, image, wide_view) in [(wide, wide_frame, true), (tall, tall_frame, false)] {
        assert_eq!(image.dimensions(), (view.width as u32, view.height as u32));
        for (wide, tall, rgb, name) in cases {
            let point = if wide_view { wide } else { tall };
            pixel(&image, point, rgb);
            click(editor, view, point.map(|v| v as f32), name);
        }
    }
    let back = editor.entity("WorldBack");
    let near = editor.entity("WorldNear");
    let mut authored = canvas(editor, "WorldBack");
    authored.sorting_order = 1;
    edit_components(&mut editor.state, &mut editor.app, back, "Play Sort Order", [Edit::Canvas(Some(authored))]);
    pixel(&capture(editor, wide, output, "game-sort-order")?, [340, 360], BLUE);
    click(editor, wide, [340.0, 360.0], Some("BackButton"));
    authored.sorting_order = 0;
    edit_components(&mut editor.state, &mut editor.app, back, "Play Sort Order", [Edit::Canvas(Some(authored))]);
    let depth = editor.app.world.get::<LocalTransform>(near).unwrap().translation[2];
    let back_depth = editor.app.world.get::<LocalTransform>(back).unwrap().translation[2];
    editor.app.world.get_mut::<LocalTransform>(near).unwrap().translation[2] = back_depth;
    // Runtime display poses are published by the Play frame, after transform propagation.
    editor.app.tick(0.0);
    let image = capture(editor, wide, output, "game-tied-depth")?;
    let frame = editor.app.world.resource::<CanvasRuntime>().frame();
    let root_depth = |entity| frame.roots.iter().find(|root| root.entity == entity).unwrap().depth;
    assert_eq!(root_depth(back), root_depth(near), "WorldSpace depth tie");
    pixel(&image, [340, 360], BLUE);
    click(editor, wide, [340.0, 360.0], Some("BackButton"));
    editor.app.world.get_mut::<LocalTransform>(near).unwrap().translation[2] = depth;
    editor.app.tick(0.0);

    let inner = editor.entity("InnerClip");
    editor.app.world.entity_mut(inner).insert(UiText {
        text: "Long text wraps in the rotated local rectangle".into(), font_size: 16.0, wrap: true, ..Default::default()
    });
    let near_button = editor.entity("NearButton");
    editor.app.world.entity_mut(near_button).insert(UiText {
        text: "ABCD EFGH ABCD EFGH ABCD EFGH ABCD EFGH".into(), font_size: 55.0, wrap: true, ..Default::default()
    });
    let image = capture(editor, wide, output, "game-rotated-text")?;
    pixel(&image, [370, 320], BLUE);
    pixel(&image, [340, 330], BLUE);
    let frame = editor.app.world.resource::<CanvasRuntime>();
    let commands = frame.draw_commands(&editor.app.world, |_, _, _| None);
    let parts: Vec<_> = commands.iter().filter(|command| command.entity == near_button).map(|command| &command.primitive).collect();
    assert!(matches!(parts.as_slice(), [me_ui_bridge::CanvasPrimitive::Solid { .. }, me_ui_bridge::CanvasPrimitive::Text { .. }]));
    println!("M7 two sRGB Game targets, 14 color/hit pairs, sort/depth ties and rotated text order");

    let overlay = editor.entity("OverlayButton");
    editor.app.world.get_mut::<UiButton>(overlay).unwrap().interactable = false;
    click(editor, wide, [640.0, 360.0], None);
    editor.app.world.get_mut::<UiImage>(overlay).unwrap().raycast_target = false;
    click(editor, wide, [640.0, 360.0], Some("CameraButton"));
    editor.app.world.get_mut::<UiButton>(overlay).unwrap().interactable = true;
    editor.app.world.get_mut::<UiImage>(overlay).unwrap().raycast_target = true;
    println!("M8 disabled button blocks and raycast-off reveals Camera button");

    dpi_and_cancel(editor, wide, tall);
    optics(editor, output, wide, tall)?;
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
    assert_eq!(editor.state.scene_dirty, dirty);
    let selected = editor.app.world.get::<SceneName>(editor.state.selected.unwrap()).unwrap();
    assert_eq!(selected.0, "OuterClip");
    let restored = capture_scene_snapshot(&mut editor.app.world, "");
    assert_eq!(restored.entities.len(), edit_snapshot.entities.len());
    for expected in edit_snapshot.entities {
        let actual = restored.entities.iter().find(|entity| entity.name == expected.name).unwrap();
        assert_eq!(actual.rect_transform, expected.rect_transform, "Stop changed {}", expected.name);
        assert_eq!(actual.sibling_index, expected.sibling_index, "Stop changed sibling {}", expected.name);
        assert_eq!(actual.active, expected.active, "Stop changed active {}", expected.name);
        assert_eq!(actual.translation, expected.translation, "Stop changed transform {}", expected.name);
    }
    println!("Stop restored edit selection, dirty state, fields and marker activations");
    Ok(())
}

fn dpi_and_cancel(editor: &mut Verification, wide: UiRect, tall: UiRect) {
    let physical = UiRect { x: 120.0, y: 70.0, ..tall };
    let camera = editor.entity("CameraButton");
    editor.app.world.resource_mut::<GameViewportMetrics>().dpi_scale = 2.0;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.25;
    let physical_point = [336.0, 227.0].map(|logical| logical * 2.0);
    let moved = sample(editor, physical, physical_point, PointerAction::Move);
    assert_eq!(moved.sample.position, Some([672.0, 454.0]));
    let hit = moved.hit.unwrap();
    assert_eq!(hit.entity, camera);
    assert_eq!(hit.point.target, [690.0, 480.0]);
    assert!((hit.point.local[0] - 20.0).abs() < 0.01);
    click(editor, physical, physical_point, Some("CameraButton"));
    click(editor, physical, [119.0, 454.0], None);
    editor.app.world.resource_mut::<GameViewportMetrics>().dpi_scale = 1.0;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;

    let press = |editor: &mut Verification| {
        let held = sample(editor, wide, [680.0, 360.0], PointerAction::Press(MouseButton::Left));
        assert_eq!(held.capture.unwrap().entity, camera);
    };
    let release = |editor: &mut Verification| sample(editor, tall, [552.0, 384.0], PointerAction::Release(MouseButton::Left)).click;
    press(editor);
    editor.state.sync_game_slot(&mut editor.app, tall);
    assert_eq!(release(editor).unwrap().button, camera);
    press(editor);
    editor.state.sync_game_slot(&mut editor.app, slot([0, 0]));
    editor.state.sync_game_slot(&mut editor.app, tall);
    assert!(release(editor).is_none());
    press(editor);
    editor.click("PauseButton");
    assert!(editor.state.is_paused);
    editor.click("PauseButton");
    assert!(release(editor).is_none());
    press(editor);
    editor.state.release_game_input();
    editor.state.flush_game_pointer(&mut editor.app);
    assert!(release(editor).is_none());
    press(editor);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    editor.state.flush_game_input(&mut editor.app);
    assert!(release(editor).is_none());
    press(editor);
    let camera_root = editor.entity("CameraCanvas");
    let original = canvas(editor, "CameraCanvas");
    editor.app.world.get_mut::<me_scene::UiCanvas>(camera_root).unwrap().camera_binding = Binding::Missing(999);
    editor.state.sync_game_slot(&mut editor.app, tall);
    *editor.app.world.get_mut::<me_scene::UiCanvas>(camera_root).unwrap() = original;
    assert!(release(editor).is_none());
    click(editor, tall, [552.0, 384.0], Some("CameraButton"));
    let canceled = |reason| editor.state.console_logs.iter().filter(|log| log.message.contains("Canvas pointer canceled") && log.message.contains(reason)).count();
    assert_eq!(canceled("ViewUnavailable"), 1);
    assert_eq!(canceled("CanvasInvalid(CameraMissing)"), 1);
    assert_eq!(canceled("Host"), 3);
    println!("M9 DPI target/local, resize preservation and 5 canceled captures");
}

fn optics(editor: &mut Verification, output: &Path, wide: UiRect, tall: UiRect) -> VerifyResult {
    let camera = editor.entity("MainCamera");
    let original = *editor.app.world.get::<Camera3D>(camera).unwrap();
    let perspective = Camera3D { projection: CameraProjection::Perspective, fov_y_degrees: 2.0 * 0.36_f32.atan().to_degrees(), ..original };
    *editor.app.world.get_mut::<Camera3D>(camera).unwrap() = perspective;
    let image = capture(editor, wide, output, "game-perspective")?;
    pixel(&image, [265, 360], GREEN);
    pixel(&image, [680, 360], CYAN);
    click(editor, wide, [265.0, 360.0], Some("NearButton"));
    click(editor, wide, [680.0, 360.0], Some("CameraButton"));

    for name in ["WorldCenter", "WorldNear", "CameraCanvas", "OverlayCanvas", "WorldSprite"] {
        let entity = editor.entity(name);
        editor.app.world.entity_mut(entity).insert(SceneActive(false));
    }
    let back = editor.entity("WorldBack");
    let pose = *editor.app.world.get::<LocalTransform>(back).unwrap();
    editor.app.world.get_mut::<LocalTransform>(back).unwrap().translation = [0.0, 0.0, 9.0];
    editor.app.world.get_mut::<Camera3D>(camera).unwrap().near = 1.0;
    editor.app.tick(0.0);
    let image = capture(editor, wide, output, "game-near-plane")?;
    pixel(&image, [700, 360], BLUE);
    assert_ne!(image.get_pixel(580, 360).0, [0, 0, 255, 255]);
    click(editor, wide, [700.0, 360.0], Some("BackButton"));
    click(editor, wide, [580.0, 360.0], None);
    editor.app.world.get_mut::<LocalTransform>(back).unwrap().translation[2] = -101.0;
    editor.app.tick(0.0);
    let image = capture(editor, wide, output, "game-far-plane")?;
    assert_ne!(image.get_pixel(700, 360).0, [0, 0, 255, 255]);
    click(editor, wide, [700.0, 360.0], None);

    *editor.app.world.get_mut::<LocalTransform>(back).unwrap() = pose;
    for name in ["WorldCenter", "WorldNear", "CameraCanvas", "OverlayCanvas", "WorldSprite"] {
        let entity = editor.entity(name);
        editor.app.world.entity_mut(entity).insert(SceneActive(true));
    }
    *editor.app.world.get_mut::<Camera3D>(camera).unwrap() = Camera3D {
        pixel_perfect_2d: Some(PixelPerfectCamera2D { reference_resolution: [320, 180], assets_pixels_per_unit: 32 }), ..original
    };
    let overlay = editor.entity("OverlayButton");
    let initial = rect(editor, overlay);
    *editor.app.world.get_mut::<RectTransform>(overlay).unwrap() = RectTransform {
        anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta: [16.0, 16.0], ..initial
    };
    editor.app.tick(0.0);
    let image = capture(editor, tall, output, "game-pixel-letterbox")?;
    assert_eq!(image.dimensions(), (1024, 768));
    pixel(&image, [8, 8], MAGENTA);
    let frame_camera = editor.app.world.resource::<CanvasRuntime>().frame().view().unwrap().camera.unwrap();
    assert_eq!(frame_camera.projection_rect, [32, 114, 960, 540]);
    assert_eq!(frame_camera.visible_rect, [32, 114, 960, 540]);
    click(editor, tall, [8.0, 8.0], Some("OverlayButton"));
    click(editor, tall, [20.0, 20.0], None);
    let small = slot([240, 135]);
    let image = capture(editor, small, output, "game-pixel-crop")?;
    assert_eq!(image.dimensions(), (240, 135));
    let frame = editor.app.world.resource::<CanvasRuntime>().frame();
    let frame_camera = frame.view().unwrap().camera.unwrap();
    assert_eq!(frame_camera.projection_rect, [-40, -23, 320, 180]);
    assert_eq!(frame_camera.visible_rect, [0, 0, 240, 135]);
    let camera_button = editor.entity("CameraButton");
    let target = editor.app.world.resource::<CanvasRuntime>().frame().project_local(camera_button, [0.0; 2]).unwrap();
    assert!((target[0] - 120.0).abs() < 0.01 && (target[1] - 67.0).abs() < 0.01, "{target:?}");
    click(editor, small, [120.0, 67.0], Some("CameraButton"));
    println!("M10 perspective, near/far clipping, integer letterbox and crop");
    Ok(())
}

pub(super) fn verify_missing(editor: &mut Verification, output: &Path) -> VerifyResult {
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.click("PlayButton");
    let wide = slot([1280, 720]);
    let image = capture(editor, wide, output, "game-missing-camera")?;
    pixel(&image, [680, 360], YELLOW);
    click(editor, wide, [680.0, 360.0], Some("CenterButton"));
    let tree = editor.tree();
    let warning = crate::controls_ctx::find_named_rect(&tree, "GameCanvasDiagBtn").unwrap();
    let content = crate::controls_ctx::find_named_rect(&tree, "game_view").unwrap();
    assert!(warning.y + warning.height <= content.y);
    assert_eq!(editor.app.world.resource::<CanvasRuntime>().frame().diagnostics().iter().filter(|d| d.reason == CanvasIssue::CameraMissing).count(), 1);
    editor.capture(&output.join("game-toolbar-missing-camera.png"))?;
    editor.click_position(center(warning));
    let canvas = editor.entity("CameraCanvas");
    assert_eq!(editor.state.selected, Some(canvas));
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
    println!("M11 missing camera toolbar outside Game RT, zero interference with yellow fallback and hit");
    Ok(())
}
