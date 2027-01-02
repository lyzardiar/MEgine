use super::*;
use crate::{mixer_echo::GroupEcho, mixer_insert::InsertBoundary};
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerSnapshotDef, SceneLoadMixerPolicy};

const A: MixerGroupId = MixerGroupId(AssetGuid([31; 16]));
const B: MixerGroupId = MixerGroupId(AssetGuid([32; 16]));
const ALT: MixerSnapshotId = MixerSnapshotId(AssetGuid([33; 16]));
const FULL: MixerEchoDef = MixerEchoDef { delay_ms: 10.0, feedback: 0.5, wet: 1.0, bypass: false };
const BYPASS: MixerEchoDef = MixerEchoDef { bypass: true, ..FULL };

fn group(asset: &mut AudioMixerAsset, id: MixerGroupId) -> &mut MixerGroupDef {
    asset.groups.iter_mut().find(|group| group.id == id).unwrap()
}

fn graph(id: MixerGroupId, echo: Option<MixerEchoDef>) -> AudioMixerAsset {
    let mut asset = AudioMixerAsset::builtin_default();
    for (id, name) in [(A, "A"), (B, "B")] {
        asset.groups.push(MixerGroupDef { id, name: name.into(), output: Some(MixerGroupId::SFX), volume: 1.0, muted: false, reverb: None, low_pass: None, echo: None, compressor: None, processing: Default::default(), insert_order: None, sends: Vec::new() });
    }
    group(&mut asset, id).echo = echo;
    asset.snapshots.push(MixerSnapshotDef { id: ALT, name: "Alt".into(), overrides: Default::default() });
    asset
}

fn engine(asset: AudioMixerAsset) -> AudioEngine {
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(asset).unwrap();
    engine
}

fn impulse() -> Vec<Frame> {
    let mut input = vec![Frame::ZERO; 4_000];
    input[0].left = 0.5;
    input
}

fn pulse(engine: &mut AudioEngine) -> VoiceId { play(engine, AudioBus::Sfx, Some(A), impulse()) }

fn sample(actual: f32, expected: f64, n: usize) {
    if expected == 0.0 { assert_eq!(actual.to_bits(), 0, "frame {n}: {actual}"); }
    else { assert!((f64::from(actual) - expected).abs() <= 1e-6, "frame {n}: {actual} != {expected}"); }
}

fn silence(pcm: &[f32]) { assert!(pcm.iter().all(|x| x.to_bits() == 0)); }

fn stereo(pcm: &[f32], left: &[f64]) {
    assert_eq!(pcm.len(), left.len() * 2);
    for (n, (frame, &expected)) in pcm.chunks_exact(2).zip(left).enumerate() {
        sample(frame[0], expected, n);
        sample(frame[1], 0.0, n);
    }
}

#[test]
fn mixer_insert_order_changes_native_pcm_and_rejects_legacy_schema() {
    use me_project::{StagingDir, audio_mixer::{MixerInsert, PROJECT_AUDIO_MIXER_REL_PATH}};
    let mut asset = graph(A, Some(FULL));
    group(&mut asset, A).compressor = Some(MixerCompressorDef { threshold_db: -24.0, ratio: 4.0, attack_ms: 0.1, release_ms: 50.0, bypass: false });
    let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
    asset.save(stage.path()).unwrap();
    let source = std::fs::read_to_string(stage.path().join(PROJECT_AUDIO_MIXER_REL_PATH)).unwrap();
    let err = AudioMixerAsset::from_ron(&source.replacen("schema_version: 8", "schema_version: 6", 1)).unwrap_err();
    assert_eq!(err.code, "UnsupportedAudioMixerSchema");
    let current = AudioMixerAsset::from_ron(&source).unwrap();
    let mix = |asset| {
        let mut audio = engine(asset);
        play(&mut audio, AudioBus::Sfx, Some(A), vec![Frame::new(0.75, 0.375); 1_440]);
        render(&mut audio, 2_400)
    };
    let original = mix(current);
    group(&mut asset, A).insert_order = Some(vec![MixerInsert::Echo, MixerInsert::Compressor]);
    assert_eq!(original.iter().map(|sample| sample.to_bits()).collect::<Vec<_>>(), mix(asset.clone()).iter().map(|sample| sample.to_bits()).collect::<Vec<_>>());

    group(&mut asset, A).insert_order = Some(vec![MixerInsert::Compressor, MixerInsert::Echo]);
    let reordered = mix(asset);
    assert!(original.iter().zip(reordered).skip(1_920).any(|(left, right)| (left - right).abs() > 0.01));
}

