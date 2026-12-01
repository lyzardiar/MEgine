//! Offscreen acceptance of Animator 2D through the Editor's normal input and game view.

use super::{Verification, VerifyResult, capture_game, click, cmd, copy_fixture, layout, open, press, select, step_count, tabs};
use crate::{controls_ctx::{find_named_rect, hover_name}, inspector_anim2d, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParamValue};
use me_render::SpriteRenderer;
use me_scene::{RectTransform, TransactionLog, UiImage, animation_2d::AnimationRuntime2D};
use me_ui::{DockNode, SplitAxis, UiTree, WidgetKind};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

#[path = "headless_anim2d_blend/narrow.rs"]
mod narrow;

const PACK: &str = "assets/animator-blend-2d";
const OLD: &str = "assets/sprite-canvas-animation";
const INTERRUPT_CONTROLLER: &str = "assets/animator-blend-2d/Animations/BlendInterrupt.controller.ron";

#[derive(Deserialize)]
struct Case {
    #[serde(default)]
    events: Vec<Event>,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
struct Event { frame: u64, owner: String, parameter: String, value: Option<bool> }

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Sample {
    frame: u64,
    state: String,
    tick: f64,
    transition: Option<(usize, f32)>,
    #[serde(default)]
    sprite_slice: Option<u32>,
    #[serde(default)]
    sprite: Option<[f32; 4]>,
    #[serde(default)]
    image_slice: Option<u32>,
    image: [f32; 4],
    pos: [f32; 2],
    #[serde(default)]
    queued: bool,
}

pub(super) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-animator-blend-2d") else { return false };
    assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-animator-blend-2d requires --nographics");
    let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("output directory required");
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("animator-blend-acceptance".into()).stack_size(8 * 1024 * 1024);
        let job = worker.spawn_scoped(scope, || verify(Path::new(output)).expect("Animator Blend 2D verification")).expect("start verification");
        if let Err(payload) = job.join() { std::panic::resume_unwind(payload); }
    });
    true
}

fn scene_path(project: &Path, case: &str) -> PathBuf {
    match case {
        "Animator" => project.join(OLD).join("scenes/Animator.mscene.ron"),
        "Locked" => project.join(PACK).join("scenes/BlendInterrupt.mscene.ron"),
        _ => project.join(PACK).join(format!("scenes/{case}.mscene.ron")),
    }
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    let locked = output.join("locked-project");
    let authoring = output.join("authoring-project");
    let cwd = std::env::current_dir()?;
    for pack in [PACK, OLD] { copy_fixture(&cwd.join(pack), &project.join(pack))?; }
    copy_fixture(&cwd.join(PACK), &locked.join(PACK))?;
    copy_fixture(&cwd.join(PACK), &authoring.join(PACK))?;
    let lock_path = locked.join(INTERRUPT_CONTROLLER);
    let controller = fs::read_to_string(&lock_path)?;
    let first = "discrete_switch_weight: 0.5, interruptible: true";
    assert!(controller.contains(first), "expected interruptible T0");
    fs::write(&lock_path, controller.replacen(first, "discrete_switch_weight: 0.5, interruptible: false", 1))?;
    for root in [&project, &locked] { me_asset::bake_sprite_atlases(root, false)?; }
    let truth: BTreeMap<String, Case> = serde_json::from_slice(&fs::read(cwd.join(PACK).join("truth.json"))?)?;
    let mut editor = Verification::with_dimensions(&project, [1600, 900])?;
    println!("AB Editor GPU {}", crate::gpu_label(&editor.gpu));
    let mut status = BTreeMap::new();
    for name in ["BlendDual", "BlendInterrupt", "Locked", "Animator"] {
        let root = if name == "Locked" { &locked } else { &project };
        let passed = check(name, || {
            let mut run = Verification::with_gpu(root, [1600, 900], editor.gpu.clone());
            playback(&mut run, root, &output, name, &truth[name])
        });
        status.insert(name, passed);
    }
    for (id, run) in [
        ("AB-01", graph as fn(&mut Verification, &Path) -> VerifyResult),
        ("AB-02", duration),
        ("AB-03", preview),
        ("AB-07", restore),
        ("AB-08-ui", legacy),
        ("AB-09", narrow::verify),
    ] {
        let passed = check(id, || {
            let root = if matches!(id, "AB-01" | "AB-02") { &authoring } else { &project };
            editor = Verification::with_gpu(root, [1600, 900], editor.gpu.clone());
            run(&mut editor, root)
        });
        status.insert(id, passed);
    }
    fs::write(output.join("checks.json"), serde_json::to_vec_pretty(&status)?)?;
    if status.values().any(|&passed| !passed) { return Err("one or more AB Editor checks failed; see checks.json and Editor log".into()); }
    Ok(())
}

