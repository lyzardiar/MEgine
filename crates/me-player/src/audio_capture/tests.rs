use super::*;

#[test]
fn wav_header_has_expected_riff_layout_and_size_limit() {
    let header = wav_header(12).unwrap();
    assert_eq!(&header, b"RIFF\x24\x2c\x01\x00WAVEfmt \x10\x00\x00\x00\x03\x00\x02\x00\x80\xbb\x00\x00\x00\xdc\x05\x00\x08\x00\x20\x00data\x00\x2c\x01\x00");
    assert_eq!(&wav_header(0).unwrap()[40..44], &[0; 4]);
    let max_steps = (u32::MAX - 36) / (STEP_FRAMES * FRAME_BYTES) as u32;
    assert!(wav_header(max_steps).is_ok());
    assert!(wav_header(max_steps + 1).is_err());
}

#[test]
fn cooked_startup_captures_twelve_production_steps() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let artifacts = repo.join("tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let fixture = repo.join("assets/audio-mixer-snapshots");
    let root = stage.path();
    for dir in ["scenes", "clips", "ProjectSettings", "scripts"] { fs::create_dir(root.join(dir)).unwrap(); }
    for file in fs::read_dir(fixture.join("clips")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), root.join("clips").join(file.file_name())).unwrap();
    }
    let mixer_ron = fs::read_to_string(fixture.join("ProjectSettings/AudioMixer.ron")).unwrap()
        .replacen("schema_version: 1,", "schema_version: 8,", 1);
    fs::write(root.join("ProjectSettings/AudioMixer.ron"), mixer_ron).unwrap();
    let mut scene = me_scene::load_scene_ron(&fixture.join("scenes/MixerVerify.mscene.ron")).unwrap();
    let cooked = "scenes/MixerVerify.mscene.bin";
    me_scene::save_scene_bin(&root.join(cooked), &scene).unwrap();
    let script = "scripts/main.js";
    fs::write(root.join(script), "globalThis.onBatchUpdate = () => { ME.log.info(ME.audio.getActiveSnapshot()); return 0; };").unwrap();
    fs::write(root.join("meproject.ron"), format!("(name: \"Mixer\", engine_version: \"2.0.0-alpha.0\", startup_scene: {cooked:?}, script_entry: {script:?})")).unwrap();
    fs::write(root.join("build-manifest.ron"), format!("(project_name: \"audio-mixer-snapshots\", startup_scene: {cooked:?})")).unwrap();
    let project = Project::open(root).unwrap();
    let source_hint = Path::new("assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron");
    let selected = resolve_scene(&project, Some(source_hint)).unwrap();
    assert_eq!(selected.relative, Path::new(cooked));
    assert_eq!(resolve_scene(&project, None).unwrap().absolute, selected.absolute);
    assert!(resolve_scene(&project, Some(Path::new("assets/wrong-project/scenes/MixerVerify.mscene.ron"))).is_err());

    let mut app = crate::load_app_scene(crate::new_player_app_with_audio(CaptureAudioPlugin), &project.root, Some(&selected.absolute)).unwrap();
    let wav = root.join("captured.wav");
    run(&mut app, &project.root, Some(project.manifest.script_entry.clone()), &wav, 12, None).unwrap();
    assert_eq!(app.world.resource::<me_app::Time>().frame_count, 12);
    assert_eq!(engine(&app.world).device_status(), AudioDeviceStatus::Headless);
    let logs = app.world.non_send_mut::<me_script::ScriptHost>().drain_logs();
    let snapshots: Vec<_> = logs.iter().filter(|entry| entry.origin.hook == "onBatchUpdate").map(|entry| entry.message.as_str()).collect();
    assert_eq!(snapshots, vec!["Default"; 12]);
    let bytes = fs::read(&wav).unwrap();
    assert_eq!(bytes.len(), 76_844);
    assert_eq!(&bytes[..44], &wav_header(12).unwrap());
    assert_eq!(bytes[44..].chunks_exact(FRAME_BYTES).len(), 9600);
    assert_first_frame(&bytes, [0.25, 0.32]);
    for step in bytes[44..].chunks_exact(STEP_FRAMES * FRAME_BYTES) {
        assert!(step.chunks_exact(4).map(|sample| f32::from_le_bytes(sample.try_into().unwrap())).any(|sample| sample.abs() > 0.1));
    }

    let (mixer, _) = me_project::audio_mixer::AudioMixerAsset::load_state(&project.root).for_runtime();
    scene.audio_startup_snapshot = Some(mixer.snapshots.iter().find(|snapshot| snapshot.name == "CombatFocus").unwrap().id);
    assert_eq!(engine(&app.world).active_voice_count(), 2);
    let combat = "scenes/Combat.mscene.bin";
    me_scene::save_scene_bin(&root.join(combat), &scene).unwrap();
    let entries = [(cooked, "MixerVerify"), (combat, "Combat")].into_iter().enumerate().map(|(index, (path, name))|
        me_project::BuiltSceneEntry { build_index: index as u32, guid: me_base::AssetGuid::from_hash(path.as_bytes()),
            short_name: name.into(), bundle_path: path.into(), source_path: String::new() }).collect::<Vec<_>>();
    fs::write(root.join("build-manifest.ron"), format!("(startup_scene: {cooked:?}, scenes: {})", ron::to_string(&entries).unwrap())).unwrap();
    let catalog = me_project::RuntimeSceneCatalog::from_build(&project).unwrap().unwrap();
    let scripts = me_script::ScriptSessionOptions::player(&project.root, Some(project.manifest.script_entry)).with_adapter(me_scene::SceneScriptHost);
    me_scene::scene_switch::begin(&mut app.world, catalog, cooked, scripts, 0);
    assert!(app.world.resource_mut::<me_script::SceneSwitchQueue>().request(me_script::SceneSwitchTarget::Index(1)));
    assert_eq!(crate::scene_switch::advance_with(&mut app.world, |_, _| Ok(())), Some(me_scene::scene_switch::SceneChangeKind::Single));
    assert_eq!(engine(&app.world).active_voice_count(), 0);
    assert_eq!(engine(&app.world).active_mixer_snapshot().1, "CombatFocus");
    app.tick_fixed_once();
    let mut switched = [0.0; STEP_FRAMES * CHANNELS];
    assert_eq!(engine_mut(&mut app.world).drain_mock_capture(&mut switched), STEP_FRAMES);
    for (sample, expected) in switched[..CHANNELS].iter().zip([0.5, 0.1]) {
        assert!((sample - expected).abs() <= 1e-5, "switched first frame sample {sample}, expected {expected}");
    }
    crate::end_player_session(&mut app);
    let logs = app.world.non_send_mut::<me_script::ScriptHost>().drain_logs();
    assert!(logs.iter().any(|entry| entry.origin.hook == "onBatchUpdate" && entry.message == "CombatFocus"));
}

