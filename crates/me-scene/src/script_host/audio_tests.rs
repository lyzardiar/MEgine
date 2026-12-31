use super::*;
use me_audio::MixerSnapshotId;
use me_project::audio_mixer::{AudioMixerAsset, MixerCompressorDef, MixerEchoDef, MixerLowPassDef, MixerReverbDef, MixerSnapshotDef};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session,
    call_canvas_entity_click, call_canvas_global_callback};
use std::sync::Arc;

struct Source;

impl ScriptSourceLoader for Source {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
        let executable_js = if path == "assets/main.js" { r#"
            globalThis.failAudio = () => {
                if (!ME.audio.setGroupVolume('Music', 0.125, 0) || !ME.audio.setGroupMuted('Music', true, 0)
                    || !ME.audio.transitionToSnapshot('Combat', 1, 'equalpower') || !ME.audio.setSourceOutputGroup('Music')) throw Error('failed to stage');
                throw Error('scene audio rollback marker');
            };
            globalThis.recoverAudio = () => {
                if (ME.audio.getActiveSnapshot() !== 'Combat' || !ME.audio.isSnapshotTransitioning()
                    || ME.audio.getSourceOutputGroup() !== '49ae57f7-5537-515f-ab47-8c8c51b067d6') throw Error('legal request was lost');
                if (!ME.audio.transitionToSnapshot('4bea1b12-ede6-53d5-a5d5-187055133b90') || !ME.audio.setSourceOutputGroup(null)
                    || !ME.audio.setGroupVolume('Music', 0.25, 0) || !ME.audio.setGroupMuted('Music', true, 0)) throw Error('failed to recover');
            };
        "# } else if path == "assets/voice_controls.js" { r#"
            globalThis.startVoice = () => {
                const audio = ME.audio, target = ME.findEntityByName('voice source');
                if (!audio.playVoice3D(target, 1, [2, 0, 0], { loop: true, minDistance: 1, maxDistance: 5 })
                    || !audio.setVoicePitch(1, 2) || !audio.seekVoice(1, 0.03) || !audio.fadeInVoice(1, 0.01)) throw Error('voice controls rejected');
            };
            globalThis.moveVoice = () => {
                const audio = ME.audio, position = audio.getVoicePosition(1);
                if (position === null || Math.abs(position - 0.07) > 1e-6 || audio.getVoiceState(1) !== 'playing') throw Error('wrong playback position');
                if (!audio.setVoiceSpatial(1, [-2, 0, 0], 1, 5) || !audio.fadeOutVoice(1, 0.02)) throw Error('voice move rejected');
            };
            globalThis.stopVoice = () => {
                if (ME.audio.getVoiceState(1) !== 'playing' || !ME.audio.stopVoice(1) || ME.audio.getVoiceState(1) !== 'stopped') throw Error('voice stop rejected');
            };
        "# } else if path == "assets/voice_doppler.js" { r#"
            let positions;
            globalThis.startDoppler = () => {
                const audio = ME.audio, target = ME.findEntityByName('voice source');
                if (!audio.playVoice3D(target, 1, [5, 0, 0], {doppler: true})
                    || !audio.playVoice3D(target, 2, [5, 0, 0])) throw Error('voice start rejected');
            };
            globalThis.moveDoppler = () => {
                if (!ME.audio.setVoiceSpatial(1, [4.6, 0, 0])
                    || !ME.audio.setVoiceSpatial(2, [4.6, 0, 0])) throw Error('voice move rejected');
            };
            globalThis.resetDoppler = () => {
                if (!ME.audio.setVoiceSpatial(1, [4.2, 0, 0], 1, 40, true)) throw Error('motion reset rejected');
            };
            globalThis.readDoppler = () => {
                positions = [ME.audio.getVoicePosition(1), ME.audio.getVoicePosition(2)];
                if (positions.includes(null)) throw Error('voice position unavailable');
            };
            function verify(expected) {
                for (let i = 0; i < positions.length; ++i) {
                    const actual = (ME.audio.getVoicePosition(i + 1) - positions[i]) * 100;
                    if (Math.abs(actual - expected[i]) > 1e-4) throw Error('unexpected playback rate: ' + actual);
                }
            }
            globalThis.verifyDoppler = () => verify([343 / 323, 1]);
            globalThis.verifyNeutral = () => verify([1, 1]);
        "# } else if path == "assets/voice_occlusion.js" { r#"
            globalThis.startOcclusion = () => {
                const audio = ME.audio, target = ME.findEntityByName('voice source');
                if (!audio.playVoice3D(target, 1, [5, 0, 0], {loop: true, minDistance: 10, occlusion: {
                    layerMask: 0x80000000, blockedGain: 0.25, cutoffHz: 800
                }})) throw Error('occlusion start rejected');
            };
            globalThis.failOcclusion = () => {
                startOcclusion();
                throw Error('occlusion rollback marker');
            };
            globalThis.moveBeforeWall = () => {
                if (!ME.audio.setVoiceSpatial(1, [2, 0, 0], 10, 40)) throw Error('voice move rejected');
            };
            globalThis.moveBehindWall = () => {
                if (!ME.audio.setVoiceSpatial(1, [5, 0, 0], 10, 40)) throw Error('voice move rejected');
            };
        "# } else if path == "assets/native_mixer_dsp.js" { r#"
            globalThis.verifyMixerDsp = () => {
                const audio = ME.audio, group = 'Music';
                if (audio.getGroupVolume(group) !== 1 || audio.getGroupEffect(group, 'lowPass').cutoffHz !== 2400
                    || audio.getGroupEffect(group, 'reverb').wet !== 0.5 || audio.getGroupEffect(group, 'reverb').decaySeconds !== 2
                    || audio.getGroupEffect(group, 'compressor').ratio !== 6 || audio.getGroupEffect(group, 'echo').delayMs !== 500
                    || audio.getGroupEffect(group, 'echo').feedback !== 0.5 || audio.getGroupEffect(group, 'echo').wet !== 0.25) {
                    throw Error('wrong committed DSP settings');
                }
                const echo = audio.getGroupEffect(group, 'echo');
                if (!Object.isFrozen(echo) || !echo.bypass) throw Error('wrong echo snapshot');
            };
            globalThis.failMixerDsp = () => {
                const audio = ME.audio;
                if (!audio.setGroupEffect('Music', 'lowPass', { cutoffHz: 800 })
                    || !audio.setGroupEffect('Music', 'echo', { feedback: 0.75 })) throw Error('failed to stage rollback settings');
                throw Error('native mixer DSP rollback marker');
            };
        "# } else if path == "assets/native_mixer_dsp_behavior.js" { r#"
            export default {
                onCanvasClick(ctx) {
                    const audio = ctx.audio, group = 'Master/Music';
                    if (audio.getGroupVolume(group) !== 1 || audio.getGroupEffect(group, 'lowPass').cutoffHz !== 5000) throw Error('wrong initial DSP settings');
                    if (audio.getGroupEffect('missing', 'reverb') !== null || audio.getGroupEffect('SFX', 'reverb') !== null
                        || audio.getGroupEffect(group, 'unknown') !== null || audio.setGroupEffect(group, 'unknown', { bypass: true })
                        || audio.setGroupEffect('missing', 'reverb', { wet: 0.5 }) || audio.setGroupEffect('SFX', 'reverb', { wet: 0.5 })) {
                        throw Error('invalid insert accepted');
                    }
                    const getter = { get feedback() { throw Error('patch getter ran'); } };
                    for (const patch of [
                        null, [], {}, { delayMs: 0 }, { delayMs: 2000.00000001 }, { wet: NaN }, { wet: Infinity },
                        { wet: '0.5' }, { bypass: 1 }, { wet: 0.75, typo: 0 }, { feedback: 0.9500000001 },
                        getter, Object.create({ wet: 0.5 }), { [Symbol('wet')]: 0.5 },
                    ]) {
                        if (audio.setGroupEffect(group, 'echo', patch)) throw Error('invalid patch accepted');
                    }
                    if (audio.getGroupEffect(group, 'echo').wet !== 0.25
                        || !audio.setGroupEffect(group, 'lowPass', { cutoffHz: 2400, bypass: true })
                        || !audio.setGroupEffect('49ae57f7-5537-515f-ab47-8c8c51b067d6', 'reverb', { wet: 0.5, bypass: true })
                        || !ME.audio.setGroupEffect('Music', 'reverb', { decaySeconds: 2 })
                        || !audio.setGroupEffect(group, 'compressor', { thresholdDb: -30, ratio: 6, attackMs: 15, releaseMs: 120, bypass: true })
                        || !audio.setGroupEffect(group, 'echo', { delayMs: 500, feedback: 0.5, bypass: true })) {
                        throw Error('valid DSP settings rejected');
                    }
                    if (audio.getGroupEffect('Music', 'lowPass').cutoffHz !== 5000 || audio.getGroupEffect('Music', 'reverb').wet !== 0.25) {
                        throw Error('DSP getter observed an uncommitted write');
                    }
                },
            };
        "# } else { r#"
            export default {
                onCanvasClick(ctx) {
                    if (ctx.audio.getGroupVolume('master/music') !== 1 || ctx.audio.isGroupMuted('Music') !== false
                        || ctx.audio.getSourceOutputGroup() !== null) throw Error('wrong initial scene state');
                    if (!ctx.audio.setSourceOutputGroup('Master/Music') || !ctx.audio.transitionToSnapshot('Combat', 1, 'smoothstep')
                        || ME.audio.transitionToSnapshot('unknown') !== false || ctx.audio.transitionToSnapshot('') !== false) throw Error('wrong validation result');
                },
            };
        "# };
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: executable_js.into(), source_map_v3: None, content_blake3: [1; 32] })
    }
}

