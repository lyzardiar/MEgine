use super::*;
use me_base::AssetGuid;
use me_project::audio_mixer::{AudioMixerAsset, AudioMixerLoadState, MixerGroupDef, MixerGroupOverride, MixerSnapshotDef, PROJECT_AUDIO_MIXER_REL_PATH, SceneLoadMixerPolicy};

const A: MixerGroupId = MixerGroupId(AssetGuid([21; 16]));
const B: MixerGroupId = MixerGroupId(AssetGuid([22; 16]));
const LOW: MixerSnapshotId = MixerSnapshotId(AssetGuid([23; 16]));
const MUTE: MixerSnapshotId = MixerSnapshotId(AssetGuid([24; 16]));
const DELAYS: [usize; 4] = [1423, 1789, 1999, 2221];
const FULL: MixerReverbDef = MixerReverbDef { wet: 1.0, decay_seconds: 0.5, bypass: false };

fn graph(insert: MixerGroupId, reverb: MixerReverbDef) -> AudioMixerAsset {
    let mut asset = AudioMixerAsset::builtin_default();
    for (id, name) in [(A, "A"), (B, "B")] {
        asset.groups.push(MixerGroupDef { id, name: name.into(), output: Some(MixerGroupId::SFX), volume: 1.0, muted: false, reverb: None });
    }
    asset.groups.iter_mut().find(|g| g.id == insert).unwrap().reverb = Some(reverb);
    for (id, name, volume, muted) in [(LOW, "Low", 0.25, false), (MUTE, "Mute", 1.0, true)] {
        asset.snapshots.push(MixerSnapshotDef { id, name: name.into(), overrides: [(A, MixerGroupOverride { volume, muted: Some(muted) })].into() });
    }
    asset
}

fn engine(insert: MixerGroupId, reverb: MixerReverbDef) -> AudioEngine {
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(graph(insert, reverb)).unwrap();
    engine
}

fn play(engine: &mut AudioEngine, bus: AudioBus, group: Option<MixerGroupId>, frames: Vec<Frame>) -> VoiceId {
    let mut world = me_ecs::World::new();
    let entity = world.spawn_empty().id();
    play_on(engine, entity, bus, group, frames)
}

fn play_on(engine: &mut AudioEngine, entity: me_ecs::Entity, bus: AudioBus, group: Option<MixerGroupId>, frames: Vec<Frame>) -> VoiceId {
    let clip_id = format!("fixture-{entity:?}");
    engine.register_clip(&clip_id, StaticSoundData { sample_rate: MOCK_SAMPLE_RATE, frames: frames.into(), settings: Default::default(), slice: None });
    let output_group = group.map(|id| MixerGroupRef { id, name_hint: "fixture".into() });
    engine.play_entity_voice(entity, &AudioSource { clip_id, bus, output_group, ..Default::default() }, 1.0, 0.0).unwrap()
}

fn pulse(engine: &mut AudioEngine) -> VoiceId {
    let mut frames = vec![Frame::ZERO; 30_000];
    frames[0] = Frame::new(0.5, 0.0);
    play(engine, AudioBus::Sfx, Some(A), frames)
}

fn response(n: usize) -> f64 {
    DELAYS.into_iter().filter(|&d| n != 0 && n % d == 0)
        .map(|d| 0.125 * 10_f64.powf(-3.0 * (n - d) as f64 / 24_000.0)).sum()
}

fn close(actual: f32, expected: f64, n: usize) {
    assert!((f64::from(actual) - expected).abs() <= 1e-6, "frame {n}: {actual} != {expected}");
}

fn silence(pcm: &[f32]) { assert!(pcm.iter().all(|x| x.to_bits() == 0)); }

fn compare(pcm: &[f32], start: usize, gain: impl Fn(usize) -> f64) {
    for (n, frame) in pcm.chunks_exact(2).enumerate().map(|(n, frame)| (n + start, frame)) {
        let expected = response(n) * gain(n);
        close(frame[0], expected, n);
        if expected == 0.0 { silence(&frame[..1]); }
        silence(&frame[1..]);
    }
}

