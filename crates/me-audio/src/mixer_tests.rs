use super::*;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerGroupOverride, MixerSnapshotDef};

const WEAPONS: MixerGroupId = MixerGroupId(me_base::AssetGuid([8; 16]));
const COMBAT: MixerSnapshotId = MixerSnapshotId(me_base::AssetGuid([9; 16]));
const QUIET: MixerSnapshotId = MixerSnapshotId(me_base::AssetGuid([10; 16]));

fn asset() -> AudioMixerAsset {
    let mut asset = AudioMixerAsset::builtin_default();
    asset.groups.push(MixerGroupDef { id: WEAPONS, name: "Weapons".into(), output: Some(MixerGroupId::SFX), volume: 0.5, muted: false, reverb: None, low_pass: None, compressor: None, echo: None, processing: Default::default(), insert_order: None, sends: Vec::new() });
    asset.snapshots.push(MixerSnapshotDef {
        id: COMBAT, name: "Combat".into(), overrides: [
            (WEAPONS, MixerGroupOverride { volume: 1.0, muted: None }),
            (MixerGroupId::MUSIC, MixerGroupOverride { volume: 0.25, muted: None }),
        ].into(),
    });
    asset.snapshots.push(MixerSnapshotDef {
        id: QUIET, name: "Quiet".into(), overrides: [
            (WEAPONS, MixerGroupOverride { volume: 1.0, muted: None }),
            (MixerGroupId::SFX, MixerGroupOverride { volume: 1.0, muted: Some(true) }),
        ].into(),
    });
    asset
}

fn calibrated(engine: &mut AudioEngine) {
    for (name, frame) in [("left", Frame::new(0.5, 0.0)), ("right", Frame::new(0.0, 0.4))] {
        engine.register_clip(name, StaticSoundData { sample_rate: MOCK_SAMPLE_RATE, frames: vec![frame; 4_800].into(), settings: Default::default(), slice: None });
    }
}

fn start(engine: &mut AudioEngine, entity: me_ecs::Entity, name: &str, bus: AudioBus, output_group: Option<MixerGroupRef>) -> VoiceId {
    engine.play_entity_voice(entity, &AudioSource { clip_id: name.into(), bus, output_group, looping: true, ..Default::default() }, 1.0, 0.0).unwrap()
}

fn assert_stereo(pcm: &[f32], frame: usize, left: f32, right: f32) {
    assert!((pcm[frame * 2] - left).abs() <= 1e-7 && (pcm[frame * 2 + 1] - right).abs() <= 1e-7,
        "frame {frame}: {:?} expected [{left}, {right}]", &pcm[frame * 2..frame * 2 + 2]);
}

#[test]
fn mixer_insert_order_output_reassignment_changes_native_path_gain() {
    let mut config = asset();
    config.groups.iter_mut().find(|group| group.id == MixerGroupId::MUSIC).unwrap().volume = 0.25;
    let mix = |config, path| {
        let mut audio = AudioEngine::new_headless();
        audio.apply_mixer_asset(config).unwrap();
        calibrated(&mut audio);
        let reference = audio.mixer_group(path).unwrap();
        assert_eq!(reference.id, WEAPONS);
        let mut world = me_ecs::World::new();
        start(&mut audio, world.spawn_empty().id(), "left", AudioBus::Sfx, Some(reference));
        render(&mut audio, 1)
    };
    assert_stereo(&mix(config.clone(), "Sfx/Weapons"), 0, 0.25, 0.0);
    config.groups.iter_mut().find(|group| group.id == WEAPONS).unwrap().output = Some(MixerGroupId::MUSIC);
    assert_stereo(&mix(config, "Music/Weapons"), 0, 0.0625, 0.0);
}

#[test]
fn legacy_four_buses_preserve_sample_bits() {
    let mut engine = AudioEngine::new_headless();
    let mut world = me_ecs::World::new();
    calibrated(&mut engine);
    let cases = [(AudioBus::Master, 0.0625), (AudioBus::Music, 0.125), (AudioBus::Sfx, 0.25), (AudioBus::Ui, 0.5)];
    for (bus, gain) in cases {
        let src = AudioSource { clip_id: "left".into(), bus, ..Default::default() };
        engine.play_entity_voice(world.spawn_empty().id(), &src, gain, 0.0).unwrap();
    }
    let expected = (((0.5f32 * 0.125 + 0.5 * 0.25) + 0.5 * 0.5) + 0.5 * 0.0625).to_bits();
    assert!(render(&mut engine, 800).chunks_exact(2).all(|frame| [frame[0].to_bits(), frame[1].to_bits()] == [expected, 0]));
    assert_eq!(AudioSource::default().bus, AudioBus::Sfx);
    assert_eq!(AudioSource::default().output_group, None);
}