fn assert_first_frame(wav: &[u8], expected: [f32; CHANNELS]) {
    for (sample, expected) in wav[44..52].chunks_exact(4).zip(expected) {
        let value = f32::from_le_bytes(sample.try_into().unwrap());
        assert!((value - expected).abs() <= 1e-5, "first frame sample {value}, expected {expected}");
    }
}

#[test]
fn spatial_audio_capture_tracks_switches_fallback_and_uninterrupted_voice() {
    use me_audio::{AudioListener, AudioSource};
    use me_base::Vec3;
    use me_ecs::{LocalTransform, SceneRecordId, SiblingIndex, WorldTransform};
    use me_render::Camera3D;
    use serde_json::{Value, json};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let root = stage.path();
    let mut app = crate::new_player_app_with_audio(CaptureAudioPlugin);
    for (order, (id, x, active)) in [(10, -10.0, true), (20, 10.0, false)].into_iter().enumerate() {
        app.world.spawn((SceneRecordId(id), SiblingIndex(order as u32), LocalTransform::from_translation(Vec3::X * x), WorldTransform::IDENTITY,
            Camera3D { active, ..Camera3D::default() }, AudioListener::default()));
    }
    app.world.spawn((SceneRecordId(30), LocalTransform::from_translation(Vec3::Z * 5.0), WorldTransform::IDENTITY, AudioListener { enabled: false }));
    app.world.spawn((SceneRecordId(100), LocalTransform::IDENTITY, WorldTransform::IDENTITY, AudioSource {
        clip_id: "beacon".into(), play_on_awake: true, looping: true, min_distance: 2.0, max_distance: 22.0, ..AudioSource::default()
    }));
    app.world.spawn((SceneRecordId(101), LocalTransform::from_translation(Vec3::X * 100.0), WorldTransform::IDENTITY, AudioSource {
        clip_id: "beacon".into(), spatial: false, volume: 0.8, ..AudioSource::default()
    }));
    engine_mut(&mut app.world).register_clip("beacon", me_audio::generate_sine_clip(750.0, 1.0, MOCK_SAMPLE_RATE));

    let actions = root.join("actions.json");
    let wav = root.join("take.wav");
    let report = root.join("report.json");
    fs::write(&actions, r#"{
        "version":1,"sources":[100,101],"steps":[
            {"step":1,"label":"SP-04a"},
            {"step":2,"label":"SP-04b","ops":[{"op":"set_camera_active","record_id":10,"active":false},{"op":"set_camera_active","record_id":20,"active":true}]},
            {"step":3,"label":"L-SEL-08","ops":[{"op":"set_camera_active","record_id":20,"active":false}]},
            {"step":4,"label":"SP-04c","ops":[{"op":"set_listener_enabled","record_id":20,"enabled":false},{"op":"set_listener_enabled","record_id":30,"enabled":true}]},
            {"step":5,"label":"SP-05a","ops":[{"op":"set_listener_enabled","record_id":10,"enabled":false},{"op":"set_listener_enabled","record_id":30,"enabled":false},
                {"op":"set_listener_enabled","record_id":20,"enabled":true},{"op":"set_camera_active","record_id":20,"active":true},{"op":"set_position","record_id":100,"position":[6,0,0]}]},
            {"step":6,"label":"SP-05b","ops":[{"op":"remove_listener","record_id":20}]},
            {"step":7,"label":"SP-05c","ops":[{"op":"create_listener","record_id":40,"position":[6,0,5]}]},
            {"step":8,"label":"SP-03d","ops":[{"op":"set_position","record_id":40,"position":[0,0,0]},{"op":"set_position","record_id":100,"position":[22,0,0]}]},
            {"step":9,"label":"SP-03e","ops":[{"op":"set_position","record_id":100,"position":[35,0,0]}]},
            {"step":10,"label":"SP-03f","ops":[{"op":"set_position","record_id":100,"position":[7,0,0]}]},
            {"step":11,"label":"SP-02b","ops":[{"op":"set_position","record_id":100,"position":[6,0,0]},{"op":"set_yaw","record_id":40,"degrees":90}]},
            {"step":12,"label":"despawn","ops":[{"op":"despawn_entity","record_id":40}]},
            {"step":13,"label":"SP-03g","ops":[{"op":"set_entity_active","record_id":100,"active":false},{"op":"play_source","record_id":101}]}
        ]
    }"#).unwrap();
    run(&mut app, root, None, &wav, 13, Some((&actions, &report))).unwrap();

    let report: Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(report["window"], json!([512, 768]));
    assert_eq!(report["frames_per_step"], 800);
    let rows = report["steps"].as_array().unwrap();
    assert_eq!(rows.len(), 13);
    assert_eq!(rows[1]["ops"].as_array().unwrap().len(), 2);
    assert_eq!(rows[2]["listener"]["conflict_record_ids"], json!([10, 20]));
    assert_eq!(rows[5]["listener"]["position"], json!([0.0, 0.0, 0.0]));
    assert_eq!(rows[5]["listener"]["right"], json!([1.0, 0.0, 0.0]));
    assert!(rows[10]["listener"]["right"][2].as_f64().unwrap() < -0.999);
    let expectations = [
        (Some(10), Some(0), [0.0, 0.424264]), (Some(20), Some(0), [0.424264, 0.0]), (Some(10), Some(1), [0.0, 0.424264]),
        (Some(30), Some(0), [0.425, 0.425]), (Some(20), Some(0), [0.636396, 0.0]), (None, None, [0.0, 0.565685]),
        (Some(40), Some(0), [0.425, 0.425]), (Some(40), Some(0), [0.0, 0.0]), (Some(40), Some(0), [0.0, 0.0]),
        (Some(40), Some(0), [0.0, 0.530330]), (Some(40), Some(0), [0.4, 0.4]), (None, None, [0.0, 0.565685]),
    ];
    let wav = fs::read(wav).unwrap();
    let voice_id = rows[0]["voices"][0]["voice_id"].as_u64().unwrap();
    let start_cursor = rows[0]["voices"][0]["cursor"].as_u64().unwrap();
    for (index, (row, (id, tier, peaks))) in rows.iter().zip(expectations).enumerate() {
        let listener = &row["listener"];
        assert_eq!(listener["active_record_id"], json!(id), "step {}", index + 1);
        assert_eq!(listener["tier"], json!(tier));
        assert_eq!(listener["fallback_origin"], id.is_none());
        let voice = &row["voices"][0];
        assert_eq!(voice["voice_id"], voice_id);
        assert_eq!(voice["cursor"], start_cursor + index as u64 * 800);
        assert_eq!(voice["state"], "Playing");
        for (channel, expected_peak) in peaks.into_iter().enumerate() {
            let offset = 44 + index * STEP_FRAMES * FRAME_BYTES;
            let window = &wav[offset + 512 * FRAME_BYTES..offset + 768 * FRAME_BYTES];
            let samples = window.chunks_exact(FRAME_BYTES).map(|frame| f32::from_le_bytes(frame[channel * 4..channel * 4 + 4].try_into().unwrap()) as f64);
            let peak = samples.clone().map(f64::abs).fold(0.0, f64::max);
            let rms = (samples.map(|sample| sample * sample).sum::<f64>() / 256.0).sqrt();
            assert_eq!(row["peak"][channel].as_f64().unwrap() as f32, peak as f32);
            assert!((row["rms"][channel].as_f64().unwrap() - rms).abs() < 1e-9);
            // The generated tone has half the amplitude of the specification fixture.
            assert!((peak - expected_peak / 2.0).abs() <= 1.5e-3, "step {} channel {channel} peak {peak}", index + 1);
            assert!((rms - expected_peak / (2.0 * 2.0_f64.sqrt())).abs() <= 1.5e-3);
        }
    }
    assert_eq!(rows[12]["voices"][0]["state"], "Stopped");
    assert_eq!(rows[12]["voices"][1]["state"], "Playing");
    for sample in rows[12]["peak"].as_array().unwrap() {
        assert!((sample.as_f64().unwrap() - 0.2).abs() <= 1.5e-3);
    }
    crate::end_player_session(&mut app);
}