#[test]
fn rv01_dry_bits_legacy_and_insert_states() {
    let guard = FileFixture::new(&[]);
    let root = guard.0.with_extension("mixer");
    let path = root.join(PROJECT_AUDIO_MIXER_REL_PATH);
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join(PROJECT_AUDIO_MIXER_REL_PATH));
            let _ = fs::remove_dir(self.0.join("ProjectSettings"));
            let _ = fs::remove_dir(&self.0);
        }
    }
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _cleanup = Cleanup(root.clone());
    let pattern = [Frame::new(0.5, -0.25), Frame::new(-0.125, 0.0625), Frame::ZERO, Frame::new(0.0, -0.5)];
    let input: Vec<_> = pattern.into_iter().cycle().take(5_000).collect();
    let mut baseline = Vec::new();
    for mode in 0..6 {
        let mut engine = AudioEngine::new_headless();
        let mut asset = AudioMixerAsset::builtin_default();
        let mut source = None;
        match mode {
            0 => assert!(matches!(AudioMixerAsset::load_state(&root), AudioMixerLoadState::Legacy)),
            1 | 2 => {
                // Use canonical group and snapshot values with either legacy version spelling.
                asset.save(&root).unwrap();
                let v2 = fs::read_to_string(&path).unwrap();
                let legacy = if mode == 1 { v2.replace("schema_version: 2,", "schema_version: 1,") } else { v2.replace("schema_version: 2,", "") };
                assert_ne!(legacy, v2);
                fs::write(&path, legacy.as_bytes()).unwrap();
                source = Some(legacy.into_bytes());
            }
            _ => {
                asset.groups.iter_mut().find(|g| g.id == MixerGroupId::SFX).unwrap().reverb = match mode {
                    4 => Some(MixerReverbDef { bypass: true, ..FULL }),
                    5 => Some(MixerReverbDef { wet: 0.0, ..FULL }),
                    _ => None,
                };
                asset.save(&root).unwrap();
                source = Some(fs::read(&path).unwrap());
            }
        }
        if source.is_some() { assert!(matches!(AudioMixerAsset::load_state(&root), AudioMixerLoadState::Ready(_))); }
        engine.load_project_mixer(&root).unwrap();
        engine.begin_play_session();
        play(&mut engine, AudioBus::Sfx, None, input.clone());
        let pcm = render(&mut engine, input.len());
        for (actual, expected) in pcm.chunks_exact(2).zip(&input) {
            assert_eq!([actual[0].to_bits(), actual[1].to_bits()], [expected.left.to_bits(), expected.right.to_bits()]);
        }
        if mode == 0 { baseline = pcm; } else { assert_eq!(pcm, baseline); }
        engine.end_play_session();
        engine.set_mixer_group_muted(MixerGroupId::SFX, true, 0.0).unwrap();
        play(&mut engine, AudioBus::Sfx, Some(A), input.clone());
        assert_eq!(render(&mut engine, input.len()), baseline);
        if let Some(bytes) = source { assert_eq!(fs::read(&path).unwrap(), bytes); } else { assert!(!path.exists()); }
    }
}

#[test]
fn rv02_rv03_impulse_order_and_source_stop() {
    let mut wet = engine(A, FULL);
    let source = pulse(&mut wet);
    let mut pcm = render(&mut wet, 3_200);
    wet.stop_voice(source);
    pcm.extend(render(&mut wet, 25_615 - 3_200));
    compare(&pcm, 0, |_| 1.0);
    for (n, expected, db) in [
        (22_768, 0.000268401546, -53.3625), (24_191, 0.0001782009492, -56.9200), (25_614, 0.0001183136937, -60.4775),
    ] {
        let actual = f64::from(pcm[n * 2]);
        assert!((actual - expected).abs() <= 1e-8 + 0.0025 * expected);
        assert!((20.0 * (actual / 0.125).log10() - db).abs() <= 0.03);
    }

    let mut parent = engine(MixerGroupId::SFX, FULL);
    for id in [A, MixerGroupId::SFX, MixerGroupId::MASTER] { parent.set_mixer_group_volume(id, 0.5, 0.0).unwrap(); }
    pulse(&mut parent);
    close(render(&mut parent, 1_424)[1_423 * 2], 0.015625, 1_423);

    let mut mixed = engine(A, MixerReverbDef { wet: 0.25, ..FULL });
    pulse(&mut mixed);
    let pcm = render(&mut mixed, 1_424);
    close(pcm[0], 0.375, 0);
    close(pcm[1_423 * 2], 0.03125, 1_423);
}