fn check(name: &str, run: impl FnOnce() -> VerifyResult) -> bool {
    let passed = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(Ok(())) => true,
        Ok(Err(err)) => { eprintln!("{name}: {err}"); false }
        Err(_) => false,
    };
    println!("AB Editor {name} {}", if passed { "PASS" } else { "FAIL" });
    passed
}

fn playback(editor: &mut Verification, project: &Path, output: &Path, name: &str, case: &Case) -> VerifyResult {
    layout(editor, "animator", "timeline", 310.0);
    open(editor, &scene_path(project, name))?;
    click(editor, "PlayButton");
    click(editor, "PauseButton");
    let mut actual = Vec::new();
    for target in &case.samples {
        while step_count(editor) < target.frame {
            let frame = step_count(editor) + 1;
            for event in case.events.iter().filter(|event| event.frame == frame) {
                let owner = editor.entity(&event.owner);
                let mut runtime = editor.app.world.resource_mut::<AnimationRuntime2D>();
                let ctrl = runtime.animator_mut(owner).expect("live Animator for fixed-step event");
                if let Some(value) = event.value { ctrl.set_bool(&event.parameter, value); } else { ctrl.fire_trigger(&event.parameter); }
            }
            cmd(editor, "StepButton");
            assert_eq!(step_count(editor), frame, "{name}: StepButton must advance one fixed step");
        }
        let sample = read_sample(editor, name);
        let image = capture_game(editor)?;
        image.save(output.join(format!("{name}-f{}.png", target.frame)))?;
        for _ in 0..3 { editor.app.tick_edit_only(); }
        assert_eq!(read_sample(editor, name), sample, "{name} F{} paused refresh drift", target.frame);
        actual.push(sample);
    }
    click(editor, "StopButton");
    fs::write(output.join(format!("{name}.json")), serde_json::to_vec_pretty(&actual)?)?;
    for (sample, expected) in actual.iter().zip(&case.samples) { assert_sample(name, sample, expected); }
    Ok(())
}

fn read_sample(editor: &mut Verification, name: &str) -> Sample {
    let owner = editor.entity("Animation");
    let (sprite, panel) = match name {
        "Animator" => (Some(editor.entity("Sprite")), editor.entity("Panel")),
        "BlendDual" => (Some(editor.entity("WorldSprite")), editor.entity("HudCard")),
        _ => (None, editor.entity("HudCard")),
    };
    let world = &mut editor.app.world;
    let sprite = sprite.and_then(|entity| world.get::<SpriteRenderer>(entity)).map(|sprite| (sprite.sprite_slice_id, sprite.color));
    let image = world.get::<UiImage>(panel).unwrap();
    let (image_slice, image) = (image.sprite_slice_id, image.color);
    let pos = world.get::<RectTransform>(panel).unwrap().anchored_position;
    let mut runtime = world.resource_mut::<AnimationRuntime2D>();
    let frame = runtime.steps();
    let sample = runtime.frame(owner).expect("frame from live AnimationRuntime2D").clone();
    let ctrl = runtime.animator_mut(owner).expect("live controller");
    Sample { frame, state: sample.state.unwrap(), tick: sample.tick.unwrap(), transition: ctrl.active_transition,
        sprite: sprite.map(|(_, color)| color), sprite_slice: sprite.map(|(slice, _)| slice),
        image_slice: matches!(name, "Locked" | "BlendInterrupt").then_some(image_slice), image, pos,
        queued: ctrl.parameters.iter().any(|param| param.name == "DoCancel" && param.value == AnimatorParamValue::Trigger(true)) }
}

fn assert_sample(name: &str, got: &Sample, expected: &Sample) {
    let close = |a: f32, b: f32| (a - b).abs() < 1e-5;
    let transition_ok = match (got.transition, expected.transition) {
        (Some((i, a)), Some((j, b))) => i == j && close(a, b),
        (None, None) => true,
        _ => false,
    };
    let sprite_ok = match (got.sprite, expected.sprite) {
        (Some(a), Some(b)) => a.into_iter().zip(b).all(|(a, b)| close(a, b)),
        (None, None) => true,
        _ => false,
    };
    assert!(got.frame == expected.frame && got.state == expected.state && (got.tick - expected.tick).abs() < 1e-5
        && got.sprite_slice == expected.sprite_slice && got.image_slice == expected.image_slice && got.queued == expected.queued
        && transition_ok && sprite_ok && got.image.into_iter().zip(expected.image).all(|(a, b)| close(a, b))
        && got.pos.into_iter().zip(expected.pos).all(|(a, b)| close(a, b)), "{name} F{}: actual {got:?}, expected {expected:?}", got.frame);
}

