//! Editor offscreen acceptance of the Canvas mask, scroll and input fixture.

#[path = "headless_canvas_controls/authoring.rs"]
mod authoring;
#[path = "headless_canvas_controls/variants.rs"]
mod variants;

use super::{Verification, VerifyResult, copy_fixture};
use crate::game_input::GameViewportMetrics;
use me_ecs::Entity;
use me_platform::{KeyCode, MouseButton};
use me_render::RenderPipelineAsset;
use me_scene::{CanvasBindingSlot, RectTransform, UiInputField, UiText};
use me_ui::UiRect;
use me_ui::pointer::{ButtonState, PointerAction};
use me_ui_bridge::{
    CanvasImeEvent, CanvasKeySample, CanvasPointerEvent, CanvasRuntime, CanvasScrollStatus,
    CanvasTextResult, CanvasWheelDelta, CanvasWheelResult, CanvasWheelSample,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

const PACK: &str = "assets/canvas-mask-scroll-input";
const SCENE: &str = "assets/canvas-mask-scroll-input/scenes/Main.mscene.ron";
const WIDE: [u32; 2] = [1280, 720];
const SMALL: [u32; 2] = [960, 540];
const INPUT: &str = "Name_InputField";
const SCROLL: &str = "Scroll_Root";
const CONTENT: &str = "Content";
const PRESS: PointerAction = PointerAction::Press(MouseButton::Left);
const RELEASE: PointerAction = PointerAction::Release(MouseButton::Left);

/// Call from the headless Canvas argument dispatcher before window creation.
pub(crate) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    copy_fixture(&std::env::current_dir()?.join(PACK), &project.join(PACK))?;
    let mut editor = Verification::new(&project)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    type Case = fn(&mut Controls, &Path) -> VerifyResult;
    let cases: &[(&str, &str, Case)] = &[
        ("C2/C5", "Canvas draw and hit, exact clip, decoration, legacy button", clip_and_legacy),
        ("C3", "Runtime padding expansion, contraction and empty-mask diagnostic", authoring::padding),
        ("C4", "Editor deletion and undo, stable binding, working scroll", authoring::reconnect),
        ("C6/C7", "Canvas wheel consumption and physical drag at both resolutions", scroll),
        ("C6/C7 nested", "Nested wheel axis routing and drag cancellation of a child input", variants::nested_input),
        ("C2/C8 visual commands", "Square caret and preedit underline, horizontal caret tracking", variants::text_geometry),
        ("C8/C9/C10/C11", "Canvas text, synthetic IME, candidate anchor and focus", text_input),
        ("SaveReopen", "Editor transactions, RON and scene archive round trip, four bindings and sidecar", authoring::reopen),
        ("PlayStop", "Editor Play/Stop snapshot and runtime state reset", play_stop),
    ];
    let mut results = Vec::<Value>::new();
    let mut failed = 0;
    let mut controls = Controls { editor, size: WIDE, time: 0 };
    for &(id, scope, run) in cases {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if controls.editor.state.is_playing { controls.editor.state.exit_play_mode(&mut controls.editor.app); }
            controls.editor.state.open_scene_document(Path::new(SCENE), &mut controls.editor.app)?;
            controls.resize(WIDE);
            run(&mut controls, &output)
        }));
        let error = match result {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error.to_string()),
            Err(error) => Some(error.downcast_ref::<String>().map(String::as_str)
                .or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("assertion failed").to_owned()),
        };
        failed += usize::from(error.is_some());
        results.push(json!({ "id": id, "scope": scope, "status": if error.is_some() { "FAIL" } else { "PASS" }, "error": error }));
    }
    let passed = results.len() - failed;
    let receipt = output.join("controls_report.json");
    fs::write(&receipt, serde_json::to_vec_pretty(&json!({
        "passed": passed, "failed": failed, "assertions": results,
        "pending": {
            "C1": "Editor creation menus, template and Add Component host",
            "C2": "Inspector and Scene decoration nodes, GPU thin-line visual review",
            "C3": "Inspector field and Scene gizmo/Alt handles",
            "C4": "Inspector presentation and recovery buttons",
            "C6": "Editor wheel host and Scene camera isolation",
            "C8": "Desktop appearance of the full input state matrix",
            "C9": "Editor shortcut isolation and third Escape releasing Game capture",
            "C10": "Editor panel focus transfer",
            "C12": "Desktop 880x640 / 200px narrow Inspector",
            "IME-01": "Windows native candidate position and DPI",
            "IME-02": "Windows native composition cancel",
            "IME-03": "Windows native CJK commit",
            "IME-04": "Windows native candidate and cross-panel focus",
            "IME-05": "Windows native letterbox and multiline candidate tracking"
        }
    }))?)?;
    println!("Canvas controls Editor: {passed} passed, {failed} failed; {}", receipt.display());
    if failed > 0 { return Err(format!("{failed} Canvas control cases failed; see {}", receipt.display()).into()); }
    Ok(())
}

