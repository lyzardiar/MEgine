//! Fixed-step Player audio receipt for the Pulse and Horizon acceptance assets.

mod metrics;

use crate::{audio_session::{self, engine, engine_mut}, begin_player_session_with_audio, canvas::PlayerCanvas, create_output_parent,
    end_player_session, read_player_scene, restore_player_scene};
use me_app::App;
use me_audio::{AudioClipRef, AudioDeviceStatus, AudioVoiceCommand, MOCK_SAMPLE_RATE};
use me_ecs::Entity;
use me_project::StagingDir;
use me_scene::{SceneAsset, SceneName};
use metrics::{BLOCK, Pcm, Point, released};
use serde_json::{Value, json};
use std::{fs, io::Write, path::{Path, PathBuf}};

const HORIZON: &str = "Horizon";
const PULSE: &str = "Pulse";
const STREAM_FRAMES: u64 = 3_072_000;
const WAV_FRAMES: u64 = 24_000;
const SEEK_FRAME: u64 = 2_976_000;

pub(crate) fn run(app: &mut App, project: &Path, scene: Option<&Path>, script: Option<String>, output: &Path, size: [u32; 2]) -> Result<(), String> {
    let path = project.join(scene.ok_or("audio report requires a startup scene")?);
    let scene = read_player_scene(&path)?;
    create_output_parent(output)?;
    let parent = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let stage = StagingDir::new(parent).map_err(|err| err.to_string())?;
    let stage_path = stage.path().canonicalize().map_err(|err| err.to_string())?;
    let profile = std::env::var("ME_AUDIO_UE_PROFILE").unwrap_or_else(|_|
        if scene.entities.iter().any(|record| record.name == HORIZON && record.audio_source.is_some()) { HORIZON.into() } else { PULSE.into() });
    require(matches!(profile.as_str(), HORIZON | PULSE), "audio report profile must be Horizon or Pulse")?;
    let run_kind = std::env::var("ME_AUDIO_UE_RUN_KIND").unwrap_or_else(|_|
        if project.join("Library/AudioStreams").is_dir() { "windows-package".into() } else { "project".into() });
    require(matches!(run_kind.as_str(), "project" | "windows-package"), "invalid audio report run kind")?;
    let mut report = json!({"schema": 2, "host": "player", "profile": profile, "run_kind": run_kind, "scene": scene.name, "checkpoints": {}});
    let result = {
        let mut run = Probe { app, project, path: &path, scene: &scene, script, stage: &stage_path, size, report: &mut report, peak: 0, fixed_steps: 0 };
        run.execute(&profile)
    };
    // Release on every outcome before the staging directory drops.
    end_player_session(app);
    if let Err(error) = &result { report["error"] = json!(error); }
    let bytes = serde_json::to_vec_pretty(&report).map_err(|err| err.to_string())?;
    fs::write(output, bytes).map_err(|err| format!("write {}: {err}", output.display()))?;
    result
}

struct Probe<'a> {
    app: &'a mut App,
    project: &'a Path,
    path: &'a Path,
    scene: &'a SceneAsset,
    script: Option<String>,
    stage: &'a Path,
    size: [u32; 2],
    report: &'a mut Value,
    peak: usize,
    fixed_steps: u32,
}

struct Started {
    entity: Entity,
    file_root: PathBuf,
    source: Option<PathBuf>,
}

