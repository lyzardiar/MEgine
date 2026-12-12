use me_ecs::{Entity, ParentEntity, World};
use me_platform::{KeyCode, Modifiers};
use me_scene::{CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, ScrollRect, UiButton, UiCanvas, UiImage, UiSlider};
use me_ui_bridge::{CanvasNavInput, CanvasRuntime, CanvasTouchInput, CanvasTouchKey, CanvasTouchPhase, CanvasView, CanvasViewport, SelectableVisualState};
use me_ui_bridge::canvas_multi_touch_replay::verify_canvas_multi_touch_replay;

#[test]
fn cmt_contract_matches_the_approved_fixture() {
    let spec = include_str!("../../../docs/designs/canvas-multi-touch.md");
    let (_, code_block) = spec.split_once("```json").expect("CMT fixture opening block");
    let (_, code_block) = code_block.split_once('\n').expect("CMT fixture heading newline");
    let (fixture, _) = code_block.split_once("```").expect("CMT fixture closing block");
    let result = verify_canvas_multi_touch_replay(fixture).expect("valid CMT fixture");
    println!("CMT-01..10 {} passed, {} failed, fixture BLAKE3 {}", result.passed, result.failed, result.fixture_blake3);
    let failures: Vec<_> = result.cases.iter().filter(|case| !case.errors.is_empty()).map(|case| (&case.id, &case.errors)).collect();
    assert_eq!(result.passed, 10, "CMT run: {} failed\n{failures:#?}", result.failed);
}

#[test]
fn cmt_ue_replay_links_controls_to_offscreen_frames() {
    const INPUT: &str = include_str!("fixtures/canvas-multi-touch-ue.json");
    cmt_contract_matches_the_approved_fixture();
    let report = if let Some(output) = std::env::var_os("ME_CANVAS_MULTI_TOUCH_REPORT") {
        let output = std::path::PathBuf::from(output);
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/canvas-multi-touch-ue.json");
        let result = me_ui_bridge::canvas_multi_touch_replay::write_canvas_multi_touch_report(&fixture, &output);
        let report: serde_json::Value = serde_json::from_slice(&std::fs::read(output.join("canvas-multi-touch.json")).unwrap_or_else(|error| {
            panic!("could not read replay report: {error}; replay result: {result:?}")
        })).unwrap();
        assert_ue_passed(&report);
        result.unwrap();
        let fixture: serde_json::Value = serde_json::from_str(INPUT).unwrap();
        let mut count = 0;
        for (expected, actual) in fixture["cases"].as_array().unwrap().iter().zip(report["cases"].as_array().unwrap()) {
            assert_eq!(expected["id"], actual["id"]);
            let boundaries = actual["boundaries"].as_array().unwrap();
            let frames: Vec<_> = boundaries.iter().filter_map(|boundary| Some((&boundary["step"], boundary.get("capture")?))).collect();
            assert_eq!(frames.len(), expected["captures"].as_array().unwrap().len());
            for (selected, (step, frame)) in expected["captures"].as_array().unwrap().iter().zip(frames) {
                assert_eq!(selected, step);
                assert_eq!(*selected, frame["frame"]);
                let png = std::fs::read(output.join(frame["path"].as_str().unwrap())).unwrap();
                assert_eq!(frame["pngBlake3"], blake3::hash(&png).to_hex().as_str());
                assert_eq!(frame["size"], serde_json::json!([800, 480]));
                assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
                assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 800);
                assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 480);
                assert!(frame["drawQuads"].as_u64().unwrap() > 0);
                count += 1;
            }
        }
        for (id, before, stable, changed) in [("CMT-U09-cancel", 2, 3, 4), ("CMT-U13", 5, 7, 8)] {
            let case = report["cases"].as_array().unwrap().iter().find(|case| case["id"] == id).unwrap();
            let hash = |step| &case["boundaries"].as_array().unwrap().iter().find(|b| b["step"] == step).unwrap()["capture"]["pngBlake3"];
            assert_eq!(hash(before), hash(stable), "{id} should retain its displayed state");
            assert_ne!(hash(stable), hash(changed), "{id} should display the next committed state");
        }
        println!("CMT-U capture: {count} PNGs linked to verified boundaries");
        report
    } else {
        serde_json::to_value(verify_canvas_multi_touch_replay(INPUT).unwrap()).unwrap()
    };
    assert_ue_passed(&report);
    for (id, cancel_step) in [("CMT-U10", 4), ("CMT-U11", 5)] {
        let case = report["cases"].as_array().unwrap().iter().find(|case| case["id"] == id).unwrap();
        let observed = |step| &case["boundaries"].as_array().unwrap().iter().find(|boundary| boundary["step"] == step).unwrap()["controls"]["sliders"]["L"];
        for part in ["handleRect", "fillRect"] {
            assert!(observed(0)[part].is_array());
            assert_ne!(observed(0)[part], observed(cancel_step - 1)[part], "{id} drag should move the {part}");
            assert_eq!(observed(0)[part], observed(cancel_step)[part], "{id} cancel should restore the {part}");
        }
    }
}

