use super::*;
use me_app::{PhysicsFixedUpdate, Stage};
use me_ecs::{Resource, bevy_ecs::schedule::IntoScheduleConfigs};
use ScriptPhysicsEvent3D::{Collision, Trigger};
use ScriptPhysicsEventKind3D::{Enter, Exit};

#[test]
fn physics_3d_sdk_keeps_mask_overloads_hooks_and_canvas_fill() {
    let sdk = generate_sdk_dts(&me_base::TypeRegistry::default());
    let (_, api) = sdk.split_once("export interface ScriptHostApi {").unwrap();
    let (global, context) = api.split_once("export interface ScriptContext extends ScriptHostApi {").unwrap();
    assert!(global.contains("raycast3D(origin: Readonly<ScriptVec3>, direction: Readonly<ScriptVec3>, maxDistance: number, options?: ScriptRayOptions3D): ScriptRayHit3D | null;"));
    let target_mask = "setCollisionMask3D(target: EntityId | null, mask: number): void;";
    let owner_mask = "setCollisionMask3D(mask: number): void;";
    assert!(global.contains(target_mask) && context.contains(target_mask) && context.contains(owner_mask) && !global.contains(owner_mask));
    let target_move = "moveCharacter3D(target: EntityId | null, displacement: Readonly<ScriptVec3>): void;";
    let owner_move = "moveCharacter3D(displacement: Readonly<ScriptVec3>): void;";
    assert!(global.contains("hasCharacterController3D(target?: EntityId | null): boolean;"));
    assert!(global.contains(target_move) && context.contains(target_move) && context.contains(owner_move) && !global.contains(owner_move));
    assert!(global.contains("options?: ScriptShapeQueryOptions3D): ScriptShapeCastHit3D | null;") && global.contains("options?: ScriptShapeQueryOptions3D): readonly ScriptOverlapHit3D[];"));
    for (name, event_type) in [("CollisionEnter", "Collision"), ("CollisionExit", "Collision"), ("TriggerEnter", "Trigger"), ("TriggerExit", "Trigger")] {
        assert!(sdk.contains(&format!("on{name}3D?(ctx: ScriptContext, event: Script{event_type}Event3D): void;")));
    }
    assert!(global.contains("setImageFill(target: EntityId | null, patch: ScriptImageFillPatch): void;"));
    assert!(context.contains("setImageFill(patch: ScriptImageFillPatch): void;"));
}

#[derive(Component)]
struct TestCollider3D { layer: u8, mask: u32, toi: f32, sensor: bool }

#[derive(Resource)]
struct FixedEvents {
    a: Entity,
    b: Entity,
    step: usize,
    ordered: Vec<ScriptPhysicsEvent3D>,
    old_2d: Vec<(Entity, Entity)>,
}

struct PhysicsAdapter;

impl ScriptHostAdapter for PhysicsAdapter {
    fn raycast_3d(&self, world: &World, query: ScriptRayQuery3D) -> Option<ScriptRayHit3D> {
        assert_eq!(query.origin, [0.0; 3]);
        assert_eq!(query.direction, [1.0, 0.0, 0.0]);
        let mut colliders = world.try_query::<(Entity, &TestCollider3D)>()?;
        colliders.iter(world).filter(|(entity, collider)| {
            query.exclude_entity != Some(*entity) && query.layer_mask & (1u32 << collider.layer) != 0 && collider.toi <= query.max_distance
                && if collider.sensor { query.include_sensors } else { query.include_solids }
        }).map(|(entity, collider)| {
            let toi = if collider.toi == 0.0 && !query.solid { 0.25 } else { collider.toi };
            ScriptRayHit3D { entity, toi, point: [toi, 0.0, 0.0], normal: [-1.0, 0.0, 0.0], is_sensor: collider.sensor }
        }).min_by(|a, b| a.toi.total_cmp(&b.toi))
    }

