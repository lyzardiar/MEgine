use crate::{LoadedScriptModule, ScriptAudioCommand, ScriptAudioCurve, ScriptAudioGroup, ScriptComponents, ScriptError, ScriptHostAdapter,
    ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, WebJsModules, begin_play_session, call_canvas_entity_click,
    call_canvas_global_callback};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::{Component, Entity, LocalTransform, Resource, World};
use std::sync::Arc;
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

const PATH: &str = "assets/web-mixer.js";
const MUSIC: AssetGuid = AssetGuid([1; 16]);
const DEFAULT: AssetGuid = AssetGuid([2; 16]);
const COMBAT: AssetGuid = AssetGuid([3; 16]);

#[derive(Component)]
struct Source(Option<AssetGuid>);

#[derive(Resource)]
struct Mixer {
    volume: f32,
    muted: bool,
    snapshot: AssetGuid,
    transitioning: bool,
    commands: Vec<ScriptAudioCommand>,
}

struct Adapter { peer: Entity }

impl ScriptHostAdapter for Adapter {
    fn entity_name<'w>(&self, _: &'w World, entity: Entity) -> Option<&'w str> { (entity == self.peer).then_some("peer") }

    fn resolve_audio_group(&self, world: &World, key: &str) -> Option<ScriptAudioGroup> {
        (world.contains_resource::<Mixer>() && (key == "Music" || key.parse().ok() == Some(MUSIC)))
            .then(|| ScriptAudioGroup { id: MUSIC, name: "Music".into() })
    }

    fn audio_group_state(&self, world: &World, id: AssetGuid) -> Option<(f32, bool)> {
        let mixer = world.get_resource::<Mixer>()?;
        (id == MUSIC).then_some((mixer.volume, mixer.muted))
    }

    fn resolve_audio_snapshot(&self, world: &World, key: &str) -> Option<AssetGuid> {
        world.get_resource::<Mixer>()?;
        match key { "Default" => Some(DEFAULT), "Combat" => Some(COMBAT), _ => key.parse().ok().filter(|id| [DEFAULT, COMBAT].contains(id)) }
    }

    fn active_audio_snapshot(&self, world: &World) -> Option<(String, AssetGuid, bool)> {
        let mixer = world.get_resource::<Mixer>()?;
        Some((if mixer.snapshot == DEFAULT { "Default" } else { "Combat" }.into(), mixer.snapshot, mixer.transitioning))
    }

    fn audio_source_group(&self, world: &World, entity: Entity) -> Option<Option<AssetGuid>> { Some(world.get::<Source>(entity)?.0) }

    fn apply_audio_command(&self, world: &mut World, command: ScriptAudioCommand) {
        if let ScriptAudioCommand::SetSourceGroup(entity, ref group) = command {
            world.get_mut::<Source>(entity).unwrap().0 = group.as_ref().map(|group| group.id);
        }
        let mut mixer = world.resource_mut::<Mixer>();
        match command {
            ScriptAudioCommand::SetVolume(_, volume, _) => mixer.volume = volume,
            ScriptAudioCommand::SetMute(_, muted, _) => mixer.muted = muted,
            ScriptAudioCommand::Transition(id, duration, _) => { mixer.snapshot = id; mixer.transitioning = duration > 0.0; }
            ScriptAudioCommand::SetSourceGroup(..) => {}
        }
        mixer.commands.push(command);
    }
}

struct SourceLoader;
impl ScriptSourceLoader for SourceLoader {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: format!("export default {SCRIPT};"), content_blake3: [1; 32] })
    }
}