struct Controls {
    editor: Verification,
    size: [u32; 2],
    time: u64,
}

impl Controls {
    fn world(&self) -> &me_ecs::World { &self.editor.app.world }
    fn runtime(&self) -> &CanvasRuntime { self.world().resource::<CanvasRuntime>() }
    fn entity(&mut self, name: &str) -> Entity { self.editor.entity(name) }
    fn slot(&self) -> UiRect { UiRect { x: 0.0, y: 0.0, width: self.size[0] as f32, height: self.size[1] as f32 } }
    fn step(&mut self) -> u64 { self.time += 1; self.time }

    fn resize(&mut self, size: [u32; 2]) {
        self.size = size;
        let slot = self.slot();
        self.editor.state.sync_game_slot(&mut self.editor.app, slot);
        assert_eq!(self.runtime().frame().view().unwrap().viewport.target_size, size);
    }

    fn play(&mut self) {
        self.editor.state.enter_play_mode(&mut self.editor.app);
        assert!(self.editor.state.is_playing);
        self.resize(self.size);
    }

    fn pointer(&mut self, position: [f32; 2], action: PointerAction) -> CanvasPointerEvent {
        let slot = self.slot();
        self.editor.state.route_game_pointer(&mut self.editor.app, slot, Some(position), action)
    }

    fn click(&mut self, position: [f32; 2]) -> CanvasPointerEvent {
        self.pointer(position, PRESS);
        self.pointer(position, RELEASE)
    }

    fn expect_click(&mut self, position: [f32; 2], name: &str, count: u32) {
        let entity = self.entity(name);
        let click = self.click(position).click.expect(name);
        assert_eq!((click.button, click.count), (entity, count), "{name} at {position:?}");
    }

    fn wheel(&mut self, position: [f32; 2], delta: [f32; 2]) -> CanvasWheelResult {
        let sample = CanvasWheelSample { position, delta: CanvasWheelDelta::Lines(delta), pointer_id: 0, shift: false, time: self.step() };
        self.editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| runtime.route_wheel(world, sample))
    }

    fn key(&mut self, key: KeyCode) -> CanvasTextResult {
        let sample = CanvasKeySample { key, modifiers: Default::default(), time: self.step() };
        self.editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| runtime.route_key(world, sample, None))
    }

    fn type_text(&mut self, text: &str) -> CanvasTextResult {
        let time = self.step();
        self.editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| runtime.route_text(world, text, time))
    }

    fn ime(&mut self, event: CanvasImeEvent<'_>) -> CanvasTextResult {
        let time = self.step();
        self.editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| runtime.route_ime(world, event, time))
    }

    fn focus_lost(&mut self) {
        self.editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| runtime.focus_lost(world));
    }

    fn capture(&mut self) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        let slot = self.slot();
        let image = self.editor.compositor.capture_game(&mut self.editor.app, &mut self.editor.state, slot)?;
        assert_eq!([image.width(), image.height()], self.size);
        Ok(image)
    }

    fn scroll_status(&mut self) -> CanvasScrollStatus {
        let scroll = self.entity(SCROLL);
        self.runtime().scroll_status(self.world(), scroll).expect("scroll geometry")
    }

    fn offset(&mut self) -> f32 {
        let content = self.entity(CONTENT);
        self.world().get::<RectTransform>(content).unwrap().anchored_position[1]
    }

    fn text(&mut self, name: &str) -> String {
        let entity = self.entity(name);
        self.world().get::<UiText>(entity).unwrap().text.clone()
    }

    fn value(&mut self) -> String {
        let entity = self.entity(INPUT);
        self.world().get::<UiInputField>(entity).unwrap().text.clone()
    }

    fn draws(&self, entity: Entity) -> bool {
        self.runtime().draw_commands(self.world(), |_, _, _| None).iter().any(|command| command.entity == entity)
    }
}