#[test]
fn rv04_sibling_and_solo_reset_including_ancestors() {
    for insert in [A, MixerGroupId::SFX] {
        let mut engine = engine(insert, FULL);
        let mut world = me_ecs::World::new();
        let mut frames = vec![Frame::ZERO; 6_400];
        frames[0] = Frame::new(0.5, 0.0);
        play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(A), frames);
        let right = if insert == A { -0.25 } else { 0.0 };
        play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(B), vec![Frame::new(0.0, right); 6_400]);
        let first = render(&mut engine, 3_200);
        engine.set_mixer_group_solo(B, true).unwrap();
        let second = render(&mut engine, 1_600);
        engine.set_mixer_group_solo(B, false).unwrap();
        let third = render(&mut engine, 1_600);
        for (n, frame) in first.chunks_exact(2).enumerate() { close(frame[0], response(n), n); }
        for frame in first.chunks_exact(2).chain(second.chunks_exact(2)).chain(third.chunks_exact(2)) {
            assert_eq!(frame[1].to_bits(), right.to_bits());
        }
        for frame in second.chunks_exact(2).chain(third.chunks_exact(2)) { silence(&frame[..1]); }
    }
    let mut engine = engine(MixerGroupId::SFX, FULL);
    engine.set_mixer_group_solo(A, true).unwrap();
    pulse(&mut engine);
    render(&mut engine, 3_200);
    engine.set_mixer_group_solo(A, true).unwrap();
    compare(&render(&mut engine, 3_200), 3_200, |_| 1.0);
}

#[test]
fn rv05_group_parent_and_snapshot_gates() {
    for group in [A, MixerGroupId::SFX] {
        let mut engine = engine(A, FULL);
        pulse(&mut engine);
        render(&mut engine, 3_200);
        engine.set_mixer_group_muted(group, true, 0.0).unwrap();
        silence(&render(&mut engine, 1_600));
        engine.set_mixer_group_muted(group, false, 0.0).unwrap();
        compare(&render(&mut engine, 2_000), 4_800, |_| 1.0);
    }
    for (snapshot, target, unmute) in [("Low", 0.25, false), ("Mute", 0.0, false), ("Mute", 0.0, true)] {
        let mut engine = engine(A, FULL);
        pulse(&mut engine);
        render(&mut engine, 3_200);
        engine.transition_to_snapshot(snapshot, 1.0 / 30.0, MixerCurve::LinearAmplitude).unwrap();
        compare(&render(&mut engine, 1_600), 3_200, |n| 1.0 + (target - 1.0) * (n - 3_200) as f64 / 1_600.0);
        if unmute { engine.transition_to_snapshot("Default", 0.0, MixerCurve::LinearAmplitude).unwrap(); }
        compare(&render(&mut engine, 2_000), 4_800, |_| if unmute { 1.0 } else { target });
    }
}