#[test]
fn echo01_impulse_bounds_and_dry_bits() {
    let mut mixed = engine(graph(A, Some(MixerEchoDef { wet: 0.25, ..FULL })));
    pulse(&mut mixed);
    let pcm = render(&mut mixed, 2_400);
    let mut expected = vec![0.0; 2_400];
    for (n, value) in [(0, 0.375), (480, 0.125), (960, 0.0625), (1440, 0.03125), (1920, 0.015625)] { expected[n] = value; }
    stereo(&pcm, &expected);
    for n in [960, 1440, 1920] {
        let db = 20.0 * f64::from(pcm[n * 2] / pcm[(n - 480) * 2]).log10();
        assert!((db + 6.020599913).abs() <= 0.001);
    }

    let mut zero_feedback = engine(graph(A, Some(MixerEchoDef { feedback: 0.0, ..FULL })));
    pulse(&mut zero_feedback);
    expected.fill(0.0);
    expected[480] = 0.5;
    stereo(&render(&mut zero_feedback, 2_400), &expected);

    let dry: Vec<_> = [Frame::new(0.5, -0.25), Frame::new(-0.125, 0.0625), Frame::ZERO].into_iter().cycle().take(2_400).collect();
    for echo in [None, Some(BYPASS), Some(MixerEchoDef { wet: 0.0, ..FULL })] {
        let mut engine = engine(graph(A, echo));
        play(&mut engine, AudioBus::Sfx, Some(A), dry.clone());
        for (frame, input) in render(&mut engine, dry.len()).chunks_exact(2).zip(&dry) {
            assert_eq!([frame[0].to_bits(), frame[1].to_bits()], [input.left.to_bits(), input.right.to_bits()]);
        }
    }

    let mut dry_then_wet = engine(graph(A, Some(MixerEchoDef { wet: 0.0, ..FULL })));
    pulse(&mut dry_then_wet);
    render(&mut dry_then_wet, 501);
    dry_then_wet.set_mixer_group_echo(A, FULL).unwrap();
    let wet = render(&mut dry_then_wet, 460);
    sample(wet[(960 - 501) * 2], 0.25, 960);

    let mut echo = GroupEcho::new(MixerEchoDef { delay_ms: 5.0, wet: 1.0, feedback: 0.0, bypass: false }, 0, 44_100);
    let mut pcm = [Frame::ZERO; 222];
    pcm[0].left = 0.5;
    echo.process(&mut pcm, 222, InsertBoundary::default(), None);
    for (n, frame) in pcm.into_iter().enumerate() {
        sample(frame.left, if n == 221 { 0.5 } else { 0.0 }, n);
        sample(frame.right, 0.0, n);
    }
    // At the maximum delay, the next write position is also the read position.
    let mut echo = GroupEcho::new(MixerEchoDef { delay_ms: 2_000.0, ..FULL }, 0, MOCK_SAMPLE_RATE);
    let mut pcm = vec![Frame::ZERO; 192_001];
    pcm[0].left = 0.5;
    let len = pcm.len();
    echo.process(&mut pcm, len, InsertBoundary::default(), None);
    for (n, frame) in pcm.into_iter().enumerate() {
        sample(frame.left, match n { 96_000 => 0.5, 192_000 => 0.25, _ => 0.0 }, n);
    }
}

#[test]
fn echo02_group_and_channel_isolation() {
    let mixed = MixerEchoDef { wet: 0.25, ..FULL };
    for active in [0, 1] {
        let mut engine = engine(graph(A, Some(mixed)));
        let mut input = impulse();
        if active == 1 { input[0] = Frame::new(0.0, 0.5); }
        let mut world = me_ecs::World::new();
        play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(A), input);
        let sibling = if active == 0 { -0.25_f32 } else { 0.0 };
        if active == 0 {
            play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(B), vec![Frame::new(0.0, sibling); 2_400]);
        }
        for (n, frame) in render(&mut engine, 2_400).chunks_exact(2).enumerate() {
            let expected = match n { 0 => 0.375, 480 | 960 | 1440 | 1920 => 0.125 * 0.5_f64.powi(n as i32 / 480 - 1), _ => 0.0 };
            sample(frame[active], expected, n);
            assert_eq!(frame[1 - active].to_bits(), sibling.to_bits());
        }
    }
    let mut engine = engine(graph(MixerGroupId::SFX, Some(mixed)));
    play(&mut engine, AudioBus::Sfx, Some(B), vec![Frame::new(0.0, 0.25)]);
    let pcm = render(&mut engine, 481);
    sample(pcm[480 * 2 + 1], 0.0625, 480);
    assert!(pcm.iter().step_by(2).all(|sample| sample.to_bits() == 0));
}

