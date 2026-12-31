use super::*;
use crate::{mixer_compressor::GroupCompressor, mixer_insert::InsertBoundary};
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef};

const SETUP: MixerCompressorDef = MixerCompressorDef { threshold_db: -12.041199826559248, ratio: 2.0, attack_ms: 10.0, release_ms: 50.0, bypass: false };
const BYPASS: MixerCompressorDef = MixerCompressorDef { bypass: true, ..SETUP };
const Q: f64 = 3.010299956639812;

fn close(actual: f32, expected: f64, frame: usize) {
    assert!((f64::from(actual) - expected).abs() <= 2e-5, "frame {frame}: {actual} != {expected}");
}

fn gain(db: f64) -> f64 { 10.0_f64.powf(-db / 20.0) }
fn attack(frames: usize, rate: u32) -> f64 { Q * (1.0 - (-(frames as f64) / (f64::from(rate) * 0.01)).exp()) }
fn process(insert: &mut GroupCompressor, frames: &mut [Frame], command: Option<(u64, MixerCompressorDef)>) {
    insert.process(frames, frames.len(), InsertBoundary::default(), command);
}
fn bits(frame: Frame) -> (u32, u32) { (frame.left.to_bits(), frame.right.to_bits()) }

#[test]
fn cmp01_threshold_unity_and_over_full_scale() {
    for (left, ratio, expected, bit_exact) in [
        (0.125, 2.0, 0.125, true), (0.25, 2.0, 0.25, false), (0.5, 1.0, 0.5, true),
        (0.5, 2.0, 0.353553391, false), (1.25, 2.0, 0.559016994, false),
    ] {
        let sample = Frame::new(left, -0.0625);
        let mut frames = vec![sample; 48000];
        process(&mut GroupCompressor::new(MixerCompressorDef { ratio, ..SETUP }, 0, 48000), &mut frames, None);
        close(frames[47999].left, expected, 47999);
        if bit_exact { assert!(frames.iter().all(|frame| bits(*frame) == bits(sample))); }
        if left == 0.25 {
            for (n, frame) in frames.iter().enumerate() {
                close(frame.left, f64::from(sample.left), n);
                close(frame.right, f64::from(sample.right), n);
            }
        }
    }
}

#[test]
fn cmp02_envelope_and_cmp03_linked_channels_across_blocks() {
    for rate in [48000, 44100] {
        let high = rate as usize;
        let mut frames = vec![Frame::new(-0.5, 0.125); high + 800];
        frames[high..].fill(Frame::new(0.125, -0.5));
        frames.resize(frames.len() + high / 10, Frame::new(0.125, 0.0));
        let mut whole = frames.clone();
        process(&mut GroupCompressor::new(SETUP, 0, rate), &mut whole, None);
        let mut chunked = GroupCompressor::new(SETUP, 0, rate);
        for chunk in frames.chunks_mut(127) { process(&mut chunked, chunk, None); }
        for (n, (actual, whole)) in frames.into_iter().zip(whole).enumerate() {
            assert_eq!(bits(actual), bits(whole), "block discontinuity at {n}");
            let (left, right, db) = if n < high { (-0.5, 0.125, attack(n + 1, rate)) }
                else if n < high + 800 { (0.125, -0.5, attack(n + 1, rate)) }
                else { (0.125, 0.0, attack(high + 800, rate) * (-((n + 1 - high - 800) as f64) / (f64::from(rate) * 0.05)).exp()) };
            close(actual.left, left * gain(db), n);
            close(actual.right, right * gain(db), n);
        }
    }
}