impl Probe<'_> {
    fn start(&mut self, variant: &str, name: &str) -> Result<Started, String> {
        end_player_session(self.app);
        let mut scene = self.scene.clone();
        let mut hint = None;
        for record in &mut scene.entities {
            if record.name != name { record.audio_source = None; continue; }
            if let Some(source) = &record.audio_source && let AudioClipRef::Asset { path, .. } = &source.clip { hint = Some(path.clone()); }
        }
        let hint = hint.ok_or_else(|| format!("audio report fixture has no file on {name}"))?;
        restore_player_scene(self.app, self.project, self.path, &scene)?;
        let root = self.stage.join(variant);
        fs::create_dir(&root).map_err(|err| err.to_string())?;
        let source = self.project.join(hint);
        let source = if source.is_file() { Some(audio_session::copy_file(self.project, &source, &root)?) } else { None };
        let canvas = PlayerCanvas::new(self.app, self.size[0], self.size[1], 1.0, u32::MAX)?;
        let no_play = engine(&self.app.world).stats();
        begin_player_session_with_audio(self.app, self.project, self.script.clone(), Some(&root))?;
        if name == HORIZON {
            let mount = engine(&self.app.world).stats();
            require(mount.file_bytes_read == no_play.file_bytes_read && mount.active_streams == 0 && mount.cached_bytes == 0,
                "Horizon mount read payload or started the stream before scene synchronization")?;
            self.report["mount_payload_read_bytes"] = json!(mount.file_bytes_read - no_play.file_bytes_read);
        }
        let entity = self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world)
            .find_map(|(entity, value)| (value.0 == name).then_some(entity)).ok_or_else(|| format!("restored scene has no {name}"))?;
        if name == PULSE { engine_mut(&mut self.app.world).queue_entity_voice(entity, AudioVoiceCommand::Play); }
        canvas.refresh(self.app);
        let audio = engine_mut(&mut self.app.world);
        audio.set_mock_capture_capacity(BLOCK);
        self.peak = audio.stream_pool_reserved_bytes();
        self.fixed_steps = 0;
        Ok(Started { entity, file_root: root, source })
    }

    fn ticks(&mut self, count: u32, source_frame: u64, period: Option<u64>) -> Result<Pcm, String> {
        let mut pcm = Pcm::default();
        for _ in 0..count {
            self.app.tick_fixed_once();
            self.fixed_steps += 1;
            self.peak = self.peak.max(engine(&self.app.world).stream_pool_reserved_bytes());
            pcm.drain(self.app, source_frame, period)?;
        }
        Ok(pcm)
    }

    fn point(&mut self, name: &str, entity: Entity, pcm: Pcm) -> Result<Point, String> {
        let point = Point::sample(self.app, entity, self.peak, self.fixed_steps, pcm)?;
        self.report["checkpoints"][name] = json!(&point);
        Ok(point)
    }

    fn stream_point(&mut self, name: &str, entity: Entity, pcm: Pcm, expected: (&str, u64, u64, usize)) -> Result<Point, String> {
        let point = self.point(name, entity, pcm)?;
        point.verify(expected).and_then(|_| point.check_stream()).map_err(|err| format!("{name}: {err}"))?;
        Ok(point)
    }

    fn backing(&self, entity: Entity) -> Result<me_audio::StreamTelemetry, String> {
        engine(&self.app.world).entity_voice_telemetry(entity).and_then(|v| v.stream)
            .ok_or_else(|| "no active Horizon stream backing".into())
    }

    fn stopped(&mut self, name: &str, started: &Started, backing: &Path, before: u64) -> Result<(), String> {
        let point = self.point(name, started.entity, Pcm::default())?;
        point.verify(("Stopped", 0, 0, 0))?;
        released(engine(&self.app.world).stats(), before)?;
        overwrite_remove(&started.file_root, backing)?;
        if let Some(source) = &started.source { overwrite_remove(&started.file_root, source)?; }
        self.report["checkpoints"][name]["overwrite_remove_same_stack"] = json!(true);
        self.report["checkpoints"][name]["backing_overwrite_remove_same_stack"] = json!(true);
        self.report["checkpoints"][name]["source_overwrite_remove_same_stack"] = json!(started.source.as_ref().map(|_| true));
        // The next update must not reopen the old file or advance a retired decoder.
        self.app.tick_fixed_once();
        let after = engine(&self.app.world).stats();
        self.report["checkpoints"][name]["post_stop_open_stream_files"] = json!(after.open_stream_files);
        self.report["checkpoints"][name]["post_stop_read_bytes"] = json!(after.file_bytes_read);
        released(after, before)
    }

    fn execute(&mut self, profile: &str) -> Result<(), String> {
        require(engine(&self.app.world).device_status() == AudioDeviceStatus::Headless, "audio report did not start the headless Mock backend")?;
        self.report["backend"] = json!("MockBackend");
        self.report["sample_rate"] = json!(MOCK_SAMPLE_RATE);

        engine_mut(&mut self.app.world).enable_stream_read_trace();
        if profile == PULSE { return self.wav(); }

        let main = self.start("horizon", HORIZON)?;
        let entity = main.entity;
        let backing = self.backing(entity)?;
        let path = backing.backing_file.ok_or("Horizon is not using a file-backed stream")?;
        let relative = path.strip_prefix(&main.file_root).map_err(|_| "unexpected Horizon backing root")?;
        self.report["stream_backing"] = json!(relative.to_string_lossy().replace('\\', "/"));
        self.report["stream_payload_bytes"] = json!(backing.payload_bytes);
        self.report["stream_payload_offset"] = json!(backing.payload_offset);
        self.report["game_audio_widgets"] = json!(audio_widget_count(self.app));

        let initial = self.stream_point("S0", entity, Pcm::default(), ("Playing", 0, 0, 0))?;
        require(initial.source_frames == Some(STREAM_FRAMES) && initial.source_sample_rate == Some(MOCK_SAMPLE_RATE), "Horizon source format differs from fixture")?;
        let pcm = self.ticks(600, 0, None)?;
        let playing = self.stream_point("S1", entity, pcm, ("Playing", 480_000, 0, 480_000))?;
        require(initial.read_bytes < playing.read_bytes && playing.read_bytes < backing.payload_bytes, "Horizon read was not bounded and incremental")?;
        require(playing.rms.iter().all(|v| *v > 0.10) && (playing.rms[0] - playing.rms[1]).abs() > 0.0001, "Horizon stereo RMS")?;
        engine_mut(&mut self.app.world).pause_session();
        let mut pcm = Pcm::default();
        let mut pause_ticks = 0;
        for _ in 0..300 {
            self.app.tick_edit_only();
            pcm.drain(self.app, 480_000, None)?;
            pause_ticks += 1;
        }
        let paused = self.stream_point("S2", entity, pcm, ("Paused", 480_000, 0, 0))?;
        self.report["checkpoints"]["S2"]["pause_probe_ticks"] = json!(pause_ticks);
        require(paused.read_bytes == playing.read_bytes && paused.file_bytes_read == playing.file_bytes_read, "Horizon read while paused")?;

        engine_mut(&mut self.app.world).begin_session_step();
        let step = self.ticks(1, 480_000, None);
        engine_mut(&mut self.app.world).finish_session_step();
        self.stream_point("Step", entity, step?, ("Paused", 480_800, 0, 800))?;

        engine_mut(&mut self.app.world).resume_session();
        let pcm = self.ticks(120, 480_800, None)?;
        self.stream_point("S3", entity, pcm, ("Playing", 576_800, 0, 96_000))?;
        engine_mut(&mut self.app.world).queue_entity_voice(entity, AudioVoiceCommand::Seek(SEEK_FRAME));
        self.app.tick_edit_only();
        let pcm = self.ticks(300, SEEK_FRAME, Some(STREAM_FRAMES))?;
        let looped = self.stream_point("S4", entity, pcm, ("Playing", 144_000, 1, 240_000))?;
        require(looped.seam_delta.is_some_and(|delta| delta <= 0.05), "Horizon loop seam exceeded 0.05")?;
        let before = engine(&self.app.world).stats().file_bytes_read;
        end_player_session(self.app);
        self.stopped("S5", &main, &path, before)?;

        let replay = self.start("replay", HORIZON)?;
        let next = self.stream_point("Replay", replay.entity, Pcm::default(), ("Playing", 0, 0, 0))?;
        require(next.voice_id != initial.voice_id, "replay reused a retired voice")?;
        let _ = self.ticks(600, 0, None)?;
        engine_mut(&mut self.app.world).pause_session();
        self.app.tick_edit_only();
        engine_mut(&mut self.app.world).resume_session();
        let pcm = self.ticks(120, 480_000, None)?;
        self.stream_point("S3NoStep", replay.entity, pcm, ("Playing", 576_000, 0, 96_000))?;

        let path = self.backing(replay.entity)?.backing_file.ok_or("replay backing missing")?;
        let before = engine(&self.app.world).stats().file_bytes_read;
        self.switch()?;
        self.stopped("Switch", &replay, &path, before)
    }

    fn wav(&mut self) -> Result<(), String> {
        self.report["pulse_cached_before_mount"] = json!(engine(&self.app.world).cached_bytes());
        let wav = self.start("pulse", PULSE)?;
        self.report["game_audio_widgets"] = json!(audio_widget_count(self.app));
        let pcm = self.ticks(96, 0, Some(WAV_FRAMES))?;
        let point = self.point("Wav96", wav.entity, pcm)?;
        point.verify(("Playing", 4_800, 3, 76_800))?;
        require(point.cached_bytes == 192_000 && point.active_voices == 1 && point.active_streams == 0 && point.open_stream_files == 0
            && point.source_frames == Some(WAV_FRAMES) && point.source_sample_rate == Some(MOCK_SAMPLE_RATE),
            "Pulse must reside as one static stereo WAV")?;
        require(point.rms.iter().all(|v| *v > 0.05) && point.seam_delta.is_some_and(|delta| delta <= 0.05), "Pulse PCM or loop seam")?;
        let clip = engine(&self.app.world).entity_static_sound(wav.entity).ok_or("Pulse voice is not Kira static PCM")?;
        let points = [0, 4800, 6000, 12000, 18000, 23999];
        require(clip.frames.len() == WAV_FRAMES as usize, "Pulse PCM length")?;
        let samples: std::collections::BTreeMap<_, _> = points.into_iter().map(|index| {
            let frame = clip.frames[index];
            (index, [frame.left, frame.right])
        }).collect();
        let peak = clip.frames.iter().map(|frame| frame.left.abs().max(frame.right.abs())).fold(0.0f32, f32::max);
        self.report["decoded_wav"] = json!({"source": "KiraStaticSoundData", "sample_rate": clip.sample_rate,
            "frames": clip.frames.len(), "peak": peak, "samples": samples});
        Ok(())
    }

    fn switch(&mut self) -> Result<(), String> {
        let authored = ["Switch.mscene.bin", "Switch.mscene.ron"].map(|name| self.path.with_file_name(name)).into_iter().find(|path| path.is_file());
        let (path, scene, source) = if let Some(path) = authored {
            let scene = read_player_scene(&path)?;
            (path, scene, "authored")
        } else {
            // Deployments that publish only the startup scene still exercise normal scene replacement.
            let empty = SceneAsset { schema_version: self.scene.schema_version, name: "Switch".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: Vec::new() };
            (self.path.with_file_name("Switch.mscene.ron"), empty, "empty_scene_document")
        };
        require(scene.entities.iter().all(|record| record.audio_source.is_none()), "Switch must have no audio source")?;
        restore_player_scene(self.app, self.project, &path, &scene)?;
        self.report["switch_scene_source"] = json!(source);
        Ok(())
    }
}