#[test]
fn rv06_parameter_ramps_keep_history_and_batch_order() {
    for initial in [MixerReverbDef { bypass: true, ..FULL }, MixerReverbDef { wet: 0.0, ..FULL }] {
        let mut engine = engine(A, initial);
        let id = play(&mut engine, AudioBus::Sfx, Some(A), vec![Frame::new(0.5, 0.0); 5_000]);
        let invalid = MixerReverbDef { wet: f32::NAN, ..FULL };
        assert!(engine.set_mixer_group_reverb(A, invalid).is_err());
        assert!(engine.set_mixer_group_reverb(A, MixerReverbDef { decay_seconds: f32::INFINITY, ..FULL }).is_err());
        assert!(engine.set_mixer_group_reverb(MixerGroupId::MASTER, FULL).is_err());
        assert!(engine.set_mixer_group_reverb(B, FULL).is_err());
        assert!(matches!(engine.set_mixer_group_reverb(MixerGroupId(AssetGuid([77; 16])), FULL), Err(AudioError::MixerGroupNotFound(_))));
        assert_eq!(engine.mixer_group_reverb(A), Some(initial));
        engine.set_mixer_group_reverb(A, MixerReverbDef { wet: 0.5, ..FULL }).unwrap();
        engine.set_mixer_group_reverb(A, FULL).unwrap();
        engine.transition_to_snapshot("Default", 0.0, MixerCurve::LinearAmplitude).unwrap();
        engine.set_mixer_group_volume(A, 1.0, 0.0).unwrap();
        for (n, frame) in render(&mut engine, 241).chunks_exact(2).enumerate() {
            close(frame[0], 0.5 * (1.0 - n as f64 / 240.0), n);
            silence(&frame[1..]);
        }
        assert_eq!(voice(&engine, id).cursor, 241);
    }

    // The first feedback write affected by a decay change returns one delay later.
    // Independent truth uses absolute indices for the impulse and each subsequent arrival.
    let reference = |n: usize, offset: usize| -> f64 {
        DELAYS.into_iter().filter(|&d| n > offset && (n - offset) % d == 0).map(|d| {
            let g = |decay| 10_f64.powf(-3.0 * d as f64 / (48_000.0 * decay));
            let t = |elapsed: usize| elapsed.min(240) as f64 / 240.0;
            let first = g(0.5);
            let interrupted = first + (g(2.0) - first) * t(100);
            (offset + d..n).step_by(d).fold(0.125, |value, write| value * match write {
                0..2_699 => first,
                2_699..2_799 => first + (g(2.0) - first) * t(write - 2_699),
                _ => interrupted + (g(0.25) - interrupted) * t(write - 2_799),
            })
        }).sum()
    };
    let scenario = |chunks: &[usize]| {
        let mut engine = engine(A, FULL);
        // Four impulses place feedback writes on both sides of each command and its endpoint.
        let offsets = [0, 1_377, 1_376, 1_616, 1_617];
        let mut input = vec![Frame::ZERO; 12_000];
        for n in offsets { input[n] = Frame::new(0.5, 0.0); }
        play(&mut engine, AudioBus::Sfx, Some(A), input);
        let mut output = render(&mut engine, 2_699);
        engine.set_mixer_group_reverb(A, MixerReverbDef { decay_seconds: 2.0, ..FULL }).unwrap();
        output.extend(render(&mut engine, 100));
        engine.set_mixer_group_reverb(A, MixerReverbDef { decay_seconds: 0.25, ..FULL }).unwrap();
        for &chunk in chunks { output.extend(render(&mut engine, chunk)); }
        for (n, frame) in output.chunks_exact(2).enumerate() {
            let expected = offsets.iter().map(|&offset| reference(n, offset)).sum();
            close(frame[0], expected, n);
            silence(&frame[1..]);
        }
        output
    };
    assert_eq!(scenario(&[6_000]), scenario(&[1, 239, 17, 5_743]));
}

#[test]
fn rv06_bypass_clears_only_at_endpoint_and_zero_wet_keeps_history() {
    let bypass = MixerReverbDef { bypass: true, ..FULL };
    for (fade, retains) in [(239, true), (240, false), (241, false)] {
        let mut engine = engine(A, FULL);
        pulse(&mut engine);
        render(&mut engine, 3_200);
        engine.set_mixer_group_reverb(A, bypass).unwrap();
        render(&mut engine, fade);
        engine.set_mixer_group_reverb(A, FULL).unwrap();
        let pcm = render(&mut engine, 4_000);
        close(pcm[(5_367 - 3_200 - fade) * 2], if retains { response(5_367) } else { 0.0 }, 5_367);
        if !retains { silence(&pcm); }
    }
    let mut enabling = engine(A, bypass);
    pulse(&mut enabling);
    enabling.set_mixer_group_reverb(A, FULL).unwrap();
    let pcm = render(&mut enabling, 1_424);
    close(pcm[0], 0.5, 0);
    close(pcm[1_423 * 2], 0.125, 1_423);

    let mut engine = engine(A, MixerReverbDef { wet: 0.0, ..FULL });
    pulse(&mut engine);
    render(&mut engine, 3_200);
    engine.set_mixer_group_reverb(A, FULL).unwrap();
    compare(&render(&mut engine, 3_000), 3_200, |n| ((n - 3_200) as f64 / 240.0).min(1.0));
}