#[test]
fn script_spatial_voice_controls_render_headless_audio() {
    let mut app = me_app::App::new();
    app.add_plugin(ScriptPlugin);
    app.world.insert_non_send(AudioEngine::new_headless());
    let source = app.world.spawn((SceneName("voice source".into()), AudioSource {
        clip: me_audio::AudioClipRef::BuiltIn("beep".into()), ..Default::default()
    })).id();
    let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), Some("assets/voice_controls.js".into())).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();
    let render = |app: &mut me_app::App, frames| {
        let mut pcm = vec![f32::NAN; frames * 2];
        assert_eq!(app.world.non_send_mut::<AudioEngine>().render_mock_into(&mut pcm), frames);
        assert!(pcm.iter().all(|sample| sample.is_finite()));
        pcm
    };
    let peak = |pcm: &[f32], channel| pcm[channel..].iter().step_by(2).fold(0.0_f32, |gain, sample| gain.max(sample.abs()));

    call_canvas_global_callback(&mut app.world, source, "startVoice", 1).unwrap();
    let right = render(&mut app, 960);
    assert!(peak(&right[960..], 0) < 0.0001 && peak(&right[960..], 1) > 0.1);
    call_canvas_global_callback(&mut app.world, source, "moveVoice", 1).unwrap();
    let left = render(&mut app, 960);
    assert!(peak(&left[960..], 0) > 0.025 && peak(&left[960..], 1) < 0.0001);
    assert!(peak(&render(&mut app, 120), 0) < 0.0001);
    call_canvas_global_callback(&mut app.world, source, "stopVoice", 1).unwrap();
    assert_eq!(app.world.non_send::<AudioEngine>().active_voice_count(), 0);
}