fn audio_widget_count(app: &App) -> usize {
    let frame = app.world.resource::<me_ui_bridge::CanvasRuntime>().frame();
    frame.nodes.iter().filter(|node| app.world.get::<SceneName>(node.entity).is_some_and(|name|
        ["AudioImporter", "Fold_Audio", "AudioRuntime", "AudioPreview", "AudioMixer", "ProfMod_Audio"].iter().any(|prefix| name.0.starts_with(prefix)))).count()
}

fn overwrite_remove(root: &Path, file: &Path) -> Result<(), String> {
    let path = file.canonicalize().map_err(|err| err.to_string())?;
    require(path.starts_with(root) && path.is_file(), "audio unlock probe is outside its disposable copy")?;
    let mut options = fs::OpenOptions::new();
    options.write(true).truncate(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let mut copy = options.open(&path).map_err(|err| format!("exclusive reopen {}: {err}", path.display()))?;
    copy.write_all(b"Player audio backing release probe").and_then(|_| copy.sync_data()).map_err(|err| err.to_string())?;
    drop(copy);
    fs::remove_file(&path).map_err(|err| format!("remove {}: {err}", path.display()))
}

fn require(condition: bool, message: &str) -> Result<(), String> {
    if condition { Ok(()) } else { Err(message.to_owned()) }
}
