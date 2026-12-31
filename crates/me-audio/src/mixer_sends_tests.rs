use super::*;
use crate::headless_backend::MIX_BLOCK;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerReverbDef, MixerSendDef};

const REVERB_BUS: MixerGroupId = MixerGroupId(me_base::AssetGuid([70; 16]));
const CUSTOM_SRC: MixerGroupId = MixerGroupId(me_base::AssetGuid([71; 16]));
const CUSTOM_RET: MixerGroupId = MixerGroupId(me_base::AssetGuid([72; 16]));

fn custom_group(id: MixerGroupId, name: &str, output: MixerGroupId) -> MixerGroupDef {
    MixerGroupDef {
        id, name: name.into(), output: Some(output), volume: 1.0, muted: false,
        reverb: None, low_pass: None, compressor: None, echo: None,
        processing: Default::default(), insert_order: None, sends: Vec::new(),
    }
}

fn asset_with_reverb_return(sfx_send: MixerSendDef, music_send: Option<MixerSendDef>) -> AudioMixerAsset {
    let mut asset = AudioMixerAsset::builtin_default();
    asset.groups.push(custom_group(REVERB_BUS, "ReverbReturn", MixerGroupId::MASTER));
    asset.groups[2].sends.push(sfx_send);
    if let Some(send) = music_send { asset.groups[1].sends.push(send); }
    asset
}

fn play_const(engine: &mut AudioEngine, world: &mut me_ecs::World, bus: AudioBus, group: MixerGroupId, frame: Frame, len: usize) {
    play_on(engine, world.spawn_empty().id(), bus, Some(group), vec![frame; len]);
}

#[test]
fn pre_fader_vs_post_fader_and_mute_behavior() {
    // Post-fader send follows fader volume (0.25 * 0.5 = 0.125) on top of dry (0.25) => 0.375.
    let mut post = AudioEngine::new_headless();
    post.apply_mixer_asset(asset_with_reverb_return(
        MixerSendDef { target: REVERB_BUS, level: 0.5, pre_fader: false }, None,
    )).unwrap();
    post.set_mixer_group_volume(MixerGroupId::SFX, 0.25, 0.0).unwrap();
    let mut world = me_ecs::World::new();
    play_const(&mut post, &mut world, AudioBus::Sfx, MixerGroupId::SFX, Frame::new(1.0, 0.0), 512);
    let pcm = render(&mut post, 256);
    assert!((pcm[0] - 0.375).abs() < 1e-6, "post-fader got {}", pcm[0]);

    // Muting source zeroes post-fader send completely.
    post.set_mixer_group_muted(MixerGroupId::SFX, true, 0.0).unwrap();
    let muted_pcm = render(&mut post, 128);
    assert_eq!(muted_pcm[0], 0.0);

    // Pre-fader send ignores fader volume (0.25) and mute: dry = 0.25, send = 1.0 * 0.5 = 0.5 => 0.75.
    let mut pre = AudioEngine::new_headless();
    pre.apply_mixer_asset(asset_with_reverb_return(
        MixerSendDef { target: REVERB_BUS, level: 0.5, pre_fader: true }, None,
    )).unwrap();
    pre.set_mixer_group_volume(MixerGroupId::SFX, 0.25, 0.0).unwrap();
    play_const(&mut pre, &mut world, AudioBus::Sfx, MixerGroupId::SFX, Frame::new(1.0, 0.0), 512);
    let pcm = render(&mut pre, 256);
    assert!((pcm[0] - 0.75).abs() < 1e-6, "pre-fader got {}", pcm[0]);

    // Muting source still passes pre-fader send (0.5).
    pre.set_mixer_group_muted(MixerGroupId::SFX, true, 0.0).unwrap();
    let muted_pcm = render(&mut pre, 128);
    assert!((muted_pcm[0] - 0.5).abs() < 1e-6, "pre-fader muted got {}", muted_pcm[0]);
}

