//! Standard-controls replay through Game input and transient lifecycle assertions.

use super::{DROPDOWNS, MASKED, SMALL, UNDER, Verification, VerifyResult, WIDE, fixture_logs, open, runtime};
use crate::game_input::GameInputState;
use crate::keyboard::EditorKeyInput;
use crate::state::FocusPanel;
use me_base::Vec2;
use me_platform::{GamepadButton, GamepadId, GamepadState, KeyCode, Modifiers};
use me_scene::{RectTransform, RuntimeCanvasEntityBinding, SceneActive, SceneName, ScrollRect, TransactionLog, UiDropdown, UiSlider, capture_scene_document};
use me_script::{CanvasControlCommand, ScriptHostAdapter};
use me_ui::{SelectableVisualState, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::canvas_replay::{CanvasEvent, KeyPhase, load_event_script};
use me_ui_bridge::{CanvasWheelDelta, PointerAction};
use std::path::Path;
use winit::{event::MouseScrollDelta, keyboard::KeyCode as NativeKey};

pub(super) struct Replay {
    size: [u32; 2],
    tree: UiTree,
    pad: GamepadState,
}

impl Replay {
    pub(super) fn play(editor: &mut Verification, size: [u32; 2]) -> Self {
        editor.state.enter_play_mode(&mut editor.app);
        editor.state.game_window_focus(&mut editor.app, true);
        editor.state.focus_panel = FocusPanel::Game;
        editor.state.game_input.captured = true;
        let mut replay = Self { size, tree: UiTree::new(), pad: GamepadState::default() };
        replay.resize(editor, size);
        replay
    }

    fn slot(&self) -> UiRect { UiRect { x: 0.0, y: 0.0, width: self.size[0] as f32, height: self.size[1] as f32 } }

    fn resize(&mut self, editor: &mut Verification, size: [u32; 2]) {
        self.size = size;
        let [width, height] = size.map(|v| v as f32);
        self.tree = UiTree::new();
        let root = self.tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
            UiStyle { width: Some(width), height: Some(height), corner_radius: 0.0, ..Default::default() });
        self.tree.set_root(root);
        self.tree.compute_layout(width, height);
        editor.state.sync_game_slot(&mut editor.app, self.slot());
    }

    pub(super) fn frame(&mut self, editor: &mut Verification, events: Vec<CanvasEvent>) -> VerifyResult {
        self.pad.begin_frame();
        let mut dt = 0.0;
        let mut check_wheel = false;
        let mut check_cancel = false;
        for event in events {
            match event {
                CanvasEvent::Resize(w, h) => self.resize(editor, [w, h]),
                CanvasEvent::Pointer(action, Some(position)) => { editor.state.game_pointer(&self.tree, position, action); }
                CanvasEvent::Wheel { position, delta: CanvasWheelDelta::Lines([x, y]), shift } => {
                    check_wheel = popup(editor).is_some();
                    assert!(editor.state.game_wheel(&self.tree, position, MouseScrollDelta::LineDelta(x, y), shift, &mut editor.app));
                }
                CanvasEvent::Key { key, phase, modifiers } => {
                    check_cancel = key == KeyCode::Escape && popup(editor).is_some();
                    let code = Some(native_key(key)?);
                    let mut edge = |pressed, repeat| {
                        editor.controls.route_captured_game_key(EditorKeyInput { code, pressed, repeat, text: None }, modifiers, &mut editor.state, &mut editor.app);
                    };
                    match phase {
                        KeyPhase::Tap => { edge(true, false); edge(false, false); }
                        KeyPhase::Down => edge(true, false),
                        KeyPhase::Repeat => edge(true, true),
                        KeyPhase::Up => edge(false, false),
                    }
                }
                CanvasEvent::GamepadButton(button, down) => {
                    check_cancel = button == GamepadButton::East && down && popup(editor).is_some();
                    let mut pressed = self.pad.pressed;
                    if down { pressed.insert(button); } else { pressed.remove(button); }
                    self.pad.update(pressed, self.pad.left_stick);
                }
                CanvasEvent::GamepadStick(axes) => self.pad.update(self.pad.pressed, axes.into()),
                CanvasEvent::StepMs(ms) => dt += ms as f32 * 0.001,
                CanvasEvent::FocusLost => editor.state.game_window_focus(&mut editor.app, false),
                _ => return Err("unsupported standard-controls fixture event".into()),
            }
        }
        editor.state.flush_game_input_frame(&mut editor.app, dt, &[(GamepadId(0), self.pad)], None);
        let input = editor.app.world.resource::<GameInputState>();
        if check_wheel { assert_eq!(input.0.scroll_delta, Vec2::ZERO, "popup wheel leaked to Game"); }
        if check_cancel {
            assert!(editor.state.game_input.captured, "popup cancel dropped Game capture");
            assert!(!input.0.is_key_just_pressed(KeyCode::Escape), "popup Escape leaked to Game");
            assert!(input.1.iter().all(|(_, pad)| !pad.just_pressed.contains(GamepadButton::East)), "popup East leaked to Game");
        }
        if editor.state.game_live() && self.size.into_iter().all(|axis| axis > 0) {
            let dt = editor.app.world.resource::<me_app::Time>().fixed_dt;
            editor.app.tick(dt);
        }
        editor.state.sync_game_slot(&mut editor.app, self.slot());
        Ok(())
    }

    fn click(&mut self, editor: &mut Verification, point: [f32; 2]) -> VerifyResult {
        for down in [true, false] { self.frame(editor, vec![CanvasEvent::left(Some(point), down)])?; }
        Ok(())
    }

    fn key(&mut self, editor: &mut Verification, key: KeyCode, shift: bool) -> VerifyResult {
        self.frame(editor, vec![CanvasEvent::Key { key, phase: KeyPhase::Tap, modifiers: Modifiers { shift, ..Default::default() } }])
    }

    pub(super) fn capture(&self, editor: &mut Verification) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        editor.compositor.capture_game(&mut editor.app, &mut editor.state, self.slot())
    }
}

