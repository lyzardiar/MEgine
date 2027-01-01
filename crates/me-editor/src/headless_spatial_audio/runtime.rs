use super::*;
use me_audio::{AudioListener, AudioSource, PlaybackState, VoiceTelemetry};
use me_ecs::LocalTransform;
use me_scene::{capture_scene_document, format::{load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron}, spatial_audio_replay::{Replay, window_metrics}};

pub(super) const TOLERANCE: f64 = 1.5e-3;

// Peak references from spatial-audio-authoring §4.3. The 750 Hz fixture has four
// whole periods in the capture window, with RMS = peak / sqrt(2).
type Reference = ([f64; 2], Option<u64>);
fn references(case: &str) -> &'static [Reference] {
    match case {
        "SP-01" => &[([0.565685, 0.0], Some(10)), ([0.537587, 0.268794], Some(10)), ([0.425, 0.425], Some(10)),
            ([0.268794, 0.537587], Some(10)), ([0.0, 0.565685], Some(10)), ([0.5, 0.5], Some(10))],
        "SP-02" => &[([0.0, 0.565685], Some(10)), ([0.4, 0.4], Some(10)), ([0.565685, 0.0], Some(10)), ([0.4, 0.4], Some(10))],
        "SP-03" => &[([0.0, 0.707107], Some(10)), ([0.0, 0.707107], Some(10)), ([0.0, 0.353553], Some(10)),
            ([0.0, 0.0], Some(10)), ([0.0, 0.0], Some(10)), ([0.0, 0.530330], Some(10)), ([0.4, 0.4], Some(10))],
        "SP-04" => &[([0.0, 0.424264], Some(10)), ([0.424264, 0.0], Some(20)), ([0.425, 0.425], Some(30))],
        "SP-05" => &[([0.636396, 0.0], Some(20)), ([0.0, 0.565685], None), ([0.425, 0.425], Some(40))],
        _ => unreachable!("registered fixture case"),
    }
}

pub(super) fn sample(editor: &mut Editor, case: &str, count: u32, player: Option<&Path>, rows: &mut Vec<Value>) -> Result<Value> {
    let plan = Replay::load(&Path::new(PROJECT).join(format!("replays/{case}.json")), count)?;
    require(plan.last_step() == count, "fixture step count changed")?;
    editor.command("PlayButton")?;
    require(editor.state.is_playing, "Play did not start")?;
    let sources = plan.bind_sources(&mut editor.app.world)?;
    ui::dock(&mut editor.state, 1440, 380.0, "game_view");
    editor.audio_mut().set_mock_capture_capacity(STEP_FRAMES + 1);
    let mut previous = None;
    let mut errors = Vec::new();
    for (index, &(expected_peak, listener)) in references(case).iter().enumerate() {
        let step = index as u32 + 1;
        plan.apply(&mut editor.app.world, step)?;
        editor.app.tick_fixed_once();
        let pcm = editor.drain_step()?;
        let mut row = plan.observe(&editor.app.world, &sources, step, &pcm);
        let suffix = char::from(b'a' + index as u8);
        let expected_rms = expected_peak.map(|sample| sample * std::f64::consts::FRAC_1_SQRT_2);
        let record_id = if case == "SP-03" && step == count { 101 } else { 100 };
        let source = sources.iter().find(|source| source.0 == record_id).ok_or("fixture omitted source record")?;
        let voice = editor.audio().entity_voice_telemetry(source.1);
        editor.select(record_id)?;
        let readout = ui::readout(&editor.tree([1440, 900]));
        let checked = (|| {
            require(row["label"] == format!("{case}{suffix}"), "fixture label mismatch")?;
            require(row["listener"]["active_record_id"] == json!(listener) && row["listener"]["conflict_record_ids"] == json!([]),
                format!("unexpected listener: {}", row["listener"]))?;
            if listener.is_none() {
                require(row["listener"]["position"] == json!([0.0, 0.0, 0.0]) && row["listener"]["right"] == json!([1.0, 0.0, 0.0]), "fallback pose changed")?;
            }
            let voice = voice.as_ref().ok_or("expected active voice")?;
            require(voice.state == PlaybackState::Playing && voice.underrun_count == 0, "voice stopped or underrun")?;
            if record_id == 100 {
                if let Some(before) = previous.as_ref() { require(frame_delta(before, voice) == Some(STEP_FRAMES as u64), "original voice did not advance by one step")?; }
            }
            compare_metrics(&row, expected_peak, expected_rms)
        })();
        row["inspector_readout"] = outcome(readout.and_then(|text| {
            let power = expected_peak.map(|sample| sample * sample);
            let gain = (2.0 * (power[0] + power[1])).sqrt();
            let pan = (power[0] + power[1] > 0.0).then(|| (power[1] - power[0]) / (power[0] + power[1]));
            let displayed = |field: &str| text.split_once(field).and_then(|(_, value)| value.split_whitespace().next()).and_then(|value| value.parse::<f64>().ok());
            require(displayed("Gain ").is_some_and(|value| (value - gain).abs() <= 0.0051), format!("Inspector gain mismatch: {text}"))?;
            if let Some(pan) = pan {
                require(displayed("Pan ").is_some_and(|value| (value - pan).abs() <= 0.0051),
                    format!("Inspector pan mismatch: {text}"))?;
            }
            Ok(json!(text))
        }));
        previous = voice;
        row["reference"] = json!({"peak": expected_peak, "rms": expected_rms, "listener_record_id": listener});
        row["check"] = outcome(checked.map(|error| json!({"max_abs_error": error})));
        if row["check"]["passed"] != true { errors.push(format!("{case}{suffix}: {}", row["check"]["error"])); }
        rows.push(row);
    }
    require(errors.is_empty(), errors.join("; "))?;
    let comparison = player.map(|root| compare_player(&root.join(format!("{case}.json")), rows)).transpose()?;
    Ok(json!({"steps": rows.len(), "player_max_abs_error": comparison}))
}