fn assert_ue_passed(report: &serde_json::Value) {
    let failures: Vec<_> = report["cases"].as_array().unwrap().iter().filter(|case| !case["errors"].as_array().unwrap().is_empty())
        .map(|case| (&case["id"], &case["errors"])).collect();
    assert_eq!(report["passed"], 15, "{failures:#?}");
    assert_eq!(report["failed"], 0);
}

#[test]
fn cmt_u08_and_u09_preserve_focus_and_commit_each_eligible_button_release() {
    let extra = r#"{
        "version": 1, "viewport": [2, 100, 50, 400, 200, 800, 400], "cases": [
            {"id":"CMT-U08-blank-first", "input":[["down",7,1,110,50],["down",9,1,180,50],["cancel",7,1],
                ["up",9,1,180,50],["down",9,2,180,50],["up",9,2,180,50]],
             "expect":[[2,"down","9.1","B","B"],[4,"up","9.1","B","B"],[4,"click","9.1","B","B"],
                [5,"down","9.2","B","B"],[6,"up","9.2","B","B"],[6,"click","9.2","B","B"]],
             "checks":[[1,"gameTouchEdges",[["7.1","Down"]]],[2,"gameTouchEdges",[]],[3,"gameTouchEdges",[["7.1","Cancel"]]],
                [3,"pressed","B",true],[4,"focused",null],[6,"focused","B"]]},
            {"id":"CMT-U09-two-releases", "input":[["down",7,1,180,50],["down",9,1,180,50],["up",7,1,180,50],["up",9,1,180,50]],
             "expect":[[1,"down","7.1","B","B"],[2,"down","9.1","B","B"],[3,"up","7.1","B","B"],[3,"click","7.1","B","B"],
                [4,"up","9.1","B","B"],[4,"click","9.1","B","B"]],
             "checks":[[3,"pressed","B",true],[4,"pressed","B",false]]}
        ]
    }"#;
    let result = verify_canvas_multi_touch_replay(extra).unwrap();
    let failures: Vec<_> = result.cases.iter().filter(|case| !case.errors.is_empty()).map(|case| (&case.id, &case.errors)).collect();
    assert_eq!(result.passed, 2, "{failures:#?}");
}

struct ScrollReplay {
    world: World,
    runtime: CanvasRuntime,
    view: CanvasView,
    input: CanvasTouchInput<u8>,
    step: u64,
    left: (Entity, Entity),
    right: (Entity, Entity),
}

impl ScrollReplay {
    fn new() -> Self {
        let mut world = World::new();
        let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 0.5, ..Default::default() })).id();
        let left = scroll(&mut world, root, 20.0);
        let right = scroll(&mut world, root, 300.0);
        let view = CanvasView::new(1, CanvasViewport::from_target(520, 260, 2.0), None);
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        runtime.layout_frame(&mut world, view);
        Self { world, runtime, view, input: CanvasTouchInput::default(), step: 0, left, right }
    }

    fn point(&self, button: Entity) -> [f32; 2] {
        self.runtime.frame().project_local(button, [60.0, -60.0]).unwrap()
    }

    fn touch(&mut self, raw_id: i128, phase: CanvasTouchPhase, position: Option<[f32; 2]>) -> me_ui_bridge::CanvasPointerEvent {
        self.step += 1;
        let key = CanvasTouchKey { window: 1, device: 0, raw_id };
        let edge = self.input.ingest(key, phase, position, self.step, Some(1)).unwrap();
        self.runtime.route_pointer_in_view(&mut self.world, self.view, edge.sample)
    }

    fn offset(&self, scroll: Entity) -> f32 { self.runtime.scroll_status(&self.world, scroll).unwrap().offset[1] }

    fn slider(&mut self, entity: Entity) {
        self.world.entity_mut(entity).remove::<UiButton>().insert(UiSlider { value: 0.5, ..Default::default() });
        self.runtime.layout_frame(&mut self.world, self.view);
    }

    fn value(&self, slider: Entity) -> f32 { self.world.get::<UiSlider>(slider).unwrap().value }
}

fn scroll(world: &mut World, root: Entity, x: f32) -> (Entity, Entity) {
    let rect = |x, y: f32, width, height| RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0],
        size_delta: [width, height], anchored_position: [x, -y], ..Default::default() };
    let view = world.spawn((ParentEntity(root), rect(x, 30.0, 200.0, 200.0), RectMask2D::default())).id();
    let content = world.spawn((ParentEntity(view), rect(0.0, 0.0, 200.0, 400.0))).id();
    let button = world.spawn((ParentEntity(content), rect(20.0, 140.0, 120.0, 120.0), UiButton::default(), UiImage::default())).id();
    world.entity_mut(view).insert(ScrollRect { content: Binding::bind(content), normalized_position: [0.0, 0.5], ..Default::default() });
    (view, button)
}

