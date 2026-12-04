use super::*;
use me_audio::MixerSnapshotId;
use me_project::audio_mixer::{AudioMixerAsset, MixerSnapshotDef};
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