fn ramp(n: usize, start: usize) -> f64 { n.saturating_sub(start).min(240) as f64 / 240.0 }

// The event tables give coefficients at each frame. Use absolute indexes and independent f64 history.
fn reference(len: usize, input: impl Fn(usize) -> f64, params: impl Fn(usize) -> (usize, usize, f64, f64, f64, f64, usize)) -> Vec<f64> {
    let mut history = vec![0.0; len];
    let mut output = Vec::with_capacity(len);
    for n in 0..len {
        let (from, to, t, feedback, wet, enabled, cleared_at) = params(n);
        let tap = |delay| n.checked_sub(delay).filter(|&index| index >= cleared_at).map_or(0.0, |index| history[index]);
        let delayed = tap(from) * (1.0 - t) + tap(to) * t;
        let dry = input(n);
        if enabled > 0.0 { history[n] = dry + delayed * feedback; }
        let mix = wet * enabled;
        output.push((1.0 - mix) * dry + mix * delayed);
    }
    output
}

#[test]
fn echo03_bypass_clears_at_endpoint_and_reversal_retains_history() {
    for reenable in [1121, 1241, 1601] {
        let mut engine = engine(graph(A, Some(FULL)));
        let mut input = impulse();
        input[reenable + 1].left = 0.25;
        play(&mut engine, AudioBus::Sfx, Some(A), input.clone());
        let mut pcm = render(&mut engine, 1001);
        engine.set_mixer_group_echo(A, BYPASS).unwrap();
        pcm.extend(render(&mut engine, reenable - 1001));
        engine.set_mixer_group_echo(A, FULL).unwrap();
        pcm.extend(render(&mut engine, 2400 - reenable));
        let expected = reference(2400, |n| f64::from(input[n].left), |n| {
            let before = 1.0 - ramp(reenable, 1001);
            let enabled = if n < reenable { 1.0 - ramp(n, 1001) } else { before + (1.0 - before) * ramp(n, reenable) };
            let cleared_at = if n >= 1241 && reenable >= 1241 { 1241 } else { 0 };
            (480, 480, 0.0, 0.5, 1.0, enabled, cleared_at)
        });
        stereo(&pcm, &expected);
        sample(pcm[1440 * 2], if reenable == 1121 { 0.125 } else { 0.0 }, 1440);
        if reenable == 1601 {
            sample(pcm[1602 * 2], 0.25 * 239.0 / 240.0, 1602);
            sample(pcm[2082 * 2], 0.25, 2082);
        }
    }
}

#[test]
fn echo04_delay_queue_and_same_frame_parameter_edits() {
    for queued in [false, true] {
        let mut engine = engine(graph(A, Some(FULL)));
        pulse(&mut engine);
        let mut pcm = render(&mut engine, 300);
        let first = MixerEchoDef { delay_ms: 20.0, ..FULL };
        engine.set_mixer_group_echo(A, first).unwrap();
        if queued {
            pcm.extend(render(&mut engine, 100));
            engine.set_mixer_group_echo(A, MixerEchoDef { delay_ms: 30.0, ..FULL }).unwrap();
            pcm.extend(render(&mut engine, 50));
            let mut final_target = MixerEchoDef { delay_ms: 40.0, ..FULL };
            engine.set_mixer_group_echo(A, final_target).unwrap();
            final_target.feedback = 0.25;
            engine.set_mixer_group_echo(A, final_target).unwrap();
            final_target.feedback = 0.75;
            engine.set_mixer_group_echo(A, final_target).unwrap();
            final_target.wet = 0.5;
            engine.set_mixer_group_echo(A, final_target).unwrap();
            engine.transition_to_snapshot("Alt", 0.0, MixerCurve::LinearAmplitude).unwrap();
            engine.set_mixer_group_volume(A, 1.0, 0.0).unwrap();
            assert_eq!(engine.mixer_group_echo(A), Some(final_target));
        }
        pcm.extend(render(&mut engine, 2_800 - pcm.len() / 2));
        let expected = reference(2_800, |n| if n == 0 { 0.5 } else { 0.0 }, |n| {
            let (from, to, t) = if queued && n >= 540 { (960, 1920, ramp(n, 540)) } else { (480, 960, ramp(n, 300)) };
            let parameters = if queued { ramp(n, 450) } else { 0.0 };
            (from, to, t, 0.5 + 0.25 * parameters, 1.0 - 0.5 * parameters, 1.0, 0)
        });
        stereo(&pcm, &expected);
        let taps = if queued { &[(480, 0.1171875), (1920, 0.25), (2400, 0.033203125)][..] }
                   else { &[(480, 0.125), (960, 0.5), (1440, 0.0625), (1920, 0.25)][..] };
        for &(n, value) in taps { sample(pcm[n * 2], value, n); }
    }
}

