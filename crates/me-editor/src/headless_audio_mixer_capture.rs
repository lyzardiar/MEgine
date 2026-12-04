//! Fixed-step captures from the production Editor master bus (MX-01 through MX-08).

use super::{AudioEngine, AudioSource, Editor, MASTER, PROJECT_AUDIO_MIXER_REL_PATH, Result, SFX, STEP, err, require, write_wav};
use me_audio::{AudioClipRef, AudioLoadType};
use serde_json::{Value, json};
use std::{fs, path::Path, sync::{Arc, atomic::{AtomicUsize, Ordering}}};

const FRAMES: [usize; 8] = [2400, 4000, 1600, 5600, 8000, 115200, 9600, 2400];
const STREAM: &str = "clips/bgm_pad_48k.ogg";
const REPLAY: &str = "mx07-replay.wav";

/// `output` is the parent verifier's validated artifact directory; each run uses fresh capture filenames.
pub(super) fn run(source: &Path, output: &Path) -> Result {
    let names = (1..=FRAMES.len()).map(|case| format!("mx{case:02}")).collect::<Vec<_>>();
    for name in names.iter().map(|name| format!("{name}.wav")).chain([REPLAY.into(), "receipt.json".into()]) {
        match fs::symlink_metadata(output.join(&name)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(err(error)),
            Ok(_) => return Err(format!("capture output already exists: {name}")),
        }
    }
    let stage = me_project::StagingDir::new(output).map_err(err)?;
    let mut receipt = json!({"entry": "pub(super) fn run(source: &Path, output: &Path) -> Result", "sample_rate": 48000,
        "frames_per_step": STEP, "checks": {}, "mx03": {}, "mx06": {}, "mx07": {}});
    let mut failures = 0;
    for (index, name) in names.iter().enumerate() {
        let case = index + 1;
        let result = (|| {
            let mut editor = Editor::new(source, &stage.path().join(name), stage.path())?;
            let samples = capture(case, &mut editor, output, &mut receipt)?;
            save_wave(stage.path(), output, &format!("{name}.wav"), &samples, FRAMES[index])?;
            check_observations(case, &receipt)
        })();
        receipt["checks"][name.as_str()] = match result {
            Ok(()) => json!({"passed": true, "frames": FRAMES[index]}),
            Err(error) => { failures += 1; json!({"passed": false, "error": error}) }
        };
    }
    let report = stage.path().join("receipt.json");
    fs::write(&report, serde_json::to_vec_pretty(&receipt).map_err(err)?).map_err(err)?;
    fs::rename(report, output.join("receipt.json")).map_err(err)?;
    require(failures == 0, format!("{failures} Editor mixer captures failed; see receipt.json"))
}

fn capture(case: usize, editor: &mut Editor, output: &Path, receipt: &mut Value) -> Result<Vec<f32>> {
    if case == 3 { return capture_orphan(editor, &mut receipt["mx03"]); }
    if case == 6 { return capture_stream(editor, &mut receipt["mx06"]); }
    if case == 7 { return capture_replay(editor, output, &mut receipt["mx07"]); }
    editor.play()?;
    let mut samples = Vec::new();
    match case {
        1 => {
            samples.extend(editor.step(1)?);
            editor.gain(MASTER, 0.5)?;
            editor.gain(SFX, 0.8)?;
            samples.extend(editor.step(1)?);
            editor.start("SfxStack")?;
            samples.extend(editor.step(1)?);
        }
        2 => {
            samples.extend(editor.step(1)?);
            for group in [SFX, MASTER, MASTER, SFX] {
                editor.mute(group)?;
                samples.extend(editor.step(1)?);
            }
        }
        4 | 5 => {
            editor.snapshot("CombatFocus", 1)?;
            if case == 5 {
                samples.extend(editor.step(3)?);
                editor.snapshot("PauseMenu", 1)?;
            }
            samples.extend(editor.step(7)?);
        }
        8 => {
            samples.extend(editor.step(1)?);
            editor.snapshot("CombatFocus", 0)?;
            samples.extend(editor.step(1)?);
            editor.snapshot("PauseMenu", 1)?;
            editor.snapshot("Default", 0)?;
            editor.snapshot("PauseMenu", 0)?;
            samples.extend(editor.step(1)?);
        }
        _ => unreachable!("unknown mixer capture case"),
    }
    Ok(samples)
}

