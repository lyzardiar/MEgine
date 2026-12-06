use super::{MAIN, MARKER, PACK, POTION, SMALL, Verification, VerifyResult, WIDE, author_evidence::bounds, copy_fixture, ensure, history_labels, mount, open, select, truth};
use crate::{game_input::GameInputState, keyboard::EditorKeyInput, state::FocusPanel};
use me_platform::{KeyCode, MouseButton};
use me_scene::{RectTransform, SceneName, ScrollRect, UiDropZone, UiText, capture_scene_document, scene_record_id};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasDragCapture, CanvasDragEvent, CanvasRuntime, CanvasWheelDelta, MOUSE_POINTER_ID, PointerAction, canvas_replay::{CanvasEvent, KeyPhase}, canvas_replay_trace::CanvasTrace};
use serde_json::json;
use std::path::Path;
use winit::{event::MouseScrollDelta, keyboard::KeyCode as NativeKey};

struct Game {
    size: [u32; 2],
    tree: UiTree,
    trace: CanvasTrace,
    cursor: Option<[f32; 2]>,
    lost_focus: bool,
}

impl Game {
    fn play(editor: &mut Verification, size: [u32; 2]) -> Result<Self, Box<dyn std::error::Error>> {
        transport(editor, "PlayButton")?;
        ensure(editor.state.is_playing, "Play command failed")?;
        editor.state.game_window_focus(&mut editor.app, true);
        editor.state.focus_panel = FocusPanel::Game;
        editor.state.game_input.captured = true;
        let [width, height] = size.map(|v| v as f32);
        let mut tree = UiTree::new();
        let root = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
            UiStyle { width: Some(width), height: Some(height), ..Default::default() });
        tree.set_root(root);
        tree.compute_layout(width, height);
        let game = Self { size, tree, trace: CanvasTrace::default(), cursor: None, lost_focus: false };
        editor.state.sync_game_slot(&mut editor.app, game.slot());
        editor.state.console_logs.clear();
        Ok(game)
    }

    fn slot(&self) -> UiRect { slot(self.size) }

    fn frame(&mut self, editor: &mut Verification, events: Vec<CanvasEvent>) -> VerifyResult {
        if self.lost_focus && !events.iter().any(|event| matches!(event, CanvasEvent::FocusGained | CanvasEvent::FocusLost)) {
            self.focus(editor, true);
        }
        let mut dt = 0.0;
        for event in events {
            match event {
                CanvasEvent::Pointer(action, Some(point)) => self.pointer(editor, action, point),
                CanvasEvent::Pointer(PointerAction::Move, None) => editor.state.game_pointer_left(&mut editor.app),
                CanvasEvent::MouseButton(button, pressed) => {
                    let point = self.cursor.ok_or("mouse event without a replay cursor")?;
                    self.pointer(editor, if pressed { PointerAction::Press(button) } else { PointerAction::Release(button) }, point);
                }
                CanvasEvent::Key { key, phase, modifiers } => {
                    let code = Some(native_key(key)?);
                    let mut edge = |pressed, repeat| {
                        let input = EditorKeyInput { code, pressed, repeat, text: None };
                        editor.controls.route_captured_game_key(input, modifiers, &mut editor.state, &mut editor.app);
                    };
                    match phase {
                        KeyPhase::Tap => { edge(true, false); edge(false, false); }
                        KeyPhase::Down => edge(true, false),
                        KeyPhase::Repeat => edge(true, true),
                        KeyPhase::Up => edge(false, false),
                    }
                }
                CanvasEvent::Wheel { position, delta, shift } => {
                    let delta = match delta {
                        CanvasWheelDelta::Lines([x, y]) => MouseScrollDelta::LineDelta(x, y),
                        CanvasWheelDelta::PhysicalPixels([x, y]) => MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(f64::from(x), f64::from(y))),
                    };
                    editor.state.game_wheel(&self.tree, position, delta, shift, &mut editor.app);
                }
                CanvasEvent::FocusLost => self.focus(editor, false),
                CanvasEvent::FocusGained => self.focus(editor, true),
                CanvasEvent::StepMs(ms) => dt += ms as f32 * 0.001,
                CanvasEvent::Resize(w, h) if [w, h] == self.size => {}
                _ => return Err("unsupported drag/drop replay event".into()),
            }
        }
        editor.state.flush_game_input_frame(&mut editor.app, dt, &[], None);
        editor.app.tick_fixed_once();
        editor.state.sync_game_slot(&mut editor.app, self.slot());
        Ok(())
    }

    fn focus(&mut self, editor: &mut Verification, focused: bool) {
        editor.state.game_window_focus(&mut editor.app, focused);
        self.lost_focus = !focused;
    }

    fn pointer(&mut self, editor: &mut Verification, action: PointerAction, point: [f32; 2]) {
        editor.state.game_pointer(&self.tree, point, action);
        self.cursor = Some(point);
    }

    fn step(&mut self, editor: &mut Verification, index: usize) {
        for entry in editor.state.console_logs.drain(..) {
            if truth::trace_line(&entry.message) && !truth::drag_event(&entry.message) { println!("{}", entry.message); }
            else if let Some(reason) = entry.message.strip_prefix("Canvas pointer canceled in Game: Some(").and_then(|line| line.strip_suffix(')')) {
                println!("Canvas cancel: reason={reason}");
            }
        }
        for line in editor.app.world.resource_mut::<CanvasRuntime>().take_canvas_drag_trace() { println!("{line}"); }
        self.trace.focus(&editor.app.world);
        self.trace.observe_editor_history(&editor.app.world, 0);
        self.trace.step(&editor.app.world, self.size, index);
    }
}