#[test]
fn cmp04_bypass_endpoints_reversal_pause_and_boundaries() {
    let dry = Frame::new(0.5, 0.0);
    let input = [Frame::new(0.5, -0.125), Frame::new(-0.0, 0.0), Frame::new(-0.25, 0.0625)];
    let mut frames = input;
    process(&mut GroupCompressor::new(BYPASS, 0, 48000), &mut frames, None);
    assert_eq!(input.map(bits), frames.map(bits));
    let mut insert = GroupCompressor::new(SETUP, 0, 48000);
    process(&mut insert, &mut vec![dry; 48000], None);
    let mut fade = [dry; 480];
    process(&mut insert, &mut fade, Some((1, BYPASS)));
    for (n, frame) in fade.into_iter().enumerate() {
        close(frame.left, 0.5 * (1.0 + (1.0 - (n.min(240) as f64 / 240.0)) * (gain(Q) - 1.0)), n + 48000);
        if n >= 240 { assert_eq!(bits(frame), bits(dry)); }
    }
    let mut paused = [dry; 800];
    insert.process(&mut paused, 0, InsertBoundary::default(), Some((2, SETUP)));
    assert!(paused.into_iter().all(|frame| bits(frame) == bits(Frame::ZERO)));
    let mut resumed = [dry; 320];
    process(&mut insert, &mut resumed, Some((2, SETUP)));
    for (n, frame) in resumed.into_iter().enumerate() {
        close(frame.left, 0.5 * (1.0 + (n.min(240) as f64 / 240.0) * (gain(attack(n, 48000)) - 1.0)), n + 48480);
    }
    process(&mut insert, &mut vec![dry; 48000], None);
    process(&mut insert, &mut [dry; 120], Some((3, BYPASS)));
    let mut reverse = [dry; 241];
    process(&mut insert, &mut reverse, Some((4, SETUP)));
    for (n, frame) in reverse.into_iter().enumerate() {
        close(frame.left, 0.5 * (1.0 + (0.5 + n as f64 / 480.0) * (gain(Q) - 1.0)), n);
    }
    let mut first = [dry];
    insert.process(&mut first, 1, InsertBoundary { solo: 1, ..Default::default() }, None);
    close(first[0].left, 0.5 * gain(attack(1, 48000)), 0);
    process(&mut insert, &mut [dry; 120], Some((5, BYPASS)));
    insert.change_sample_rate(44100);
    first[0] = dry;
    process(&mut insert, &mut first, None);
    assert_eq!(bits(first[0]), bits(dry));
}