fn compare_metrics(row: &Value, peak: [f64; 2], rms: [f64; 2]) -> Result<f64> {
    let mut max_error: f64 = 0.0;
    for (key, expected) in [("peak", peak), ("rms", rms)] {
        for (ch, expected) in expected.into_iter().enumerate() {
            let actual = row[key][ch].as_f64().ok_or_else(|| format!("missing finite {key}[{ch}]"))?;
            max_error = max_error.max((actual - expected).abs());
        }
    }
    require(max_error <= TOLERANCE, format!("fixed-window absolute error {max_error} exceeds {TOLERANCE}"))?;
    Ok(max_error)
}

fn compare_player(path: &Path, rows: &[Value]) -> Result<f64> {
    let player: Value = serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)?;
    require(player["version"] == 1 && player["window"] == json!([WINDOW.start, WINDOW.end]) && player["step_hz"] == 60
        && player["sample_rate"] == me_audio::MOCK_SAMPLE_RATE && player["frames_per_step"] == STEP_FRAMES, "Player receipt format mismatch")?;
    let steps = player["steps"].as_array().filter(|steps| steps.len() == rows.len()).ok_or("Player receipt step count mismatch")?;
    let mut max: f64 = 0.0;
    for (row, player) in rows.iter().zip(steps) {
        for key in ["step", "label", "ops"] {
            require(row[key] == player[key], format!("Player {key} mismatch at {}", row["label"]))?;
        }
        for key in ["active_record_id", "tier", "conflict_record_ids", "fallback_origin"] {
            require(row["listener"][key] == player["listener"][key], format!("Player listener {key} mismatch at {}", row["label"]))?;
        }
        for key in ["position", "right"] {
            let components = |listener: &Value| listener[key].as_array().filter(|values| values.len() == 3)
                .and_then(|values| Some([values[0].as_f64()?, values[1].as_f64()?, values[2].as_f64()?]));
            let actual = components(&row["listener"]).ok_or("invalid Editor listener vector")?;
            let expected = components(&player["listener"]).ok_or("invalid Player listener vector")?;
            require(actual.into_iter().zip(expected).all(|(a, b)| (a - b).abs() <= 1e-5),
                format!("Player listener {key} mismatch at {}", row["label"]))?;
        }
        let voices = player["voices"].as_array().filter(|voices| Some(voices.len()) == row["voices"].as_array().map(Vec::len)).ok_or("Player voice count mismatch")?;
        for (editor, player) in row["voices"].as_array().unwrap().iter().zip(voices) {
            for key in ["record_id", "cursor", "loop_count", "state"] {
                require(editor[key] == player[key], format!("Player voice {key} mismatch at {}", row["label"]))?;
            }
        }
        let pair = |key| -> Result<[f64; 2]> {
            Ok([player[key][0].as_f64().ok_or("Player left metric missing")?, player[key][1].as_f64().ok_or("Player right metric missing")?])
        };
        max = max.max(compare_metrics(row, pair("peak")?, pair("rms")?)?);
    }
    Ok(max)
}