pub(super) fn run(editor: &mut Verification, size: [u32; 2], name: &str, script: Vec<Vec<CanvasEvent>>, check_scroll: bool) -> VerifyResult {
    let mut game = Game::play(editor, size)?;
    let (case, label) = name.split_once('-').unwrap_or(("", ""));
    let sample_steps: &[usize] = match case { "dd01" => &[5], "dd03" => &[2], "dd04" => &[4, 9], "dd05" => &[7], _ => &[] };
    let visual: serde_json::Value = if sample_steps.is_empty() { serde_json::Value::Null } else {
        serde_json::from_slice(&std::fs::read(editor.state.project_root.join(PACK).join("repros/visual-truth.json"))?)?
    };
    let scroll = check_scroll.then(|| editor.entity("Scroll_Inventory"));
    let read_scroll = |editor: &Verification| scroll.and_then(|entity| editor.app.world.resource::<CanvasRuntime>().scroll_status(&editor.app.world, entity));
    let initial = read_scroll(editor);
    println!("{MARKER}{name}");
    game.step(editor, 0);
    for (index, frame) in script.into_iter().enumerate() {
        let index = index + 1;
        game.frame(editor, frame)?;
        if name.starts_with("dd04-") { despawn_requested(editor, &game); }
        game.step(editor, index);
        if check_scroll && matches!(index, 2 | 7) {
            let initial = initial.ok_or("DD-05 initial scroll status missing")?;
            let current = read_scroll(editor).ok_or("DD-05 scroll status missing")?;
            if index == 2 {
                ensure(((initial.offset[1] - current.offset[1]).abs() - 20.0).abs() <= 0.01, format!("{name} step 2: axis split did not scroll by 20 logical px"))?;
            } else {
                ensure((current.normalized_position[1] - 0.5).abs() <= 0.001, format!("{name} step 7: horizontal drag moved the scrollbar"))?;
            }
        }
        if sample_steps.contains(&index) {
            let image = capture(editor, game.slot())?;
            let samples = visual["cases"][case]["steps"][index]["pixels"].as_object().filter(|samples| !samples.is_empty()).ok_or("missing drag pixel samples")?;
            let tolerance: u8 = serde_json::from_value(visual["rgba_tolerance_per_channel"].clone())?;
            for (point, color) in samples {
                let [x, y]: [u32; 2] = serde_json::from_value(visual["points"][point.as_str()][label].clone())?;
                let expected: [u8; 4] = serde_json::from_value(visual["rgba"][color.as_str().ok_or("invalid drag pixel color")?].clone())?;
                let actual = image.get_pixel_checked(x, y).ok_or("drag pixel out of bounds")?.0;
                println!("Drag pixel: {name} step={index} point={point} xy={x},{y} expected={expected:?} actual={actual:?}");
                ensure(actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= tolerance), format!("{name} step {index}: {point} pixel differs from fixture"))?;
            }
        }
    }
    transport(editor, "StopButton")
}