#[test]
fn sample_audio_capture_renders_at_absolute_frames_and_reports_calibration() {
    use me_audio::{AudioBus, AudioSource, Frame};
    use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
    use me_project::audio_mixer::{AudioMixerAsset, MixerEchoDef, MixerGroupId, MixerLowPassDef, MixerReverbDef};
    use serde_json::{Value, json};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let root = stage.path();
    let mut mixer = AudioMixerAsset::builtin_default();
    let group = mixer.groups.iter_mut().find(|group| group.id == MixerGroupId::SFX).unwrap();
    group.reverb = Some(MixerReverbDef { bypass: true, wet: 1.0, decay_seconds: 0.5 });
    group.low_pass = Some(MixerLowPassDef { cutoff_hz: 20.0, bypass: true });
    group.echo = Some(MixerEchoDef { delay_ms: 10.0, feedback: 0.0, wet: 1.0, bypass: true });
    mixer.save(root).unwrap();

    let mut app = crate::new_player_app_with_audio(CaptureAudioPlugin);
    app.world.spawn((SceneRecordId(100), LocalTransform::IDENTITY, WorldTransform::IDENTITY, AudioSource {
        clip_id: "constant".into(), bus: AudioBus::Sfx, play_on_awake: true, spatial: false, ..AudioSource::default()
    }));
    let mut clip = me_audio::generate_sine_clip(0.0, 1.0, MOCK_SAMPLE_RATE);
    std::sync::Arc::get_mut(&mut clip.frames).unwrap().fill(Frame { left: 0.5, right: 0.0 });
    engine_mut(&mut app.world).register_clip("constant", clip);

    let actions = root.join("actions.json");
    let report = root.join("report.json");
    let wav = root.join("capture.wav");
    let sfx = MixerGroupId::SFX.0.to_string();
    let plan = json!({"version": 2, "calibration_origin_frame": 0, "actions": [
        {"frame": 801, "action": {"op": "set_low_pass", "group_id": sfx, "cutoff_hz": 20.0, "bypass": false}},
        {"frame": 801, "action": {"op": "snapshot", "key": "Default", "duration_frames": 0}},
        {"frame": 801, "action": {"op": "set_reverb", "group_id": sfx, "bypass": true, "wet": 1.0, "decay_seconds": 0.5}},
        {"frame": 1601, "action": {"op": "set_low_pass", "group_id": sfx, "cutoff_hz": 20.0, "bypass": true}},
        {"frame": 2001, "action": {"op": "set_echo", "group_id": sfx, "delay_ms": 10.0, "feedback": 0.0, "wet": 1.0, "bypass": false}},
        {"frame": 2601, "action": {"op": "set_echo", "group_id": sfx, "delay_ms": 10.0, "feedback": 0.0, "wet": 1.0, "bypass": true}},
        {"frame": 3200, "action": {"op": "set_solo", "group_id": sfx, "solo": true}},
        {"frame": 3201, "action": {"op": "set_reverb", "group_id": sfx, "bypass": false, "wet": 1.0, "decay_seconds": 0.5}},
        {"frame": 4800, "action": {"op": "set_mute", "group_id": sfx, "muted": true}},
        {"frame": 4800, "action": {"op": "stop_source", "record_id": 100}},
        {"frame": 5001, "action": {"op": "snapshot", "key": "Default", "duration_frames": 1600}},
    ]});
    fs::write(&actions, serde_json::to_vec(&plan).unwrap()).unwrap();
    run(&mut app, root, None, &wav, 8, Some((&actions, &report))).unwrap();
    assert_eq!(app.world.resource::<me_app::Time>().frame_count, 8);
    let bytes = fs::read(wav).unwrap();
    assert_eq!(bytes.len(), 44 + 6400 * FRAME_BYTES);
    let sample = |frame: usize| f32::from_le_bytes(bytes[44 + frame * FRAME_BYTES..48 + frame * FRAME_BYTES].try_into().unwrap());
    assert_eq!(sample(801), 0.5);
    assert!(sample(1041) < 0.3);
    assert_eq!(sample(1841), 0.5);
    assert_eq!(sample(2001), 0.5);
    assert_eq!(sample(2481).to_bits(), 0);
    assert_eq!(sample(2482), 0.5);
    assert_eq!(sample(3200), 0.5);
    for offset in 0..=240 {
        assert!((sample(3201 + offset) - 0.5 * (1.0 - offset as f32 / 240.0)).abs() <= 1e-6, "offset {offset}");
    }
    assert!(sample(4799) > 0.0);
    assert_eq!(sample(4800).to_bits(), 0);
    let report: Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(report["frame_count"], 6400);
    assert_eq!(report["sample_count"], 12800);
    assert_eq!(report["calibration_origin_frame"], 0);
    assert_eq!(report["first_nonzero_frame_by_channel"], json!([0, null]));
    assert_eq!(report["mixer_file_unchanged"], true);
    for (actual, planned) in report["actions"].as_array().unwrap().iter().zip(plan["actions"].as_array().unwrap()) {
        assert_eq!(actual["action"], planned["action"]);
    }
    let actual = report["actions"].as_array().unwrap().iter().map(|row| row["actual_frame"].as_u64().unwrap()).collect::<Vec<_>>();
    assert_eq!(actual, [801, 801, 801, 1601, 2001, 2601, 3200, 3201, 4800, 4800, 5001]);
    crate::end_player_session(&mut app);
}