fn near(actual: f32, expected: f32) { assert!((actual - expected).abs() < 0.02, "expected {expected}, got {actual}"); }

fn pixel(image: &image::RgbaImage, point: [u32; 2], expected: [u8; 3]) {
    let actual = image.get_pixel(point[0], point[1]).0;
    assert_eq!(actual[..3], expected, "pixel {point:?}");
}

fn clip_and_legacy(controls: &mut Controls, _: &Path) -> VerifyResult {
    controls.play();
    let item = controls.entity("ItemBtn_0");
    let hidden = controls.entity("ItemBtn_3");
    let node = controls.runtime().frame().node(item).unwrap();
    let visible = node.clip.unwrap();
    for (actual, expected) in [visible.x, visible.y, visible.width, visible.height].into_iter().zip([70.0, 120.0, 420.0, 320.0]) {
        near(actual, expected);
    }
    assert_eq!(controls.runtime().frame().clips().chain(node.clip_chain).count(), 2);
    assert!(!controls.draws(hidden), "clipped list item had a draw command");
    let initial = controls.capture()?;
    pixel(&initial, [60, 160], [255, 0, 255]);
    pixel(&initial, [280, 500], [0, 255, 255]);
    controls.expect_click([60.0, 160.0], "Underlay_StripBtn", 1);
    assert_eq!(controls.runtime().click_count(item), 0);

    let label = controls.entity("ItemBtn_0::Label");
    controls.editor.app.world.get_mut::<UiText>(label).unwrap().raycast_target = true;
    controls.resize(WIDE);
    let hit = controls.runtime().frame().hit_test_detail([280.0, 160.0]).unwrap();
    assert_eq!((hit.entity, hit.button), (label, Some(item)));
    controls.expect_click([280.0, 160.0], "ItemBtn_0", 1);
    controls.expect_click([280.0, 500.0], "Outside_LegacyBtn", 1);
    assert_eq!((controls.text("Legacy_Echo").as_str(), controls.runtime().click_count(hidden)), ("Legacy:1", 0));
    Ok(())
}

fn scroll(controls: &mut Controls, _: &Path) -> VerifyResult {
    controls.play();
    let item = controls.entity("ItemBtn_2");
    let owner = controls.entity(SCROLL);
    let baseline = controls.offset();
    near(controls.scroll_status().overflow[1], 320.0);
    controls.pointer([280.0, 380.0], PRESS);
    assert_eq!(controls.runtime().button_state(item, true), ButtonState::Pressed);
    controls.pointer([280.0, 377.0], PointerAction::Move);
    assert!(controls.runtime().active_scroll_drag(0).is_none());
    near(controls.offset(), baseline);
    assert_eq!(controls.pointer([280.0, 377.0], RELEASE).click.unwrap().button, item);

    controls.pointer([280.0, 380.0], PRESS);
    assert!(controls.pointer([280.0, 374.0], PointerAction::Move).consumed);
    assert_eq!(controls.runtime().active_scroll_drag(0).unwrap().entity, owner);
    assert_ne!(controls.runtime().button_state(item, true), ButtonState::Pressed);
    near(controls.offset(), baseline + 6.0);
    controls.pointer([280.0, 220.0], PointerAction::Move);
    assert!(controls.pointer([280.0, 220.0], RELEASE).click.is_none());
    assert_eq!(controls.runtime().click_count(item), 1);
    near(controls.offset(), baseline + 160.0);
    near(controls.scroll_status().normalized_position[1], 0.5);
    pixel(&controls.capture()?, [280, 340], [0, 255, 0]);
    controls.expect_click([280.0, 360.0], "ItemBtn_3", 1);

    assert!(!controls.wheel([60.0, 160.0], [0.0, -1.0]).consumed, "clipped edge consumed wheel");
    let wheel = controls.wheel([280.0, 300.0], [0.0, -10.0]);
    assert!(wheel.consumed && wheel.layout_changed);
    near(wheel.scroll.unwrap().normalized_position[1], 0.0);
    near(controls.offset(), baseline + 320.0);
    controls.resize(SMALL);
    near(controls.scroll_status().normalized_position[1], 0.0);
    pixel(&controls.capture()?, [210, 135], [0, 255, 0]);
    controls.expect_click([210.0, 150.0], "ItemBtn_3", 2);

    controls.pointer([210.0, 150.0], PRESS);
    controls.pointer([210.0, 155.0], PointerAction::Move);
    assert!(controls.runtime().active_scroll_drag(0).is_none(), "5 physical px captured at 0.75x");
    controls.pointer([210.0, 156.0], PointerAction::Move);
    assert_eq!(controls.runtime().active_scroll_drag(0).unwrap().entity, owner);
    near(controls.offset(), baseline + 312.0);
    let release = controls.pointer([210.0, 541.0], RELEASE);
    assert!(release.consumed && release.click.is_none() && controls.runtime().active_scroll_drag(0).is_none());
    assert!(controls.offset().is_finite());

    controls.pointer([210.0, 122.0], PRESS);
    controls.pointer([210.0, 115.0], PointerAction::Move);
    assert!(controls.runtime().active_scroll_drag(0).is_some());
    controls.focus_lost();
    assert!(controls.runtime().active_scroll_drag(0).is_none());
    assert!(controls.pointer([210.0, 115.0], RELEASE).click.is_none());
    assert_eq!(controls.runtime().click_count(item), 1);
    Ok(())
}

