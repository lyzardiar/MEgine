use super::*;
use me_project::audio_mixer::{MixerGroupOverride, validate_mixer_graph};

const MUSIC: MixerGroupId = MixerGroupId::MUSIC;
const QUIET: MixerSnapshotId = MixerSnapshotId(AssetGuid([1; 16]));
const MUSIC_CHILD: MixerGroupId = MixerGroupId(AssetGuid([2; 16]));
const SFX_CHILD: MixerGroupId = MixerGroupId(AssetGuid([3; 16]));

fn mixer_asset() -> AudioMixerAsset {
    let mut asset = AudioMixerAsset::builtin_default();
    for (id, output) in [(MUSIC_CHILD, MUSIC), (SFX_CHILD, MixerGroupId::SFX)] {
        asset.groups.push(MixerGroupDef {
            id, name: "Detail".into(), output: Some(output), volume: 0.75, muted: true,
            reverb: None, low_pass: None, echo: None, compressor: None, processing: Default::default(), insert_order: None, sends: Vec::new(),
        });
    }
    asset.snapshots.push(MixerSnapshotDef {
        id: QUIET, name: "Quiet".into(), overrides: BTreeMap::from([
            (MUSIC, MixerGroupOverride { volume: 0.0, muted: None }),
            (MUSIC_CHILD, MixerGroupOverride { volume: 0.25, muted: Some(false) }),
        ]),
    });
    validate_mixer_graph(&asset).unwrap();
    asset
}

fn assert_gain(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 1e-6, "expected {expected}, got {actual}");
}

#[test]
fn snapshot_curves_follow_audio_time() {
    for (curve, expected) in [
        (ScriptAudioCurve::Linear, 0.75),
        (ScriptAudioCurve::SmoothStep, 0.84375),
        (ScriptAudioCurve::EqualPower, std::f32::consts::FRAC_PI_8.cos()),
    ] {
        let mut mixer = WebMixer::new(mixer_asset(), None);
        mixer.transition(QUIET, 4.0, curve);
        assert_eq!(mixer.active_snapshot(), (QUIET, "Quiet", true));
        mixer.flush(8.0);
        let ramp = mixer.gain(MUSIC);
        assert_eq!(ramp.linear(), curve == ScriptAudioCurve::Linear);
        assert_eq!(ramp.end(), 12.0);
        assert_eq!(ramp.value(7.0), 1.0);
        mixer.flush(9.0);
        assert_gain(mixer.group_state(MUSIC).unwrap().0, expected);
        assert_gain(ramp.value(9.0), expected);
        mixer.flush(12.0);
        assert_eq!(mixer.group_state(MUSIC), Some((0.0, false)));
        assert_eq!(ramp.value(13.0), 0.0);
        assert_eq!(mixer.active_snapshot(), (QUIET, "Quiet", false));
    }
}

#[test]
fn interrupted_snapshot_starts_from_current_gain() {
    let mut mixer = WebMixer::new(mixer_asset(), None);
    mixer.transition(QUIET, 4.0, ScriptAudioCurve::EqualPower);
    mixer.flush(0.0);
    let interrupted = mixer.gain(MUSIC).value(2.0);
    mixer.transition(MixerSnapshotId::DEFAULT, 2.0, ScriptAudioCurve::Linear);
    mixer.flush(2.0);
    assert_gain(mixer.gain(MUSIC).value(2.0), interrupted);
    assert_gain(mixer.group_state(MUSIC).unwrap().0, interrupted);
    mixer.flush(3.0);
    assert_gain(mixer.gain(MUSIC).value(3.0), (interrupted + 1.0) * 0.5);
    assert_eq!(mixer.active_snapshot(), (MixerSnapshotId::DEFAULT, "Default", true));
    mixer.flush(4.0);
    assert_eq!(mixer.group_state(MUSIC), Some((1.0, false)));
    assert_eq!(mixer.active_snapshot(), (MixerSnapshotId::DEFAULT, "Default", false));
}

#[test]
fn mute_fades_gain_without_changing_volume() {
    let mut mixer = WebMixer::new(mixer_asset(), None);
    mixer.set_mute(MUSIC, true, 2.0);
    mixer.flush(1.0);
    mixer.flush(2.0);
    assert_eq!(mixer.group_state(MUSIC), Some((1.0, false)));
    assert_eq!(mixer.gain(MUSIC).value(2.0), 0.5);
    mixer.flush(3.0);
    assert_eq!(mixer.group_state(MUSIC), Some((1.0, true)));
    assert_eq!(mixer.gain(MUSIC).value(3.0), 0.0);
    mixer.set_mute(MUSIC, false, 2.0);
    mixer.flush(3.0);
    assert_eq!(mixer.group_state(MUSIC), Some((1.0, false)));
    assert_eq!(mixer.gain(MUSIC).value(3.0), 0.0);
    assert_eq!(mixer.gain(MUSIC).value(4.0), 0.5);
    assert_eq!(mixer.gain(MUSIC).value(5.0), 1.0);
}