#[test]
fn script_voice_doppler_applies_opt_in_and_motion_reset() {
    let mut app = me_app::App::new();
    app.add_plugin(ScriptPlugin);
    app.add_plugin(me_audio::AudioPlugin { headless: true });
    app.world.insert_resource(me_audio::ExternalHeadlessAudioClock);
    let listener = app.world.spawn_empty().id();
    app.world.insert_resource(me_audio::ListenerFrame(me_audio::ListenerTelemetry { active: Some(listener), ..Default::default() }));
    let source = app.world.spawn((SceneName("voice source".into()), AudioSource {
        clip: me_audio::AudioClipRef::BuiltIn("beep".into()), ..Default::default()
    })).id();
    let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), Some("assets/voice_doppler.js".into())).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();

    let call = |app: &mut me_app::App, name| call_canvas_global_callback(&mut app.world, source, name, 1).unwrap();
    let measure = |app: &mut me_app::App, verify| {
        app.world.non_send_mut::<AudioEngine>().render_mock_into(&mut [0.0; 1200]);
        call(app, "readDoppler");
        app.world.non_send_mut::<AudioEngine>().render_mock_into(&mut [0.0; 960]);
        call(app, verify);
    };
    call(&mut app, "startDoppler");
    app.tick(0.02);
    call(&mut app, "moveDoppler");
    app.tick(0.02);
    measure(&mut app, "verifyDoppler");
    call(&mut app, "resetDoppler");
    app.tick(0.02);
    measure(&mut app, "verifyNeutral");
}