pub(super) fn wheel_occlusion(editor: &mut Verification, out: &Path) -> VerifyResult {
    let mut runs = Vec::new();
    for size in [WIDE, SMALL] {
        for dual_axis in [false, true] {
            open(editor, Path::new(MAIN))?;
            // A receiver on the fixed viewport lets one pointer position hit both
            // the wheel route and the same drop zone as the masked content moves.
            let receiver = editor.entity("Scroll_Inventory::Viewport");
            editor.app.world.entity_mut(receiver).insert(UiDropZone::default());
            if dual_axis {
                let scroll = editor.entity("Scroll_Inventory");
                let content = editor.entity("Scroll_Inventory::Content");
                editor.app.world.get_mut::<ScrollRect>(scroll).unwrap().horizontal = true;
                editor.app.world.get_mut::<RectTransform>(content).unwrap().size_delta[0] = 360.0;
            }
            let mut game = Game::play(editor, size)?;
            let source = editor.entity("Slot_ScrollSword");
            let receiver = editor.entity("Scroll_Inventory::Viewport");
            let scroll = editor.entity("Scroll_Inventory");
            let point = |x: f32, y: f32| Some([x * size[0] as f32 / WIDE[0] as f32, y * size[1] as f32 / WIDE[1] as f32]);
            let press = point(240.0, 460.0);
            let hover = point(140.0, 460.0).unwrap();
            let context = format!("CDDU-05 {size:?} dual_axis={dual_axis}");
            let observe = |editor: &Verification, step| -> Result<_, Box<dyn std::error::Error>> {
                let world = &editor.app.world;
                let runtime = world.resource::<CanvasRuntime>();
                let scroll = runtime.scroll_status(world, scroll).ok_or("CDDU-05 missing scroll status")?;
                Ok((runtime.canvas_drag_status(MOUSE_POINTER_ID), scroll, runtime.frame().clipped_screen_rect(source),
                    runtime.canvas_drag_counters(receiver), runtime.canvas_drag_trace_step(world, step, MOUSE_POINTER_ID)))
            };
            let (_, initial, _, _, _) = observe(editor, 0)?;
            let (source_id, receiver_id) = (scene_record_id(&editor.app.world, source), scene_record_id(&editor.app.world, receiver));
            game.frame(editor, vec![CanvasEvent::Pointer(PointerAction::Press(MouseButton::Left), press)])?;
            if dual_axis {
                game.frame(editor, vec![CanvasEvent::Pointer(PointerAction::Move, point(240.0, 480.0))])?;
                let (status, scroll, _, _, _) = observe(editor, 1)?;
                ensure(initial.overflow.into_iter().all(|axis| axis > 0.0) && status.capture == CanvasDragCapture::DragCapture
                    && status.active_source == Some(source) && scroll.offset == initial.offset, format!("{context}: vertical gesture did not fall back to SourceWins"))?;
            }
            game.frame(editor, vec![CanvasEvent::Pointer(PointerAction::Move, Some(hover))])?;
            let before = observe(editor, 2)?;
            game.frame(editor, vec![CanvasEvent::Wheel { position: hover, delta: CanvasWheelDelta::Lines([0.0, -20.0]), shift: false }])?;
            let after = observe(editor, 3)?;
            let active = |status: me_ui_bridge::CanvasDragStatus| status.capture == CanvasDragCapture::DragCapture
                && status.active_source == Some(source) && status.hover_target == Some(receiver) && status.ghost_visible;
            ensure(before.2.is_some() && after.2.is_none() && (before.1.offset[1] - after.1.offset[1]).abs() > 1.0, format!("{context}: wheel did not fully clip the source"))?;
            ensure(active(before.0) && active(after.0) && before.3.enters == 1 && after.3.enters == 1 && after.3.exits == 0
                && after.3.overs > before.3.overs, format!("{context}: wheel did not refresh hover on the same receiver while preserving capture"))?;
            game.frame(editor, vec![CanvasEvent::Pointer(PointerAction::Release(MouseButton::Left), Some(hover))])?;
            let released = observe(editor, 4)?;
            ensure(released.0.capture == CanvasDragCapture::Idle && !released.0.ghost_visible && released.3.commits == 1, format!("{context}: release did not commit and clear capture"))?;
            let runtime = editor.app.world.resource_mut::<CanvasRuntime>();
            let sample = |state: me_ui_bridge::CanvasDragStatus, offset, clip: Option<UiRect>, overs, trace| json!({
                "capture": format!("{:?}", state.capture), "active_source_id": state.active_source.and(source_id), "hover_target_id": state.hover_target.and(receiver_id),
                "ghost_visible": state.ghost_visible, "offset": offset, "visible_source_rect": clip.map(bounds), "receiver_over_count": overs, "trace": trace
            });
            runs.push(json!({
                "size": size, "dual_axis": dual_axis, "axis_overflow": initial.overflow, "vertical_gesture_source_wins": dual_axis,
                "wheel_position": hover, "wheel_lines": [0, -20], "source_id": source_id, "receiver_id": receiver_id,
                "before": sample(before.0, before.1.offset, before.2, before.3.overs, before.4),
                "after": sample(after.0, after.1.offset, after.2, after.3.overs, after.4),
                "released": sample(released.0, released.1.offset, released.2, released.3.overs, released.4),
                "events": runtime.into_inner().take_canvas_drag_trace()
            }));
            transport(editor, "StopButton")?;
        }
    }
    std::fs::write(out.join("cddu-05-wheel.json"), serde_json::to_vec_pretty(&runs)?)?;
    println!("CDDU-05 PASS: wheel clips #403, preserves capture and #401 hover, then commits at both resolutions and axis modes");
    Ok(())
}

