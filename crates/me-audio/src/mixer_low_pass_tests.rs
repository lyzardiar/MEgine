use super::*;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerGroupOverride, MixerSnapshotDef, SceneLoadMixerPolicy};

const A: MixerGroupId = MixerGroupId(AssetGuid([21; 16]));
const B: MixerGroupId = MixerGroupId(AssetGuid([22; 16]));
const QUIET: MixerSnapshotId = MixerSnapshotId(AssetGuid([23; 16]));
const ACTIVE: MixerLowPassDef = MixerLowPassDef { cutoff_hz: 1000.0, bypass: false };
const BYPASS: MixerLowPassDef = MixerLowPassDef { bypass: true, ..ACTIVE };

fn graph(insert: MixerGroupId, low_pass: Option<MixerLowPassDef>) -> AudioMixerAsset {
    let mut asset = AudioMixerAsset::builtin_default();
    for (id, name) in [(A, "A"), (B, "B")] {
        asset.groups.push(MixerGroupDef { id, name: name.into(), output: Some(MixerGroupId::SFX), volume: 1.0, muted: false, reverb: None, low_pass: None, compressor: None, echo: None, processing: Default::default(), insert_order: None, sends: Vec::new() });
    }
    asset.groups.iter_mut().find(|g| g.id == insert).unwrap().low_pass = low_pass;
    asset.snapshots.push(MixerSnapshotDef { id: QUIET, name: "Quiet".into(), overrides: [(A, MixerGroupOverride { volume: 0.25, muted: None })].into() });
    asset
}

fn engine(asset: AudioMixerAsset) -> AudioEngine {
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(asset).unwrap();
    engine
}

fn edit(engine: &mut AudioEngine, cutoff_hz: f32, bypass: bool) {
    engine.set_mixer_group_low_pass(A, MixerLowPassDef { cutoff_hz, bypass }).unwrap();
}

fn pulse(engine: &mut AudioEngine, group: MixerGroupId, at: usize, amp: f32) -> VoiceId {
    let mut frames = vec![Frame::ZERO; at + 8_000];
    frames[at].left = amp;
    play(engine, AudioBus::Sfx, Some(group), frames)
}

fn coefficient(cutoff: f64, rate: f64) -> f64 {
    let u = 1.0 - (std::f64::consts::TAU * cutoff.min(0.45 * rate) / rate).cos();
    (u * u + 2.0 * u).sqrt() - u
}

fn close(actual: f32, expected: f64, n: usize) {
    assert!((f64::from(actual) - expected).abs() <= 3e-6, "frame {n}: {actual} != {expected}");
}

fn silence(pcm: &[f32]) { assert!(pcm.iter().all(|x| x.to_bits() == 0)); }

fn tone(n: usize, hz: f64) -> f32 { (0.25 * (std::f64::consts::TAU * hz * n as f64 / 48_000.0).cos()) as f32 }

#[test]
fn lp01_dry_bits_and_channel_isolation() {
    let dry: Vec<_> = (0..1920).map(|n| Frame::new(if n % 2 == 0 { 0.25 } else { -0.25 }, -0.125)).collect();
    for config in [None, Some(BYPASS)] {
        let mut engine = engine(graph(A, config));
        play(&mut engine, AudioBus::Sfx, Some(A), dry.clone());
        for (actual, source) in render(&mut engine, 1920).chunks_exact(2).zip(&dry) {
            assert_eq!([actual[0].to_bits(), actual[1].to_bits()], [source.left.to_bits(), source.right.to_bits()]);
        }
    }
    let a = coefficient(1000.0, 48_000.0);
    for channel in [0, 1] {
        let mut engine = engine(graph(A, Some(ACTIVE)));
        let mut input = vec![Frame::ZERO; 1920];
        input[0] = if channel == 0 { Frame::new(0.5, 0.0) } else { Frame::new(0.0, 0.5) };
        let mut world = me_ecs::World::new();
        play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(A), input);
        let sibling = if channel == 0 { -0.25_f32 } else { 0.0 };
        if channel == 0 { play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(B), vec![Frame::new(0.0, sibling); 1920]); }
        for (n, frame) in render(&mut engine, 1920).chunks_exact(2).enumerate() {
            close(frame[channel], 0.5 * a * (1.0 - a).powi(n as i32), n);
            assert_eq!(frame[1 - channel].to_bits(), sibling.to_bits());
        }
    }
}