#[cfg(all(feature = "physics-3d", feature = "audio"))]
#[test]
fn script_voice_occlusion_tracks_segment_and_filters_colliders() {
    use me_base::Vec3;
    use me_ecs::{LocalTransform, SceneLayer, WorldTransform};
    use me_physics::{Collider3D, PhysicsPlugin};
    let mut app = me_app::App::new();
    app.add_plugin(ScriptPlugin).add_plugin(PhysicsPlugin).add_plugin(crate::ScenePlugin)
        .add_plugin(me_audio::AudioPlugin { headless: true });
    app.world.insert_resource(me_audio::ExternalHeadlessAudioClock);
    let listener = app.world.spawn((me_audio::AudioListener::default(), Collider3D::default(), SceneLayer(31),
        LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let source = app.world.spawn((SceneName("voice source".into()), Collider3D::default(), SceneLayer(31),
        LocalTransform::from_translation(Vec3::X * 5.0), WorldTransform::IDENTITY,
        AudioSource { clip_id: "occlusion tone".into(), play_on_awake: false, ..Default::default() })).id();
    let wall = app.world.spawn((Collider3D::default(), SceneLayer(31), LocalTransform::from_translation(Vec3::X * 9.0))).id();
    app.world.spawn((Collider3D::default(), SceneLayer(2), LocalTransform::from_translation(Vec3::X * 2.0)));
    app.world.spawn((Collider3D { is_sensor: true, ..Default::default() }, SceneLayer(31), LocalTransform::from_translation(Vec3::X * 3.0)));
    app.world.non_send_mut::<AudioEngine>().register_clip("occlusion tone", me_audio::generate_sine_clip(6000.0, 1.0, 48_000));
    let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), Some("assets/voice_occlusion.js".into())).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();

    let call = |app: &mut me_app::App, name| call_canvas_global_callback(&mut app.world, source, name, 1).unwrap();
    let measure = |app: &mut me_app::App| {
        app.tick(0.02);
        let mut pcm = [0.0; 2400];
        assert_eq!(app.world.non_send_mut::<AudioEngine>().render_mock_into(&mut pcm), 1200);
        pcm[1201..].iter().step_by(2).fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
    };
    let error = call_canvas_global_callback(&mut app.world, source, "failOcclusion", 1).unwrap_err();
    assert!(error.to_string().contains("occlusion rollback marker"));
    assert_eq!(app.world.non_send::<AudioEngine>().active_voice_count(), 0);

    call(&mut app, "startOcclusion");
    let dry = measure(&mut app);
    assert!(dry > 0.2, "source/listener/sensor/masked/beyond-source collider interfered: {dry}");
    app.world.entity_mut(wall).insert(LocalTransform::from_translation(Vec3::X * 3.0));
    let blocked = measure(&mut app);
    assert!(blocked > 0.0 && blocked < dry * 0.1, "{blocked} vs dry {dry}");
    call(&mut app, "moveBeforeWall");
    assert!((measure(&mut app) - dry).abs() < 0.001);
    call(&mut app, "moveBehindWall");
    assert!(measure(&mut app) < dry * 0.1);
    app.world.entity_mut(listener).insert(LocalTransform::from_translation(Vec3::X * 4.0));
    assert!((measure(&mut app) - dry).abs() < 0.001);

    me_script::end_play_session(&mut app.world);
    assert_eq!(measure(&mut app), 0.0);
    assert_eq!(app.world.non_send::<AudioEngine>().active_voice_count(), 0);
}