fn text_input(controls: &mut Controls, _: &Path) -> VerifyResult {
    controls.play();
    let input = controls.entity(INPUT);
    let placeholder = controls.entity("Placeholder");
    assert_eq!(CanvasBindingSlot::InputPlaceholder.resolve(controls.world(), input), Ok(placeholder));
    assert!(controls.draws(placeholder), "initial placeholder");
    controls.click([700.0, 168.0]);
    assert_eq!(controls.runtime().focused_input(), Some(input));

    controls.ime(CanvasImeEvent::Preedit("ce'shi", Some((0, 6))));
    assert!(controls.runtime().input_is_composing());
    assert!(!controls.draws(placeholder), "preedit did not hide placeholder");
    assert_eq!((controls.value().as_str(), controls.text("Live_Echo").as_str()), ("", "Val:"));
    assert_eq!(controls.runtime().input_history(controls.world(), input).value_changed, 0);
    controls.ime(CanvasImeEvent::Preedit("", None));
    assert!(!controls.runtime().input_is_composing());
    assert_eq!(controls.runtime().focused_input(), Some(input));
    assert!(controls.value().is_empty());
    assert!(controls.type_text("Hero").value_changed);
    assert_eq!(controls.text("Live_Echo"), "Val:Hero");

    controls.ime(CanvasImeEvent::Preedit("zhang", Some((0, 5))));
    assert!(controls.key(KeyCode::Backspace).consumed);
    assert_eq!(controls.value(), "Hero");
    let before = controls.runtime().input_history(controls.world(), input);
    assert!(controls.ime(CanvasImeEvent::Commit("张三丰李四王五")).value_changed);
    let value = controls.value();
    assert_eq!(value, "Hero张三丰李");
    assert_eq!(value.chars().count(), 8);
    let history = controls.runtime().input_history(controls.world(), input);
    assert_eq!((history.value_changed, history.submitted), (before.value_changed + 1, 0));
    assert_eq!(controls.text("Live_Echo"), "Val:Hero张三丰李");
    assert_eq!(controls.text("Submit_Echo"), "Sub:");

    let wide_anchor = controls.runtime().ime_cursor_area(controls.world()).expect("720p IME anchor");
    controls.resize(SMALL);
    let small_anchor = controls.runtime().ime_cursor_area(controls.world()).expect("540p IME anchor");
    assert!(small_anchor.width > 0.0 && small_anchor.height > 0.0);
    // The caret is snapped to physical pixels separately in each target.
    assert!((small_anchor.x - wide_anchor.x * 0.75).abs() <= 1.0, "IME anchor X: {wide_anchor:?} -> {small_anchor:?}");
    assert!((small_anchor.y - wide_anchor.y * 0.75).abs() <= 1.0, "IME anchor Y: {wide_anchor:?} -> {small_anchor:?}");
    controls.resize(WIDE);
    assert!(controls.key(KeyCode::Enter).submitted);
    assert_eq!(controls.text("Submit_Echo"), "Sub:Hero张三丰李");
    assert!(controls.runtime().focused_input().is_none());

    controls.click([700.0, 168.0]);
    controls.key(KeyCode::End);
    controls.key(KeyCode::Backspace);
    controls.key(KeyCode::Backspace);
    assert_eq!(controls.value(), "Hero张三");
    assert!(controls.key(KeyCode::Escape).consumed);
    assert_eq!(controls.value(), "Hero张三丰李");
    assert!(controls.runtime().focused_input().is_none());
    assert_eq!(controls.runtime().input_history(controls.world(), input).submitted, 1);
    assert!(!controls.key(KeyCode::Escape).consumed);

    controls.click([700.0, 168.0]);
    controls.key(KeyCode::End);
    controls.key(KeyCode::Backspace);
    controls.key(KeyCode::Backspace);
    controls.ime(CanvasImeEvent::Preedit("wei", Some((0, 3))));
    let button = controls.entity("Confirm_Btn");
    let slot = controls.slot();
    controls.editor.state.focus_panel = crate::state::FocusPanel::Game;
    controls.editor.state.game_input.captured = true;
    controls.editor.state.game_input.pointer.extend([PRESS, RELEASE].map(|action| (action, Some([710.0, 258.0]), slot)));
    controls.editor.state.flush_game_pointer(&mut controls.editor.app);
    assert!(controls.runtime().focused_input().is_none());
    assert_eq!(controls.runtime().click_count(button), 1);
    assert!(!controls.runtime().input_is_composing());
    assert_eq!(controls.text("Confirm_Echo"), "Confirm:1");
    assert_eq!(controls.text("Live_Echo"), "Val:Hero张三");

    controls.resize(SMALL);
    controls.click([525.0, 126.0]);
    assert_eq!(controls.runtime().focused_input(), Some(input));
    controls.key(KeyCode::End);
    assert!(controls.ime(CanvasImeEvent::Commit("甲")).value_changed);
    controls.ime(CanvasImeEvent::Preedit("po", Some((0, 2))));
    controls.focus_lost();
    assert!(controls.runtime().focused_input().is_none() && !controls.runtime().input_is_composing());
    assert_eq!(controls.text("Live_Echo"), "Val:Hero张三甲");
    assert_eq!(controls.text("Submit_Echo"), "Sub:Hero张三丰李");
    Ok(())
}

