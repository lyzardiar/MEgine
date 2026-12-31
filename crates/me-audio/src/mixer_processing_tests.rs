use super::*;
use crate::headless_backend::MIX_BLOCK;
use me_project::audio_mixer::{AudioMixerAsset, MixerDuckingDef, MixerEqDef, MixerFilterDef, MixerProcessingDef};

fn engine(group: MixerGroupId, processing: MixerProcessingDef) -> AudioEngine {
    let mut asset = AudioMixerAsset::builtin_default();
    asset.groups.iter_mut().find(|item| item.id == group).unwrap().processing = processing;
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(asset).unwrap();
    engine
}

fn response(hz: f64, processing: MixerProcessingDef) -> f64 {
    let mut engine = engine(MixerGroupId::SFX, processing);
    let input: Vec<_> = (0..9_600).map(|n| Frame::new((0.1 * (std::f64::consts::TAU * hz * f64::from(n) / 48_000.0).sin()) as f32, 0.0)).collect();
    play(&mut engine, AudioBus::Sfx, Some(MixerGroupId::SFX), input.clone());
    let pcm = render(&mut engine, 9_600);
    let energy: f64 = pcm[9_600..].chunks_exact(2).map(|frame| {
        assert_eq!(frame[1], 0.0);
        f64::from(frame[0]).powi(2)
    }).sum();
    let input_energy: f64 = input[4_800..].iter().map(|frame| f64::from(frame.left).powi(2)).sum();
    10.0 * (energy / input_energy).log10()
}

#[test]
fn high_pass_band_pass_and_eq_response() {
    let spec = MixerFilterDef::default();
    let high = MixerProcessingDef { high_pass: Some(spec), ..Default::default() };
    assert!(response(100.0, high) < -39.0);
    assert!((response(1_000.0, high) + 3.01).abs() < 0.03);
    assert!(response(10_000.0, high).abs() < 0.05);

    let band = MixerProcessingDef { band_pass: Some(MixerFilterDef { q: 2.0, ..spec }), ..Default::default() };
    assert!(response(1_000.0, band).abs() < 0.03);
    assert!(response(100.0, band) < -24.0);
    assert!(response(10_000.0, band) < -24.0);

    for gain_db in [-12.0, 12.0] {
        let mut eq = MixerEqDef::default();
        eq.bands[1].gain_db = gain_db;
        let settings = MixerProcessingDef { eq: Some(eq), ..Default::default() };
        assert!((response(1_000.0, settings) - f64::from(gain_db)).abs() < 0.04);
        assert!(response(100.0, settings).abs() < 0.25);
        assert!(response(10_000.0, settings).abs() < 0.25);
    }
}

#[test]
fn disabled_filters_and_eq_are_bit_exact() {
    let bypass = MixerFilterDef { bypass: true, ..Default::default() };
    let processing = MixerProcessingDef { high_pass: Some(bypass), band_pass: Some(bypass), eq: Some(MixerEqDef::default()), ..Default::default() };
    let mut engine = engine(MixerGroupId::SFX, processing);
    let input = Frame::new(0.125, -0.25);
    play(&mut engine, AudioBus::Sfx, Some(MixerGroupId::SFX), vec![input; 513]);
    for frame in render(&mut engine, 512).chunks_exact(2) {
        assert_eq!([frame[0].to_bits(), frame[1].to_bits()], [input.left.to_bits(), input.right.to_bits()]);
    }
}

fn ducked(target: MixerGroupId, source: MixerGroupId, chunks: &[usize], bypass: bool, muted: bool) -> Vec<f32> {
    let duck = MixerDuckingDef { attack_ms: 1.0, release_ms: 8.0, bypass, ..MixerDuckingDef::new(source) };
    let mut engine = engine(target, MixerProcessingDef { ducking: Some(duck), ..Default::default() });
    if muted { engine.set_mixer_group_muted(source, true, 0.0).unwrap(); }
    let mut world = me_ecs::World::new();
    play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(target), vec![Frame::new(0.25, 0.0); 4_096]);
    let key = (0..4_096).map(|index| Frame::new(0.0, if (100..1_600).contains(&index) { 0.5 } else { 0.0 })).collect();
    play_on(&mut engine, world.spawn_empty().id(), AudioBus::Sfx, Some(source), key);
    chunks.iter().flat_map(|&frames| render(&mut engine, frames)).collect()
}

#[test]
fn sidechain_uses_separate_post_fader_key_independent_of_track_order() {
    let regular = ducked(MixerGroupId::MUSIC, MixerGroupId::SFX, &[3_840], false, false);
    let reversed = ducked(MixerGroupId::SFX, MixerGroupId::MUSIC, &[73, 123, 489, 1, 117, 3_037], false, false);
    assert_eq!(regular, reversed);

    let first = 100 + MIX_BLOCK;
    let frame = |index| [regular[index * 2], regular[index * 2 + 1]];
    assert_eq!(frame(first - 1), [0.25, 0.5]);
    assert!(frame(first)[0] < 0.25);
    assert!((frame(1_000)[0] - 0.25 * 10.0_f32.powf(-12.0 / 20.0)).abs() < 1e-5);
    assert_eq!(frame(1_000)[1], 0.5);
    assert!(frame(1_600 + MIX_BLOCK)[0] < frame(2_300)[0]);
    assert!(frame(3_800)[0] > 0.249);

    for (bypass, muted) in [(true, false), (false, true)] {
        let pcm = ducked(MixerGroupId::MUSIC, MixerGroupId::SFX, &[3_840], bypass, muted);
        assert!(pcm.chunks_exact(2).all(|frame| frame[0] == 0.25));
    }
}

#[test]
fn sidechain_history_isolated_by_scene_and_missing_samples() {
    let mut tap = crate::mixer_processing::SidechainTap::default();
    let boundary = crate::mixer_insert::InsertBoundary::default();
    let next = crate::mixer_insert::InsertBoundary { scene: 1, ..boundary };
    tap.write(0, &[Frame::new(0.25, -0.75)], boundary);
    assert_eq!(tap.peak(MIX_BLOCK as u64, boundary), 0.75);
    assert_eq!(tap.peak(MIX_BLOCK as u64 + 1, boundary), 0.0);
    assert_eq!(tap.peak(MIX_BLOCK as u64, next), 0.0);
    tap.write(1, &[Frame::new(0.0, 0.5)], next);
    assert_eq!(tap.peak(MIX_BLOCK as u64, next), 0.0);
    assert_eq!(tap.peak(MIX_BLOCK as u64 + 1, next), 0.5);
}