#[test]
fn script_audio_scene_commits_and_rolls_back_with_headless_engine() {
    let mut app = me_app::App::new();
    app.add_plugin(ScriptPlugin);
    let mut mixer = AudioMixerAsset::builtin_default();
    let combat = MixerSnapshotId(AssetGuid::from_hash(b"script audio test combat"));
    mixer.snapshots.push(MixerSnapshotDef { id: combat, name: "Combat".into(), overrides: Default::default() });
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(mixer).unwrap();
    app.world.insert_non_send(engine);
    let source = app.world.spawn((AudioSource::default(), ScriptComponents::from_slots(vec![ScriptSlot {
        slot_id: 1, script_path: "assets/audio.js".into(), ..Default::default()
    }], 2))).id();
    let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), Some("assets/main.js".into())).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();

    let error = call_canvas_global_callback(&mut app.world, source, "failAudio", 1).unwrap_err();
    assert!(error.to_string().contains("scene audio rollback marker"), "{error}");
    let engine = app.world.non_send::<AudioEngine>();
    assert_eq!(engine.active_mixer_snapshot().0, MixerSnapshotId::DEFAULT);
    assert_eq!(engine.mixer_group_volume(MixerGroupId::MUSIC), Some(1.0));
    assert_eq!(engine.mixer_group_muted(MixerGroupId::MUSIC), Some(false));
    assert!(app.world.get::<AudioSource>(source).unwrap().output_group.is_none());

    call_canvas_entity_click(&mut app.world, source, 1);
    assert_eq!(app.world.non_send::<AudioEngine>().active_mixer_snapshot().0, combat);
    let group = app.world.get::<AudioSource>(source).unwrap().output_group.as_ref().unwrap();
    assert_eq!((group.id, group.name_hint.as_str()), (MixerGroupId::MUSIC, "Music"));
    call_canvas_global_callback(&mut app.world, source, "recoverAudio", 1).unwrap();
    assert!(app.world.get::<AudioSource>(source).unwrap().output_group.is_none());
    let mut engine = app.world.non_send_mut::<AudioEngine>();
    engine.render_mock_into(&mut [0.0; 512]);
    assert_eq!(engine.active_mixer_snapshot().0, MixerSnapshotId::DEFAULT);
    assert_eq!(engine.mixer_group_volume(MixerGroupId::MUSIC), Some(0.25));
    assert_eq!(engine.mixer_group_muted(MixerGroupId::MUSIC), Some(true));
}

#[test]
fn native_mixer_dsp_commits_partial_updates_and_rolls_back_failed_callbacks() {
    let mut app = me_app::App::new();
    app.add_plugin(ScriptPlugin);
    let mut mixer = AudioMixerAsset::builtin_default();
    let music = mixer.groups.iter_mut().find(|group| group.id == MixerGroupId::MUSIC).unwrap();
    music.low_pass = Some(MixerLowPassDef::default());
    music.reverb = Some(MixerReverbDef::default());
    music.compressor = Some(MixerCompressorDef::default());
    music.echo = Some(MixerEchoDef::default());
    let mut engine = AudioEngine::new_headless();
    engine.apply_mixer_asset(mixer).unwrap();
    app.world.insert_non_send(engine);
    let source = app.world.spawn((AudioSource::default(), ScriptComponents::from_slots(vec![ScriptSlot {
        slot_id: 1, script_path: "assets/native_mixer_dsp_behavior.js".into(), ..Default::default()
    }], 2))).id();
    let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), Some("assets/native_mixer_dsp.js".into())).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();

    call_canvas_entity_click(&mut app.world, source, 1);
    call_canvas_global_callback(&mut app.world, source, "verifyMixerDsp", 1).unwrap();
    let error = call_canvas_global_callback(&mut app.world, source, "failMixerDsp", 1).unwrap_err();
    assert!(error.to_string().contains("native mixer DSP rollback marker"), "{error}");
    let engine = app.world.non_send::<AudioEngine>();
    let group = MixerGroupId::MUSIC;
    assert_eq!(engine.mixer_group_low_pass(group), Some(MixerLowPassDef { cutoff_hz: 2400.0, bypass: true }));
    assert_eq!(engine.mixer_group_reverb(group), Some(MixerReverbDef { wet: 0.5, decay_seconds: 2.0, bypass: true }));
    assert_eq!(engine.mixer_group_compressor(group), Some(MixerCompressorDef { threshold_db: -30.0, ratio: 6.0, attack_ms: 15.0, release_ms: 120.0, bypass: true }));
    assert_eq!(engine.mixer_group_echo(group), Some(MixerEchoDef { delay_ms: 500.0, feedback: 0.5, wet: 0.25, bypass: true }));
}
