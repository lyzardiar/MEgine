use super::*;
use me_ecs::Resource;

const MUSIC: AssetGuid = AssetGuid([1; 16]);
const DEFAULT: AssetGuid = AssetGuid([2; 16]);
const COMBAT: AssetGuid = AssetGuid([3; 16]);

#[derive(Component)]
struct Source(Option<AssetGuid>);

#[derive(Resource, Debug, PartialEq)]
struct Mixer {
    volume: f32,
    muted: bool,
    snapshot: AssetGuid,
    transitioning: bool,
    commands: Vec<ScriptAudioCommand>,
}

struct Adapter;

impl ScriptHostAdapter for Adapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }
    fn set_text(&self, world: &mut World, entity: Entity, text: String) { TestAdapter.set_text(world, entity, text); }
    fn resolve_audio_group(&self, _world: &World, key: &str) -> Option<ScriptAudioGroup> {
        (key == "Music" || key.parse().ok() == Some(MUSIC)).then(|| ScriptAudioGroup { id: MUSIC, name: "Music".into() })
    }
    fn audio_group_state(&self, world: &World, id: AssetGuid) -> Option<(f32, bool)> {
        let mixer = world.resource::<Mixer>();
        (id == MUSIC).then_some((mixer.volume, mixer.muted))
    }
    fn resolve_audio_snapshot(&self, _world: &World, key: &str) -> Option<AssetGuid> {
        match key { "Default" => Some(DEFAULT), "Combat" => Some(COMBAT), _ => key.parse().ok().filter(|id| [DEFAULT, COMBAT].contains(id)) }
    }
    fn active_audio_snapshot(&self, world: &World) -> Option<(String, AssetGuid, bool)> {
        let mixer = world.resource::<Mixer>();
        Some((if mixer.snapshot == DEFAULT { "Default" } else { "Combat" }.into(), mixer.snapshot, mixer.transitioning))
    }
    fn audio_source_group(&self, world: &World, entity: Entity) -> Option<Option<AssetGuid>> { Some(world.get::<Source>(entity)?.0) }
    fn audio_clip_duration_2d(&self, world: &World, entity: Entity) -> Option<f64> { world.get::<Source>(entity).map(|_| 0.75) }
    fn apply_audio_command(&self, world: &mut World, command: ScriptAudioCommand) {
        if let ScriptAudioCommand::SetSourceGroup(entity, ref group) = command {
            world.get_mut::<Source>(entity).unwrap().0 = group.as_ref().map(|group| group.id);
        }
        let mut mixer = world.resource_mut::<Mixer>();
        match command {
            ScriptAudioCommand::SetVolume(_, volume, _) => mixer.volume = volume,
            ScriptAudioCommand::SetMute(_, muted, _) => mixer.muted = muted,
            ScriptAudioCommand::Transition(id, duration, _) => { mixer.snapshot = id; mixer.transitioning = duration > 0.0; }
            ScriptAudioCommand::SetSourceGroup(..) | ScriptAudioCommand::PlayOneShot2D(..) | ScriptAudioCommand::Voice2D(..) => {}
        }
        mixer.commands.push(command);
    }
}