#[test]
fn hierarchy_orphan_mute_solo_and_recovery() {
    let mut engine = AudioEngine::new_headless();
    let mut world = me_ecs::World::new();
    calibrated(&mut engine);
    engine.apply_mixer_asset(asset()).unwrap();
    let weapons = engine.mixer_group("Master/Sfx/Weapons").unwrap();
    assert_eq!(engine.mixer_group("Sfx/Weapons"), Some(weapons.clone()));
    start(&mut engine, world.spawn_empty().id(), "left", AudioBus::Sfx, Some(weapons));
    start(&mut engine, world.spawn_empty().id(), "left", AudioBus::Sfx, None);
    start(&mut engine, world.spawn_empty().id(), "right", AudioBus::Music, None);
    engine.set_mixer_group_volume(MixerGroupId::SFX, 0.8, 0.0).unwrap();
    engine.set_mixer_group_volume(MixerGroupId::MASTER, 0.5, 0.0).unwrap();
    assert_stereo(&render(&mut engine, 1), 0, 0.3, 0.2);
    engine.set_mixer_group_solo(WEAPONS, true).unwrap();
    assert_stereo(&render(&mut engine, 1), 0, 0.1, 0.0);
    engine.set_mixer_group_muted(MixerGroupId::SFX, true, 0.0).unwrap();
    let pcm = render(&mut engine, 1);
    assert_eq!(pcm[0].to_bits(), 0);
    assert_eq!(engine.mixer_group_muted(WEAPONS), Some(false));
    engine.set_mixer_group_muted(MixerGroupId::SFX, false, 0.0).unwrap();
    assert_stereo(&render(&mut engine, 1), 0, 0.1, 0.0);

    engine.stop_all_voices();
    engine.apply_mixer_asset(AudioMixerAsset::builtin_default()).unwrap();
    let orphan = MixerGroupRef { id: WEAPONS, name_hint: "Weapons".into() };
    let source = AudioSource { clip_id: "left".into(), output_group: Some(orphan.clone()), looping: true, ..Default::default() };
    let id = engine.play_entity_voice(world.spawn_empty().id(), &source, 1.0, 0.0).unwrap();
    for _ in 0..3 {
        engine.update_bound_voice(id, VoiceParams::from_source(&source, 1.0, 0.0), source.output_group.as_ref()).unwrap();
    }
    assert_eq!(source.output_group, Some(orphan));
    assert_eq!(engine.mixer_diagnostics.orphans.len(), 1);
    assert_stereo(&render(&mut engine, 10), 0, 0.5, 0.0);
    engine.apply_mixer_asset(asset()).unwrap();
    let pcm = render(&mut engine, 481);
    for (frame, expected) in [(0, 0.5), (240, 0.375), (479, 0.5 - 0.25 * 479.0 / 480.0), (480, 0.25)] {
        assert_stereo(&pcm, frame, expected, 0.0);
    }
    assert_eq!(voice(&engine, id).cursor, 491);
}

fn snapshot_engine() -> AudioEngine {
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(asset()).unwrap();
    calibrated(&mut engine);
    let mut world = me_ecs::World::new();
    let weapons = engine.mixer_group("Weapons");
    start(&mut engine, world.spawn_empty().id(), "left", AudioBus::Sfx, weapons);
    start(&mut engine, world.spawn_empty().id(), "right", AudioBus::Music, None);
    engine
}

#[test]
fn three_curves_and_exact_first_and_last_samples() {
    for (curve, quarter, midpoint) in [
        (MixerCurve::LinearAmplitude, 0.625, 0.75),
        (MixerCurve::SmoothStep, 0.578125, 0.75),
        (MixerCurve::EqualPower, 0.59986245, 0.7905694),
    ] {
        let mut engine = snapshot_engine();
        engine.transition_to_snapshot("Combat", 0.1, curve).unwrap();
        assert_eq!(engine.active_mixer_snapshot(), (COMBAT, "Combat"));
        assert!(engine.is_snapshot_transitioning());
        let pcm = render(&mut engine, 4_801);
        assert_stereo(&pcm, 0, 0.25, 0.4);
        assert!((pcm[2_400] - quarter * 0.5).abs() < 1e-7);
        assert!((pcm[4_800] - midpoint * 0.5).abs() < 1e-7);
        assert_stereo(&pcm, 4_800, 0.5, 0.1);
        assert!(!engine.is_snapshot_transitioning());
    }
    let mut engine = snapshot_engine();
    engine.transition_to_snapshot("Combat", 0.0, MixerCurve::LinearAmplitude).unwrap();
    assert_stereo(&render(&mut engine, 1), 0, 0.5, 0.1);
    engine.transition_to_snapshot("Quiet", f64::INFINITY, MixerCurve::EqualPower).unwrap();
    assert_stereo(&render(&mut engine, 1), 0, 0.0, 0.4);
}