#[test]
fn echo04_endpoint_commands_and_quantized_queue_cancellation() {
    for (frame, delay_ms, end_delay) in [(450, 20.005, 960), (540, 1.0, 48)] {
        let mut engine = engine(graph(A, Some(FULL)));
        let mut input = impulse();
        input[552].left = 0.25;
        play(&mut engine, AudioBus::Sfx, Some(A), input.clone());
        let mut pcm = render(&mut engine, 300);
        let first = MixerEchoDef { delay_ms: 20.0, ..FULL };
        engine.set_mixer_group_echo(A, first).unwrap();
        pcm.extend(render(&mut engine, 100));
        engine.set_mixer_group_echo(A, MixerEchoDef { delay_ms: 40.0, ..FULL }).unwrap();
        pcm.extend(render(&mut engine, frame - 400));
        let target = MixerEchoDef { delay_ms, ..FULL };
        engine.set_mixer_group_echo(A, target).unwrap();
        pcm.extend(render(&mut engine, 160));
        engine.set_mixer_group_echo(A, target).unwrap();
        pcm.extend(render(&mut engine, 2_800 - pcm.len() / 2));
        let expected = reference(2_800, |n| f64::from(input[n].left), |n| {
            let (from, to, t) = if n < 540 { (480, 960, ramp(n, 300)) } else { (960, end_delay, ramp(n, 540)) };
            (from, to, t, 0.5, 1.0, 1.0, 0)
        });
        stereo(&pcm, &expected);
    }

    for paused in [false, true] {
        let mut engine = engine(graph(A, Some(BYPASS)));
        engine.begin_play_session();
        if paused {
            engine.pause_session();
            engine.set_mixer_group_echo(A, FULL).unwrap();
            silence(&render(&mut engine, 800));
        }
        engine.set_mixer_group_echo(A, MixerEchoDef { delay_ms: 1.0, feedback: 0.0, ..FULL }).unwrap();
        engine.resume_session();
        let mut input = impulse();
        input[1].left = 0.25;
        play(&mut engine, AudioBus::Sfx, Some(A), input);
        let pcm = render(&mut engine, 481);
        sample(pcm[0], 0.5, 0);
        sample(pcm[48 * 2], 0.0, 48);
        sample(pcm[49 * 2], 0.25 * 49.0 / 240.0, 49);
        sample(pcm[480 * 2], 0.0, 480);
    }
}