    fn get_collision_mask_3d(&self, world: &World, entity: Entity) -> Option<u32> { Some(world.get::<TestCollider3D>(entity)?.mask) }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        if let ScriptRuntimeCommand::CollisionMask3D(mask) = command
            && let Some(mut collider) = world.get_mut::<TestCollider3D>(entity) { collider.mask = mask; }
    }

    fn physics_events_3d(&self, world: &World, cursor: &mut ScriptPhysicsEventCursor3D) -> Vec<ScriptPhysicsEvent3D> {
        let Some(events) = world.get_resource::<FixedEvents>() else { return Vec::new(); };
        let result = events.ordered[cursor.ordered..].to_vec();
        cursor.ordered = events.ordered.len();
        result
    }

    fn trigger_enters_2d(&self, world: &World, cursor: &mut usize) -> Vec<(Entity, Entity)> {
        let events = &world.resource::<FixedEvents>().old_2d;
        let appended = events[*cursor..].to_vec();
        *cursor = events.len();
        appended
    }
}

fn test_collider(layer: u8, toi: f32, sensor: bool) -> TestCollider3D { TestCollider3D { layer, mask: u32::MAX, toi, sensor } }

#[test]
fn physics_3d_raycast_ctx_and_me_filter_high_bits_and_stage_mask_transactions() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.checkGlobalRay = (lo, hi) => {
            const hit = ME.raycast3D([0,0,0], [2,0,0], 2, {layerMask: 0x80000000});
            if (hit?.toi !== 2 || hit.isSensor) throw Error("global ray");
            ME.setCollisionMask3D({lo, hi}, 0x80000000);
            if (ME.getCollisionMask3D({lo, hi}) !== 0xffffffff) throw Error("uncommitted mask");
        };
        globalThis.onBatchUpdate = () => {
            const hit = ME.raycast3D([0,0,0], [1,0,0], 5, {excludeSelf: true});
            if (hit?.toi !== 0 || ME.getCollisionMask3D() !== null) throw Error("global batch owner");
            ME.log.info("batch checked");
            return 0;
        };
    "#);
    project.write("assets/check.js", r#"
        export default { onCanvasClick(ctx) {
            const cast = (options, max = 5) => ctx.raycast3D([0,0,0], [9,0,0], max, options);
            if (ctx.getCollisionMask3D() !== 0x80000000 || ME.getCollisionMask3D() !== 0x80000000) throw Error("high bit lost");
            const own = cast();
            if (own.toi !== 0 || own.entity.lo !== ctx.entity.lo || own.entity.hi !== ctx.entity.hi) throw Error("default query");
            if (cast({solid: false}).toi !== 0.25) throw Error("inside exit surface");
            const sensor = cast({layerMask: 0x80000000, includeSensors: true, includeSolids: false});
            if (!sensor?.isSensor || sensor.toi !== 1 || sensor.point.join() !== "1,0,0" ||
                !Object.isFrozen(sensor) || !Object.isFrozen(sensor.entity) || !Object.isFrozen(sensor.normal) ||
                !Object.isFrozen(sensor.point)) throw Error("sensor payload");
            if (cast({includeSolids: false}) !== null || cast({layerMask: 0}) !== null ||
                cast({excludeSelf: true}, 1.5) !== null ||
                cast({excludeEntity: ctx.entity}).toi !== 2 ||
                ME.raycast3D([0,0,0], [1,0,0], 5, {excludeSelf: true}).toi !== 2) throw Error("ray filter");
            for (const request of [
                () => cast({layerMask: -1}),
                () => ctx.raycast3D([0,0,0], [0,0,0], 1),
                () => ctx.raycast3D([0,0,0], [1,0,0], Infinity)
            ]) {
                let threw = false;
                try { request(); } catch (_) { threw = true; }
                if (!threw) throw Error("invalid ray accepted");
            }
            ctx.setCollisionMask3D(0xffffffff);
            ctx.setCollisionMask3D(0);
            if (ctx.getCollisionMask3D() !== 0x80000000) throw Error("in-callback write leaked");
            ctx.log.info("checked");
        }};
    "#);
    let mut app = app();
    let owner = app.world.spawn((test_collider(0, 0.0, false), LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(1, "assets/check.js")], 2))).id();
    app.world.spawn(test_collider(31, 1.0, true));
    app.world.spawn(test_collider(31, 2.0, false));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(PhysicsAdapter)).unwrap();
    call_canvas_global_callback(&mut app.world, owner, "checkGlobalRay", 1).unwrap();
    assert_eq!(app.world.get::<TestCollider3D>(owner).unwrap().mask, 0x80000000);
    call_canvas_entity_click(&mut app.world, owner, 1);
    assert_eq!(trace(&mut app.world), ["checked"]);
    assert_eq!(app.world.get::<TestCollider3D>(owner).unwrap().mask, 0);
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["batch checked"]);
}