#[test]
fn rv06_pause_fixed_step_resume_and_session_stop() {
    let mut engine = engine(A, FULL);
    engine.set_mixer_group_solo(B, true).unwrap();
    engine.begin_play_session();
    let id = pulse(&mut engine);
    compare(&render(&mut engine, 3_200), 0, |_| 1.0);
    engine.pause_session();
    assert_eq!(voice(&engine, id).cursor, 3_200);
    let edit = MixerReverbDef { wet: 0.5, ..FULL };
    engine.set_mixer_group_reverb(A, edit).unwrap();
    silence(&render(&mut engine, 4_800));
    assert_eq!(voice(&engine, id).cursor, 3_200);

    engine.set_mock_capture_capacity(800);
    assert_eq!(engine.step_session(1.0 / 60.0), 800);
    let mut stepped = [f32::NAN; 1600];
    assert_eq!(engine.drain_mock_capture(&mut stepped), 800);
    assert_eq!(voice(&engine, id).cursor, 4_000);
    let mut continuous = self::engine(A, FULL);
    pulse(&mut continuous);
    render(&mut continuous, 3_200);
    continuous.set_mixer_group_reverb(A, edit).unwrap();
    assert_eq!(stepped.as_slice(), render(&mut continuous, 800));

    // The device-style step allowance can end partway through a render block.
    engine.mixer.request_step(800);
    let mut partial = render(&mut engine, 1_000);
    assert_eq!(partial[..1_600], render(&mut continuous, 800));
    silence(&partial.split_off(1_600));
    assert_eq!(voice(&engine, id).cursor, 4_800);
    engine.resume_session();
    assert_eq!(render(&mut engine, 1_000), render(&mut continuous, 1_000));
    engine.pause_session();
    engine.end_play_session();
    assert_eq!(engine.mixer_group_reverb(A), Some(FULL));
    assert_eq!(engine.mixer_group_solo(B), Some(true));
    engine.begin_play_session();
    silence(&render(&mut engine, 4_800));
}

#[test]
fn rv06_stop_discards_ramp_even_if_author_target_is_restored_before_stop() {
    let mut engine = engine(A, FULL);
    engine.begin_play_session();
    pulse(&mut engine);
    render(&mut engine, 3_200);
    engine.set_mixer_group_reverb(A, MixerReverbDef { wet: 0.0, ..FULL }).unwrap();
    render(&mut engine, 120);
    engine.set_mixer_group_reverb(A, FULL).unwrap();
    engine.end_play_session();
    engine.begin_play_session();
    play(&mut engine, AudioBus::Sfx, Some(A), vec![Frame::new(0.5, 0.0); 241]);
    silence(&render(&mut engine, 241));
    silence(&render(&mut engine, 1_182));
    close(render(&mut engine, 1)[0], 0.125, 1_423);
}

#[test]
fn rv06_scene_policies_and_device_rebuild_clear_tail() {
    for policy in [SceneLoadMixerPolicy::ResetToStartupSnapshot, SceneLoadMixerPolicy::KeepCurrentSnapshot] {
        let mut engine = AudioEngine::new_headless();
        let mut asset = graph(A, FULL);
        asset.scene_load_policy = policy;
        engine.apply_mixer_asset(asset).unwrap();
        pulse(&mut engine);
        render(&mut engine, 3_200);
        engine.transition_to_snapshot("Low", 0.1, MixerCurve::LinearAmplitude).unwrap();
        render(&mut engine, 800);
        engine.reset_mixer_for_scene(None).unwrap();
        if policy == SceneLoadMixerPolicy::KeepCurrentSnapshot {
            assert_eq!(engine.active_mixer_snapshot().0, LOW);
            assert!(engine.is_snapshot_transitioning());
            assert_eq!(engine.mixer_group_live_gain(A), Some(0.875));
            silence(&render(&mut engine, 2_400));
            assert_eq!(engine.mixer_group_live_gain(A), Some(0.5));
        } else {
            assert_eq!(engine.active_mixer_snapshot().0, MixerSnapshotId::DEFAULT);
            assert!(!engine.is_snapshot_transitioning());
            silence(&render(&mut engine, 2_400));
        }
    }
    let mut engine = engine(A, FULL);
    let id = pulse(&mut engine);
    render(&mut engine, 3_200);
    let updated = MixerReverbDef { decay_seconds: 1.0, ..FULL };
    engine.set_mixer_group_reverb(A, updated).unwrap();
    engine.simulate_device_loss();
    assert!(engine.poll_audio_device());
    silence(&render(&mut engine, 4_800));
    assert_eq!(engine.mixer_group_reverb(A), Some(updated));
    assert_eq!(voice(&engine, id).cursor, 8_000);
}