fn capture_orphan(editor: &mut Editor, observation: &mut Value) -> Result<Vec<f32>> {
    let warnings = Arc::new(AtomicUsize::new(0));
    let result = tracing::subscriber::with_default(MissingGroupWarnings(warnings.clone()), || {
        editor.disable_fixture_autoplay()?;
        editor.play()?;
        editor.app.tick_fixed_once();
        editor.gain(MASTER, 0.5)?;
        editor.gain(SFX, 0.4)?;
        editor.start("LegacySfx")?;
        let orphan = editor.start("MissingGroup")?;
        let mut samples = editor.step(1)?;
        let weapons = editor.source("Weapons")?;
        let clip = editor.app.world.get::<AudioSource>(weapons).ok_or("missing Weapons AudioSource")?.clip.clone();
        editor.app.world.get_mut::<AudioSource>(orphan).ok_or("missing orphan AudioSource")?.clip = clip;
        {
            let mut audio = editor.app.world.non_send_mut::<AudioEngine>();
            let voice = audio.entity_voice(orphan).ok_or("missing orphan voice at switch")?;
            // MX-03 specifies a hard clip switch. Pausing the old voice suppresses the normal Stop tail.
            audio.pause_voice(voice);
        }
        editor.start("MissingGroup")?;
        editor.mute(SFX)?;
        samples.extend(editor.step(1)?);
        Ok(samples)
    });
    observation["missing_group_warn_count"] = json!(warnings.load(Ordering::Relaxed));
    result
}

fn capture_stream(editor: &mut Editor, observation: &mut Value) -> Result<Vec<f32>> {
    let entity = editor.source("StreamingMusic")?;
    let world = &mut editor.app.world;
    for (id, mut source) in world.query::<(me_ecs::Entity, &mut AudioSource)>().iter_mut(world) {
        if id != entity {
            source.play_on_awake = false;
            source.clip = AudioClipRef::None;
            source.clip_id.clear();
        }
    }
    editor.play()?;
    editor.start("StreamingMusic")?;
    let mut samples = editor.step(72)?;
    editor.snapshot("CombatFocus", 0)?;
    samples.extend(editor.step(72)?);
    let audio = editor.app.world.non_send::<AudioEngine>();
    observation["cached_bytes"] = json!(audio.cached_bytes());
    let voice = audio.entity_voice_telemetry(entity).ok_or("stream voice vanished")?;
    observation["underrun_count"] = json!(voice.underrun_count);
    require(voice.load_type == AudioLoadType::Streaming && voice.error.is_none(), format!("invalid streaming voice: {:?}, {:?}", voice.load_type, voice.error))?;
    Ok(samples)
}

