//! Fixed-step Editor evidence for the legacy two-state Animator blend fixtures.

use super::{Verification, VerifyResult, anim2d::{capture_game, cmd, open, select}, copy_fixture};
use me_anim::AnimatorParamValue;
use me_ecs::Entity;
use me_render::SpriteRenderer;
use me_scene::{RectTransform, TransactionLog, UiImage, animation_2d::AnimationRuntime2D};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

const FLAG: &str = "--verify-animator-blend-2d";
const PACK: &str = "assets/animator-blend-2d";
const LEGACY: &str = "assets/sprite-canvas-animation";
const SCENES: [(&str, &[u64]); 3] = [
    ("BlendDual", &[0, 29, 30, 43, 44, 59, 60]),
    ("BlendInterrupt", &[14, 15, 19, 29, 45, 52, 59, 65, 70]),
    ("Animator", &[29, 30]),
];

#[derive(Deserialize)]
struct Case {
    #[serde(default)]
    events: Vec<Event>,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
struct Event { frame: u64, owner: String, parameter: String, value: Option<bool> }

#[derive(Debug, Deserialize, PartialEq, Serialize)]
struct Sample {
    frame: u64,
    state: Option<String>,
    tick: Option<f64>,
    transition: Option<(usize, f64)>,
    #[serde(default)]
    weight: Option<f64>,
    #[serde(default)]
    queued: bool,
    #[serde(flatten)]
    pose: Pose,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
struct Pose {
    sprite_slice: Option<u32>,
    sprite: Option<[f32; 4]>,
    image_slice: Option<u32>,
    image: [f32; 4],
    pos: [f32; 2],
}

#[derive(PartialEq, Serialize)]
struct AuthorState {
    pose: Pose,
    undo: Vec<(u64, String)>,
    redo: Vec<(u64, String)>,
    scene_dirty: bool,
    playing: bool,
}

#[derive(Serialize)]
struct StopReport {
    before_play: AuthorState,
    before_stop: AuthorState,
    after_stop: AuthorState,
    passed: bool,
}

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == FLAG) else { return false };
    assert!(args.iter().any(|arg| arg == "--nographics"), "{FLAG} requires --nographics");
    let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("output directory required");
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("animator-blend-2d-verification".into()).stack_size(8 * 1024 * 1024);
        let job = worker.spawn_scoped(scope, || verify(Path::new(output)).expect("Animator Blend 2D verification")).expect("spawn Animator Blend 2D verification");
        if let Err(payload) = job.join() { std::panic::resume_unwind(payload); }
    });
    true
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    let cwd = std::env::current_dir()?;
    for pack in [PACK, LEGACY] {
        let source = cwd.join(pack);
        let staged = project.join(pack);
        if source.is_dir() {
            copy_fixture(&source, &staged)?;
        } else if !staged.is_dir() {
            return Err(format!("missing fixture {pack}; supply it in the working directory or {}", staged.display()).into());
        }
    }
    let truth: BTreeMap<String, Case> = serde_json::from_slice(&fs::read(project.join(PACK).join("truth.json"))?)?;
    me_asset::bake_sprite_atlases(&project, false)?;
    let dimensions = [1600, 900];
    let mut editor = Verification::with_dimensions(&project, dimensions)?;
    println!("Animator Blend 2D Editor GPU {}", crate::gpu_label(&editor.gpu));
    let mut stops = BTreeMap::new();
    let mut previews = BTreeMap::new();
    let mut checks = BTreeMap::new();
    for (name, frames) in SCENES {
        let case = truth.get(name).ok_or_else(|| format!("missing {name} in truth.json"))?;
        let scene = project.join(if name == "Animator" { LEGACY } else { PACK }).join(format!("scenes/{name}.mscene.ron"));
        let gpu = editor.gpu.clone();
        open(&mut editor, &scene)?;
        seed_history(&mut editor);
        let before_play = author_state(&mut editor, name);
        cmd(&mut editor, "PlayButton");
        cmd(&mut editor, "PauseButton");
        let (played, play_stable) = sample_frames(&mut editor, name, frames, case, &output, false)?;
        write_json(&output.join(format!("{name}.json")), &played)?;
        let before_stop = author_state(&mut editor, name);
        cmd(&mut editor, "StopButton");
        let after_stop = author_state(&mut editor, name);
        let stopped = before_play == after_stop && before_play.scene_dirty && !before_play.undo.is_empty() && !before_play.redo.is_empty()
            && before_stop.playing && before_stop.pose != before_play.pose;
        stops.insert(name, StopReport { before_play, before_stop, after_stop, passed: stopped });
        write_json(&output.join("stop.json"), &stops)?;

        // The current Timeline previews individual clips. Run the Animator preview in a
        // separate Edit app so the sampled pose cannot modify the authoring scene or history.
        let mut preview = Verification::with_gpu(&project, dimensions, gpu);
        open(&mut preview, &scene)?;
        let preview_base = author_state(&mut preview, name);
        crate::timeline_2d_actions::begin_fixed_runtime(&mut preview.state, &mut preview.app);
        let (previewed, preview_stable) = sample_frames(&mut preview, name, frames, case, &output, true)?;
        AnimationRuntime2D::stop(&mut preview.app.world);
        let preview_restored = preview_base == author_state(&mut preview, name);
        previews.insert(name, previewed);
        write_json(&output.join("preview.json"), &previews)?;

        let play_ok = check_samples(name, "Play", &played, case) && play_stable;
        let preview_ok = check_samples(name, "Preview", &previews[name], case) && preview_stable && preview_restored;
        checks.insert(name, BTreeMap::from([("play", play_ok), ("preview", preview_ok), ("stop", stopped)]));
        println!("{name}: Play {play_ok}, Preview {preview_ok}, Stop {stopped}");
    }
    write_json(&output.join("checks.json"), &checks)?;
    if checks.values().any(|case| case.values().any(|&passed| !passed)) {
        return Err("Animator Blend 2D mismatch; see checks.json, stop.json and the recorded samples".into());
    }
    Ok(())
}