fn authoring(editor: &mut Verification, project: &Path, scene: &str) -> VerifyResult {
    layout(editor, "animator", "timeline", 310.0);
    open(editor, &scene_path(project, scene))?;
    editor.tree();
    Ok(())
}

fn controller(editor: &Verification) -> &AnimatorController {
    inspector_anim2d::controller(&editor.state, &editor.app).expect("authored Controller document")
}

fn graph(editor: &mut Verification, project: &Path) -> VerifyResult {
    let path = project.join(INTERRUPT_CONTROLLER);
    let mut blank: AnimatorController = ron::from_str(&fs::read_to_string(&path)?)?;
    blank.transitions.clear();
    for (state, position) in blank.states.iter_mut().zip([[142.0, 120.0], [380.0, 120.0], [142.0, 245.0], [380.0, 245.0]]) { state.position = position; }
    fs::write(&path, ron::to_string(&blank)?)?;
    authoring(editor, project, "BlendInterrupt")?;
    for (source, target, from, to) in [
        ("AnimState_0", "AnimState_1", "Idle", "Charge"),
        ("AnimState_1", "AnimState_0", "Charge", "Idle"),
        ("AnimState_0", "AnimState_0", "Idle", "Idle"),
        ("AnimNode_Any", "AnimState_3", "Any State", "Cancel"),
    ] {
        click(editor, source);
        click(editor, "AnimBeginTransBtn");
        click(editor, target);
        let edge = controller(editor).transitions.last().expect("new transition");
        assert_eq!((edge.from_state.as_str(), edge.to_state.as_str()), (from, to));
        assert_eq!(blend_duration(editor, controller(editor).transitions.len() - 1), 0.0);
    }
    let tree = editor.tree();
    let forward = find_named_rect(&tree, "AnimTrans_0").expect("forward capsule");
    let reverse = find_named_rect(&tree, "AnimTrans_1").expect("reverse capsule");
    let loop_edge = find_named_rect(&tree, "AnimTrans_2").expect("self-loop capsule");
    let offset = (forward.y - reverse.y).abs();
    assert!((offset - 21.0).abs() < 1.1, "two 10.5 px lanes, measured separation {offset}");
    assert!(loop_edge.x > forward.x || loop_edge.y != forward.y, "self-loop capsule overlaps forward edge");

    click(editor, "AnimNode_Any");
    click(editor, "AnimBeginTransBtn");
    // Entry may be static outside pending mode, so send the pointer to its actual rectangle.
    editor.click("AnimNode_Entry");
    assert_eq!(controller(editor).transitions.len(), 4, "Entry cannot receive a transition");
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(controller(editor).transitions.len(), 3, "invalid target must leave Undo untouched");
    press(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(controller(editor).transitions.len(), 4);
    click(editor, "AnimTrans_2");
    let before = controller(editor).transitions.clone();
    press(editor, KeyCode::Delete, ModifiersState::empty());
    assert_eq!(controller(editor).transitions.len(), 3);
    assert_eq!(controller(editor).states.len(), 4);
    editor.entity("HudCard");
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(controller(editor).transitions, before);
    press(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(controller(editor).transitions.len(), 3);
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    click(editor, "AnimSaveAssetBtn");
    let saved: AnimatorController = ron::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(saved.transitions, before);
    let mut reopened = Verification::with_gpu(project, [1600, 900], editor.gpu.clone());
    authoring(&mut reopened, project, "BlendInterrupt")?;
    assert_eq!(controller(&reopened).transitions, before);
    assert!(!inspector_anim2d::controller_dirty(&reopened.state));
    println!("AB-01 saved and reopened four edges; measured lane separation {offset:.2}px");
    Ok(())
}

fn blend_duration(editor: &Verification, i: usize) -> f64 {
    // Read persisted author data without a dependency on the clock implementation.
    let serialized = serde_json::to_value(&controller(editor).transitions[i]).unwrap();
    serialized["blend_2d"]["duration_sec"].as_f64().unwrap_or(0.0)
}

fn duration(editor: &mut Verification, project: &Path) -> VerifyResult {
    authoring(editor, project, "BlendDual")?;
    click(editor, "AnimTrans_0");
    click(editor, "Btn_AnimTransQuickCut");
    click(editor, "AnimSaveAssetBtn");
    assert_eq!(blend_duration(editor, 0), 0.0);
    assert!(!inspector_anim2d::controller_dirty(&editor.state));
    let slider = find_named_rect(&editor.tree(), "Slider_AnimTransBlendDur").expect("Blend Duration slider");
    let point = |value: f32| [slider.x + slider.width * value / 5.0, slider.y + slider.height * 0.5];
    editor.pointer(point(0.10), ElementState::Pressed);
    for value in [0.10, 0.35, 0.50] {
        editor.move_cursor(point(value));
        assert!((blend_duration(editor, 0) - f64::from(value)).abs() < 1e-5, "drag to {value}, got {}", blend_duration(editor, 0));
    }
    editor.pointer(point(0.50), ElementState::Released);
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(blend_duration(editor, 0), 0.0);
    assert!(!inspector_anim2d::controller_dirty(&editor.state));
    press(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(blend_duration(editor, 0), 0.5);
    let dirty = inspector_anim2d::controller_dirty(&editor.state);
    editor.pointer(point(0.50), ElementState::Pressed);
    editor.move_cursor(point(2.00));
    assert_eq!(blend_duration(editor, 0), 2.0);
    press(editor, KeyCode::Escape, ModifiersState::empty());
    editor.pointer(point(2.00), ElementState::Released);
    assert_eq!(blend_duration(editor, 0), 0.5);
    assert_eq!(inspector_anim2d::controller_dirty(&editor.state), dirty);

    for (input, expected) in [("-1.0", 0.0), ("15.0", 10.0), ("abc", 10.0)] {
        click(editor, "Input_AnimTransBlendDur");
        press(editor, KeyCode::KeyA, ModifiersState::CONTROL);
        editor.controls.handle_ime_commit(input, &mut editor.state);
        press(editor, KeyCode::Enter, ModifiersState::empty());
        assert_eq!(blend_duration(editor, 0), expected, "input {input:?}");
    }
    for expected in [0.0, 0.5, 0.0] {
        press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!(blend_duration(editor, 0), expected, "Undo after clamped and rejected drafts");
    }
    press(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(blend_duration(editor, 0), 0.5);
    click(editor, "AnimSaveAssetBtn");
    let mut reopened = Verification::with_gpu(project, [1600, 900], editor.gpu.clone());
    authoring(&mut reopened, project, "BlendDual")?;
    assert_eq!(blend_duration(&reopened, 0), 0.5);
    assert!(!inspector_anim2d::controller_dirty(&reopened.state));
    println!("AB-02 drag 0.10/0.35/0.50, Esc 2.00→0.50, typed -1→0 and 15→10, rejected draft kept Undo; reopened 0.50s");
    Ok(())
}

fn readout(tree: &UiTree) -> String {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } | WidgetKind::Button { label: text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

fn tick_label(text: &str, tick: u32) -> bool {
    text.contains(&format!("T{tick}/")) || text.contains(&format!("T{tick} ")) || text.contains(&format!("Tick {tick}")) || text.contains(&format!("T:{tick}"))
}

fn authored_pose(editor: &mut Verification) -> ([f32; 4], u32, [f32; 4], [f32; 2]) {
    let sprite = editor.entity("WorldSprite");
    let panel = editor.entity("HudCard");
    let world = &editor.app.world;
    let sprite = world.get::<SpriteRenderer>(sprite).unwrap();
    (sprite.color, sprite.sprite_slice_id, world.get::<UiImage>(panel).unwrap().color, world.get::<RectTransform>(panel).unwrap().anchored_position)
}

fn start_preview(editor: &mut Verification) {
    click(editor, "AnimTrans_0");
    click(editor, "Btn_AnimTransPreview");
}

fn midpoint(editor: &mut Verification) -> String {
    click(editor, "Btn_AnimPrevJumpSwitch");
    let card = readout(&editor.tree());
    assert!(tick_label(&card, 44) && tick_label(&card, 14) && card.contains("50") && card.contains("#3"), "AB midpoint readout: {}", card.chars().take(400).collect::<String>());
    card
}

fn preview(editor: &mut Verification, project: &Path) -> VerifyResult {
    authoring(editor, project, "BlendDual")?;
    let base = authored_pose(editor);
    let undo = editor.app.world.resource::<TransactionLog>().undo_len();
    start_preview(editor);
    let mut first = false;
    for _ in 0..=30 {
        let card = readout(&editor.tree());
        if tick_label(&card, 30) && tick_label(&card, 0) && card.contains("#2") {
            first = true;
            break;
        }
        press(editor, KeyCode::Period, ModifiersState::empty());
    }
    assert!(first, "preview never displayed trigger step Src T30/Dst T0 and slice #2");
    let out = project.parent().unwrap();
    capture_game(editor)?.save(out.join("Preview-f30.png"))?;
    let at_switch = midpoint(editor);
    for _ in 0..3 { editor.app.tick_edit_only(); editor.tree(); }
    assert_eq!(readout(&editor.tree()), at_switch, "paused preview must retain the exact midpoint");
    capture_game(editor)?.save(out.join("Preview-f44.png"))?;
    click(editor, "Btn_AnimPrevEnd");
    click(editor, "Btn_AnimPrevStop");
    assert!(find_named_rect(&editor.tree(), "Btn_AnimPrevStop").is_none());
    assert_eq!(authored_pose(editor), base);
    assert!(!editor.state.scene_dirty && !editor.state.is_playing);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), undo);
    println!("AB-03 preview read Src T30/Dst T0 and Src T44/Dst T14; author pose unchanged");
    Ok(())
}

fn restore(editor: &mut Verification, project: &Path) -> VerifyResult {
    authoring(editor, project, "BlendDual")?;
    select(editor, "Camera");
    editor.state.begin_rename_selected(&editor.app);
    editor.state.rename_draft = "Camera Author Edit".into();
    editor.state.commit_rename(&mut editor.app);
    select(editor, "Animation");
    editor.tree();
    let base = authored_pose(editor);
    let log = editor.app.world.resource::<TransactionLog>();
    let depth = (log.undo_len(), log.redo_len());
    assert!(depth.0 > 0 && editor.state.scene_dirty);
    start_preview(editor);
    midpoint(editor);
    let selection = editor.state.tools.anim_selected;
    press(editor, KeyCode::KeyP, ModifiersState::CONTROL);
    assert!(editor.state.is_playing, "Ctrl+P must enter Play");
    let zero = read_sample(editor, "BlendDual");
    assert_eq!((zero.frame, zero.state.as_str(), zero.tick, zero.transition), (0, "Calm", 0.0, None));
    click(editor, "PauseButton");
    for _ in 0..44 { cmd(editor, "StepButton"); }
    let paused = read_sample(editor, "BlendDual");
    assert_eq!((paused.frame, paused.sprite_slice), (44, Some(3)));
    for _ in 0..3 { editor.app.tick_edit_only(); editor.tree(); }
    assert_eq!(read_sample(editor, "BlendDual"), paused);
    click(editor, "StopButton");
    assert_eq!(authored_pose(editor), base);
    let owner = editor.entity("Animation");
    assert_eq!(editor.state.selected, Some(owner));
    assert!(editor.state.scene_dirty && !editor.state.is_playing);
    let log = editor.app.world.resource::<TransactionLog>();
    assert_eq!((log.undo_len(), log.redo_len()), depth);
    assert_eq!(editor.state.tools.anim_selected, selection);
    layout(editor, "animator", "timeline", 310.0);
    let tree = editor.tree();
    let restored = readout(&tree);
    assert!(find_named_rect(&tree, "Btn_AnimPrevStop").is_some() && tick_label(&restored, 44) && tick_label(&restored, 14) && restored.contains("#3"),
        "Stop must restore the paused preview without reseeking");
    click(editor, "Btn_AnimPrevStop");
    assert_eq!(authored_pose(editor), base);
    println!("AB-07 F0, paused F44, Stop restored author pose, selection, Undo/Redo {depth:?}, dirty and step 15");
    Ok(())
}

fn legacy(editor: &mut Verification, project: &Path) -> VerifyResult {
    authoring(editor, project, "Animator")?;
    click(editor, "AnimTrans_0");
    let text = readout(&editor.tree());
    let file = fs::read_to_string(project.join(OLD).join("Animations/Animation.controller.ron"))?;
    assert!(file.contains("duration: 0.25") && !file.contains("blend_2d"));
    assert!(text.contains("Instant Cut") && text.contains("Legacy 3D duration"), "missing legacy read-only hint");
    assert!(!inspector_anim2d::controller_dirty(&editor.state) && !editor.state.scene_dirty);
    Ok(())
}