#[test]
fn echo05_source_stop_mute_and_effective_solo_boundaries() {
    let mut stopped = engine(graph(A, Some(FULL)));
    let source = pulse(&mut stopped);
    render(&mut stopped, 701);
    stopped.stop_voice(source);
    let pcm = render(&mut stopped, 740);
    sample(pcm[(960 - 701) * 2], 0.25, 960);
    sample(pcm[(1440 - 701) * 2], 0.125, 1440);

    for gate in [Some(A), Some(MixerGroupId::SFX), None] {
        let mut engine = engine(graph(A, Some(FULL)));
        pulse(&mut engine);
        render(&mut engine, 701);
        if let Some(id) = gate { engine.set_mixer_group_muted(id, true, 0.0).unwrap(); }
        else { engine.set_editor_mute(true); }
        silence(&render(&mut engine, 300));
        if let Some(id) = gate { engine.set_mixer_group_muted(id, false, 0.0).unwrap(); }
        else { engine.set_editor_mute(false); }
        let pcm = render(&mut engine, 440);
        sample(pcm[(1440 - 1001) * 2], 0.125, 1440);
    }

    let mut solo = engine(graph(MixerGroupId::SFX, Some(FULL)));
    pulse(&mut solo);
    render(&mut solo, 701);
    solo.set_mixer_group_solo(B, true).unwrap();
    silence(&render(&mut solo, 300));
    solo.set_mixer_group_solo(B, false).unwrap();
    silence(&render(&mut solo, 960));

    let mut solo = engine(graph(MixerGroupId::SFX, Some(FULL)));
    solo.set_mixer_group_solo(A, true).unwrap();
    pulse(&mut solo);
    render(&mut solo, 701);
    solo.set_mixer_group_solo(A, true).unwrap();
    sample(render(&mut solo, 260)[(960 - 701) * 2], 0.25, 960);
    solo.set_mixer_group_solo(B, true).unwrap();
    solo.set_mixer_group_solo(A, false).unwrap();
    silence(&render(&mut solo, 300));
    solo.set_mixer_group_solo(B, false).unwrap();
    silence(&render(&mut solo, 1_000));
}

#[test]
fn echo05_pause_step_session_scene_and_track_rebuild() {
    let mut paused = engine(graph(A, Some(FULL)));
    let mut continuous = engine(graph(A, Some(FULL)));
    for engine in [&mut paused, &mut continuous] {
        engine.begin_play_session();
        pulse(engine);
        render(engine, 701);
    }
    paused.pause_session();
    let edit = MixerEchoDef { delay_ms: 20.0, ..FULL };
    for engine in [&mut paused, &mut continuous] { engine.set_mixer_group_echo(A, edit).unwrap(); }
    silence(&render(&mut paused, 1_600));
    paused.set_mock_capture_capacity(800);
    assert_eq!(paused.step_session(1.0 / 60.0), 800);
    let mut stepped = [f32::NAN; 1600];
    assert_eq!(paused.drain_mock_capture(&mut stepped), 800);
    assert_eq!(stepped.as_slice(), render(&mut continuous, 800));
    paused.resume_session();
    assert_eq!(render(&mut paused, 800), render(&mut continuous, 800));
    paused.end_play_session();
    assert_eq!(paused.mixer_group_echo(A), Some(FULL));
    paused.begin_play_session();
    silence(&render(&mut paused, 960));

    let mut restarted = engine(graph(A, Some(FULL)));
    restarted.begin_play_session();
    pulse(&mut restarted);
    sample(render(&mut restarted, 701)[480 * 2], 0.5, 480);
    restarted.end_play_session();
    restarted.begin_play_session();
    silence(&render(&mut restarted, 960));

    for policy in [SceneLoadMixerPolicy::ResetToStartupSnapshot, SceneLoadMixerPolicy::KeepCurrentSnapshot] {
        let mut asset = graph(A, Some(FULL));
        asset.scene_load_policy = policy;
        let mut engine = engine(asset);
        pulse(&mut engine);
        engine.transition_to_snapshot("Alt", 0.0, MixerCurve::LinearAmplitude).unwrap();
        render(&mut engine, 701);
        engine.reset_mixer_for_scene(None).unwrap();
        let snapshot = if policy == SceneLoadMixerPolicy::KeepCurrentSnapshot { ALT } else { MixerSnapshotId::DEFAULT };
        assert_eq!(engine.active_mixer_snapshot().0, snapshot);
        silence(&render(&mut engine, 960));
    }

    for device_loss in [false, true] {
        let mut asset = graph(A, Some(FULL));
        let mut engine = engine(asset.clone());
        pulse(&mut engine);
        render(&mut engine, 701);
        if device_loss {
            engine.set_mixer_group_echo(A, edit).unwrap();
            engine.simulate_device_loss();
            assert!(engine.poll_audio_device());
            assert_eq!(engine.mixer_group_echo(A), Some(edit));
        } else {
            group(&mut asset, B).echo = Some(FULL);
            engine.apply_mixer_asset(asset).unwrap();
        }
        silence(&render(&mut engine, 1_920));
    }
}