fn capture_replay(editor: &mut Editor, output: &Path, observation: &mut Value) -> Result<Vec<f32>> {
    let config = editor.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let hash = || crate::headless_physics_3d::evidence::sha256(fs::File::open(&config).map_err(err)?);
    observation["audio_mixer_sha256_before"] = json!(hash()?);
    let source = editor.root.join(STREAM);
    let original = fs::read(&source).map_err(err)?;
    editor.play()?;
    let samples = editor.step(12)?;
    let entity = editor.start("StreamingMusic")?;
    let AudioClipRef::Asset { guid, .. } = editor.app.world.get::<AudioSource>(entity).ok_or("missing stream AudioSource")?.clip else {
        return Err("stream fixture must reference an imported asset".into());
    };
    let backing = me_asset::resolve_audio_backing(&editor.root, guid).map_err(err)?.path;
    editor.snapshot("PauseMenu", 1)?;
    editor.mute(MASTER)?;
    editor.step(1)?;
    require(editor.app.world.non_send::<AudioEngine>().entity_voice(entity).is_some(), "no active stream at Stop")?;
    editor.state.exit_play_mode(&mut editor.app);
    require(!editor.state.is_playing, "Stop failed")?;
    observation["scene_dirty"] = json!(editor.state.scene_dirty);
    observation["audio_mixer_sha256_after"] = json!(hash()?);

    // The engine reads the cooked payload, so probe it as well as the authored OGG in this isolated project.
    let (opened, deleted) = probe_stream_release(&source, observation, "source")?;
    let (backing_opened, backing_deleted) = probe_stream_release(&backing, observation, "backing")?;
    observation["stream_write_opened"] = json!(opened && backing_opened);
    observation["stream_deleted"] = json!(deleted && backing_deleted);
    if deleted { fs::write(&source, original).map_err(err)?; }

    editor.play()?;
    let replay = editor.step(1)?;
    observation["replay_first_frame_bits"] = json!([replay[0].to_bits(), replay[1].to_bits()]);
    save_wave(&editor.output, output, REPLAY, &replay, STEP)?;
    editor.state.exit_play_mode(&mut editor.app);
    Ok(samples)
}

fn probe_stream_release(path: &Path, observation: &mut Value, label: &str) -> Result<(bool, bool)> {
    require(path.is_file(), format!("missing {label} stream probe file"))?;
    let mut options = fs::OpenOptions::new();
    options.write(true);
    #[cfg(windows)] {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let opened = options.open(path).map(drop);
    let deleted = fs::remove_file(path);
    observation[label] = json!({"write_opened": opened.is_ok(), "deleted": deleted.is_ok(),
        "write_open_error": opened.as_ref().err().map(err), "delete_error": deleted.as_ref().err().map(err)});
    Ok((opened.is_ok(), deleted.is_ok()))
}

fn save_wave(stage: &Path, output: &Path, name: &str, samples: &[f32], frames: usize) -> Result {
    require(samples.len() == frames * 2 && samples.iter().all(|sample| sample.is_finite()), format!("{name}: expected {frames} finite stereo frames, got {} samples", samples.len()))?;
    let temporary = stage.join(name);
    write_wav(&temporary, samples)?;
    fs::rename(temporary, output.join(name)).map_err(err)
}

fn check_observations(case: usize, receipt: &Value) -> Result {
    match case {
        3 => require(receipt["mx03"]["missing_group_warn_count"] == 1, "expected one missing-group warning"),
        6 => require(receipt["mx06"]["cached_bytes"] == 0 && receipt["mx06"]["underrun_count"] == 0, "isolated OGG used PCM cache or underrun"),
        7 => {
            let row = &receipt["mx07"];
            require(row["scene_dirty"] == false && row["stream_write_opened"] == true && row["stream_deleted"] == true
                && row["audio_mixer_sha256_before"] == row["audio_mixer_sha256_after"], "Stop changed author state or failed to release stream files")?;
            require(row["replay_first_frame_bits"] == json!([0x3e800000, 0x3ea3d70b]), "second Play did not restore the first frame")
        }
        _ => Ok(()),
    }
}

struct MissingGroupWarnings(Arc<AtomicUsize>);

impl tracing::Subscriber for MissingGroupWarnings {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN && metadata.target() == "me_audio::mixer_session"
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id { tracing::span::Id::from_u64(1) }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct Message(bool);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" { self.0 = format!("{value:?}") == "missing audio mixer group; routing to Master"; }
            }
        }
        let mut message = Message(false);
        event.record(&mut message);
        if message.0 { self.0.fetch_add(1, Ordering::Relaxed); }
    }
}