pub(super) fn stop_and_restore(editor: &mut Verification, dd01: Vec<Vec<CanvasEvent>>) -> VerifyResult {
    let probe = editor.entity("Nested_Badge");
    select(editor, probe);
    mount(editor, "Add2D_DragSource")?;
    let with_mount = capture_scene_document(&mut editor.app.world, "Main");
    super::undo(editor);
    editor.state.save_current_scene(&mut editor.app);
    ensure(!editor.state.scene_dirty, "DD-07 edit baseline did not save")?;
    let before = capture_scene_document(&mut editor.app.world, "Main");
    let undo = history_labels(editor);
    ensure(!undo[1].is_empty(), "DD-07 author action did not leave a redo entry")?;
    let before_pixels = capture(editor, slot(WIDE))?;
    let mut game = Game::play(editor, WIDE)?;
    for events in dd01 { game.frame(editor, events)?; }
    let echo = editor.entity("Echo_DragStatus");
    let text = editor.app.world.get::<me_scene::UiText>(echo).ok_or("DD-07 echo has no UiText")?;
    ensure(text.text.contains("Committed") && text.text.contains("DropZone_Equip"), format!("DD-07 expected committed drop in echo, got {:?}", text.text))?;
    game.frame(editor, vec![CanvasEvent::left(Some([200.0, 240.0]), true)])?;
    game.frame(editor, vec![CanvasEvent::Pointer(PointerAction::Move, Some([520.0, 280.0]))])?;
    let in_flight = capture_scene_document(&mut editor.app.world, "Main");
    ensure(in_flight.entities.len() == before.entities.len(), "DD-06 live preview produced a serialized entity")?;
    ensure(in_flight.entities.iter().zip(&before.entities).all(|(play, edit)| play.stable_id == edit.stable_id && play.ui_image == edit.ui_image),
        "DD-06 live drag modified serialized image fields or entity identity")?;
    let before_stop = capture(editor, game.slot())?;
    ensure(before_stop.get_pixel(520, 280) != before_pixels.get_pixel(520, 280), "DD-07 no visible in-flight overlay before Stop")?;
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    let status = runtime.canvas_drag_status(MOUSE_POINTER_ID);
    ensure(status.capture == CanvasDragCapture::DragCapture && status.ghost_visible && runtime.tooltip_input_boundary().suppressed_by_capture,
        "DD-07 no active drag immediately before Stop")?;

    editor.state.console_logs.clear();
    let mut runtime = editor.app.world.resource_mut::<CanvasRuntime>();
    runtime.take_canvas_drag_trace();
    runtime.set_canvas_drag_dispatch(Some(count_stop_callback));
    STOP_CALLBACKS.with(|count| count.set(0));
    // Dispatch the toolbar command with the Game pointer still held.
    transport(editor, "StopButton")?;
    ensure(!editor.state.is_playing && !editor.state.scene_dirty && !editor.state.game_input.captured && editor.state.game_input.pointer.is_empty(),
        "DD-07 Stop left Play, dirty state, or Game capture latched")?;
    ensure(!editor.state.game_input.platform.is_mouse_down(MouseButton::Left)
        && !editor.app.world.resource::<GameInputState>().0.is_mouse_down(MouseButton::Left), "DD-07 Stop left the physical Game input latched")?;
    ensure(editor.state.console_logs.iter().all(|entry| !truth::drag_event(&entry.message)), "DD-07 Stop emitted drag/drop callbacks")?;
    let mut runtime = editor.app.world.resource_mut::<CanvasRuntime>();
    let status = runtime.canvas_drag_status(MOUSE_POINTER_ID);
    ensure(status.capture == CanvasDragCapture::Idle && !status.ghost_visible && status.active_source.is_none() && status.hover_target.is_none()
        && !runtime.tooltip_input_boundary().suppressed_by_capture,
        "DD-07 Stop left an active Canvas capture or ghost")?;
    ensure(runtime.take_canvas_drag_trace().is_empty() && STOP_CALLBACKS.with(|count| count.get() == 0), "DD-07 Stop dispatched a drag/drop callback")?;
    runtime.set_canvas_drag_dispatch(None);
    ensure(capture_scene_document(&mut editor.app.world, "Main") == before, "DD-07 Stop changed the authored scene")?;
    ensure(history_labels(editor) == undo, "DD-07 Stop changed the edit history")?;
    ensure(capture(editor, slot(WIDE))? == before_pixels, "DD-07 Stop changed edit-mode viewport pixels")?;
    super::redo(editor);
    ensure(capture_scene_document(&mut editor.app.world, "Main") == with_mount, "DD-07 Redo did not restore the author action")?;
    super::undo(editor);
    ensure(capture_scene_document(&mut editor.app.world, "Main") == before, "DD-07 Undo did not restore the edit scene")?;
    let mut game = Game::play(editor, WIDE)?;
    let potion = editor.entity(POTION);
    ensure(editor.app.world.resource::<CanvasRuntime>().click_count(potion) == 0, "DD-07 second Play inherited click history")?;
    println!("{MARKER}dd07-second-play");
    game.step(editor, 0);
    for (index, pressed) in [true, false].into_iter().enumerate() {
        game.frame(editor, vec![CanvasEvent::left(Some([200.0, 240.0]), pressed)])?;
        game.step(editor, index + 1);
    }
    ensure(editor.app.world.resource::<CanvasRuntime>().click_count(potion) == 1, "DD-07 first click after restart failed")?;
    transport(editor, "StopButton")
}