pub(super) fn frame_delta(before: &VoiceTelemetry, after: &VoiceTelemetry) -> Option<u64> {
    if before.id != after.id || before.total_frames != after.total_frames { return None; }
    after.loop_count.checked_mul(after.total_frames)?.checked_add(after.cursor)?
        .checked_sub(before.loop_count.checked_mul(before.total_frames)?.checked_add(before.cursor)?)
}

impl Editor {
    pub(super) fn drain_step(&mut self) -> Result<[f32; STEP_FRAMES * 2]> {
        let mut pcm = [0.0; STEP_FRAMES * 2];
        let frames = self.audio_mut().drain_mock_capture(&mut pcm);
        require(frames == STEP_FRAMES, format!("expected {STEP_FRAMES} frames, captured {frames}"))?;
        require(pcm.iter().all(|x| x.is_finite()), "non-finite PCM")?;
        Ok(pcm)
    }

    pub(super) fn voice(&mut self, id: u64) -> Result<VoiceTelemetry> {
        let entity = self.entity(id)?;
        self.audio().entity_voice_telemetry(entity).ok_or_else(|| format!("no voice for {id}"))
    }
}

pub(super) fn lifecycle(editor: &mut Editor) -> Result<Value> {
    let mut phases = serde_json::Map::new();
    let audition_and_transport = transport(editor, &mut phases);
    let archive_path = Path::new(PROJECT).join("scenes/SpatialArena.mscene.ron");
    let roundtrip = Editor::new(&editor.root.join("archive")).and_then(|mut archive| archives(&mut archive, &archive_path));
    let failed = audition_and_transport.is_err() || roundtrip.is_err();
    Ok(json!({"passed": !failed, "transport": outcome(audition_and_transport.map(|()| json!(true))), "phases": phases, "archive_roundtrip": outcome(roundtrip)}))
}