#[test]
fn echo05_sample_rate_rebuild_starts_clean_at_latest_target() {
    let mut echo = GroupEcho::new(FULL, 0, MOCK_SAMPLE_RATE);
    let mut before = [Frame::ZERO; 701];
    before[0].left = 0.5;
    echo.process(&mut before, 701, InsertBoundary::default(), None);
    sample(before[480].left, 0.5, 480);
    echo.change_sample_rate(44_100);
    let mut pcm = [Frame::ZERO; 882];
    let config = MixerEchoDef { delay_ms: 5.0, ..FULL };
    echo.process(&mut pcm, 882, InsertBoundary::default(), Some((1, config)));
    for (n, frame) in pcm.into_iter().enumerate() { sample(frame.left, 0.0, n); }
    pcm[0].left = 0.25;
    echo.process(&mut pcm, 222, InsertBoundary::default(), None);
    sample(pcm[0].left, 0.0, 0);
    sample(pcm[221].left, 0.25, 221);
}

#[test]
fn echo07_fixed_low_pass_reverb_echo_order() {
    let mut asset = graph(A, None);
    let inserts = group(&mut asset, A);
    inserts.low_pass = Some(MixerLowPassDef { cutoff_hz: 1000.0, bypass: false });
    inserts.reverb = Some(MixerReverbDef { wet: 1.0, decay_seconds: 0.5, bypass: false });
    let mut baseline = engine(asset.clone());
    pulse(&mut baseline);
    let baseline = render(&mut baseline, 4_000);

    let no_feedback = MixerEchoDef { feedback: 0.0, ..FULL };
    group(&mut asset, A).echo = Some(MixerEchoDef { bypass: true, ..no_feedback });
    let mut bypass = engine(asset.clone());
    pulse(&mut bypass);
    let bypass = render(&mut bypass, 4_000);
    assert!(bypass.iter().zip(&baseline).all(|(a, b)| a.to_bits() == b.to_bits()));

    group(&mut asset, A).echo = Some(no_feedback);
    let mut all = engine(asset.clone());
    pulse(&mut all);
    let all = render(&mut all, 4_000);
    silence(&all[..1903 * 2]);
    sample(all[1903 * 2], 0.0153163235, 1903);
    for (n, (actual, expected)) in all[480 * 2..].iter().zip(&baseline).enumerate() {
        sample(*actual, if expected.abs() < 1e-20 { 0.0 } else { f64::from(*expected) }, n / 2 + 480);
    }

    let inserts = group(&mut asset, A);
    inserts.low_pass = None;
    inserts.echo = Some(MixerEchoDef { bypass: true, ..no_feedback });
    let mut ordered = engine(asset);
    pulse(&mut ordered);
    silence(&render(&mut ordered, 801));
    ordered.set_mixer_group_echo(A, no_feedback).unwrap();
    let pcm = render(&mut ordered, 1904 - 801);
    silence(&pcm[..(1903 - 801) * 2]);
    sample(pcm[(1903 - 801) * 2], 0.125, 1903);
}

#[test]
fn echo_api_rejects_invalid_targets_and_requires_an_existing_insert() {
    let mut engine = engine(graph(A, Some(FULL)));
    for (delay_ms, feedback, wet) in [
        (f32::NAN, 0.5, 1.0), (0.9, 0.5, 1.0), (2000.1, 0.5, 1.0),
        (10.0, f32::INFINITY, 1.0), (10.0, -0.01, 1.0), (10.0, 0.951, 1.0),
        (10.0, 0.5, f32::NEG_INFINITY), (10.0, 0.5, -0.01), (10.0, 0.5, 1.01),
    ] {
        assert!(engine.set_mixer_group_echo(A, MixerEchoDef { delay_ms, feedback, wet, bypass: true }).is_err());
        assert_eq!(engine.mixer_group_echo(A), Some(FULL));
    }
    for id in [MixerGroupId::MASTER, B, MixerGroupId(AssetGuid([34; 16]))] {
        assert!(engine.set_mixer_group_echo(id, FULL).is_err());
        assert_eq!(engine.mixer_group_echo(id), None);
    }
    let valid = MixerEchoDef { delay_ms: 123.5, feedback: 0.625, wet: 0.375, bypass: true };
    engine.set_mixer_group_echo(A, valid).unwrap();
    assert_eq!(engine.mixer_group_echo(A), Some(valid));
}