#[test]
fn physics_3d_character_controller_rejects_invalid_displacements_atomically() {
    struct Controller;
    impl ScriptHostAdapter for Controller {
        fn has_character_controller_3d(&self, _: &World, _: Entity) -> bool { true }
        fn apply_runtime_command(&self, _: &mut World, _: Entity, _: ScriptRuntimeCommand) { panic!("invalid move was published"); }
    }
    let project = Project::new();
    project.write("assets/motor.js", r#"
        import { Behaviour, CharacterController3D } from "@mengine/sdk";
        export default class Motor extends Behaviour {
            static __mengine_component = true;
            onCanvasClick() {
                const motor = this.getComponent(CharacterController3D);
                motor.move([1,0,0]);
                for (const invalid of [[1,2], [1,2,3,4], [NaN,0,0], [0,Infinity,0], [0,0,1e40]]) {
                    try { motor.move(invalid); } catch (error) { if (error instanceof RangeError) continue; throw error; }
                    throw Error("invalid displacement accepted");
                }
                this.ctx.log.info("all invalid moves rejected");
            }
        }
    "#);
    let mut app = app();
    let owner = app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(1, "assets/motor.js")], 2))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(Controller)).unwrap();
    call_canvas_entity_click(&mut app.world, owner, 1);
    assert!(logs(&mut app.world).iter().any(|log| log.message == "all invalid moves rejected"));
    assert!(app.world.non_send::<ScriptHost>().slot_status(owner, 1).unwrap().fault.is_some());
}