fn play_stop(controls: &mut Controls, _: &Path) -> VerifyResult {
    let baseline = controls.offset();
    let input = controls.entity(INPUT);
    let content = controls.entity(CONTENT);
    let input_id = me_scene::scene_record_id(controls.world(), input).unwrap();
    let content_id = me_scene::scene_record_id(controls.world(), content).unwrap();
    assert!(!controls.editor.state.scene_dirty);
    controls.play();
    let confirm = controls.entity("Confirm_Btn");
    controls.editor.app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
        assert!(canvas.set_input_focus(world, Some(input)));
        assert!(!canvas.set_input_focus(world, Some(confirm)));
        assert_eq!(canvas.focused_input(), Some(input));
        assert!(canvas.set_input_focus(world, None));
        assert!(canvas.focused_input().is_none());
    });
    assert!(controls.wheel([280.0, 160.0], [0.0, -4.0]).consumed);
    assert_ne!(controls.offset(), baseline);
    controls.click([700.0, 168.0]);
    assert!(controls.type_text("试玩").value_changed);
    controls.editor.state.exit_play_mode(&mut controls.editor.app);
    controls.resize(WIDE);
    assert!(!controls.editor.state.is_playing && !controls.editor.state.scene_dirty);
    assert!(controls.value().is_empty());
    let input = controls.entity(INPUT);
    let content = controls.entity(CONTENT);
    assert_eq!(me_scene::scene_record_id(controls.world(), input), Some(input_id));
    assert_eq!(me_scene::scene_record_id(controls.world(), content), Some(content_id));
    assert_eq!(controls.scroll_status().content, content);
    assert_eq!(controls.text("Live_Echo"), "Val:");
    near(controls.scroll_status().normalized_position[1], 1.0);
    near(controls.offset(), baseline);
    let placeholder = controls.entity("Placeholder");
    assert!(controls.draws(placeholder));
    assert!(controls.runtime().focused_input().is_none());
    Ok(())
}
