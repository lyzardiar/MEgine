use super::*;
use me_ecs::Resource;

#[derive(Component)]
struct Support(ScriptOneWaySupport2D);

#[derive(Debug, PartialEq)]
enum Command {
    Allow(Entity, Option<Entity>, f32),
    Clear(Entity),
}

#[derive(Default, Resource)]
struct Commands(Vec<Command>);

struct Adapter;

impl ScriptHostAdapter for Adapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }
    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> { TestAdapter.entity_stable_id(world, entity) }
    fn set_text(&self, world: &mut World, entity: Entity, text: String) { TestAdapter.set_text(world, entity, text); }
    fn one_way_support_2d(&self, world: &World, entity: Entity) -> ScriptOneWaySupport2D {
        world.get::<Support>(entity).map_or(ScriptOneWaySupport2D::Unsupported, |support| support.0)
    }
    fn apply_runtime_command(&self, world: &mut World, actor: Entity, command: ScriptRuntimeCommand) {
        let command = match command {
            ScriptRuntimeCommand::AllowOneWayPassThrough2D { platform, duration_sec } => Command::Allow(actor, platform, duration_sec),
            ScriptRuntimeCommand::ClearOneWayPassThrough2D => Command::Clear(actor),
            _ => panic!("unexpected runtime command"),
        };
        world.resource_mut::<Commands>().0.push(command);
    }
}

fn start(world: &mut World, project: &Project, entry: Option<&str>) {
    world.init_resource::<Commands>();
    begin_play_session(world, ScriptSessionOptions::editor(project.root(), entry.map(str::to_owned)).with_adapter(Adapter)).unwrap();
}

#[test]
fn one_way_fixed_callback_commits_default_pulse_and_clear_in_order_before_physics() {
    let project = Project::new();
    project.write("assets/drop.js", r#"
        export default {
            fields: {platform: {type: "entity", default: null}},
            onFixedUpdate(ctx) {
                if (me !== ME || !Object.isFrozen(me.physics2d)) throw Error("missing global API");
                if (!ctx.physics2d.allowOneWayPassThrough(ctx.entity, this.platform)) throw Error("specific platform rejected");
                if (me.physics2d.clearOneWayPassThrough(ctx.entity) !== undefined) throw Error("clear returned a value");
                if (!ME.physics2d.allowOneWayPassThrough(ctx.entity, null, 0.0)) throw Error("wildcard pulse rejected");
                ctx.setText("committed");
            },
        };
    "#);
    let mut app = app();
    let platform = app.world.spawn((TestScene::new("platform", 2), Support(ScriptOneWaySupport2D::Platform))).id();
    let mut behavior = slot(1, "assets/drop.js");
    behavior.fields.push(ScriptFieldEntry { name: "platform".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(platform, 2)) });
    let actor = app.world.spawn((TestScene::new("actor", 1), Support(ScriptOneWaySupport2D::Actor), ScriptComponents::from_slots(vec![behavior], 2))).id();
    start(&mut app.world, &project, None);
    let verify_at_physics = move |world: &mut World| {
        assert_eq!(world.get::<TestScene>(actor).unwrap().text, "committed");
        assert_eq!(world.resource::<Commands>().0, [Command::Allow(actor, Some(platform), 0.2), Command::Clear(actor), Command::Allow(actor, None, 0.0)]);
    };
    app.add_systems(Stage::FixedUpdate, verify_at_physics.in_set(me_app::PhysicsFixedUpdate));
    app.tick_fixed_once();
}

#[test]
fn one_way_rejects_invalid_targets_and_a_deleted_platform_handle() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        let deleted;
        globalThis.rememberPlatform = (lo, hi) => { deleted = {lo, hi}; };
        globalThis.tryDrop = (lo, hi) => {
            const actor = {lo, hi};
            const api = me.physics2d;
            const platform = me.findEntityByName("platform");
            for (const target of [undefined, 2, {}, {lo: 0.5, hi: 0}, {lo: "0", hi: 0}, actor, deleted, me.findEntityByName("inactive"), me.findEntityByName("solid")]) {
                if (api.allowOneWayPassThrough(actor, target) !== false) throw Error("accepted invalid platform");
            }
            for (const value of [null, -1, -Number.MIN_VALUE, NaN, Infinity, "0.2", true]) {
                if (api.allowOneWayPassThrough(actor, platform, value) !== false) throw Error("accepted invalid duration");
            }
            for (const target of [undefined, null, {}, deleted, me.findEntityByName("inactive")]) {
                if (api.allowOneWayPassThrough(target, null) !== false) throw Error("accepted invalid actor");
                api.clearOneWayPassThrough(target);
            }
            if (!api.allowOneWayPassThrough(actor, platform, Number.MAX_VALUE)) throw Error("rejected finite duration");
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn(Support(ScriptOneWaySupport2D::Actor)).id();
    let deleted = app.world.spawn(Support(ScriptOneWaySupport2D::Platform)).id();
    let parent = app.world.spawn(SceneActive(false)).id();
    app.world.spawn((TestScene::new("inactive", 1), Support(ScriptOneWaySupport2D::Platform), ParentEntity(parent)));
    app.world.spawn((TestScene::new("solid", 2), Support(ScriptOneWaySupport2D::Actor)));
    start(&mut app.world, &project, Some("scripts/main.js"));
    call_canvas_global_callback(&mut app.world, deleted, "rememberPlatform", 1).unwrap();
    assert!(app.world.despawn(deleted));
    let platform = app.world.spawn((TestScene::new("platform", 3), Support(ScriptOneWaySupport2D::Platform))).id();
    assert_ne!(deleted, platform);
    call_canvas_global_callback(&mut app.world, actor, "tryDrop", 1).unwrap();
    assert_eq!(app.world.resource::<Commands>().0, [Command::Allow(actor, Some(platform), f32::MAX)]);
}

#[test]
fn one_way_exception_discards_allow_clear_and_other_host_writes() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.badDrop = (lo, hi) => {
            const actor = {lo, hi};
            if (!me.physics2d.allowOneWayPassThrough(actor, null)) throw Error("valid drop rejected");
            me.physics2d.clearOneWayPassThrough(actor);
            me.setText(actor, "dirty");
            throw Error("drop rollback");
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn((TestScene::new("actor", 1), Support(ScriptOneWaySupport2D::Actor))).id();
    start(&mut app.world, &project, Some("scripts/main.js"));
    let fault = call_canvas_global_callback(&mut app.world, actor, "badDrop", 1).unwrap_err();
    assert!(fault.to_string().contains("drop rollback"), "{fault}");
    assert!(app.world.resource::<Commands>().0.is_empty());
    assert!(app.world.get::<TestScene>(actor).unwrap().text.is_empty());
}