thread_local! { static STOP_CALLBACKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }

fn count_stop_callback(_: &mut me_ecs::World, _: &CanvasDragEvent) -> bool {
    STOP_CALLBACKS.with(|count| count.set(count.get() + 1));
    true
}

fn despawn_requested(editor: &mut Verification, game: &Game) {
    // The fixture controller requests this World operation through its echo.
    let world = &mut editor.app.world;
    let requested = world.query::<(&SceneName, &UiText)>().iter(world).any(|(name, text)|
        name.0 == "Echo_DragStatus" && text.text == "Fixture:DespawnRequested(#103)");
    if requested {
        let target = world.query::<(me_ecs::Entity, &SceneName)>().iter(world).find_map(|(entity, name)|
            (name.0 == "Source_TempScroll" && scene_record_id(world, entity) == Some(103)).then_some(entity));
        if let Some(target) = target {
            world.despawn(target);
            editor.app.tick_edit_only();
            editor.state.sync_game_slot(&mut editor.app, game.slot());
        }
    }
}

pub(super) fn minimum() -> Vec<Vec<CanvasEvent>> {
    let point = [200.0, 240.0];
    let target = [680.0, 280.0];
    vec![
        vec![CanvasEvent::left(Some(point), true)],
        vec![CanvasEvent::Pointer(PointerAction::Move, Some([204.0, 240.0]))],
        vec![CanvasEvent::left(Some([204.0, 240.0]), false)],
        vec![CanvasEvent::left(Some(point), true)],
        vec![CanvasEvent::Pointer(PointerAction::Move, Some(target))],
        vec![CanvasEvent::left(Some(target), false)],
    ]
}

