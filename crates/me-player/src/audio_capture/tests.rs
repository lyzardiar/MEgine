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
    fs::copy(fixture.join("ProjectSettings/AudioMixer.ron"), root.join("ProjectSettings/AudioMixer.ron")).unwrap();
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

    let mut app = crate::load_app(&project.root, Some(&selected.absolute), true).unwrap();
    let wav = root.join("captured.wav");
    run(&mut app, &project.root, Some(project.manifest.script_entry.clone()), &wav, 12).unwrap();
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