fn native_key(key: KeyCode) -> Result<NativeKey, Box<dyn std::error::Error>> {
    Ok(match key {
        KeyCode::Tab => NativeKey::Tab,
        KeyCode::Enter => NativeKey::Enter,
        KeyCode::Space => NativeKey::Space,
        KeyCode::Escape => NativeKey::Escape,
        KeyCode::ArrowUp => NativeKey::ArrowUp,
        KeyCode::ArrowDown => NativeKey::ArrowDown,
        KeyCode::ArrowLeft => NativeKey::ArrowLeft,
        KeyCode::ArrowRight => NativeKey::ArrowRight,
        _ => return Err(format!("unsupported standard-controls key {key:?}").into()),
    })
}

pub(super) fn popup(editor: &Verification) -> Option<(usize, String, usize, usize, f64)> {
    runtime(editor).open_dropdown().map(|popup| {
        let name = &editor.app.world.get::<SceneName>(popup.host.entity).unwrap().0;
        let owner = DROPDOWNS.iter().position(|&candidate| candidate == name).expect("unexpected dropdown fixture owner");
        (owner, format!("{:?}", popup.layout.placement), popup.layout.visible_items(popup.scroll_offset).len(),
            popup.highlighted_index.unwrap_or(usize::MAX), popup.scroll_offset)
    })
}

pub(super) fn host_geometry(editor: &mut Verification, size: [u32; 2]) {
    for (name, bounds) in [
        ("Volume_Slider", [80.0, 100.0, 380.0, 132.0]), ("Degenerate_Slider", [80.0, 180.0, 380.0, 212.0]),
        ("VerticalMix_Slider", [420.0, 100.0, 452.0, 300.0]), ("Toggle_Low", [80.0, 340.0, 300.0, 372.0]),
        ("Toggle_Med", [80.0, 384.0, 300.0, 416.0]), ("Toggle_High", [80.0, 428.0, 300.0, 460.0]),
        ("Mute_Toggle", [80.0, 496.0, 300.0, 528.0]), ("Header_Mask", [600.0, 80.0, 860.0, 152.0]),
        (MASKED, [600.0, 104.0, 860.0, 144.0]), (UNDER, [600.0, 180.0, 960.0, 260.0]),
        ("Empty_Dropdown", [80.0, 560.0, 340.0, 600.0]), ("Disabled_Slider", [80.0, 612.0, 340.0, 644.0]),
        ("Disabled_Dropdown", [356.0, 640.0, 580.0, 680.0]), (DROPDOWNS[3], [600.0, 640.0, 860.0, 680.0]),
    ] {
        let entity = editor.entity(name);
        let rect = runtime(editor).frame().clipped_screen_rect(entity).unwrap_or_else(|| panic!("missing {name} rect"));
        let actual = [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height];
        let expected = bounds.map(|value| value * size[0] as f32 / 1280.0);
        assert!(actual.into_iter().zip(expected).all(|(actual, expected)| (actual - expected).abs() <= 0.01), "{name} {size:?} rect: expected {expected:?}, got {actual:?}");
    }
    let header = editor.entity("Header_Mask");
    assert!(editor.app.world.get::<me_scene::RectMask2D>(header).is_some(), "fixture lost its authored RectMask2D");
}