#[test]
fn snapshot_interruption_last_valid_request_and_manual_detach() {
    let mut engine = snapshot_engine();
    engine.transition_to_snapshot("Quiet", 0.0, MixerCurve::LinearAmplitude).unwrap();
    engine.transition_to_snapshot("Combat", 0.1, MixerCurve::LinearAmplitude).unwrap();
    assert!(matches!(engine.transition_to_snapshot("", 0.0, MixerCurve::LinearAmplitude), Err(AudioError::SnapshotNotFound(_))));
    assert_stereo(&render(&mut engine, 2_400), 0, 0.25, 0.4);
    engine.transition_to_snapshot("Quiet", 0.1, MixerCurve::LinearAmplitude).unwrap();
    let pcm = render(&mut engine, 1_200);
    assert_stereo(&pcm, 0, 0.375, 0.25);
    assert_eq!(engine.mixer_group_muted(MixerGroupId::SFX), Some(false));
    engine.transition_to_snapshot("Default", 0.1, MixerCurve::LinearAmplitude).unwrap();
    assert_stereo(&render(&mut engine, 1), 0, 0.3046875, 0.2875);
    engine.set_mixer_group_volume(WEAPONS, 0.8, 0.0).unwrap();
    engine.set_mixer_group_muted(MixerGroupId::MUSIC, true, 0.0).unwrap();
    let pcm = render(&mut engine, 4_800);
    assert_stereo(&pcm, 4_799, 0.4, 0.0);
    assert!(!engine.is_snapshot_transitioning());
    assert_eq!(engine.mixer_group_muted(MixerGroupId::SFX), Some(false));
    engine.transition_to_snapshot("Quiet", 0.005, MixerCurve::LinearAmplitude).unwrap();
    let pcm = render(&mut engine, 241);
    assert_stereo(&pcm, 0, 0.4, 0.0);
    assert_eq!(pcm[480].to_bits(), 0);
    assert_eq!(engine.mixer_group_muted(MixerGroupId::SFX), Some(true));
    engine.transition_to_snapshot("Combat", 0.005, MixerCurve::LinearAmplitude).unwrap();
    let pcm = render(&mut engine, 241);
    assert_eq!(pcm[0].to_bits(), 0);
    assert_stereo(&pcm, 120, 0.25, 0.25);
    assert_stereo(&pcm, 240, 0.5, 0.1);
    assert_eq!(engine.mixer_group_muted(MixerGroupId::SFX), Some(false));
}

#[test]
fn streaming_rebind_uses_one_consumer_and_240_frames() {
    let mut engine = AudioEngine::new_headless();
    let pcm = 8192i16.to_le_bytes().repeat(72_000);
    let file = FileFixture::new(&pcm);
    let clip = add(&mut engine, header(AudioLoadType::Streaming, AudioPayloadEncoding::PcmI16Le, 72_000, pcm.len()), &file, 0);
    engine.set_mixer_group_volume(MixerGroupId::MUSIC, 0.0, 0.0).unwrap();
    let params = VoiceParams { loop_region: Some([0, 1000]), ..looping(AudioBus::Sfx) };
    let id = engine.play_ref(&clip, params).unwrap();
    assert_eq!(engine.advance_mock(1.0 / 60.0), 800);
    let before = voice(&engine, id).stream.unwrap();
    engine.update_voice(id, VoiceParams { bus: AudioBus::Music, ..params }).unwrap();
    let pcm = render(&mut engine, 241);
    for (frame, expected) in [(0, 0.25), (120, 0.125), (239, 0.25 * (1.0 - 239.0 / 240.0)), (240, 0.0)] {
        assert_stereo(&pcm, frame, expected, expected);
    }
    let after = voice(&engine, id);
    assert_eq!((after.cursor, after.loop_count, after.underrun_count), (41, 1, 0));
    assert_eq!(after.stream.unwrap().bytes_read, before.bytes_read);
    assert_eq!((engine.played_count(), engine.stats().open_stream_files, engine.active_stream_count()), (1, 1, 1));
}

