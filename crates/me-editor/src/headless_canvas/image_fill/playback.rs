//! Game capture, real pointer replay and authored-state restoration.

use super::{EVENTS, FULL, HALF, SIZE, ZERO, Verification, VerifyResult, capture, history, image, node, select, slot};
use crate::{inspector_image_fill::guide, rect_tool_projection::{node_point, scene_camera_plane}};
use me_asset::{AssetMeta, ImporterKind};
use me_base::{ImageFillMethod, Vec2};
use me_scene::{CanvasComponentEdit, UiImage};
use me_ui::{UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasRuntime, canvas_replay::{CanvasEvent, parse_event_script}};
use serde::Deserialize;
use std::fs;

pub(super) const BG: [u8; 4] = [17, 24, 39, 255];
const GREEN: [u8; 4] = [34, 197, 94, 255];
const MATRIX_EVENTS: &str = "assets/canvas-image-fill/repros/fill_matrix_events.ron";

pub(super) fn geometry_and_clicks(editor: &mut Verification) -> VerifyResult {
    let zero = select(editor, ZERO);
    let full = editor.entity(FULL);
    let blocker = editor.entity("Overlay_Mask_Blocker");
    let initial = capture(editor)?;
    let count = editor.compositor.canvas.primitives(2).len();
    assert!(count > 0, "CIFU-07 no Game primitives");
    let frame = editor.app.world.resource::<CanvasRuntime>().frame();
    assert_eq!(frame.node(zero).unwrap().target_rect, me_ui::UiRect { x: 328.0, y: 344.0, width: 128.0, height: 128.0 });
    for point in [[392., 408.], [330., 346.], [454., 346.], [330., 470.], [454., 470.]] {
        assert_eq!(frame.hit_test(point).and_then(|hit| hit.button), Some(zero), "CIFU-09 Game zero-fill hit at {point:?}");
    }
    let blocked = frame.hit_test([664.0, 376.0]).expect("CIFU-09 F8 must hit the blocker, not empty space");
    assert_eq!((blocked.entity, blocked.button), (blocker, None), "CIFU-09 transparent sector consumes F8");

    for (entity, amount, expected_count) in [(zero, 1.0, count + 1), (full, 0.0, count - 1)] {
        let before = image(editor, entity).fill.amount;
        editor.app.world.get_mut::<UiImage>(entity).unwrap().fill.amount = amount;
        let _ = capture(editor)?;
        assert_eq!(editor.compositor.canvas.primitives(2).len(), expected_count, "CIFU-07 full/zero contribution");
        editor.app.world.get_mut::<UiImage>(entity).unwrap().fill.amount = before;
    }
    assert_eq!(capture(editor)?, initial, "CIFU-07 original primitive and pixels restored");
    println!("CIFU-07 PASS zero emits zero Game primitives, full adds one; 128x128 hit rectangle held");

    editor.state.show_gizmos = true;
    editor.state.set_rect_tool(true);
    assert!(crate::rect_tool::focus(&mut editor.state, &mut editor.app));
    let tree = editor.tree();
    let viewport = node(&tree, "scene_view").computed_rect;
    let scene = crate::rect_tool::viewport_frame(&mut editor.app, viewport, &editor.state);
    let canvas_node = scene.node(zero).unwrap();
    let plane = scene_camera_plane(&editor.app.world, &scene, canvas_node.canvas, true);
    let p = (Vec2::from_array(canvas_node.local_rect.min) + Vec2::from_array(canvas_node.local_rect.max)) * 0.5;
    let point = node_point(&scene, zero, p.to_array(), plane).expect("CIFU-09 projected zero-fill node").to_array();
    assert_eq!(crate::rect_tool::pick(&mut editor.app, &editor.state, point, viewport), Some(zero));
    node(&editor.tree(), "scene_view::rect_resize");
    assert!(!tree.iter().any(|(_, node)| node.name.starts_with(guide::START)), "CIFU-09 zero fill guide");

    replay_clicks(editor, EVENTS, 'F', 10)?;
    replay_clicks(editor, MATRIX_EVENTS, 'M', 112)?;
    println!("CIFU-09 PASS Editor F1..F10 click counts [5, 2, 0, 1, 1], 112 matrix clicks, full zero-fill pick bounds with RectTool handles");
    Ok(())
}

fn replay_clicks(editor: &mut Verification, relative: &str, prefix: char, count: usize) -> VerifyResult {
    let path = editor.state.project_root.join(relative);
    let acceptance: CanvasAcceptance = ron::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(acceptance.frames.len(), count);
    let mut tree = UiTree::new();
    let [width, height] = SIZE.map(|value| value as f32);
    let game = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: String::new() },
        UiStyle { width: Some(width), height: Some(height), ..Default::default() });
    tree.set_root(game);
    tree.compute_layout(width, height);
    let before = me_scene::capture_scene_document(&mut editor.app.world, "Canvas fill replay");
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    editor.state.game_window_focus(&mut editor.app, true);
    editor.state.sync_game_slot(&mut editor.app, slot());
    for (index, step) in acceptance.frames.into_iter().enumerate() {
        let id = format!("{prefix}{}", index + 1);
        assert_eq!(step.checks.len(), 1, "CIFU-09 {id} checkpoint");
        let check = &step.checks[0];
        assert_eq!(check.id, id);
        assert!(!check.clicks.is_empty(), "CIFU-09 {id} click expectations");
        let events = parse_event_script(&step.input, &path)?.into_iter().flatten().collect::<Vec<_>>();
        assert_eq!(events.len(), 2, "CIFU-09 {id} pointer pair");
        for event in events {
            let CanvasEvent::Pointer(action, Some(point)) = event else { return Err("expected replay pointer event".into()); };
            assert!(editor.state.game_pointer(&tree, point, action), "CIFU-09 {id} Game pointer");
        }
        editor.state.flush_game_input(&mut editor.app);
        editor.app.tick_fixed_once();
        for (target, expected) in &check.clicks {
            let entity = editor.entity(target);
            assert_eq!(editor.app.world.resource::<CanvasRuntime>().click_count(entity), *expected, "CIFU-09 {id} {target}");
        }
    }
    editor.state.exit_play_mode(&mut editor.app);
    let after = me_scene::capture_scene_document(&mut editor.app.world, "Canvas fill replay");
    assert_eq!(after.entities.len(), before.entities.len(), "CIFU-11 Stop changed the entity count");
    for (actual, expected) in after.entities.iter().zip(&before.entities) {
        assert!(actual == expected, "CIFU-11 Stop changed the authored record {}", expected.name);
    }
    Ok(())
}