const SCRIPT: &str = r#"
    (() => {
        const music = '01010101-0101-0101-0101-010101010101';
        const defaultId = '02020202-0202-0202-0202-020202020202';
        const combat = '03030303-0303-0303-0303-030303030303';
        const same = (actual, expected) => {
            if (!Object.is(actual, expected)) throw Error(String(actual) + ' !== ' + String(expected));
        };
        return {
            empty() {
                const a = ME.audio;
                same(a.getGroupVolume('Music'), null);
                same(a.isGroupMuted('Music'), null);
                same(a.getActiveSnapshot(), '');
                same(a.getActiveSnapshotId(), '');
                same(a.isSnapshotTransitioning(), false);
                same(a.getSourceOutputGroup(), null);
                same(a.setGroupVolume('Music', 1), false);
                same(a.setGroupMuted('Music', true), false);
                same(a.transitionToSnapshot('Default'), false);
                same(a.setSourceOutputGroup('Music'), false);
            },
            fail(entity) {
                const a = ME.audio;
                same(a.setGroupVolume('Music', .125), true);
                same(a.setGroupMuted('Music', true), true);
                same(a.transitionToSnapshot('Combat', 1, 'equalpower'), true);
                same(a.setSourceOutputGroup('Music'), true);
                a.getSourceOutputGroup({ lo: entity.lo, get hi() { throw Error('audio rollback marker'); } });
            },
            default: {
                onCanvasClick(ctx) {
                    const peer = ME.findEntityByName('peer');
                    for (const a of [ctx.audio, ME.audio]) {
                        same(Object.isFrozen(a), true);
                        same(typeof a.playOneShot2D, 'function');
                        same(typeof a.playVoice2D, 'undefined');
                        same(typeof a.getClipDuration2D, 'undefined');
                        same(a.getGroupVolume(music), 1);
                        same(a.isGroupMuted('Music'), false);
                        same(a.getActiveSnapshot(), 'Default');
                        same(a.getActiveSnapshotId(), defaultId);
                        same(a.isSnapshotTransitioning(), false);
                        same(a.getSourceOutputGroup(), null);
                        same(a.getSourceOutputGroup(peer), music);
                        same(a.getSourceOutputGroup({ lo: -1, hi: 0 }), null);
                        same(a.getSourceOutputGroup(null), null);
                        same(a.getGroupVolume('missing'), null);
                        same(a.isGroupMuted(3), null);
                    }
                    const a = ctx.audio;
                    same(a.setSourceOutputGroup(), false);
                    same(a.setSourceOutputGroup(null, 'Music'), false);
                    same(a.setSourceOutputGroup({ lo: 1.5, hi: 0 }, 'Music'), false);
                    same(a.setSourceOutputGroup(undefined), false);
                    same(a.setGroupVolume('Music', 2.001), false);
                    same(a.setGroupVolume('Music', 1, Infinity), false);
                    same(a.setGroupMuted('Music', 1), false);
                    same(a.setGroupMuted('Music', true, -1), false);
                    same(a.transitionToSnapshot('missing'), false);
                    same(a.transitionToSnapshot('Combat', NaN), false);
                    same(a.transitionToSnapshot('Combat', 0, 'ease'), false);
                    same(a.setGroupVolume(music, 2), true);
                    same(a.setGroupMuted('Music', true, .25), true);
                    same(a.transitionToSnapshot(defaultId), true);
                    same(a.transitionToSnapshot('Combat', .5, 'smoothstep'), true);
                    same(a.transitionToSnapshot(combat, 1, 'equalpower'), true);
                    same(a.setSourceOutputGroup('Music'), true);
                    const reentrantTarget = { get lo() { same(ME.audio.getGroupVolume('Music'), 1); return peer.lo; }, hi: peer.hi };
                    same(a.setSourceOutputGroup(reentrantTarget, null), true);
                    same(a.getSourceOutputGroup(peer), music);
                    same(a.getSourceOutputGroup(), null);
                    same(a.getGroupVolume('Music'), 1);
                    same(a.isGroupMuted('Music'), false);
                    same(a.isSnapshotTransitioning(), false);
                }
            },
            committed() {
                const a = ME.audio;
                same(a.getGroupVolume('Music'), 2);
                same(a.isGroupMuted('Music'), true);
                same(a.getActiveSnapshot(), 'Combat');
                same(a.getActiveSnapshotId(), combat);
                same(a.isSnapshotTransitioning(), true);
                same(a.getSourceOutputGroup(), music);
                same(a.getSourceOutputGroup(ME.findEntityByName('peer')), null);
            }
        };
    })()
"#;

#[wasm_bindgen]
pub fn run_audio_mixer_web_bridge() -> Result<(), JsValue> {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let peer = app.world.spawn((LocalTransform::IDENTITY, Source(Some(MUSIC)))).id();
    let actor = app.world.spawn((LocalTransform::IDENTITY, Source(None),
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: PATH.into(), ..Default::default() }], 2))).id();
    let js_error = |error: ScriptError| JsValue::from_str(&error.to_string());
    let mut modules = WebJsModules::default();
    modules.insert(PATH, [1; 32], js_sys::eval(SCRIPT)?).map_err(js_error)?;
    app.world.insert_non_send(modules);
    let mut options = ScriptSessionOptions::player(".", Some(PATH.into())).with_adapter(Adapter { peer });
    options.loader = Some(Arc::new(SourceLoader));
    begin_play_session(&mut app.world, options).map_err(|error| JsValue::from_str(&error.to_string()))?;
    call_canvas_global_callback(&mut app.world, actor, "empty", 1).map_err(js_error)?;
    app.world.insert_resource(Mixer { volume: 1.0, muted: false, snapshot: DEFAULT, transitioning: false, commands: vec![] });
    let error = call_canvas_global_callback(&mut app.world, actor, "fail", 1).unwrap_err();
    assert!(error.to_string().contains("audio rollback marker"), "{error}");
    let mixer = app.world.resource::<Mixer>();
    assert_eq!((mixer.volume, mixer.muted, mixer.snapshot, mixer.transitioning), (1.0, false, DEFAULT, false));
    assert!(mixer.commands.is_empty());
    assert_eq!(app.world.get::<Source>(actor).unwrap().0, None);

    call_canvas_entity_click(&mut app.world, actor, 1);
    call_canvas_global_callback(&mut app.world, actor, "committed", 1).map_err(js_error)?;
    assert_eq!(app.world.resource::<Mixer>().commands.as_slice(), [
        ScriptAudioCommand::SetVolume(MUSIC, 2.0, 0.005),
        ScriptAudioCommand::SetMute(MUSIC, true, 0.25),
        ScriptAudioCommand::Transition(DEFAULT, 0.0, ScriptAudioCurve::Linear),
        ScriptAudioCommand::Transition(COMBAT, 0.5, ScriptAudioCurve::SmoothStep),
        ScriptAudioCommand::Transition(COMBAT, 1.0, ScriptAudioCurve::EqualPower),
        ScriptAudioCommand::SetSourceGroup(actor, Some(ScriptAudioGroup { id: MUSIC, name: "Music".into() })),
        ScriptAudioCommand::SetSourceGroup(peer, None),
    ]);
    Ok(())
}