#[test]
fn same_frame_volume_and_mute_keep_independent_durations() {
    let mut mixer = WebMixer::new(mixer_asset(), None);
    mixer.set_volume(MUSIC, 0.5, 1.0);
    mixer.set_mute(MUSIC, true, 3.0);
    mixer.flush(5.0);
    mixer.flush(6.0);
    assert_eq!(mixer.group_state(MUSIC), Some((0.5, false)));
    assert_gain(mixer.gain(MUSIC).value(6.0), 2.0 / 3.0);
    mixer.flush(8.0);
    assert_eq!(mixer.group_state(MUSIC), Some((0.5, true)));
    mixer.set_mute(MUSIC, false, 0.0);
    assert_eq!(mixer.group_state(MUSIC), Some((0.5, false)));
    mixer.flush(8.0);
    assert_eq!(mixer.gain(MUSIC).value(8.0), 0.5);
}

#[test]
fn startup_snapshot_and_group_paths_use_validated_graph() {
    let mut asset = mixer_asset();
    asset.default_snapshot = QUIET;
    validate_mixer_graph(&asset).unwrap();
    let mut startup = WebMixer::new(asset.clone(), Some(MixerSnapshotId::DEFAULT));
    assert_eq!(startup.active_snapshot(), (MixerSnapshotId::DEFAULT, "Default", false));
    assert_eq!(startup.group_state(MUSIC_CHILD), Some((0.75, true)));
    assert_eq!(startup.resolve_group("detail"), None);
    assert_eq!(startup.resolve_group("master/music/detail"), Some((MUSIC_CHILD, "Detail")));
    assert_eq!(startup.resolve_group("sfx/Detail"), Some((SFX_CHILD, "Detail")));
    assert_eq!(startup.resolve_group(&MUSIC_CHILD.0.to_string()), Some((MUSIC_CHILD, "Detail")));
    assert_eq!(startup.resolve_snapshot("quiet"), Some(QUIET));
    assert_eq!(startup.resolve_snapshot(&QUIET.0.to_string()), Some(QUIET));
    assert_eq!(startup.asset(), &asset);
    startup.transition(QUIET, 0.0, ScriptAudioCurve::SmoothStep);
    assert_eq!(startup.active_snapshot(), (QUIET, "Quiet", false));
    assert_eq!(startup.group_state(MUSIC_CHILD), Some((0.25, false)));
    let fallback = WebMixer::new(asset, Some(MixerSnapshotId(AssetGuid([4; 16]))));
    assert_eq!(fallback.active_snapshot(), (QUIET, "Quiet", false));
    assert_eq!(fallback.group_state(MUSIC_CHILD), Some((0.25, false)));
    assert_eq!(fallback.group_state(SFX_CHILD), Some((0.75, true)));
}

#[test]
fn invalid_commands_leave_state_intact_and_clock_is_monotonic() {
    let mut mixer = WebMixer::new(mixer_asset(), None);
    mixer.set_volume(MUSIC, f32::NAN, 0.0);
    mixer.set_volume(MUSIC, 2.5, 0.0);
    mixer.set_mute(MUSIC, true, -1.0);
    mixer.set_mute(MUSIC, true, f64::INFINITY);
    mixer.transition(QUIET, f64::NAN, ScriptAudioCurve::Linear);
    mixer.transition(MixerSnapshotId(AssetGuid([4; 16])), 0.0, ScriptAudioCurve::Linear);
    mixer.flush(10.0);
    assert_eq!(mixer.group_state(MUSIC), Some((1.0, false)));
    assert_eq!(mixer.active_snapshot(), (MixerSnapshotId::DEFAULT, "Default", false));
    mixer.set_volume(MUSIC, 0.0, 7200.0);
    mixer.flush(9.0);
    assert_eq!(mixer.gain(MUSIC).end(), 3610.0);
    mixer.flush(1810.0);
    mixer.flush(0.0);
    assert_eq!(mixer.group_state(MUSIC), Some((0.5, false)));
    mixer.flush(3610.0);
    assert_eq!(mixer.group_state(MUSIC), Some((0.0, false)));
}
