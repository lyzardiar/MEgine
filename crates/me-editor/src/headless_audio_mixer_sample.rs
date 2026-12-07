//! Production Editor Play capture with sample-addressed mixer actions.

use super::{Editor, Result, STEP, err, require, wav_header};
use crate::state::EditorState;
use me_audio::{AudioDeviceStatus, AudioEngine, AudioSource, ExternalHeadlessAudioClock, MixerCurve, MOCK_SAMPLE_RATE};
use me_ecs::{Entity, SceneRecordId};
use me_project::{Project, Role, StagingDir, audio_mixer::{MixerGroupId, MixerReverbDef, PROJECT_AUDIO_MIXER_REL_PATH}};
use me_script::{SceneSwitchQueue, SceneSwitchTarget};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, io::{BufWriter, Write}, path::{Path, PathBuf}};

pub(super) struct Options { steps: usize, actions: PathBuf, scene: Option<PathBuf> }

impl Options {
    pub(super) fn parse(args: &[String]) -> Result<Option<Self>> {
        let flag = |key: &str| -> Result<Option<&str>> {
            let Some(index) = args.iter().position(|arg| arg == key) else { return Ok(None); };
            args.get(index + 1).filter(|arg| !arg.starts_with("--")).map(|arg| Some(arg.as_str())).ok_or_else(|| format!("{key} requires a value"))
        };
        let Some(actions) = flag("--audio-capture-actions")? else { return Ok(None); };
        let steps = flag("--frames")?.ok_or("--audio-capture-actions requires --frames <fixed steps>")?.parse::<usize>().map_err(err)?;
        require((1..=(u32::MAX as usize - 36) / (STEP * 8)).contains(&steps), "capture frame count exceeds the Float32 WAV range")?;
        Ok(Some(Self { steps, actions: actions.into(), scene: flag("--scene")?.map(PathBuf::from) }))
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

    fn apply(&self, editor: &mut Editor) -> Result<Value> {
        let parse = |key: &str| key.parse::<me_base::AssetGuid>().map(MixerGroupId).map_err(err);
        let world = &mut editor.app.world;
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
            Self::Step => return Err("Step must render a full fixed block".into()),
        }
        Ok(observe(editor))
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
        let mut frame = start;
        let mut ticked = false;
        while frame < start + STEP {
            if let Some(action) = actions.peek().copied().filter(|action| action.frame == frame) {
                let before = editor.app.world.non_send::<AudioEngine>().stats().mock_frames;
                require(before - origin == frame as u64, format!("clock mismatch before action at {frame}"))?;
                if matches!(action.action, Operation::Step) {
                    require(frame == start && !ticked && editor.state.is_playing && editor.state.is_paused, "Step requires an unrendered, paused fixed-step boundary")?;
                    require(!actions.clone().nth(1).is_some_and(|action| action.frame < start + STEP), "Step overlaps another action")?;
                    let mut result = Err("Editor Step did not tick".into());
                    editor.state.step_play_frame_with(&mut editor.app, |_, app| {
                        app.tick_fixed_once();
                        result = render(app, &mut pcm);
                    });
                    result?;
                    require(editor.app.world.non_send::<AudioEngine>().session_paused(), "Step failed to restore pause")?;
                    applied.push(json!({"frame": frame, "actual_frame": before - origin, "action": action.action, "state": observe(&editor)}));
                    actions.next();
                    break;
                }
                if !action.action.lifecycle() && !ticked && editor.state.is_playing && !editor.state.is_paused {
                    editor.app.tick_fixed_once();
                    ticked = true;
                }
                require(!action.action.lifecycle() || !ticked, "lifecycle actions must precede mixer actions at a fixed-step boundary")?;
                let state = action.action.apply(&mut editor).map_err(|error| format!("action at frame {frame}: {error}"))?;
                applied.push(json!({"frame": frame, "actual_frame": before - origin, "action": action.action, "state": state}));
                actions.next();
                continue;
            }
            require(editor.state.is_playing && !editor.state.is_paused, format!("frame {frame}: resume, step or re-enter Play before rendering"))?;
            if !ticked { editor.app.tick_fixed_once(); ticked = true; }
            let end = actions.peek().map_or(start + STEP, |action| action.frame.min(start + STEP));
            render(&mut editor.app, &mut pcm[(frame - start) * 2..(end - start) * 2])?;
            frame = end;
        }
        for (channel, first) in first.iter_mut().enumerate().filter(|(_, first)| first.is_none()) {
            *first = pcm.chunks_exact(2).position(|frame| frame[channel] != 0.0).map(|offset| start + offset);
        }
        for (sample, target) in pcm.iter().zip(bytes.chunks_exact_mut(4)) { target.copy_from_slice(&sample.to_le_bytes()); }
        writer.write_all(&bytes).map_err(err)?;
    }
    writer.into_inner().map_err(err)?.sync_all().map_err(err)?;
    require(editor.app.world.non_send::<AudioEngine>().stats().mock_frames - origin == total as u64, "unexpected samples outside capture")?;
    require(mixer_bytes(&mixer_path)? == source_mixer, "capture changed the source Mixer file")?;
    let report = json!({"version": 2, "host": "editor", "step_hz": 60, "sample_rate": MOCK_SAMPLE_RATE, "channels": 2,
        "frames_per_step": STEP, "frame_count": total, "sample_count": total * 2, "first_capture_frame": 0,
        "calibration_origin_frame": plan.calibration_origin_frame, "first_nonzero_frame_by_channel": first, "actions": applied,
        "mixer_file_present": source_mixer.is_some(), "mixer_file_unchanged": true, "scene": editor.scene, "wav": "master.wav"});
    fs::write(stage.path().join("report.json"), serde_json::to_vec_pretty(&report).map_err(err)?).map_err(err)?;
    stage.publish(&output.join("editor-pcm")).map_err(err)?;
    println!("Audio Mixer Editor capture: {total} frames, {} actions", applied.len());
    Ok(())
}

fn mixer_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(err(error)),
    }
}

fn observe(editor: &Editor) -> Value {
    let audio = editor.app.world.non_send::<AudioEngine>();
    let group_volumes: serde_json::Map<String, Value> = editor.state.mixer.asset.groups.iter().filter_map(|group| {
        audio.mixer_group_volume(group.id).map(|volume| (group.id.0.to_string(), json!(volume)))
    }).collect();
    json!({"playing": editor.state.is_playing, "paused": audio.session_paused(), "steps": editor.state.play_step_count,
        "mock_frames": audio.stats().mock_frames, "snapshot": audio.active_mixer_snapshot().1, "group_volumes": group_volumes,
        "scene": editor.app.world.get_resource::<SceneSwitchQueue>().map(|queue| &queue.current.path)})
}

fn render(app: &mut me_app::App, pcm: &mut [f32]) -> Result {
    let mut audio = app.world.non_send_mut::<AudioEngine>();
    require(audio.device_status() == AudioDeviceStatus::Headless && audio.render_mock_into(pcm) == pcm.len() / 2, "missing production headless PCM frames")
}