#[test]
fn multi_source_summation_and_shared_return_reverb_insert() {
    let mut asset = asset_with_reverb_return(
        MixerSendDef { target: REVERB_BUS, level: 0.5, pre_fader: false },
        Some(MixerSendDef { target: REVERB_BUS, level: 0.25, pre_fader: false }),
    );
    asset.groups[4].reverb = Some(MixerReverbDef { bypass: false, wet: 1.0, decay_seconds: 1.5 });
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(asset).unwrap();

    // Music = (0.4, 0.0), Sfx = (0.0, 0.6) -> return receives (0.1, 0.3) before its 100% wet reverb.
    // Dry impulse of length 1 leaves a reverb tail produced solely by the summed return bus!
    let mut world = me_ecs::World::new();
    play_const(&mut engine, &mut world, AudioBus::Music, MixerGroupId::MUSIC, Frame::new(0.4, 0.0), 4);
    play_const(&mut engine, &mut world, AudioBus::Sfx, MixerGroupId::SFX, Frame::new(0.0, 0.6), 4);
    let pcm = render(&mut engine, 4_800);
    // Dry impulse appears at sample 0.
    assert!((pcm[0] - 0.4).abs() < 1e-6);
    assert!((pcm[1] - 0.6).abs() < 1e-6);
    // Shared reverb tail appears > 1400 frames later on BOTH stereo channels.
    let left_tail = pcm[2_800..].chunks_exact(2).any(|f| f[0].abs() > 1e-4);
    let right_tail = pcm[2_800..].chunks_exact(2).any(|f| f[1].abs() > 1e-4);
    assert!(left_tail && right_tail, "expected stereo reverb tail from summed return bus");
}

#[test]
fn solo_respects_parallel_sends_and_live_level_ramps() {
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(asset_with_reverb_return(
        MixerSendDef { target: REVERB_BUS, level: 0.5, pre_fader: false },
        Some(MixerSendDef { target: REVERB_BUS, level: 0.5, pre_fader: false }),
    )).unwrap();
    let mut world = me_ecs::World::new();
    play_const(&mut engine, &mut world, AudioBus::Sfx, MixerGroupId::SFX, Frame::new(0.5, 0.0), 4_800);
    play_const(&mut engine, &mut world, AudioBus::Music, MixerGroupId::MUSIC, Frame::new(0.0, 0.5), 4_800);

    // Soloing Music silences Sfx AND its send to ReverbReturn (0.5 dry + 0.25 send = 0.75).
    engine.set_mixer_group_solo(MixerGroupId::MUSIC, true).unwrap();
    let pcm = render(&mut engine, 64);
    assert_eq!(pcm[0], 0.0);
    assert!((pcm[1] - 0.75).abs() < 1e-6, "music dry+send got {}", pcm[1]);

    // Clear solo and ramp Music's send level from 0.5 to 0.0.
    engine.set_mixer_group_solo(MixerGroupId::MUSIC, false).unwrap();
    engine.set_mixer_group_send_level(MixerGroupId::MUSIC, REVERB_BUS, 0.0).unwrap();
    let pcm = render(&mut engine, 1_024);
    assert!(pcm[1] > 0.74 && pcm[1] <= 0.76, "ramp start {}", pcm[1]);
    let last_right = pcm[(1_023) * 2 + 1];
    assert!((last_right - 0.5).abs() < 1e-4, "ramp end got {last_right}");
}

#[test]
fn custom_sibling_order_and_reverse_builtin_send_delay() {
    // Custom return placed before custom source in vec; topological ordering gives 0-sample latency!
    let mut asset = AudioMixerAsset::builtin_default();
    asset.groups.push(custom_group(CUSTOM_RET, "Return", MixerGroupId::MASTER));
    asset.groups.push(custom_group(CUSTOM_SRC, "Source", MixerGroupId::MASTER));
    asset.groups[5].sends.push(MixerSendDef { target: CUSTOM_RET, level: 0.5, pre_fader: false });
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(asset).unwrap();
    let mut world = me_ecs::World::new();
    play_const(&mut engine, &mut world, AudioBus::Sfx, CUSTOM_SRC, Frame::new(0.5, 0.0), 256);
    let pcm = render(&mut engine, 128);
    assert!((pcm[0] - 0.75).abs() < 1e-6, "expected zero-latency custom send, got {}", pcm[0]);

    // Reverse send into Music (built-in order kept) applies static MIX_BLOCK delay.
    let mut rev = AudioMixerAsset::builtin_default();
    rev.groups[2].sends.push(MixerSendDef { target: MixerGroupId::MUSIC, level: 0.5, pre_fader: false });
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(rev).unwrap();
    let mut world = me_ecs::World::new();
    play_const(&mut engine, &mut world, AudioBus::Sfx, MixerGroupId::SFX, Frame::new(0.5, 0.0), 512);
    let pcm = render(&mut engine, MIX_BLOCK + 16);
    assert!((pcm[0] - 0.5).abs() < 1e-6, "before MIX_BLOCK delay only dry should appear");
    assert!((pcm[MIX_BLOCK * 2] - 0.75).abs() < 1e-6, "at MIX_BLOCK delay send should sum");
}