#[test]
fn lp02_frequency_response_at_48khz() {
    for (hz, expected_db) in [(200.0, -0.17056), (1000.0, -3.01030), (10_000.0, -19.42681)] {
        let mut engine = engine(graph(A, Some(ACTIVE)));
        let input: Vec<_> = (0..4800).map(|n| Frame::new(tone(n, hz), 0.0)).collect();
        play(&mut engine, AudioBus::Sfx, Some(A), input.clone());
        let pcm = render(&mut engine, 4800);
        let mut energy = 0.0;
        for frame in pcm[4800..].chunks_exact(2) {
            energy += f64::from(frame[0]).powi(2);
            silence(&frame[1..]);
        }
        let input_energy: f64 = input[2400..].iter().map(|f| f64::from(f.left).powi(2)).sum();
        let db = 10.0 * (energy / input_energy).log10();
        assert!((db - expected_db).abs() <= 0.02, "{hz} Hz: {db} dB != {expected_db} dB");
    }
}

fn fraction(n: usize, start: usize, duration: usize) -> f64 { n.saturating_sub(start).min(duration) as f64 / duration as f64 }
fn lerp(from: f64, to: f64, t: f64) -> f64 { from + (to - from) * t }

#[test]
fn lp03_cutoff_bypass_endpoints_interruptions_and_coalescing() {
    let mut engine = engine(graph(A, Some(ACTIVE)));
    let input: Vec<_> = (0..3200).map(|n| Frame::new(tone(n, 10_000.0), 0.0)).collect();
    play(&mut engine, AudioBus::Sfx, Some(A), input.clone());
    let mut pcm = Vec::new();
    for (at, cutoff, bypass) in [(1001, 4000.0, false), (1121, 2000.0, false), (1501, 2000.0, true), (1621, 2000.0, false), (1901, 2000.0, true), (2183, 5000.0, true), (2501, 5000.0, false), (2561, 5000.0, false)] {
        pcm.extend(render(&mut engine, at - pcm.len() / 2));
        if at == 1121 { edit(&mut engine, 3000.0, true); }
        edit(&mut engine, cutoff, bypass);
    }
    pcm.extend(render(&mut engine, 3200 - pcm.len() / 2));

    let [a1, a4, a2, a5] = [1000.0, 4000.0, 2000.0, 5000.0].map(|hz| coefficient(hz, 48_000.0));
    let coefficients: Vec<_> = (0..3200).map(|n| match n {
        0..1121 => lerp(a1, a4, fraction(n, 1001, 240)),
        1121..2183 => lerp((a1 + a4) / 2.0, a2, fraction(n, 1121, 240)),
        _ => lerp(a2, a5, fraction(n, 2183, 240)),
    }).collect();
    for (n, frame) in pcm.chunks_exact(2).enumerate() {
        let enabled = match n {
            0..1621 => 1.0 - fraction(n, 1501, 240),
            1621..1901 => lerp(0.5, 1.0, fraction(n, 1621, 240)),
            1901..2502 => 1.0 - fraction(n, 1901, 240),
            _ => fraction(n, 2501, 240),
        };
        if enabled == 0.0 {
            assert_eq!(frame[0].to_bits(), input[n].left.to_bits(), "frame {n}");
        } else {
            let first = if n < 2502 { 0 } else { 2502 };
            let mut weight = 1.0;
            let mut filtered = 0.0;
            for k in (first..=n).rev() {
                filtered += weight * coefficients[k] * f64::from(input[k].left);
                weight *= 1.0 - coefficients[k];
                if weight < 1e-24 { break; }
            }
            close(frame[0], (1.0 - enabled) * f64::from(input[n].left) + enabled * filtered, n);
        }
        silence(&frame[1..]);
    }
}

#[test]
fn lp04_group_and_ancestor_mute_preserve_history() {
    let a = coefficient(1000.0, 48_000.0);
    for group in [A, MixerGroupId::SFX] {
        let mut engine = engine(graph(A, Some(ACTIVE)));
        pulse(&mut engine, A, 1, 0.5);
        close(render(&mut engine, 2)[2], 0.5 * a, 1);
        engine.set_mixer_group_muted(group, true, 0.0).unwrap();
        silence(&render(&mut engine, 4));
        engine.set_mixer_group_muted(group, false, 0.0).unwrap();
        close(render(&mut engine, 1)[0], 0.5 * a * (1.0 - a).powi(5), 6);
    }
}