#[test]
fn cmt_u12_busy_scroll_requires_a_new_down_and_keeps_the_other_button_press() {
    use CanvasTouchPhase::{Cancel, Down, Move, Up};
    let mut replay = ScrollReplay::new();
    let (scroll, button) = replay.left;
    let [x, y] = replay.point(button);
    let first = replay.touch(7, Down, Some([x, y])).sample.pointer_id;
    let second = replay.touch(9, Down, Some([x, y])).sample.pointer_id;
    replay.touch(7, Move, Some([x, y + 20.0]));
    assert_eq!(replay.runtime.active_scroll_drag(first).unwrap().entity, scroll);
    assert_eq!(replay.runtime.selectable_visual_state(&replay.world, button), SelectableVisualState::Pressed);
    let committed = replay.offset(scroll);
    replay.touch(9, Move, Some([x, y + 30.0]));
    assert!(replay.runtime.active_scroll_drag(second).is_none());
    assert!(replay.runtime.pointer_suppressed(second));
    assert_ne!(replay.runtime.selectable_visual_state(&replay.world, button), SelectableVisualState::Pressed);
    replay.touch(7, Cancel, None);
    replay.touch(9, Move, Some([x, y + 40.0]));
    assert!(replay.touch(9, Up, Some([x, y + 40.0])).click.is_none());
    assert_eq!(replay.offset(scroll), committed);
    let fresh = replay.touch(9, Down, Some([x, y])).sample.pointer_id;
    replay.touch(9, Move, Some([x, y + 20.0]));
    assert_eq!(replay.runtime.active_scroll_drag(fresh).unwrap().entity, scroll);
    replay.touch(9, Up, Some([x, y + 20.0]));
    assert_eq!(replay.input.active_count(), 0);
}

#[test]
fn cmt_u13_cancel_keeps_the_committed_offset_and_other_scroll_motion() {
    use CanvasTouchPhase::{Cancel, Down, Move, Up};
    let mut replay = ScrollReplay::new();
    let (left, left_button) = replay.left;
    let (right, right_button) = replay.right;
    let [left_x, left_y] = replay.point(left_button);
    let [right_x, right_y] = replay.point(right_button);
    let initial_left = replay.offset(left);
    let initial_right = replay.offset(right);
    replay.touch(7, Down, Some([left_x, left_y]));
    let right_id = replay.touch(9, Down, Some([right_x, right_y])).sample.pointer_id;
    replay.touch(7, Move, Some([left_x, left_y + 20.0]));
    replay.touch(9, Move, Some([right_x, right_y + 20.0]));
    let committed_left = replay.offset(left);
    let committed_right = replay.offset(right);
    assert_ne!(committed_left, initial_left);
    assert_ne!(committed_right, initial_right);
    replay.touch(7, Cancel, None);
    for _ in 0..2 {
        replay.runtime.route_nav_input(&mut replay.world, &CanvasNavInput { unscaled_dt_sec: 1.0 / 60.0, ..Default::default() });
        replay.runtime.layout_frame(&mut replay.world, replay.view);
        assert_eq!(replay.offset(left), committed_left);
    }
    assert_eq!(replay.runtime.active_scroll_drag(right_id).unwrap().entity, right);
    replay.touch(9, Move, Some([right_x, right_y + 40.0]));
    assert_ne!(replay.offset(right), committed_right);
    replay.touch(9, Up, Some([right_x, right_y + 40.0]));
    assert!(replay.runtime.pointer_capture(right_id).is_none());
    assert_eq!(replay.input.active_count(), 0);
}

