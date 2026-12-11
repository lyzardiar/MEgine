//! Production Editor Play capture with sample-addressed mixer actions.

use super::{Editor, Result, STEP, err, require, wav_header};
use crate::state::EditorState;
use me_audio::{AudioDeviceStatus, AudioEngine, AudioSource, ExternalHeadlessAudioClock, MixerCurve, MOCK_SAMPLE_RATE};
use me_ecs::{Entity, SceneRecordId};
use me_project::{Project, Role, StagingDir, audio_mixer::{MixerCompressorDef, MixerEchoDef, MixerGroupId, MixerLowPassDef, MixerReverbDef, PROJECT_AUDIO_MIXER_REL_PATH}};
use me_script::{SceneSwitchQueue, SceneSwitchTarget};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, io::{BufWriter, Write}, path::{Path, PathBuf}};

pub(super) struct Options { steps: usize, actions: PathBuf, scene: Option<PathBuf>, restart_scene: Option<PathBuf> }

impl Options {
    pub(super) fn parse(args: &[String]) -> Result<Option<Self>> {
        let flag = |key: &str| -> Result<Option<&str>> {
            let Some(index) = args.iter().position(|arg| arg == key) else { return Ok(None); };
            args.get(index + 1).filter(|arg| !arg.starts_with("--")).map(|arg| Some(arg.as_str())).ok_or_else(|| format!("{key} requires a value"))
        };
        let Some(actions) = flag("--audio-capture-actions")? else { return Ok(None); };
        let steps = flag("--frames")?.ok_or("--audio-capture-actions requires --frames <fixed steps>")?.parse::<usize>().map_err(err)?;
        require((1..=(u32::MAX as usize - 36) / (STEP * 8)).contains(&steps), "capture frame count exceeds the Float32 WAV range")?;
        Ok(Some(Self { steps, actions: actions.into(), scene: flag("--scene")?.map(PathBuf::from), restart_scene: flag("--audio-capture-restart-scene")?.map(PathBuf::from) }))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan { version: u32, calibration_origin_frame: Option<usize>, actions: Vec<Action> }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Action { frame: usize, action: Operation }

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    StopSource { record_id: u64 },
    SetVolume { group_id: String, volume: f32 },
    SetMute { group_id: String, muted: bool },
    SetSolo { group_id: String, solo: bool },
    Snapshot { key: String, #[serde(default)] duration_frames: u32 },
    SetReverb { group_id: String, bypass: bool, wet: f32, decay_seconds: f32 },
    SetLowPass { group_id: String, cutoff_hz: f32, bypass: bool },
    SetCompressor { group_id: String, threshold_db: f32, ratio: f32, attack_ms: f32, release_ms: f32, bypass: bool },
    SetEcho { group_id: String, delay_ms: f32, feedback: f32, wet: f32, bypass: bool },
    Pause,
    Resume,
    Step,
    Stop,
    Play,
    SwitchScene { path: String },
}

impl Operation {
    fn lifecycle(&self) -> bool {
        matches!(self, Self::Pause | Self::Resume | Self::Step | Self::Stop | Self::Play | Self::SwitchScene { .. })
    }

    fn apply_mixer(&self, world: &mut me_ecs::World) -> Result {
        let parse = |key: &str| key.parse::<me_base::AssetGuid>().map(MixerGroupId).map_err(err);
        match self {
            Self::StopSource { record_id } => {
                let mut query = world.query::<(Entity, &SceneRecordId, &AudioSource)>();
                let mut matches = query.iter(world).filter(|(_, id, _)| id.0 == *record_id);
                let (entity, _, _) = matches.next().ok_or_else(|| format!("missing AudioSource record ID {record_id}"))?;
                require(matches.next().is_none(), format!("ambiguous AudioSource record ID {record_id}"))?;
                let mut audio = world.non_send_mut::<AudioEngine>();
                audio.stop_entity_voice(entity);
            }
            Self::SetVolume { group_id, volume } => world.non_send_mut::<AudioEngine>().set_mixer_group_volume(parse(group_id)?, *volume, 0.0).map_err(err)?,
            Self::SetMute { group_id, muted } => world.non_send_mut::<AudioEngine>().set_mixer_group_muted(parse(group_id)?, *muted, 0.0).map_err(err)?,
            Self::SetSolo { group_id, solo } => world.non_send_mut::<AudioEngine>().set_mixer_group_solo(parse(group_id)?, *solo).map_err(err)?,
            Self::Snapshot { key, duration_frames } => {
                require(*duration_frames <= 3600 * MOCK_SAMPLE_RATE, "snapshot duration exceeds 3600 seconds")?;
                world.non_send_mut::<AudioEngine>().transition_to_snapshot(key, f64::from(*duration_frames) / f64::from(MOCK_SAMPLE_RATE), MixerCurve::LinearAmplitude).map_err(err)?;
            }
            Self::SetReverb { group_id, bypass, wet, decay_seconds } => {
                world.non_send_mut::<AudioEngine>().set_mixer_group_reverb(parse(group_id)?, MixerReverbDef { bypass: *bypass, wet: *wet, decay_seconds: *decay_seconds }).map_err(err)?;
            }
            Self::SetLowPass { group_id, cutoff_hz, bypass } => {
                world.non_send_mut::<AudioEngine>().set_mixer_group_low_pass(parse(group_id)?, MixerLowPassDef { cutoff_hz: *cutoff_hz, bypass: *bypass }).map_err(err)?;
            }
            Self::SetCompressor { group_id, threshold_db, ratio, attack_ms, release_ms, bypass } => {
                let compressor = MixerCompressorDef { threshold_db: *threshold_db, ratio: *ratio, attack_ms: *attack_ms, release_ms: *release_ms, bypass: *bypass };
                world.non_send_mut::<AudioEngine>().set_mixer_group_compressor(parse(group_id)?, compressor).map_err(err)?;
            }
            Self::SetEcho { group_id, delay_ms, feedback, wet, bypass } => {
                world.non_send_mut::<AudioEngine>().set_mixer_group_echo(parse(group_id)?, MixerEchoDef { delay_ms: *delay_ms, feedback: *feedback, wet: *wet, bypass: *bypass }).map_err(err)?;
            }
            _ => return Err("lifecycle action after mixer rendering began at a fixed step".into()),
        }
        Ok(())
    }

    fn apply_lifecycle(&self, editor: &mut Editor, restart_scene: Option<&Path>) -> Result {
        let world = &mut editor.app.world;
        match self {
            Self::Pause | Self::Resume => {
                let pause = matches!(self, Self::Pause);
                require(editor.state.is_playing && editor.state.is_paused != pause, "invalid Pause/Resume transition")?;
                editor.state.toggle_audio_pause(&mut editor.app);
                let before = editor.app.world.non_send::<AudioEngine>().stats().mock_frames;
                if pause { editor.app.tick_edit_only(); }
                let audio = editor.app.world.non_send::<AudioEngine>();
                require(audio.session_paused() == pause && audio.stats().mock_frames == before, "Pause/Resume changed the audio clock")?;
            }
            Self::Stop => {
                require(editor.state.is_playing, "Stop requires Play")?;
                editor.state.exit_play_mode(&mut editor.app);
                require(!editor.state.is_playing, "Stop failed")?;
            }
            Self::Play => {
                require(!editor.state.is_playing, "Play requires a stopped session")?;
                if let Some(scene) = restart_scene { editor.state.open_scene_document(scene, &mut editor.app)?; }
                editor.play()?;
            }
            Self::SwitchScene { path } => {
                require(editor.state.is_playing, "scene switch requires Play")?;
                let mut queue = world.get_resource_mut::<SceneSwitchQueue>().ok_or("missing runtime scene catalog")?;
                let revision = queue.revision;
                require(queue.request(SceneSwitchTarget::PathOrName(path.clone())), "scene switch rejected")?;
                crate::play_scene_switch::frame_boundary(world);
                let queue = world.resource::<SceneSwitchQueue>();
                if let Some(error) = &queue.last_error { return Err(error.to_string()); }
                require(queue.revision != revision, "scene switch was not applied")?;
            }
            _ => return Err("expected a boundary lifecycle action".into()),
        }
        Ok(())
    }
}

pub(super) fn capture(project: &Path, output: &Path, options: Options) -> Result {
    let plan: Plan = serde_json::from_slice(&fs::read(&options.actions).map_err(err)?).map_err(err)?;
    let total = options.steps * STEP;
    require(plan.version == 2, "expected version 2 sample action plan")?;
    require(plan.calibration_origin_frame.is_none_or(|frame| frame < total), "calibration origin is outside capture")?;
    let mut previous = 0;
    for action in &plan.actions {
        require(action.frame >= previous && action.frame < total, format!("action frame {} must be ordered and inside 0..{total}", action.frame))?;
        require(!action.action.lifecycle() || action.frame % STEP == 0, format!("Editor lifecycle action at {} must be on a fixed-step boundary", action.frame))?;
        previous = action.frame;
    }
    let project = Project::open(project).map_err(err)?;
    let scene = project.scene(options.scene.as_deref(), Role::Editor, true).map_err(err)?.absolute;
    let restart_scene = options.restart_scene.as_deref().map(|path| project.scene(Some(path), Role::Editor, true).map(|scene| scene.absolute)).transpose().map_err(err)?;
    let mixer_path = project.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let source_mixer = mixer_bytes(&mixer_path)?;
    let mut app = crate::build_editor_app(true);
    app.world.insert_resource(ExternalHeadlessAudioClock);
    let mut state = EditorState::for_project(project.root.clone(), project.assets.clone());
    state.open_scene_document(&scene, &mut app)?;
    let mut editor = Editor { app, state, root: project.root, output: output.into(), scene };
    let origin = editor.app.world.non_send::<AudioEngine>().stats().mock_frames;
    editor.play()?;
    let stage = StagingDir::new(output).map_err(err)?;
    let mut writer = BufWriter::new(fs::File::create(stage.path().join("master.wav")).map_err(err)?);
    writer.write_all(&wav_header((total * 8) as u32)).map_err(err)?;
    let mut actions = plan.actions.iter().peekable();
    let mut applied = Vec::new();
    let mut first = [None; 2];
    let mut pcm = [0.0; STEP * 2];
    let mut bytes = [0; STEP * 8];
    for start in (0..total).step_by(STEP) {
        let mut stepped = false;
        while let Some(action) = actions.next_if(|action| action.frame == start && (action.action.lifecycle() || !editor.state.is_playing || editor.state.is_paused)) {
            let actual = clock_at(&editor.app, origin, start)?;
            if matches!(action.action, Operation::Step) {
                require(editor.state.is_playing && editor.state.is_paused, "Step requires a paused fixed-step boundary")?;
                let index = applied.len();
                let mut result = Err("Editor Step did not tick".into());
                editor.state.step_play_frame_with(&mut editor.app, |state, app| {
                    result = render_block(state, app, origin, start, &mut actions, &mut applied, &mut pcm);
                });
                result?;
                clock_at(&editor.app, origin, start + STEP)?;
                require(editor.app.world.non_send::<AudioEngine>().session_paused(), "Step failed to restore pause")?;
                applied.insert(index, receipt(action, actual, observe(&editor.state, &editor.app)));
                stepped = true;
                break;
            }
            let result = if action.action.lifecycle() { action.action.apply_lifecycle(&mut editor, restart_scene.as_deref()) }
                else { action.action.apply_mixer(&mut editor.app.world) };
            result.map_err(|error| format!("action at frame {start}: {error}"))?;
            applied.push(receipt(action, actual, observe(&editor.state, &editor.app)));
        }
        if !stepped {
            require(editor.state.is_playing && !editor.state.is_paused, format!("frame {start}: resume, step or re-enter Play before rendering"))?;
            render_block(&editor.state, &mut editor.app, origin, start, &mut actions, &mut applied, &mut pcm)?;
        }
        for (channel, first) in first.iter_mut().enumerate().filter(|(_, first)| first.is_none()) {
            *first = pcm.chunks_exact(2).position(|frame| frame[channel] != 0.0).map(|offset| start + offset);
        }
        for (sample, target) in pcm.iter().zip(bytes.chunks_exact_mut(4)) { target.copy_from_slice(&sample.to_le_bytes()); }
        writer.write_all(&bytes).map_err(err)?;
    }
    writer.into_inner().map_err(err)?.sync_all().map_err(err)?;
    clock_at(&editor.app, origin, total)?;
    if editor.state.is_playing { editor.state.exit_play_mode(&mut editor.app); }
    require(!editor.state.is_playing, "capture failed to stop Editor Play")?;
    clock_at(&editor.app, origin, total)?;
    require(mixer_bytes(&mixer_path)? == source_mixer, "capture changed the source Mixer file")?;
    let report = json!({"version": 2, "host": "editor", "step_hz": 60, "sample_rate": MOCK_SAMPLE_RATE, "channels": 2,
        "frames_per_step": STEP, "frame_count": total, "sample_count": total * 2, "first_capture_frame": 0,
        "calibration_origin_frame": plan.calibration_origin_frame, "first_nonzero_frame_by_channel": first, "actions": applied,
        "mixer_file_present": source_mixer.is_some(), "mixer_file_unchanged": true, "scene": editor.scene, "wav": "master.wav",
        "end_state": observe(&editor.state, &editor.app)});
    fs::write(stage.path().join("report.json"), serde_json::to_vec_pretty(&report).map_err(err)?).map_err(err)?;
    stage.publish(&output.join("editor-pcm")).map_err(err)?;
    println!("Audio Mixer Editor capture: {total} frames, {} actions", applied.len());
    Ok(())
}

fn render_block(state: &EditorState, app: &mut me_app::App, origin: u64, start: usize, actions: &mut std::iter::Peekable<std::slice::Iter<'_, Action>>, applied: &mut Vec<Value>, pcm: &mut [f32]) -> Result {
    app.tick_fixed_once();
    let mut frame = start;
    let end = start + STEP;
    while let Some(action) = actions.next_if(|action| action.frame < end) {
        render(app, &mut pcm[(frame - start) * 2..(action.frame - start) * 2])?;
        frame = action.frame;
        let actual = clock_at(app, origin, frame)?;
        action.action.apply_mixer(&mut app.world).map_err(|error| format!("action at frame {frame}: {error}"))?;
        applied.push(receipt(action, actual, observe(state, app)));
    }
    render(app, &mut pcm[(frame - start) * 2..])
}

fn clock_at(app: &me_app::App, origin: u64, frame: usize) -> Result<u64> {
    let actual = app.world.non_send::<AudioEngine>().stats().mock_frames.checked_sub(origin);
    actual.filter(|&actual| actual == frame as u64).ok_or_else(|| format!("clock mismatch at frame {frame}: {actual:?}"))
}

fn receipt(action: &Action, actual: u64, state: Value) -> Value {
    json!({"frame": action.frame, "actual_frame": actual, "action": action.action, "state": state})
}

fn mixer_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(err(error)),
    }
}