pub(super) fn cancellation_inputs(editor: &mut Verification) -> VerifyResult {
    for (reason, event) in [
        ("Escape", CanvasEvent::Key { key: KeyCode::Escape, phase: KeyPhase::Tap, modifiers: Default::default() }),
        ("RightClick", CanvasEvent::MouseButton(MouseButton::Right, true)),
        ("FocusLost", CanvasEvent::FocusLost),
    ] {
        open(editor, Path::new(MAIN))?;
        let mut game = Game::play(editor, WIDE)?;
        let potion = editor.entity(POTION);
        let origin = [200.0, 240.0];
        game.frame(editor, vec![CanvasEvent::left(Some(origin), true)])?;
        game.frame(editor, vec![CanvasEvent::Pointer(PointerAction::Move, Some([520.0, 280.0]))])?;
        let mut runtime = editor.app.world.resource_mut::<CanvasRuntime>();
        ensure(runtime.canvas_drag_status(MOUSE_POINTER_ID).ghost_visible, format!("CDDU-10 {reason}: no active ghost before cancellation"))?;
        runtime.take_canvas_drag_trace();
        game.frame(editor, vec![event])?;
        let mut runtime = editor.app.world.resource_mut::<CanvasRuntime>();
        let status = runtime.canvas_drag_status(MOUSE_POINTER_ID);
        let events = runtime.take_canvas_drag_trace();
        let cancel = format!("Canvas drag-cancel: source=\"Source_Potion\" reason={reason} ");
        ensure(!status.ghost_visible && status.hover_target.is_none() && events.iter().filter(|line| line.starts_with(&cancel)).count() == 1,
            format!("CDDU-10 {reason}: expected one cancellation and no overlay or hovered zone"))?;
        game.frame(editor, vec![CanvasEvent::left(Some(origin), false)])?;
        let runtime = editor.app.world.resource::<CanvasRuntime>();
        ensure(runtime.canvas_drag_status(MOUSE_POINTER_ID).capture == CanvasDragCapture::Idle && runtime.click_count(potion) == 0,
            format!("CDDU-10 {reason}: residual release clicked or left capture"))?;
        transport(editor, "StopButton")?;
    }
    println!("Canvas drag/drop CDDU-10 Escape/RightClick/FocusLost PASS");
    Ok(())
}

pub(super) fn legacy(editor: &mut Verification, project: &Path, out: &Path) -> VerifyResult {
    for (version, pack, scene) in [
        ("v18", "assets/canvas-group", "scenes/Main.mscene.ron"),
        ("v19", "assets/sprite-normal-lighting-2d", "scenes/MixedOrder.mscene.ron"),
    ] {
        copy_fixture(Path::new(pack), &project.join(pack))?;
        let source = project.join(pack).join(scene);
        let migrated = out.join(format!("legacy-{version}-migrated.mscene.ron"));
        let document = me_scene::load_scene_ron(&source)?;
        me_scene::save_scene_ron(&migrated, &document)?;
        let mut baseline = None;
        for (label, path) in [(format!("legacy-{version}"), source), (format!("legacy-{version}-migrated"), migrated)] {
            open(editor, &path)?;
            let image = capture(editor, slot(WIDE))?;
            if let Some(previous) = &baseline { ensure(previous == &image, format!("DD-06 {version} migration changed viewport pixels"))?; }
            else { baseline = Some(image); }
            run(editor, WIDE, &label, vec![vec![CanvasEvent::Pointer(PointerAction::Move, Some([200.0, 240.0]))]], false)?;
        }
    }
    Ok(())
}

fn slot(size: [u32; 2]) -> UiRect {
    UiRect { x: 0.0, y: 0.0, width: size[0] as f32, height: size[1] as f32 }
}

fn capture(editor: &mut Verification, slot: UiRect) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)
}

fn transport(editor: &mut Verification, id: &str) -> VerifyResult {
    ensure(crate::control_actions::handle_unity_command(id, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer)), format!("missing toolbar command {id}"))
}

fn native_key(key: KeyCode) -> Result<NativeKey, Box<dyn std::error::Error>> {
    Ok(match key {
        KeyCode::B => NativeKey::KeyB, KeyCode::D => NativeKey::KeyD, KeyCode::I => NativeKey::KeyI, KeyCode::W => NativeKey::KeyW,
        KeyCode::Escape => NativeKey::Escape,
        _ => return Err(format!("unsupported drag/drop replay key {key:?}").into()),
    })
}