#[test]
fn physics_3d_collision_mask_skips_failed_and_caught_invalid_writes() {
    let project = Project::new();
    project.write("assets/throw.js", r#"
        export default { onCanvasClick(ctx) { ctx.setCollisionMask3D(0x80000000); ctx.setPosition([8,0,0]); throw Error("bad mask transaction"); }};
    "#);
    project.write("assets/invalid.js", r#"
        export default { onCanvasClick(ctx) {
            ctx.setCollisionMask3D(0);
            for (const invalid of [-1, 4294967296, 1.5, NaN, Infinity, "1"]) {
                let threw = false;
                try { ctx.setCollisionMask3D(invalid); } catch (_) { threw = true; }
                if (!threw) throw Error("invalid mask was accepted: " + invalid);
            }
            ctx.log.info("all invalid writes rejected");
        }};
    "#);
    let mut app = app();
    let owner = app.world.spawn((test_collider(31, 0.0, false), LocalTransform::IDENTITY,
        ScriptComponents::from_slots(vec![slot(1, "assets/throw.js"), slot(2, "assets/invalid.js")], 3))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(PhysicsAdapter)).unwrap();
    call_canvas_entity_click(&mut app.world, owner, 1);
    let reports = logs(&mut app.world);
    assert!(reports.iter().any(|log| log.message == "all invalid writes rejected"));
    let host = app.world.non_send::<ScriptHost>();
    for id in [1, 2] { assert!(host.slot_status(owner, id).unwrap().fault.is_some()); }
    assert_eq!(app.world.get::<TestCollider3D>(owner).unwrap().mask, u32::MAX);
    assert_eq!(app.world.get::<LocalTransform>(owner).unwrap().translation, [0.0; 3]);
}

fn clear_events(mut events: me_ecs::ResMut<FixedEvents>) {
    events.ordered.clear();
    events.old_2d.clear();
}

fn emit_events(mut events: me_ecs::ResMut<FixedEvents>) {
    let (a, b) = (events.a, events.b);
    let hit = |kind| Collision { kind, entity_a: a, entity_b: b, point: [0.0, 2.0, 0.0], normal_a_to_b: [0.0, 1.0, 0.0] };
    events.step += 1;
    match events.step {
        1 => { events.ordered.push(hit(Enter)); events.old_2d.push((a, b)); }
        2 => { events.ordered.push(hit(Exit)); events.ordered.push(Trigger { kind: Enter, sensor: b, other: a }); }
        3 => events.ordered.push(Trigger { kind: Exit, sensor: b, other: a }),
        4 => events.ordered.push(Trigger { kind: Exit, sensor: a, other: b }),
        _ => {}
    }
}

#[test]
fn physics_3d_fixed_events_order_sequence_live_endpoints_and_fresh_sessions() {
    let project = Project::new();
    project.write("assets/events.js", r#"
        export default {
            onFixedUpdate(ctx) { ctx.log.info("F" + ctx.slotId); },
            onTriggerEnter2D(ctx) { ctx.log.info("2d" + ctx.slotId); },
            onCollisionEnter3D(ctx, event) {
                if (event.point.join() !== "0,2,0" || event.normalAToB.join() !== "0,1,0" ||
                    !Object.isFrozen(event) || !Object.isFrozen(event.entityA) || !Object.isFrozen(event.normalAToB))
                    throw Error("collision payload");
                ctx.log.info("C+" + event.sequence + ":" + ctx.slotId);
            },
            onCollisionExit3D(ctx, event) { ctx.log.info("C-" + event.sequence + ":" + ctx.slotId); },
            onTriggerEnter3D(ctx, event) { ctx.log.info("T+" + event.sequence + ":" + ctx.slotId); },
            onTriggerExit3D(ctx, event) {
                if (!ctx.isActive(event.other)) {
                    if (ctx.getCollisionMask3D(event.other) !== null || ctx.getTransform(event.other) !== null || !Object.isFrozen(event.other))
                        throw Error("dead endpoint was exposed as a live object");
                    ctx.setCollisionMask3D(event.other, 0);
                }
                ctx.log.info("T-" + event.sequence + ":" + ctx.slotId);
            },
        };
    "#);
    for mode in [ScriptSessionMode::Editor, ScriptSessionMode::Player] {
        let mut app = app();
        app.world.resource_mut::<Time>().fixed_dt = 0.0625;
        app.add_systems(Stage::First, clear_events);
        app.add_systems(Stage::FixedUpdate, emit_events.in_set(PhysicsFixedUpdate));
        let actor = |app: &mut App, id| app.world.spawn((HierarchyOrder(id), LocalTransform::IDENTITY, test_collider(0, 0.0, false),
            ScriptComponents::from_slots(vec![slot(id, "assets/events.js")], id + 1))).id();
        let a = actor(&mut app, 1);
        let b = actor(&mut app, 2);
        app.world.insert_resource(FixedEvents { a, b, step: 0, ordered: Vec::new(), old_2d: Vec::new() });
        let enter = |world: &mut World| {
            let options = match mode {
                ScriptSessionMode::Editor => ScriptSessionOptions::editor(project.root(), None),
                ScriptSessionMode::Player => ScriptSessionOptions::player(project.root(), None),
            };
            begin_play_session(world, options.with_adapter(PhysicsAdapter)).unwrap();
        };
        enter(&mut app.world);
        app.tick(0.1875);
        assert_eq!(trace(&mut app.world), [
            "F1", "F2", "2d1", "2d2", "C+0:1", "C+0:2",
            "F1", "F2", "C-1:1", "C-1:2", "T+2:2", "T+2:1",
            "F1", "F2", "T-3:2", "T-3:1",
        ]);
        crate::script_physics_events_system(&mut app.world);
        assert!(trace(&mut app.world).is_empty());
        assert!(app.world.despawn(b));
        let replacement = app.world.spawn(test_collider(31, 0.0, false)).id();
        app.tick_fixed_once();
        assert_eq!(trace(&mut app.world), ["F1", "T-0:1"]);
        assert_eq!(app.world.get::<TestCollider3D>(replacement).unwrap().mask, u32::MAX);

        end_play_session(&mut app.world);
        crate::script_physics_events_system(&mut app.world);
        enter(&mut app.world);
        crate::script_physics_events_system(&mut app.world);
        assert!(trace(&mut app.world).is_empty());
        app.tick(0.0);
        assert!(trace(&mut app.world).is_empty());
    }
}