pub(super) fn popup_geometry(editor: &Verification, size: [u32; 2], step: usize) {
    let runtime = runtime(editor);
    let opened = runtime.open_dropdown().expect("popup geometry");
    let rect = opened.layout.popup;
    let frame = runtime.frame();
    let canvas = opened.host.canvas;
    let [left, top] = frame.project_plane(canvas, [rect.min[0], rect.max[1]]).unwrap();
    let [right, bottom] = frame.project_plane(canvas, [rect.max[0], rect.min[1]]).unwrap();
    let bounds = if step == 17 { [600.0, 144.0, 860.0, 280.0] } else { [600.0, 504.0, 860.0, 640.0] };
    let expected = bounds.map(|v| v * size[0] as f32 / 1280.0);
    for (actual, expected) in [left, top, right, bottom].into_iter().zip(expected) {
        assert!((actual - expected).abs() <= 0.01, "{size:?} step {step} popup bounds: expected {expected}, got {actual}");
    }
}

pub(super) fn pixels(before: &image::RgbaImage, after: &image::RgbaImage, size: [u32; 2], step: usize) {
    assert_eq!(before.dimensions(), (size[0], size[1]));
    assert_eq!(after.dimensions(), before.dimensions());
    let sample = |image: &image::RgbaImage, [x, y]: [u32; 2]| image.get_pixel(x * size[0] / 1280, y * size[1] / 720).0;
    let points = if step == 17 { [[820, 160], [820, 220], [820, 270]] } else { [[820, 512], [820, 575], [820, 626]] };
    for point in points {
        let a = sample(before, point);
        let b = sample(after, point);
        assert!(a[..3].iter().zip(&b[..3]).map(|(a, b)| u32::from(a.abs_diff(*b))).sum::<u32>() >= 12,
            "step {step} popup pixel at {point:?} remained unchanged: {a:?} -> {b:?}");
        assert!(b[0] < b[1] && b[1] < b[2], "step {step} popup fill at {point:?}: {b:?}");
    }
    for point in if step == 17 { [[910, 220], [820, 286]] } else { [[870, 580], [820, 688]] } {
        assert_eq!(sample(before, point), sample(after, point), "step {step} changed outside-popup pixel {point:?}");
    }
}

fn start(editor: &mut Verification) -> Result<Replay, Box<dyn std::error::Error>> {
    if editor.state.is_playing { editor.state.exit_play_mode(&mut editor.app); }
    open(editor)?;
    Ok(Replay::play(editor, WIDE))
}

fn enabled_popup(editor: &mut Verification, replay: &mut Replay) -> VerifyResult {
    replay.click(editor, [730.0, 124.0])?;
    assert_eq!(popup(editor), Some((0, "Below".into(), 4, 0, 0.0)));
    Ok(())
}