fn observe(state: &EditorState, app: &me_app::App) -> Value {
    let audio = app.world.non_send::<AudioEngine>();
    let group_volumes: serde_json::Map<String, Value> = state.mixer.asset.groups.iter().filter_map(|group| {
        audio.mixer_group_volume(group.id).map(|volume| (group.id.0.to_string(), json!(volume)))
    }).collect();
    json!({"playing": state.is_playing, "paused": audio.session_paused(), "steps": state.play_step_count,
        "mock_frames": audio.stats().mock_frames, "snapshot": audio.active_mixer_snapshot().1, "group_volumes": group_volumes,
        "scene": app.world.get_resource::<SceneSwitchQueue>().map(|queue| &queue.current.path)})
}

fn render(app: &mut me_app::App, pcm: &mut [f32]) -> Result {
    let mut audio = app.world.non_send_mut::<AudioEngine>();
    require(audio.device_status() == AudioDeviceStatus::Headless && audio.render_mock_into(pcm) == pcm.len() / 2, "missing production headless PCM frames")
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_project::audio_mixer::AudioMixerAsset;

    #[test]
    fn step_replays_mixer_actions_inside_the_paused_block() {
        std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| {
            let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let artifacts = repo.join("tmp/docs-artifacts");
            fs::create_dir_all(&artifacts).unwrap();
            let stage = StagingDir::new(&artifacts).unwrap();
            let root = stage.path().join("project");
            let fixture = Project::open(&repo.join("assets/audio-mixer-snapshots")).unwrap();
            drop(Editor::new(&fixture.root, &root, stage.path()).unwrap());
            let (mut mixer, _) = AudioMixerAsset::load_state(&root).for_runtime();
            mixer.groups.iter_mut().find(|group| group.id == MixerGroupId::SFX).unwrap().low_pass = Some(MixerLowPassDef { cutoff_hz: 1000.0, bypass: false });
            mixer.save(&root).unwrap();
            let low_pass = json!({"frame": 921, "action": {"op": "set_low_pass", "group_id": MixerGroupId::SFX.0.to_string(), "cutoff_hz": 2000, "bypass": false}});
            let snapshot = json!({"frame": 921, "action": {"op": "snapshot", "key": "CombatFocus", "duration_frames": 1600}});
            let capture_case = |name: &str, actions: Vec<Value>| {
                let plan = stage.path().join(format!("{name}.json"));
                let output = stage.path().join(name);
                fs::create_dir_all(&output).unwrap();
                fs::write(&plan, serde_json::to_vec(&json!({"version": 2, "calibration_origin_frame": 0, "actions": actions})).unwrap()).unwrap();
                capture(&root, &output, Options { steps: 3, actions: plan, scene: None, restart_scene: None }).unwrap();
                output.join("editor-pcm")
            };
            let continuous = capture_case("continuous", vec![low_pass.clone(), snapshot.clone()]);
            let stepped = capture_case("stepped", vec![
                json!({"frame": 800, "action": {"op": "pause"}}), json!({"frame": 800, "action": {"op": "step"}}),
                low_pass, snapshot, json!({"frame": 1600, "action": {"op": "resume"}}),
            ]);
            let bytes = fs::read(stepped.join("master.wav")).unwrap();
            assert_eq!(bytes.len(), 44 + 2400 * 8);
            assert_eq!(bytes, fs::read(continuous.join("master.wav")).unwrap());
            let report: Value = serde_json::from_slice(&fs::read(stepped.join("report.json")).unwrap()).unwrap();
            let actions = report["actions"].as_array().unwrap();
            let frames: Vec<_> = actions.iter().map(|action| action["actual_frame"].as_u64().unwrap()).collect();
            assert_eq!(frames, [800, 800, 921, 921, 1600]);
            assert_eq!(actions[1]["state"]["paused"], true);
            assert_eq!(actions[1]["state"]["mock_frames"].as_u64().unwrap() - actions[0]["state"]["mock_frames"].as_u64().unwrap(), 800);
            assert_eq!(actions[3]["state"]["snapshot"], "CombatFocus");
        }).unwrap().join().unwrap();
    }
}