#[test]
fn cmp05_player_reads_v5_and_sample_addresses_compressor_bypass() {
    use me_audio::{AudioBus, AudioSource, Frame};
    use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
    use me_project::audio_mixer::{AudioMixerAsset, MixerCompressorDef, MixerGroupId, PROJECT_AUDIO_MIXER_REL_PATH};
    use serde_json::{Value, json};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let root = stage.path();
    let mut mixer = AudioMixerAsset::builtin_default();
    let def = MixerCompressorDef { threshold_db: -12.0412, ratio: 2.0, attack_ms: 10.0, release_ms: 50.0, bypass: false };
    mixer.groups.iter_mut().find(|group| group.id == MixerGroupId::SFX).unwrap().compressor = Some(def);
    mixer.save(root).unwrap();
    let archive = root.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let original = fs::read(&archive).unwrap();

    let mut app = crate::new_player_app_with_audio(CaptureAudioPlugin);
    app.world.spawn((SceneRecordId(100), LocalTransform::IDENTITY, WorldTransform::IDENTITY, AudioSource {
        clip_id: "compressor-fixture".into(), bus: AudioBus::Sfx, play_on_awake: true, spatial: false, looping: true, ..AudioSource::default()
    }));
    let mut clip = me_audio::generate_sine_clip(0.0, 1.0, MOCK_SAMPLE_RATE);
    std::sync::Arc::get_mut(&mut clip.frames).unwrap().fill(Frame::new(0.5, -0.125));
    engine_mut(&mut app.world).register_clip("compressor-fixture", clip);
    let actions = root.join("actions.json");
    let report = root.join("report.json");
    let wav = root.join("capture.wav");
    let operation = |frame, bypass| json!({"frame": frame, "action": {"op": "set_compressor", "group_id": MixerGroupId::SFX.0.to_string(),
        "threshold_db": def.threshold_db, "ratio": def.ratio, "attack_ms": def.attack_ms, "release_ms": def.release_ms, "bypass": bypass}});
    fs::write(&actions, json!({"version": 2, "calibration_origin_frame": 0, "actions": [operation(48001, true), operation(48481, false)]}).to_string()).unwrap();
    run(&mut app, root, None, &wav, 61, Some((&actions, &report))).unwrap();
    let bytes = fs::read(wav).unwrap();
    let q = 10.0 * 2.0_f64.log10();
    for (n, frame) in bytes[44..].chunks_exact(FRAME_BYTES).enumerate() {
        let (steps, enabled) = if n < 48001 { (n + 1, 1.0) }
            else if n < 48481 { (n + 1, 1.0 - ((n - 48001).min(240) as f64 / 240.0)) }
            else { (n - 48481, (n - 48481).min(240) as f64 / 240.0) };
        let db = q * (1.0 - (-(steps as f64) / 480.0).exp());
        let gain = 1.0 + enabled * (10.0_f64.powf(-db / 20.0) - 1.0);
        for (channel, input) in frame.chunks_exact(4).zip([0.5_f32, -0.125]) {
            let actual = f32::from_le_bytes(channel.try_into().unwrap());
            assert!((f64::from(actual) - f64::from(input) * gain).abs() <= 2e-5, "frame {n}: {actual}");
            if enabled == 0.0 { assert_eq!(actual.to_bits(), input.to_bits(), "frame {n}"); }
        }
    }
    let report: Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(report["actions"][0]["actual_frame"], 48001);
    assert_eq!(report["actions"][1]["actual_frame"], 48481);
    assert_eq!(report["mixer_file_unchanged"], true);
    assert_eq!(fs::read(archive).unwrap(), original);
    crate::end_player_session(&mut app);
}