#[test]
fn cmp05_legacy_archives_keep_their_pcm_through_v5_save() {
    use me_project::audio_mixer::{AudioMixerLoadState, PROJECT_AUDIO_MIXER_REL_PATH};

    const LEGACY: &str = include_str!("../../../assets/audio-mixer-snapshots/ProjectSettings/AudioMixer.ron");
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path();
    let path = root.join(PROJECT_AUDIO_MIXER_REL_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let input = Frame::new(0.5, -0.125);
    let pcm = |asset, count| {
        let mut audio = AudioEngine::new_headless();
        audio.apply_mixer_asset(asset).unwrap();
        let mut world = me_ecs::World::new();
        play_on(&mut audio, world.spawn_empty().id(), AudioBus::Sfx, Some(MixerGroupId::SFX), vec![input; count + 2]);
        render(&mut audio, count).into_iter().map(f32::to_bits).collect::<Vec<_>>()
    };
    let dry_frames = [input.left.to_bits(), input.right.to_bits()].repeat(800);
    assert!(matches!(AudioMixerAsset::load_state(root), AudioMixerLoadState::Legacy));
    assert_eq!(pcm(AudioMixerAsset::builtin_default(), 800), dry_frames);
    assert!(!path.exists());
    for version in ["", "schema_version: 1,", "schema_version: 2,", "schema_version: 3,", "schema_version: 4,", "schema_version: 5,"] {
        let text = LEGACY.replacen("schema_version: 1,", version, 1);
        fs::write(&path, &text).unwrap();
        let AudioMixerLoadState::Ready(asset) = AudioMixerAsset::load_state(root) else { panic!("failed to read {version}"); };
        assert_eq!(pcm(asset, 800), dry_frames);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
    for (version, fields) in [
        (2, "reverb: Some((wet: 0.4, decay_seconds: 0.6, bypass: false)),"),
        (3, "reverb: Some((wet: 0.4, decay_seconds: 0.6, bypass: false)), low_pass: Some((cutoff_hz: 500.0, bypass: false)),"),
        (4, "reverb: Some((wet: 0.4, decay_seconds: 0.6, bypass: false)), low_pass: Some((cutoff_hz: 500.0, bypass: false)), echo: Some((delay_ms: 20.0, feedback: 0.5, wet: 0.25, bypass: false)),"),
    ] {
        let text = LEGACY.replacen("schema_version: 1,", &format!("schema_version: {version},"), 1)
            .replacen("name: \"Sfx\",", &format!("name: \"Sfx\", {fields}"), 1);
        fs::write(&path, &text).unwrap();
        let AudioMixerLoadState::Ready(asset) = AudioMixerAsset::load_state(root) else { panic!("failed to read v{version} with inserts"); };
        let before = pcm(asset.clone(), 4800);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        asset.save(root).unwrap();
        let AudioMixerLoadState::Ready(reopened) = AudioMixerAsset::load_state(root) else { panic!("failed to reopen v5"); };
        assert_eq!(reopened, asset);
        assert_eq!(pcm(reopened, 4800), before);
    }
}

#[test]
fn cmp06_echo_splits_the_impulse_before_compression() {
    let mut asset = AudioMixerAsset::builtin_default();
    let sfx = asset.groups.iter_mut().find(|group| group.id == MixerGroupId::SFX).unwrap();
    sfx.echo = Some(MixerEchoDef { delay_ms: 1.0, feedback: 0.0, wet: 0.5, bypass: false });
    sfx.compressor = Some(SETUP);
    let mut audio = AudioEngine::new_headless();
    audio.apply_mixer_asset(asset).unwrap();
    let mut world = me_ecs::World::new();
    let mut input = vec![Frame::ZERO; 128];
    input[0] = Frame::new(0.4, 0.0);
    play_on(&mut audio, world.spawn_empty().id(), AudioBus::Sfx, Some(MixerGroupId::SFX), input);
    let pcm = render(&mut audio, 64);
    // Echo produces two 0.2 peaks below the compressor's 0.25 threshold.
    for (n, frame) in pcm.chunks_exact(2).enumerate() {
        close(frame[0], if n == 0 || n == 48 { 0.2 } else { 0.0 }, n);
        assert_eq!(frame[1].to_bits(), 0.0_f32.to_bits(), "frame {n}");
    }
}

#[test]
fn cmp06_shared_graph_sums_children_before_compression_and_fader() {
    const CHILD: MixerGroupId = MixerGroupId(AssetGuid([26; 16]));
    let mut asset = AudioMixerAsset::builtin_default();
    let sfx = asset.groups.iter_mut().find(|group| group.id == MixerGroupId::SFX).unwrap();
    sfx.compressor = Some(SETUP);
    sfx.volume = 0.5;
    asset.groups.push(MixerGroupDef { id: CHILD, name: "Child".into(), output: Some(MixerGroupId::SFX), volume: 1.0, muted: false, reverb: None, low_pass: None, echo: None, compressor: None, processing: Default::default(), insert_order: None, sends: Vec::new() });
    let mut audio = AudioEngine::new_headless();
    audio.apply_mixer_asset(asset).unwrap();
    let mut world = me_ecs::World::new();
    for (group, input) in [(MixerGroupId::SFX, Frame::new(0.25, 0.0)), (CHILD, Frame::new(0.25, 0.0)), (MixerGroupId::UI, Frame::new(0.0, -0.125))] {
        play_on(&mut audio, world.spawn_empty().id(), AudioBus::Sfx, Some(group), vec![input; 48200]);
    }
    let invalid = MixerCompressorDef { ratio: f32::NAN, ..SETUP };
    assert!(audio.set_mixer_group_compressor(MixerGroupId::SFX, invalid).is_err());
    assert_eq!(audio.mixer_group_compressor(MixerGroupId::SFX), Some(SETUP));
    let pcm = render(&mut audio, 48000);
    for (n, sample) in pcm.chunks_exact(2).enumerate() {
        close(sample[0], 0.25 * gain(attack(n + 1, 48000)), n);
        assert_eq!(sample[1].to_bits(), (-0.125_f32).to_bits(), "frame {n}");
    }
}