fn transport(editor: &mut Editor, phases: &mut serde_json::Map<String, Value>) -> Result {
    let source = editor.select(100)?;
    editor.app.world.get_mut::<LocalTransform>(source).ok_or("fixture source transform")?.translation[0] = -6.0;
    editor.app.tick_edit_only();
    for value in ["1.25", "1.0", "1.5"] {
        require(crate::state::audio::actions::write_number(&mut editor.state, &mut editor.app, "AudioEdit_Pitch", value), "could not seed SP-06 history")?;
    }
    editor.state.undo(&mut editor.app).ok_or("could not seed SP-06 redo history")?;
    editor.state.save_current_scene(&mut editor.app);
    let before = capture_scene_document(&mut editor.app.world, "SP-06");
    let history = editor.history();
    let dirty = editor.state.scene_dirty;
    require(!dirty && history[0] > 0 && history[1] > 0 && editor.audio().active_voice_count() == 0, "SP-06 requires saved and silent editor state with populated undo and redo")?;
    let labels = history_labels(editor);
    editor.command("AudioSrcPreviewPlayPauseBtn")?;
    let preview = editor.audio().preview_telemetry().ok_or("audition did not start")?;
    let mut pcm = [0.0; STEP_FRAMES * 2];
    require(editor.audio_mut().render_mock_into(&mut pcm) == STEP_FRAMES, "incomplete audition block")?;
    let (peak, rms) = window_metrics(&pcm);
    phases.insert("audition".into(), json!({"voice_id": preview.id.0, "cursor": preview.cursor, "peak": peak, "rms": rms,
        "undo_before": history[0], "undo_after": editor.history()[0], "dirty": editor.state.scene_dirty, "active_voice_count": editor.audio().active_voice_count()}));
    compare_metrics(&json!({"peak": peak, "rms": rms}), [0.5; 2], [0.353552; 2])?;
    require(editor.history() == history && editor.state.scene_dirty == dirty && editor.audio().active_voice_count() == 1, "audition changed authoring state or was not exclusive")?;

    editor.command("PlayButton")?;
    require(editor.state.is_playing && editor.audio().preview_slot().is_none(), "Play did not close audition")?;
    editor.app.tick_fixed_once();
    let playing = editor.voice(100)?;
    phases.insert("play".into(), json!({"voice_id": playing.id.0, "cursor": playing.cursor, "active_voice_count": editor.audio().active_voice_count()}));
    require(playing.state == PlaybackState::Playing && playing.cursor == STEP_FRAMES as u64 && editor.audio().active_voice_count() == 1,
        "Play did not start and advance the sole authored voice")?;
    let west = editor.entity(10)?;
    let east = editor.entity(20)?;
    let source = editor.entity(100)?;
    editor.app.world.entity_mut(west).remove::<AudioListener>();
    editor.app.world.get_mut::<me_render::Camera3D>(west).unwrap().active = false;
    editor.app.world.get_mut::<me_render::Camera3D>(east).unwrap().active = true;
    editor.app.world.get_mut::<LocalTransform>(source).unwrap().translation[0] = 12.0;
    editor.app.world.get_mut::<AudioSource>(source).unwrap().min_distance = 4.0;
    editor.command("PauseButton")?;
    editor.app.tick_edit_only();
    let paused = editor.voice(100)?;
    let pause_delta = frame_delta(&playing, &paused);
    phases.insert("pause".into(), json!({"voice_id": paused.id.0, "cursor": paused.cursor, "advanced": pause_delta}));
    require(editor.state.is_paused && paused.state == PlaybackState::Paused && pause_delta == Some(0), "Pause did not freeze the original voice")?;
    editor.audio_mut().set_mock_capture_capacity(STEP_FRAMES + 1);
    editor.command("StepButton")?;
    let stepped = editor.voice(100)?;
    let pcm = editor.drain_step()?;
    let (step_peak, step_rms) = window_metrics(&pcm);
    let listener = editor.audio().listener_telemetry().active_record_id;
    let step_delta = frame_delta(&paused, &stepped);
    phases.insert("step".into(), json!({"voice_id": stepped.id.0, "cursor": stepped.cursor, "advanced": step_delta, "listener_record_id": listener, "peak": step_peak, "rms": step_rms}));
    require(step_delta == Some(STEP_FRAMES as u64) && stepped.state == PlaybackState::Paused && listener == Some(20), "Step did not advance 800 frames on the same voice or apply the listener switch")?;
    compare_metrics(&json!({"peak": step_peak, "rms": step_rms}), [0.0, std::f64::consts::FRAC_1_SQRT_2], [0.0, 0.5])?;
    editor.command("StopButton")?;
    let after = capture_scene_document(&mut editor.app.world, "SP-06");
    let selected = editor.entity(100)?;
    require(before == after && editor.state.selected == Some(selected) && editor.history() == history && history_labels(editor) == labels && editor.state.scene_dirty == dirty
        && !editor.state.is_playing && editor.audio().active_voice_count() == 0 && editor.audio().stats().open_stream_files == 0, "Stop failed to restore authoring snapshot or release voices")?;
    phases.insert("stop".into(), json!({"archive_restored": true, "selection_restored": true, "history": history, "dirty": dirty, "active_voice_count": 0, "open_stream_files": 0}));
    Ok(())
}