fn write_json(path: &Path, value: &impl Serialize) -> VerifyResult {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

fn seed_history(editor: &mut Verification) {
    select(editor, "Camera");
    for name in ["Camera Author Edit", "Camera Pending Redo"] {
        editor.state.begin_rename_selected(&editor.app);
        editor.state.rename_draft = name.into();
        editor.state.commit_rename(&mut editor.app);
    }
    editor.state.undo(&mut editor.app);
    select(editor, "Animation");
}

fn author_state(editor: &mut Verification, name: &str) -> AuthorState {
    let pose = read_pose(editor, name);
    let log = editor.app.world.resource::<TransactionLog>();
    AuthorState { pose, undo: log.undo_labels(), redo: log.redo_labels(), scene_dirty: editor.state.scene_dirty, playing: editor.state.is_playing }
}

fn sample_frames(editor: &mut Verification, name: &str, frames: &[u64], case: &Case, output: &Path, preview: bool) -> Result<(Vec<Sample>, bool), Box<dyn std::error::Error>> {
    let png_dir = if preview && name != "BlendDual" { output.join("preview").join(name) } else { output.to_owned() };
    fs::create_dir_all(&png_dir)?;
    let prefix = if preview { "preview" } else { name };
    let owner = editor.entity("Animation");
    let mut actual = Vec::new();
    let mut stable = if preview { !editor.state.is_playing } else { editor.state.is_playing && editor.state.is_paused };
    for &target in frames {
        while steps(editor)? < target {
            let next = steps(editor)? + 1;
            for event in case.events.iter().filter(|event| event.frame == next) {
                let entity = editor.entity(&event.owner);
                let mut runtime = editor.app.world.resource_mut::<AnimationRuntime2D>();
                let ctrl = runtime.animator_mut(entity).ok_or("missing live Animator for fixed-step event")?;
                if let Some(value) = event.value { ctrl.set_bool(&event.parameter, value); } else { ctrl.fire_trigger(&event.parameter); }
            }
            if preview { editor.app.tick_fixed_once(); } else { cmd(editor, "StepButton"); }
            if steps(editor)? != next { return Err(format!("{name}: fixed step failed to advance exactly once at F{next}").into()); }
        }
        let sample = read_sample(editor, owner, name);
        capture_game(editor)?.save(png_dir.join(format!("{prefix}-f{target}.png")))?;
        for _ in 0..3 { editor.app.tick_edit_only(); }
        if read_sample(editor, owner, name) != sample {
            eprintln!("{name} {prefix} F{target}: sample drifted during edit refresh");
            stable = false;
        }
        actual.push(sample);
    }
    Ok((actual, stable))
}

fn steps(editor: &Verification) -> Result<u64, Box<dyn std::error::Error>> {
    Ok(editor.app.world.get_resource::<AnimationRuntime2D>().ok_or("missing AnimationRuntime2D")?.steps())
}

fn read_pose(editor: &mut Verification, name: &str) -> Pose {
    let (sprite, panel) = match name {
        "Animator" => (Some(editor.entity("Sprite")), editor.entity("Panel")),
        "BlendDual" => (Some(editor.entity("WorldSprite")), editor.entity("HudCard")),
        _ => (None, editor.entity("HudCard")),
    };
    let world = &editor.app.world;
    let sprite = sprite.map(|entity| world.get::<SpriteRenderer>(entity).expect("fixture SpriteRenderer"));
    let image = world.get::<UiImage>(panel).expect("fixture UiImage");
    let rect = world.get::<RectTransform>(panel).expect("fixture RectTransform");
    Pose { sprite_slice: sprite.map(|sprite| sprite.sprite_slice_id), sprite: sprite.map(|sprite| sprite.color),
        image_slice: Some(image.sprite_slice_id), image: image.color, pos: rect.anchored_position }
}

fn read_sample(editor: &mut Verification, owner: Entity, name: &str) -> Sample {
    let pose = read_pose(editor, name);
    let mut runtime = editor.app.world.resource_mut::<AnimationRuntime2D>();
    let frame = runtime.steps();
    let tick = runtime.frame(owner).and_then(|sample| sample.tick);
    let fixed = runtime.animator_fixed_frame(owner);
    let state = fixed.map(|sample| sample.state.clone());
    let transition = fixed.and_then(|sample| sample.transition.active).map(|blend| (blend.transition_index, blend.weight));
    let weight = fixed.and_then(|sample| sample.transition.weight());
    let queued = runtime.animator_mut(owner).is_some_and(|ctrl| ctrl.parameters.iter().any(|param| param.name == "DoCancel" && param.value == AnimatorParamValue::Trigger(true)));
    Sample { frame, state, tick, transition, weight, queued, pose }
}

fn check_samples(name: &str, mode: &str, actual: &[Sample], case: &Case) -> bool {
    let mut passed = true;
    for got in actual {
        let expected = case.samples.iter().find(|sample| sample.frame == got.frame);
        let completed = matches!((name, got.frame), ("BlendDual", 59) | ("BlendInterrupt", 29 | 59 | 70) | ("Animator", 30));
        if !expected.is_some_and(|expected| matches_truth(got, expected, completed)) {
            eprintln!("{name} {mode} F{}: actual {got:?}, expected {expected:?}", got.frame);
            passed = false;
        }
    }
    passed
}

fn matches_truth(got: &Sample, expected: &Sample, completed: bool) -> bool {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-5;
    let channels_close = |got: &[f32], expected: &[f32]| got.iter().zip(expected).all(|(&a, &b)| close(a.into(), b.into()));
    let transition_ok = match (got.transition, expected.transition) {
        (Some((i, a)), Some((j, b))) => i == j && close(a, b),
        (None, None) => true,
        _ => false,
    };
    let sprite_ok = match (got.pose.sprite, expected.pose.sprite) {
        (Some(a), Some(b)) => channels_close(&a, &b),
        (None, None) => true,
        _ => false,
    };
    let tick_ok = got.tick.zip(expected.tick).is_some_and(|(a, b)| close(a, b));
    let weight_ok = !completed || got.weight.is_some_and(|weight| close(weight, 1.0));
    got.frame == expected.frame && got.state == expected.state && tick_ok && transition_ok && got.queued == expected.queued
        && weight_ok && got.pose.sprite_slice == expected.pose.sprite_slice && sprite_ok
        && expected.pose.image_slice.is_none_or(|slice| got.pose.image_slice == Some(slice))
        && channels_close(&got.pose.image, &expected.pose.image) && channels_close(&got.pose.pos, &expected.pose.pos)
}