#[test]
fn scene_session_and_fallback_keep_deterministic_clock() {
    let mut engine = snapshot_engine();
    engine.set_mixer_group_volume(WEAPONS, 0.75, 0.0).unwrap();
    engine.set_mixer_group_solo(WEAPONS, true).unwrap();
    engine.begin_play_session();
    assert_eq!(engine.active_voice_count(), 0);
    assert_eq!(engine.mixer_group_solo(WEAPONS), Some(false));
    engine.transition_to_snapshot("Combat", 0.1, MixerCurve::LinearAmplitude).unwrap();
    engine.set_mock_capture_capacity(800);
    assert_eq!(engine.advance_mock(1.0 / 60.0), 800);
    engine.pause_session();
    render(&mut engine, 128);
    assert_eq!(engine.mixer_group_volume(WEAPONS), Some(0.5 + 0.5 / 6.0));
    assert_eq!(engine.step_session(1.0 / 60.0), 800);
    let mut capture = [0.0; 1600];
    assert_eq!(engine.drain_mock_capture(&mut capture), 800);
    assert_eq!(engine.mixer_group_volume(WEAPONS), Some(0.5 + 0.5 / 3.0));
    engine.simulate_device_loss();
    assert!(engine.poll_audio_device());
    assert!(engine.is_snapshot_transitioning());
    engine.resume_session();
    for _ in 0..4 { assert_eq!(engine.advance_mock(1.0 / 60.0), 800); }
    assert_eq!(engine.mixer_group_volume(WEAPONS), Some(1.0));
    assert!(!engine.is_snapshot_transitioning());
    engine.reset_mixer_for_scene(Some(QUIET)).unwrap();
    assert_eq!(engine.active_mixer_snapshot(), (QUIET, "Quiet"));
    assert_eq!(engine.mixer_group_muted(MixerGroupId::SFX), Some(true));
    engine.end_play_session();
    assert_eq!(engine.active_mixer_snapshot().0, MixerSnapshotId::DEFAULT);
    assert_eq!(engine.mixer_group_volume(WEAPONS), Some(0.75));
    assert_eq!(engine.mixer_group_solo(WEAPONS), Some(true));
}

#[test]
fn blocked_project_mixer_falls_back_without_writing() {
    use me_project::audio_mixer::PROJECT_AUDIO_MIXER_REL_PATH;

    let guard = FileFixture::new(&[]);
    let project = guard.0.with_extension("project");
    struct ProjectCleanup(PathBuf);
    impl Drop for ProjectCleanup {
        fn drop(&mut self) {
            let settings = self.0.join("ProjectSettings");
            let _ = fs::remove_file(self.0.join(PROJECT_AUDIO_MIXER_REL_PATH));
            let _ = fs::remove_dir(settings);
            let _ = fs::remove_dir(&self.0);
        }
    }

    fs::create_dir(&project).unwrap();
    let _cleanup = ProjectCleanup(project.clone());
    let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let mut engine = AudioEngine::new_headless();
    engine.load_project_mixer(&project).unwrap();
    assert!(!path.exists());
    fs::create_dir(path.parent().unwrap()).unwrap();
    for bytes in [b"(schema_version: 122)".as_slice(), b"corrupt (".as_slice()] {
        engine.apply_mixer_asset(asset()).unwrap();
        fs::write(&path, bytes).unwrap();
        engine.load_project_mixer(&project).unwrap();
        assert!(engine.mixer_group("Weapons").is_none());
        assert_eq!(engine.active_mixer_snapshot().0, MixerSnapshotId::DEFAULT);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}

#[test]
fn keep_current_scene_policy_preserves_the_transition() {
    let mut engine = AudioEngine::new_headless();
    let mut config = asset();
    config.scene_load_policy = me_project::audio_mixer::SceneLoadMixerPolicy::KeepCurrentSnapshot;
    engine.apply_mixer_asset(config).unwrap();
    engine.begin_play_session();
    engine.transition_to_snapshot("Combat", 0.1, MixerCurve::LinearAmplitude).unwrap();
    engine.advance_mock(1.0 / 60.0);
    engine.reset_mixer_for_scene(None).unwrap();
    assert_eq!(engine.active_mixer_snapshot().0, COMBAT);
    assert!(engine.is_snapshot_transitioning());
    engine.reset_mixer_for_scene(Some(QUIET)).unwrap();
    assert_eq!(engine.active_mixer_snapshot().0, QUIET);
    assert!(!engine.is_snapshot_transitioning());
}

#[test]
fn queued_session_step_consumes_exactly_800_even_inside_a_renderer_callback() {
    let mut engine = AudioEngine::new_headless();
    calibrated(&mut engine);
    engine.begin_play_session();
    let mut world = me_ecs::World::new();
    let id = start(&mut engine, world.spawn_empty().id(), "left", AudioBus::Sfx, None);
    engine.pause_session();
    engine.mixer.request_step(800);
    let pcm = render(&mut engine, 1000);
    assert_stereo(&pcm, 0, 0.5, 0.0);
    assert_stereo(&pcm, 799, 0.5, 0.0);
    assert!(pcm[1600..].iter().all(|value| value.to_bits() == 0));
    assert_eq!(voice(&engine, id).cursor, 800);
    assert_eq!(voice(&engine, id).state, PlaybackState::Paused);
}