#[test]
fn lp05_insert_order_and_same_frame_reverb_snapshot_commands() {
    let wet = MixerReverbDef { wet: 1.0, decay_seconds: 0.5, bypass: false };
    let a = coefficient(1000.0, 48_000.0);
    for group in [A, MixerGroupId::SFX] {
        let mut asset = graph(A, Some(BYPASS));
        asset.groups.iter_mut().find(|g| g.id == group).unwrap().reverb = Some(wet);
        let mut engine = engine(asset);
        pulse(&mut engine, A, 0, 0.5);
        silence(&render(&mut engine, 801));
        edit(&mut engine, 1000.0, false);
        let pcm = render(&mut engine, 624);
        assert_eq!(pcm[(1423 - 801) * 2].to_bits(), 0.125_f32.to_bits());
        silence(&pcm[(1424 - 801) * 2..]);
    }
    for snapshot_first in [false, true] {
        let mut asset = graph(A, Some(BYPASS));
        asset.groups.iter_mut().find(|g| g.id == A).unwrap().reverb = Some(wet);
        let mut engine = engine(asset);
        let mut input = vec![Frame::ZERO; 3200];
        input[0].left = 0.5;
        input[1100].left = 0.5;
        play(&mut engine, AudioBus::Sfx, Some(A), input);
        silence(&render(&mut engine, 801));
        if snapshot_first { engine.transition_to_snapshot("Quiet", 1600.0 / 48_000.0, MixerCurve::LinearAmplitude).unwrap(); }
        edit(&mut engine, 1000.0, false);
        engine.set_mixer_group_reverb(A, MixerReverbDef { wet: 0.5, ..wet }).unwrap();
        if !snapshot_first { engine.transition_to_snapshot("Quiet", 1600.0 / 48_000.0, MixerCurve::LinearAmplitude).unwrap(); }
        let dry = |n: usize| if n >= 1100 { 0.25 * a * (1.0 - a).powi((n - 1100) as i32) } else { 0.0 };
        for (n, frame) in render(&mut engine, 3200 - 801).chunks_exact(2).enumerate().map(|(n, frame)| (n + 801, frame)) {
            let mut expected = dry(n);
            for delay in [1423, 1789, 1999, 2221] {
                if n == delay { expected += 0.0625; }
                if n == 2 * delay { expected += 0.0625 * 10_f64.powf(-3.0 * delay as f64 / 24_000.0); }
                if n >= delay { expected += 0.25 * dry(n - delay); }
            }
            close(frame[0], expected * lerp(1.0, 0.25, fraction(n, 801, 1600)), n);
            silence(&frame[1..]);
        }
    }
}

#[test]
fn lp06_solo_change_clears_ancestors_and_resend_preserves_history() {
    let mut engine = engine(graph(MixerGroupId::SFX, Some(ACTIVE)));
    let mut world = me_ecs::World::new();
    for (group, frame, amp) in [(A, 3199, 0.5), (B, 3200, 0.25)] {
        let mut input = vec![Frame::ZERO; 6400];
        input[frame].left = amp;
        play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(group), input);
    }
    let a = coefficient(1000.0, 48_000.0);
    close(render(&mut engine, 3200)[6398], 0.5 * a, 3199);
    engine.set_mixer_group_solo(B, true).unwrap();
    close(render(&mut engine, 1)[0], 0.25 * a, 3200);
    engine.set_mixer_group_solo(B, true).unwrap();
    close(render(&mut engine, 1599)[0], 0.25 * a * (1.0 - a), 3201);
    engine.set_mixer_group_solo(B, false).unwrap();
    silence(&render(&mut engine, 1600));
}

#[test]
fn lp06_pause_step_and_resume_continue_the_same_audio_clock() {
    let input: Vec<_> = (0..3400).map(|n| Frame::new(tone(n, 10_000.0), 0.0)).collect();
    let mut engine = engine(graph(A, Some(ACTIVE)));
    let mut continuous = self::engine(graph(A, Some(ACTIVE)));
    let mut ids = Vec::new();
    for engine in [&mut engine, &mut continuous] {
        engine.begin_play_session();
        ids.push(play(engine, AudioBus::Sfx, Some(A), input.clone()));
        render(engine, 1001);
        edit(engine, 4000.0, false);
        render(engine, 49);
    }
    engine.pause_session();
    edit(&mut engine, 3000.0, true);
    silence(&render(&mut engine, 4800));
    edit(&mut engine, 4000.0, false);
    silence(&render(&mut engine, 240));
    assert_eq!(voice(&engine, ids[0]).cursor, 1050);

    engine.set_mock_capture_capacity(800);
    assert_eq!(engine.step_session(1.0 / 60.0), 800);
    let mut stepped = [f32::NAN; 1600];
    assert_eq!(engine.drain_mock_capture(&mut stepped), 800);
    assert_eq!(voice(&engine, ids[0]).cursor, 1850);
    assert_eq!(stepped.as_slice(), render(&mut continuous, 800));
    engine.resume_session();
    assert_eq!(render(&mut engine, 1100), render(&mut continuous, 1100));
}