#[derive(Deserialize)]
struct CanvasAcceptance { frames: Vec<InputFrame> }

#[derive(Deserialize)]
struct InputFrame { input: String, checks: Vec<ClickCheckpoint> }

#[derive(Deserialize)]
struct ClickCheckpoint { id: String, clicks: Vec<(String, u32)> }

pub(super) fn pixel(frame: &image::RgbaImage, [x, y]: [u32; 2], expected: [u8; 4]) {
    let actual = frame.get_pixel(x, y).0;
    assert!(actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2), "pixel ({x},{y}) {actual:?}, expected {expected:?} ±2");
}

pub(super) fn play_restore(editor: &mut Verification) -> VerifyResult {
    use me_anim::anim2d::{AnimationClip2D, ClipRef, Track2D, TrackProperty2D, TrackValue2D};
    use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};
    use me_script::{ScriptComponents, ScriptSlot};

    let script_asset = format!("{}/repros/verify_fill_runtime.js", super::PACK);
    let clip_asset = format!("{}/repros/verify_fill_runtime.anim2d.ron", super::PACK);
    let project = &editor.state.project_root;
    let script_path = project.join(&script_asset);
    let clip_path = project.join(&clip_asset);
    fs::write(&script_path, r#"export default { onUpdate(ctx) { ctx.setImageFill({method: "Horizontal", origin: 1, amount: 0.25, clockwise: false}); } };"#)?;
    let script_meta = AssetMeta::for_path(&script_asset, ImporterKind::Script);
    script_meta.write(&script_path)?;
    let mut kind = TrackProperty2D::ImageFillAmount.empty_kind();
    assert!(kind.upsert_key(0, TrackValue2D::ImageFillAmount(0.25)));
    assert!(kind.upsert_key(60, TrackValue2D::ImageFillAmount(0.75)));
    let clip = AnimationClip2D { tracks: vec![Track2D { slot: 0, kind }], ..Default::default() };
    fs::write(&clip_path, clip.to_ron()?)?;
    let clip_meta = AssetMeta::for_path(&clip_asset, ImporterKind::Animation2DClip);
    clip_meta.write(&clip_path)?;

    let full = select(editor, FULL);
    let half = editor.entity(HALF);
    editor.app.world.entity_mut(full).insert(ScriptComponents::from_slots(vec![ScriptSlot {
        slot_id: 1, script_guid: Some(script_meta.guid), script_path: script_asset, ..Default::default()
    }], 2));
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(ClipRef { guid: clip_meta.guid, path: clip_asset });
    editor.app.world.entity_mut(half).insert(player);
    editor.state.refresh_assets();
    let history_probe = editor.entity("P02_Rad360_025_CW");
    for amount in [0.375, 0.5] {
        let mut value = image(editor, history_probe).clone();
        value.fill.amount = amount;
        crate::canvas_ops::edit_components(&mut editor.state, &mut editor.app, history_probe, "Fill history probe", [CanvasComponentEdit::Image(Some(value))]);
    }
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Fill history probe"));
    let original = [image(editor, full).clone(), image(editor, half).clone()];
    let dirty = editor.state.scene_dirty;
    let log = history(editor);
    assert!(dirty && log.into_iter().all(|count| count > 0), "CIFU-11 needs dirty author state and nonempty undo and redo");
    let before = capture(editor)?;
    pixel(&before, [512, 56], [239, 68, 68, 255]);
    pixel(&before, [424, 120], [59, 130, 246, 255]);
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing, "CIFU-11 Play");
    editor.app.tick(1.0 / 60.0);
    let updated = image(editor, full).fill;
    assert_eq!((updated.method, updated.origin, updated.amount, updated.clockwise), (ImageFillMethod::Horizontal, 1, 0.25, false), "CIFU-11 script fill");
    assert!((0.25..0.3).contains(&image(editor, half).fill.amount), "CIFU-11 animation fill");
    let frame = capture(editor)?;
    pixel(&frame, [512, 56], BG);
    pixel(&frame, [592, 56], GREEN);
    pixel(&frame, [424, 120], BG);
    editor.state.exit_play_mode(&mut editor.app);
    let full = editor.entity(FULL);
    let half = editor.entity(HALF);
    assert_eq!([image(editor, full).clone(), image(editor, half).clone()], original, "CIFU-11 Stop restored both Image components");
    assert_eq!(editor.state.scene_dirty, dirty);
    assert_eq!(history(editor), log);
    assert_eq!(capture(editor)?, before, "CIFU-11 stopped authored pixels");
    for asset in [script_path, clip_path] {
        fs::remove_file(AssetMeta::sidecar_path(&asset))?;
        fs::remove_file(asset)?;
    }
    println!("CIFU-11 PASS QuickJS onUpdate and animation read in the same Game capture; Stop restored both fills, history, dirty and pixels");
    Ok(())
}