fn history_labels(editor: &Editor) -> (Vec<(u64, String)>, Vec<(u64, String)>) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_labels(), log.redo_labels())
}

fn archives(editor: &mut Editor, modern: &Path) -> Result<Value> {
    let mut versions = Vec::new();
    let legacy = editor.root.join("Legacy.mscene.ron");
    let resaved = editor.root.join("Resaved.mscene.ron");
    for version in 2..=19 {
        fs::write(&legacy, format!(r#"(schema_version:{version}, name:"Legacy", entities:[(stable_id:1, name:"Unbound", tag:"", parent_id:None, translation:(0.0,0.0,0.0), rotation:(0.0,0.0,0.0,1.0), scale:(1.0,1.0,1.0))])"#)).map_err(err)?;
        editor.state.open_scene_document(&legacy, &mut editor.app)?;
        let scene = capture_scene_document(&mut editor.app.world, "Legacy");
        require(!editor.state.scene_dirty && scene.entities.len() == 1 && scene.entities[0].audio_listener.is_none() && scene.entities[0].audio_source.is_none(), format!("legacy v{version} acquired a component or dirty flag"))?;
        save_scene_ron(&resaved, &scene).map_err(err)?;
        let first = fs::read(&resaved).map_err(err)?;
        let reloaded = load_scene_ron(&resaved).map_err(err)?;
        save_scene_ron(&resaved, &reloaded).map_err(err)?;
        require(reloaded == scene && fs::read(&resaved).map_err(err)? == first, format!("legacy v{version} changed on second save"))?;
        versions.push(version);
    }
    let mut listener_world = me_ecs::World::new();
    listener_world.spawn((LocalTransform::IDENTITY, me_scene::SceneName("ActiveListener".into()), AudioListener { enabled: true }));
    listener_world.spawn((LocalTransform::IDENTITY, me_scene::SceneName("SilentNode".into())));
    let listener_doc = capture_scene_document(&mut listener_world, "ListenerRoundtrip");
    let released = editor.root.join("ListenerRoundtrip.mscene.bin");
    save_scene_bin(&released, &listener_doc).map_err(err)?;
    editor.state.open_scene_document(&released, &mut editor.app)?;
    let migrated = capture_scene_document(&mut editor.app.world, "ListenerRoundtrip");
    require(!editor.state.scene_dirty && migrated.schema_version == me_scene::SCENE_SCHEMA_VERSION
        && migrated.entities.iter().any(|record| record.audio_listener.is_some_and(|listener| listener.enabled))
        && migrated.entities.iter().any(|record| record.audio_listener.is_none()), "current binary listener round-trip lost presence or enabled state")?;
    save_scene_ron(&resaved, &migrated).map_err(err)?;
    require(load_scene_ron(&resaved).map_err(err)? == migrated, "current binary listener round-trip did not match RON")?;
    let current = load_scene_ron(modern).map_err(err)?;
    let binary = editor.root.join("Current.mscene.bin");
    save_scene_ron(&resaved, &current).map_err(err)?;
    save_scene_bin(&binary, &current).map_err(err)?;
    require(load_scene_ron(&resaved).map_err(err)? == current && load_scene_bin(&binary).map_err(err)? == current, "current spatial RON or binary archive lost authoring data")?;
    for path in [&resaved, &binary] {
        editor.state.open_scene_document(path, &mut editor.app)?;
        let source = editor.entity(100)?;
        let west = editor.entity(10)?;
        require(!editor.state.scene_dirty && editor.audio().active_voice_count() == 0
            && editor.app.world.get::<AudioSource>(source).is_some_and(|source| source.spatial && source.min_distance == 2.0 && source.max_distance == 22.0)
            && editor.app.world.get::<AudioListener>(west).is_some_and(|listener| listener.enabled), "Editor did not reopen current archive with its authored state")?;
    }
    Ok(json!({"legacy_ron_versions": versions, "released_binary_version": current.schema_version, "current_schema": current.schema_version, "current_formats": ["RON", "binary"], "stable_on_second_save": true}))
}