#[test]
fn lp06_scene_reset_clears_history_and_preserves_cutoff_ramp() {
    let [a1, a4] = [1000.0, 4000.0].map(|hz| coefficient(hz, 48_000.0));
    for policy in [SceneLoadMixerPolicy::KeepCurrentSnapshot, SceneLoadMixerPolicy::ResetToStartupSnapshot] {
        let mut asset = graph(A, Some(ACTIVE));
        asset.scene_load_policy = policy;
        let mut engine = engine(asset);
        engine.transition_to_snapshot("Quiet", 0.0, MixerCurve::LinearAmplitude).unwrap();
        pulse(&mut engine, A, 119, 0.5);
        edit(&mut engine, 4000.0, false);
        close(render(&mut engine, 120)[238], 0.125 * lerp(a1, a4, 119.0 / 240.0), 119);
        engine.reset_mixer_for_scene(None).unwrap();
        let keep = policy == SceneLoadMixerPolicy::KeepCurrentSnapshot;
        assert_eq!(engine.active_mixer_snapshot().0, if keep { QUIET } else { MixerSnapshotId::DEFAULT });
        assert_eq!(engine.mixer_group_low_pass(A).unwrap().cutoff_hz, 4000.0);
        silence(&render(&mut engine, 1));
        pulse(&mut engine, A, 0, 0.5);
        close(render(&mut engine, 1)[0], (if keep { 0.125 } else { 0.5 }) * lerp(a1, a4, 121.0 / 240.0), 121);
        engine.reset_mixer_for_scene(None).unwrap();
        silence(&render(&mut engine, 4800));
    }
}

#[test]
fn lp06_stop_graph_and_device_rebuild_start_clean_at_configured_target() {
    let [a1, a4] = [1000.0, 4000.0].map(|hz| coefficient(hz, 48_000.0));
    let mut engine = engine(graph(A, Some(ACTIVE)));
    engine.begin_play_session();
    pulse(&mut engine, A, 119, 0.5);
    edit(&mut engine, 4000.0, false);
    close(render(&mut engine, 120)[238], 0.5 * lerp(a1, a4, 119.0 / 240.0), 119);
    // Returning to the author value before Stop leaves the existing graph in place.
    edit(&mut engine, 1000.0, false);
    engine.end_play_session();
    assert_eq!(engine.mixer_group_low_pass(A), Some(ACTIVE));
    engine.begin_play_session();
    silence(&render(&mut engine, 1));
    let id = pulse(&mut engine, A, 0, 0.5);
    close(render(&mut engine, 1)[0], 0.5 * a1, 0);
    edit(&mut engine, 4000.0, false);
    engine.simulate_device_loss();
    assert!(engine.poll_audio_device());
    silence(&render(&mut engine, 4800));
    assert_eq!(voice(&engine, id).cursor, 4801);
    assert_eq!(engine.mixer_group_low_pass(A).unwrap().cutoff_hz, 4000.0);
    pulse(&mut engine, A, 0, 0.5);
    close(render(&mut engine, 1)[0], 0.5 * a4, 0);
    engine.end_play_session();
    assert_eq!(engine.mixer_group_low_pass(A), Some(ACTIVE));
    engine.begin_play_session();
    silence(&render(&mut engine, 4800));
    engine.apply_mixer_asset(graph(A, None)).unwrap();
    assert_eq!(engine.mixer_group_low_pass(A), None);
    engine.apply_mixer_asset(graph(A, Some(ACTIVE))).unwrap();
    pulse(&mut engine, A, 0, 0.5);
    close(render(&mut engine, 1)[0], 0.5 * a1, 0);
}

#[test]
fn low_pass_api_rejects_invalid_edits_and_accepts_inclusive_bounds() {
    let mut engine = engine(graph(A, Some(ACTIVE)));
    for cutoff_hz in [19.9, 20_000.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(engine.set_mixer_group_low_pass(A, MixerLowPassDef { cutoff_hz, bypass: true }), Err(AudioError::InvalidMixer(_))));
        assert_eq!(engine.mixer_group_low_pass(A), Some(ACTIVE));
    }
    for group in [B, MixerGroupId::MASTER] {
        assert!(matches!(engine.set_mixer_group_low_pass(group, ACTIVE), Err(AudioError::InvalidMixer(_))));
    }
    let missing = MixerGroupId(AssetGuid([99; 16]));
    assert!(matches!(engine.set_mixer_group_low_pass(missing, ACTIVE), Err(AudioError::MixerGroupNotFound(id)) if id == missing));
    assert_eq!(engine.mixer_group_low_pass(missing), None);
    for cutoff_hz in [20.0, 20_000.0] {
        edit(&mut engine, cutoff_hz, true);
        assert_eq!(engine.mixer_group_low_pass(A), Some(MixerLowPassDef { cutoff_hz, bypass: true }));
    }
}