#[test]
fn audio_api_global_and_entity_commands_validate_and_commit_in_order() {
    let project = Project::new();
    project.write("assets/mixer.js", r#"
        const same = (a, b) => { if (a !== b) throw Error(`${a} !== ${b}`); };
        export default {
            onCanvasClick(ctx) {
                const peer = ME.findEntityByName('peer');
                for (const audio of [ME.audio, ctx.audio]) {
                    same(Object.isFrozen(audio), true);
                    same(audio.getGroupVolume('Music'), 1);
                    same(audio.isGroupMuted('Music'), false);
                    same(audio.getActiveSnapshot(), 'Default');
                    same(audio.getActiveSnapshotId(), '02020202-0202-0202-0202-020202020202');
                    same(audio.isSnapshotTransitioning(), false);
                    same(audio.getSourceOutputGroup(), null);
                    same(audio.getSourceOutputGroup(peer), '01010101-0101-0101-0101-010101010101');
                    same(audio.getSourceOutputGroup(null), null);
                    same(audio.getGroupVolume('missing'), null);
                    same(audio.isGroupMuted(123), null);
                }
                same(ME.audio.setGroupVolume('01010101-0101-0101-0101-010101010101', 0.5), true);
                same(ctx.audio.setGroupVolume('Music', 0.75, 0), true);
                same(ME.audio.setGroupMuted('Music', true), true);
                same(ctx.audio.setGroupMuted('Music', false, 0), true);
                same(ME.audio.transitionToSnapshot('Default'), true);
                same(ctx.audio.transitionToSnapshot('03030303-0303-0303-0303-030303030303', 1, 'smoothstep'), true);
                same(ME.audio.transitionToSnapshot('missing'), false);
                same(ctx.audio.transitionToSnapshot(''), false);
                same(ctx.audio.transitionToSnapshot('Default', 1, 'bad-curve'), false);
                same(ctx.audio.transitionToSnapshot('Default', Infinity), false);
                same(ctx.audio.setGroupVolume('Music', 2.01), false);
                same(ctx.audio.setGroupVolume('Music', '0.5'), false);
                same(ctx.audio.setGroupVolume('Music', 0.5, -1), false);
                same(ME.audio.setGroupMuted('Music', 1), false);
                same(ME.audio.setGroupMuted('missing', true), false);
                same(ctx.audio.setSourceOutputGroup('Music'), true);
                same(ME.audio.setSourceOutputGroup(peer, null), true);
                same(ctx.audio.setSourceOutputGroup('missing'), false);
                same(ctx.audio.setSourceOutputGroup(null, 'Music'), false);
                same(ME.audio.setSourceOutputGroup({lo: 1.5, hi: 0}, 'Music'), false);
                same(ctx.audio.setSourceOutputGroup(ME.findEntityByName('plain'), 'Music'), false);
                same(ctx.audio.getSourceOutputGroup(), null);
                same(ctx.audio.getClipDuration2D(), 0.75);
                same(ctx.audio.getClipDuration2D(ME.findEntityByName('plain')), null);
                same(ctx.audio.playOneShot2D(), true);
                same(ME.audio.playOneShot2D(peer, 0.25), true);
                same(ME.audio.playOneShot2D(null, 1), false);
                same(ctx.audio.playOneShot2D(ME.findEntityByName('plain')), false);
                for (const value of [NaN, Infinity, -0.1, 1.1, '0.5', null]) same(ctx.audio.playOneShot2D(peer, value), false);
            },
            onUpdate(ctx) {
                same(ctx.audio.getGroupVolume('Music'), 0.75);
                same(ME.audio.isGroupMuted('Music'), false);
                same(ctx.audio.getActiveSnapshot(), 'Combat');
                same(ME.audio.getActiveSnapshotId(), '03030303-0303-0303-0303-030303030303');
                same(ctx.audio.isSnapshotTransitioning(), true);
                same(ME.audio.getSourceOutputGroup(), '01010101-0101-0101-0101-010101010101');
                same(ctx.audio.getSourceOutputGroup(ME.findEntityByName('peer')), null);
                ctx.log.info('audio committed');
            }
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn((TestScene::new("actor", 1), Source(None), ScriptComponents::from_slots(vec![slot(1, "assets/mixer.js")], 2))).id();
    let peer = app.world.spawn((TestScene::new("peer", 2), Source(Some(MUSIC)))).id();
    app.world.spawn(TestScene::new("plain", 3));
    start(&mut app.world, &project, None);
    dispatch_canvas_click(&mut app.world, actor, 1, None).unwrap();
    use ScriptAudioCommand::*;
    assert_eq!(app.world.resource::<Mixer>().commands, [SetVolume(MUSIC, 0.5, 0.005), SetVolume(MUSIC, 0.75, 0.0),
        SetMute(MUSIC, true, 0.005), SetMute(MUSIC, false, 0.0), Transition(DEFAULT, 0.0, ScriptAudioCurve::Linear),
        Transition(COMBAT, 1.0, ScriptAudioCurve::SmoothStep), SetSourceGroup(actor, Some(ScriptAudioGroup { id: MUSIC, name: "Music".into() })),
        SetSourceGroup(peer, None), PlayOneShot2D(actor, 1.0), PlayOneShot2D(peer, 0.25)]);
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["audio committed"]);
}

#[test]
fn audio_api_validates_local_slots_and_reads_staged_voice_state() {
    let project = Project::new();
    project.write("assets/voice.js", r#"
        export default {
            onCanvasClick(ctx) {
                const a = ctx.audio, peer = ME.findEntityByName("peer");
                function check(value) { if (!value) throw Error("bad controlled voice"); }
                for (const id of [0, -1, NaN, 2.5, 4294967296, "1", true, null]) {
                    check(!a.playVoice2D(peer, id) && a.getVoiceState2D(id) === null && !a.stopVoice2D(id));
                }
                check(!a.playVoice2D(peer, 2, 1.1) && !a.playVoice2D(peer, 2, 0.5, 1));
                check(!a.playVoice2D(null, 2) && !a.updateVoice2D(2, -1, true));
                check(!a.updateVoice2D(2, 0.5, 0) && a.getVoiceState2D(2) === "stopped");
                check(a.playVoice2D(peer, 2, 0.25, true) && ME.audio.getVoiceState2D(2) === "playing");
                check(a.getVoiceState2D(3) === "stopped");
                check(a.pauseVoice2D(2) && a.getVoiceState2D(2) === "paused");
                check(a.updateVoice2D(2, 0.5, false) && a.getVoiceState2D(2) === "paused");
                check(a.resumeVoice2D(2) && a.getVoiceState2D(2) === "playing");
                check(a.stopVoice2D(2) && a.getVoiceState2D(2) === "stopped");
            }
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn((TestScene::new("actor", 1), ScriptComponents::from_slots(vec![slot(1, "assets/voice.js")], 2))).id();
    let peer = app.world.spawn((TestScene::new("peer", 2), Source(None))).id();
    start(&mut app.world, &project, None);
    dispatch_canvas_click(&mut app.world, actor, 1, None).unwrap();
    let commands = &app.world.resource::<Mixer>().commands;
    assert_eq!(commands.len(), 5);
    use crate::ScriptVoiceAction::*;
    for (command, expected) in commands.iter().zip([Play(peer, 0.25, true), Pause, Update(0.5, false), Resume, Stop]) {
        let ScriptAudioCommand::Voice2D(key, action) = command else { panic!("missing controlled voice"); };
        assert_eq!(key.slot, 2);
        assert_eq!(*action, expected);
        assert_ne!(key.owner.strong_count(), 0);
    }
}

#[test]
fn audio_api_exception_rolls_back_mixer_and_sources_then_next_call_commits() {
    let project = Project::new();
    project.write("assets/main.js", r#"
        globalThis.failAudio = () => {
            if (!ME.audio.setGroupVolume('Music', 0.125, 0) || !ME.audio.setGroupMuted('Music', true)
                || !ME.audio.transitionToSnapshot('Combat', 1, 'equalpower') || !ME.audio.setSourceOutputGroup('Music')) throw Error('audio not staged');
            ME.setText(ME.findEntityByName('actor'), 'must roll back');
            if (!ME.audio.playOneShot2D()) throw Error('sound not staged');
            if (!ME.audio.playVoice2D(ME.findEntityByName('actor'), 7, 0.7, true)) throw Error('loop not staged');
            throw Error('audio rollback marker');
        };
        globalThis.recoverAudio = () => {
            if (!ME.audio.setGroupVolume('Music', 0.25) || !ME.audio.transitionToSnapshot('Combat', 1, 'equalpower')
                || !ME.audio.setSourceOutputGroup('Music')) throw Error('recovery not staged');
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn((TestScene::new("actor", 1), Source(None))).id();
    start(&mut app.world, &project, Some("assets/main.js"));
    let error = call_canvas_global_callback(&mut app.world, actor, "failAudio", 1).unwrap_err();
    assert!(error.to_string().contains("audio rollback marker"), "{error}");
    assert_eq!(*app.world.resource::<Mixer>(), Mixer { volume: 1.0, muted: false, snapshot: DEFAULT, transitioning: false, commands: vec![] });
    assert_eq!(app.world.get::<Source>(actor).unwrap().0, None);
    assert!(app.world.get::<TestScene>(actor).unwrap().text.is_empty());
    call_canvas_global_callback(&mut app.world, actor, "recoverAudio", 1).unwrap();
    let mixer = app.world.resource::<Mixer>();
    assert_eq!((mixer.volume, mixer.snapshot, mixer.commands.len()), (0.25, COMBAT, 3));
    assert_eq!(mixer.commands[1], ScriptAudioCommand::Transition(COMBAT, 1.0, ScriptAudioCurve::EqualPower));
    assert_eq!(app.world.get::<Source>(actor).unwrap().0, Some(MUSIC));
}

fn start(world: &mut World, project: &Project, entry: Option<&str>) {
    world.insert_resource(Mixer { volume: 1.0, muted: false, snapshot: DEFAULT, transitioning: false, commands: vec![] });
    begin_play_session(world, ScriptSessionOptions::editor(project.root(), entry.map(str::to_owned)).with_adapter(Adapter)).unwrap();
}