#[test]
fn sample_audio_capture_switches_cooked_scene_at_the_boundary() {
    use me_audio::{AudioBus, AudioSource, Frame};
    use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
    use me_project::audio_mixer::{AudioMixerAsset, MixerGroupId, MixerLowPassDef, SceneLoadMixerPolicy};
    use serde_json::{Value, json};

    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = repo.join("assets/audio-mixer-snapshots");
    let artifacts = repo.join("tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let root = stage.path();
    let (source, target) = ("take.mscene.bin", "silent.mscene.bin");
    let mut silent = me_scene::load_scene_ron(&fixture.join("scenes/MixerVerify.mscene.ron")).unwrap();
    silent.entities.clear();
    silent.audio_startup_snapshot = None;
    me_scene::save_scene_bin(&root.join(source), &silent).unwrap();
    me_scene::save_scene_bin(&root.join(target), &silent).unwrap();
    fs::write(root.join("meproject.ron"), format!("(name: \"Mixer\", engine_version: \"2.0.0-alpha.0\", startup_scene: {source:?})")).unwrap();
    let entries: Vec<_> = [(source, "take"), (target, "silent")].into_iter().enumerate().map(|(index, (path, name))|
        me_project::BuiltSceneEntry { build_index: index as u32, guid: me_base::AssetGuid::from_hash(path.as_bytes()),
            short_name: name.into(), bundle_path: path.into(), source_path: format!("{name}.mscene.ron") }).collect();
    fs::write(root.join("build-manifest.ron"), format!("(startup_scene: {source:?}, scenes: {})", ron::to_string(&entries).unwrap())).unwrap();
    let project = Project::open(root).unwrap();
    let root = project.root.as_path();
    let actions = root.join("switch.json");
    fs::write(&actions, json!({"version": 2, "calibration_origin_frame": 0, "actions": [
        {"frame": 800, "action": {"op": "snapshot", "key": "CombatFocus", "duration_frames": 0}},
        {"frame": 800, "action": {"op": "switch_scene", "path": "silent.mscene.ron"}},
    ]}).to_string()).unwrap();

    let mixer_ron = fs::read_to_string(fixture.join("ProjectSettings/AudioMixer.ron")).unwrap()
        .replacen("schema_version: 1,", "schema_version: 8,", 1);
    let mut mixer = AudioMixerAsset::from_ron(&mixer_ron).unwrap();
    mixer.groups.iter_mut().find(|group| group.id == MixerGroupId::SFX).unwrap().low_pass = Some(MixerLowPassDef { cutoff_hz: 1000.0, bypass: false });
    for (policy, snapshot) in [(SceneLoadMixerPolicy::KeepCurrentSnapshot, "CombatFocus"), (SceneLoadMixerPolicy::ResetToStartupSnapshot, "Default")] {
        mixer.scene_load_policy = policy;
        mixer.save(root).unwrap();
        let mut app = crate::load_app_scene(crate::new_player_app_with_audio(CaptureAudioPlugin), root, Some(&root.join(source))).unwrap();
        app.world.spawn((SceneRecordId(100), LocalTransform::IDENTITY, WorldTransform::IDENTITY, AudioSource {
            clip_id: "pulse".into(), bus: AudioBus::Sfx, play_on_awake: true, spatial: false, ..AudioSource::default()
        }));
        let mut clip = me_audio::generate_sine_clip(0.0, 1.0, MOCK_SAMPLE_RATE);
        std::sync::Arc::get_mut(&mut clip.frames).unwrap()[799] = Frame { left: 0.5, right: 0.0 };
        engine_mut(&mut app.world).register_clip("pulse", clip);
        let scripts = me_script::ScriptSessionOptions::player(root, None).with_adapter(me_scene::SceneScriptHost);
        let catalog = me_project::RuntimeSceneCatalog::from_build(&project).unwrap().unwrap();
        me_scene::scene_switch::begin(&mut app.world, catalog, "take.mscene.ron", scripts, 0);
        let wav = root.join(format!("{snapshot}.wav"));
        let report = root.join(format!("{snapshot}.json"));
        run(&mut app, root, None, &wav, 7, Some((&actions, &report))).unwrap();
        let report: Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        assert_eq!(report["start_state"]["scene"], "take.mscene.ron");
        assert_eq!(report["actions"][0]["actual_frame"], 800);
        assert_eq!(report["actions"][0]["state"]["snapshot"], "CombatFocus");
        assert_eq!(report["actions"][1]["actual_frame"], 800);
        assert_eq!(report["actions"][1]["state"]["snapshot"], snapshot);
        assert_eq!(report["actions"][1]["state"]["scene"], "silent.mscene.ron");
        assert_eq!(report["sample_count"], 11200);
        assert_eq!(report["first_nonzero_frame_by_channel"], json!([799, null]));
        assert!(fs::read(wav).unwrap()[44 + 800 * FRAME_BYTES..].iter().all(|&byte| byte == 0));
        crate::end_player_session(&mut app);
    }
}