#[test]
fn cmt_u15_keyboard_navigation_keeps_focus_after_a_late_touch_release() {
    use CanvasTouchPhase::{Cancel, Down, Up};
    let mut replay = ScrollReplay::new();
    let (_, left) = replay.left;
    let (_, right) = replay.right;
    let point = replay.point(left);
    let tab = CanvasNavInput { keys_just_pressed: vec![KeyCode::Tab], ..Default::default() };
    assert_eq!(replay.runtime.route_nav_input(&mut replay.world, &tab).focused_entity, Some(left));
    replay.touch(7, Down, Some(point));
    assert_eq!(replay.runtime.route_nav_input(&mut replay.world, &tab).focused_entity, Some(right));
    assert_eq!(replay.touch(7, Up, Some(point)).click.unwrap().button, left);
    assert_eq!(replay.runtime.focused_entity(), Some(right));
    replay.runtime.route_nav_input(&mut replay.world, &CanvasNavInput::default());
    let enter_down = CanvasNavInput { keys_down: vec![KeyCode::Enter], keys_just_pressed: vec![KeyCode::Enter], ..Default::default() };
    assert!(replay.runtime.route_nav_input(&mut replay.world, &enter_down).clicks.is_empty());
    replay.touch(7, Down, Some(point));
    replay.touch(7, Cancel, None);
    assert_eq!(replay.runtime.selectable_visual_state(&replay.world, right), SelectableVisualState::Pressed);
    assert_eq!(replay.runtime.focused_entity(), Some(right));
    let enter_up = CanvasNavInput { keys_just_released: vec![KeyCode::Enter], ..Default::default() };
    let clicks = replay.runtime.route_nav_input(&mut replay.world, &enter_up).clicks;
    assert_eq!(clicks.iter().map(|click| click.button).collect::<Vec<_>>(), [right]);
    assert!(replay.runtime.route_nav_input(&mut replay.world, &enter_up).clicks.is_empty());
    let reverse_tab = CanvasNavInput { modifiers: Modifiers { shift: true, ..Default::default() }, ..tab };
    assert_eq!(replay.runtime.route_nav_input(&mut replay.world, &reverse_tab).focused_entity, Some(left));
}

#[test]
fn cmt_u11_cancel_restores_only_the_cancelled_slider() {
    use CanvasTouchPhase::{Cancel, Down, Move, Up};
    let mut replay = ScrollReplay::new();
    let (left_scroll, left) = replay.left;
    let (_, right) = replay.right;
    let root = replay.world.get::<ParentEntity>(left_scroll).unwrap().0;
    for (entity, x) in [(left, 40.0), (right, 320.0)] {
        replay.world.entity_mut(entity).insert((ParentEntity(root), RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0],
            pivot: [0.0, 1.0], size_delta: [120.0, 120.0], anchored_position: [x, -70.0], ..Default::default() }));
    }
    replay.slider(left);
    replay.slider(right);
    let [lx, ly] = replay.point(left);
    let [rx, ry] = replay.point(right);
    let left_id = replay.touch(7, Down, Some([lx, ly])).sample.pointer_id;
    let right_id = replay.touch(9, Down, Some([rx, ry])).sample.pointer_id;
    replay.touch(7, Move, Some([lx + 24.0, ly]));
    replay.touch(9, Move, Some([rx - 24.0, ry]));
    assert!(replay.value(left) > 0.5);
    let right_value = replay.value(right);
    assert!(right_value < 0.5);
    assert_eq!(replay.runtime.slider_writer(left), Some(left_id));
    assert_eq!(replay.runtime.slider_writer(right), Some(right_id));
    replay.touch(7, Cancel, None);
    assert_eq!(replay.value(left), 0.5);
    assert_eq!(replay.value(right), right_value);
    assert_eq!(replay.runtime.slider_writer(right), Some(right_id));
    replay.touch(9, Move, Some([rx - 36.0, ry]));
    let committed = replay.value(right);
    assert!(committed < right_value);
    replay.touch(9, Up, Some([rx - 36.0, ry]));
    assert_eq!(replay.value(right), committed);
    assert!(replay.runtime.slider_writer(right).is_none());
}

#[test]
fn cmt_u14_track_gesture_dispatches_to_only_one_axis_owner() {
    use CanvasTouchPhase::{Cancel, Down, Move, Up};
    let mut replay = ScrollReplay::new();
    let (scroll, slider) = replay.left;
    replay.slider(slider);
    let [x, y] = replay.point(slider);
    let start = replay.offset(scroll);
    let vertical = replay.touch(7, Down, Some([x + 12.0, y])).sample.pointer_id;
    assert_eq!(replay.value(slider), 0.5);
    assert_eq!(replay.runtime.selectable_visual_state(&replay.world, slider), SelectableVisualState::Pressed);
    replay.touch(7, Move, Some([x + 12.0, y + 4.0]));
    assert_eq!(replay.offset(scroll), start);
    replay.touch(7, Move, Some([x + 12.0, y + 24.0]));
    assert_eq!(replay.runtime.active_scroll_drag(vertical).unwrap().entity, scroll);
    assert_eq!(replay.value(slider), 0.5);
    assert_ne!(replay.runtime.selectable_visual_state(&replay.world, slider), SelectableVisualState::Pressed);
    replay.touch(7, Cancel, None);
    let after_vertical = replay.offset(scroll);
    assert_ne!(after_vertical, start);
    let [x, y] = replay.point(slider);
    replay.touch(9, Down, Some([x, y]));
    replay.touch(9, Move, Some([x + 24.0, y]));
    assert!(replay.value(slider) > 0.5);
    assert_eq!(replay.offset(scroll), after_vertical);
    replay.touch(9, Up, Some([x + 24.0, y]));
}