fn expect_closed(editor: &mut Verification, suffix: usize, id: &str) {
    assert!(popup(editor).is_none(), "{id} popup remained open");
    let logs = fixture_logs(editor);
    assert_eq!(&logs[suffix..], &[r#"Canvas popup: entity="Masked_Dropdown" state=Closed visible_items=0 scroll=0.0"#], "{id} Closed receipt and no value changes");
}

fn under(editor: &mut Verification, replay: &mut Replay) -> VerifyResult {
    let button = editor.entity(UNDER);
    replay.click(editor, [910.0, 220.0])?;
    assert_eq!(runtime(editor).click_count(button), 1, "underlying button still blocked");
    Ok(())
}

pub(super) fn exits(editor: &mut Verification, fixture: &Path) -> VerifyResult {
    // E01/E03/E04/E07 are also asserted at every boundary of the fixed 33-step sequence.
    for (id, action) in [("E02 confirm current", KeyCode::Enter), ("E05 Escape", KeyCode::Escape), ("E06 Tab", KeyCode::Tab), ("E06 ShiftTab", KeyCode::Tab)] {
        let mut replay = start(editor)?;
        enabled_popup(editor, &mut replay)?;
        let suffix = fixture_logs(editor).len();
        replay.key(editor, action, id.ends_with("ShiftTab"))?;
        expect_closed(editor, suffix, id);
        // The shared Tab order uses screen reading order, including the controls beside the mask.
        let expected = match id { "E06 Tab" => "Degenerate_Slider", "E06 ShiftTab" => "VerticalMix_Slider", _ => MASKED };
        assert_focus(editor, expected);
    }
    for (id, edit) in [("disable", 0), ("inactive host", 1), ("inactive ancestor", 2), ("delete", 3), ("clear options", 4)] {
        let mut replay = start(editor)?;
        enabled_popup(editor, &mut replay)?;
        let host = editor.entity(MASKED);
        let parent = editor.entity("Header_Mask");
        let suffix = fixture_logs(editor).len();
        match edit {
            0 => editor.app.world.get_mut::<UiDropdown>(host).unwrap().interactable = false,
            1 => { editor.app.world.entity_mut(host).insert(SceneActive(false)); }
            2 => { editor.app.world.entity_mut(parent).insert(SceneActive(false)); }
            3 => { assert!(editor.app.world.despawn(host)); }
            4 => {
                let changes = me_scene::SceneScriptHost.apply_canvas_control(&mut editor.app.world, host, CanvasControlCommand::SetDropdownOptions(vec![]));
                assert!(changes.is_empty(), "E08 replacing options must be silent");
            }
            _ => unreachable!(),
        }
        replay.frame(editor, vec![])?;
        expect_closed(editor, suffix, &format!("E08 {id}"));
        if edit != 4 { assert_ne!(runtime(editor).focused_entity(), Some(host), "E08 {id} focus recovery"); }
        else { assert_eq!(editor.app.world.get::<UiDropdown>(host).unwrap().value, -1, "E08 cleared options value"); }
        under(editor, &mut replay)?;
    }

    let mut replay = start(editor)?;
    let viewport = editor.entity("Header_Mask");
    let host = editor.entity(MASKED);
    // Add a scrollable parent in the E09 variant while keeping the fixed fixture intact.
    let content = editor.app.world.spawn((SceneName("E09_Content".into()), RectTransform {
        anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0],
        size_delta: [260.0, 240.0], ..Default::default()
    }, me_ecs::LocalTransform::default())).id();
    editor.app.world.entity_mut(content).insert(me_ecs::ParentEntity(viewport));
    editor.app.world.entity_mut(host).insert(me_ecs::ParentEntity(content));
    editor.app.world.entity_mut(viewport).insert(ScrollRect { viewport: RuntimeCanvasEntityBinding::bind(viewport),
        content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() });
    editor.app.tick_edit_only();
    replay.frame(editor, vec![])?;
    enabled_popup(editor, &mut replay)?;
    let suffix = fixture_logs(editor).len();
    editor.app.world.get_mut::<RectTransform>(content).unwrap().anchored_position[1] += 168.0;
    replay.frame(editor, vec![])?;
    assert!(runtime(editor).frame().clipped_screen_rect(host).is_none(), "E09 host escaped ScrollRect clip");
    expect_closed(editor, suffix, "E09 ScrollRect full clip");
    under(editor, &mut replay)?;

    let mut replay = start(editor)?;
    let frames = load_event_script(&fixture.join("events-resize.ron"))?;
    for (index, events) in frames.into_iter().enumerate() {
        let suffix = fixture_logs(editor).len();
        replay.frame(editor, events)?;
        match index {
            2 => {
                assert_eq!(popup(editor).map(|state| state.0), Some(0), "E09 nonzero resize closed dropdown");
                let host = editor.entity(MASKED);
                let rect = runtime(editor).frame().clipped_screen_rect(host).unwrap();
                assert!([rect.x, rect.y, rect.width, rect.height].into_iter().zip([450.0, 78.0, 195.0, 30.0])
                    .all(|(actual, expected)| (actual - expected).abs() <= 0.01), "E09 0.75 reprojection: {rect:?}");
            }
            4 => {
                let host = editor.entity(MASKED);
                assert_eq!(editor.app.world.get::<UiDropdown>(host).unwrap().value, 1, "E09 reprojected item was not clickable");
            }
            7 => expect_closed(editor, suffix, "E09 zero-size resize"),
            _ => {}
        }
    }
    let button = editor.entity(UNDER);
    assert_eq!(runtime(editor).click_count(button), 1, "E09 restore nonzero did not unblock underlying button");
    assert_eq!(replay.size, SMALL);

    let mut replay = start(editor)?;
    enabled_popup(editor, &mut replay)?;
    let suffix = fixture_logs(editor).len();
    replay.frame(editor, vec![CanvasEvent::FocusLost])?;
    expect_closed(editor, suffix, "E10 window focus loss");
    assert!(!editor.state.game_input.captured);
    editor.state.game_window_focus(&mut editor.app, true);
    under(editor, &mut replay)?;
    Ok(())
}

fn assert_focus(editor: &mut Verification, name: &str) {
    let entity = editor.entity(name);
    assert_eq!(runtime(editor).focused_entity(), Some(entity), "expected focus on {name}");
}

pub(super) fn stop(editor: &mut Verification) -> VerifyResult {
    editor.state.exit_play_mode(&mut editor.app);
    open(editor)?;
    let before = capture_scene_document(&mut editor.app.world, "");
    let undo = editor.app.world.resource::<TransactionLog>().undo_labels();
    let mut replay = Replay::play(editor, WIDE);
    enabled_popup(editor, &mut replay)?;
    let paused = popup(editor);
    let before_pause = replay.capture(editor)?;
    editor.state.toggle_pause();
    replay.frame(editor, vec![])?;
    replay.key(editor, KeyCode::Enter, false)?;
    assert_eq!(popup(editor), paused, "E10 Pause changed popup");
    assert_eq!(replay.capture(editor)?, before_pause, "E10 Pause changed the Game pixels");
    editor.state.toggle_pause();
    replay.frame(editor, vec![])?;
    use crate::tool_state::frame_debugger_actions::{Status, Target};
    editor.state.tools.frame_dbg.target = Target::Game;
    editor.state.tools.frame_dbg.status = Status::Frozen;
    replay.key(editor, KeyCode::Enter, false)?;
    assert_eq!(popup(editor), paused, "E10 frozen Game changed popup");
    editor.state.tools.frame_dbg.status = Status::Disabled;
    replay.frame(editor, vec![])?;
    replay.click(editor, [910.0, 220.0])?;

    replay.frame(editor, vec![CanvasEvent::left(Some([230.0, 116.0]), true)])?;
    replay.frame(editor, vec![CanvasEvent::Pointer(PointerAction::Move, Some([343.0, 116.0]))])?;
    let slider = editor.entity("Volume_Slider");
    assert_eq!(editor.app.world.get::<UiSlider>(slider).unwrap().value, 88.0);
    assert_eq!(runtime(editor).selectable_visual_state(&editor.app.world, slider), SelectableVisualState::Pressed);
    for _ in 0..2 { replay.key(editor, KeyCode::Tab, false)?; }
    assert_focus(editor, MASKED);
    replay.key(editor, KeyCode::Enter, false)?;
    assert!(popup(editor).is_some(), "E10 popup missing before Stop");
    assert_eq!(runtime(editor).selectable_visual_state(&editor.app.world, slider), SelectableVisualState::Pressed, "E10 drag lost before Stop");
    let suffix = fixture_logs(editor).len();
    editor.state.exit_play_mode(&mut editor.app);
    expect_closed(editor, suffix, "E10 Stop");
    assert!(runtime(editor).focused_entity().is_none());
    assert!(!editor.state.game_input.captured && !editor.state.scene_dirty);
    assert_eq!(capture_scene_document(&mut editor.app.world, ""), before, "E10 Stop snapshot");
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_labels(), undo, "E10 Stop history");
    Ok(())
}

pub(super) fn legacy(editor: &mut Verification) -> VerifyResult {
    editor.state.open_scene_document(Path::new(crate::scene_document::CANVAS_SAMPLE), &mut editor.app)?;
    let mut replay = Replay::play(editor, WIDE);
    let button = editor.entity(super::super::BUTTON);
    let rect = runtime(editor).frame().clipped_screen_rect(button).expect("legacy Canvas MVP button rect");
    replay.click(editor, [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5])?;
    assert_eq!(runtime(editor).click_count(button), 1, "legacy Canvas MVP click");
    editor.state.exit_play_mode(&mut editor.app);
    Ok(())
}
