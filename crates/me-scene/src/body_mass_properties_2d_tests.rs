use crate::SceneScriptHost;
use me_app::{App, PhysicsFixedUpdate, Stage};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, World, bevy_ecs::schedule::IntoScheduleConfigs};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, ComputedTileColliderChunks2D, PhysicsPlugin, PhysicsSettings2D,
    PhysicsWorld2D, RigidBody2D, RigidBodyInterpolation2D, TileChunkCollisionShape2D, TileColliderChunk2D, TilemapCollider2D,
    reset_physics_2d, sample_physics_2d, sync_bodies_and_colliders_2d};
use me_script::{LoadedScriptModule, ScriptBodyMassProperties2D, ScriptComponents, ScriptFixedUpdate, ScriptHost, ScriptHostAdapter,
    ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};
use std::sync::Arc;

const SETTINGS: PhysicsSettings2D = PhysicsSettings2D { gravity: [0.0; 2] };
const CENTERED: [f32; 6] = [8.0, 0.0, 0.0, 2.0, -3.0, 16.0 / 3.0];
const ROTATED: [f32; 6] = [8.0, 1.5, 0.0, 10.0, 21.5, 70.0 / 3.0];
const UPDATED: [f32; 6] = [16.0, 0.75, 0.0, 10.0, 20.75, 113.0 / 3.0];

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin).add_plugin(ScriptPlugin);
    reset_physics_2d(&mut app.world, SETTINGS);
    app
}

fn rect(app: &mut App, origin: [f32; 2], angle: f32, density: f32) -> Entity {
    app.world.spawn((LocalTransform::from_trs(Vec3::new(origin[0], origin[1], 0.0), Quat::from_rotation_z(angle), Vec3::ONE),
        RigidBody2D { angular_damping: 0.0, ..Default::default() },
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [1.0; 2] }, density, ..Default::default() })).id()
}

fn compound(app: &mut App, angle: f32) -> Entity {
    let actor = rect(app, [10.0, 20.0], angle, 1.0);
    app.world.entity_mut(actor).insert((TilemapCollider2D::default(), ComputedTileColliderChunks2D {
        chunks: [([0, 0], TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([3.0, 0.0], [1.0; 2])]) })].into(),
    }));
    actor
}

fn read(app: &App, actor: Entity) -> Option<ScriptBodyMassProperties2D> {
    SceneScriptHost.get_body_mass_properties_2d(&app.world, actor)
}

fn check(app: &App, actor: Entity, label: &str, expected: [f32; 6]) {
    let record = read(app, actor).unwrap_or_else(|| panic!("{label}: missing publication"));
    let [lx, ly] = record.local_center_of_mass;
    let [wx, wy] = record.world_center_of_mass;
    let actual = [record.mass, lx, ly, wx, wy, record.inertia];
    let errors = std::array::from_fn::<_, 6, _>(|i| (actual[i] - expected[i]).abs());
    println!("{label} step={} expected={expected:?} actual={actual:?} max_error={}", sample_physics_2d(&app.world, &[], &[], &[]).fixed_step,
        errors.into_iter().fold(0.0_f32, f32::max));
    for (i, error) in errors.into_iter().enumerate() {
        assert!(error <= if i == 0 || i == 5 { 1e-4 } else { 1e-5 }, "{label} component {i}: {error}");
    }
}

#[test]
fn mp2_initial_geometry_and_no_step_publication() {
    let mut centered = app();
    let actor = rect(&mut centered, [2.0, -3.0], 0.0, 2.0);
    sync_bodies_and_colliders_2d(&mut centered.world);
    check(&centered, actor, "MP2-01 initial", CENTERED);

    let mut unrotated = app();
    let actor = compound(&mut unrotated, 0.0);
    sync_bodies_and_colliders_2d(&mut unrotated.world);
    check(&unrotated, actor, "MP2-02 initial", [8.0, 1.5, 0.0, 11.5, 20.0, 70.0 / 3.0]);

    let mut rotated = app();
    let actor = compound(&mut rotated, std::f32::consts::FRAC_PI_2);
    sync_bodies_and_colliders_2d(&mut rotated.world);
    check(&rotated, actor, "MP2-03 initial", ROTATED);
    rotated.world.get_mut::<Collider2D>(actor).unwrap().density = 3.0;
    rotated.tick(0.0);
    check(&rotated, actor, "MP2-04 zero-step frame", ROTATED);
    sync_bodies_and_colliders_2d(&mut rotated.world);
    check(&rotated, actor, "MP2-04 explicit sync", UPDATED);
    assert_eq!(sample_physics_2d(&rotated.world, &[], &[], &[]).fixed_step, 0);
}

#[test]
fn mp2_liveness_binding_retirement_and_zero() {
    let mut app = app();
    let parent = app.world.spawn(LocalTransform::IDENTITY).id();
    let actor = rect(&mut app, [2.0, -3.0], 0.0, 2.0);
    app.world.entity_mut(actor).insert(ParentEntity(parent));
    let collider_only = app.world.spawn(Collider2D::default()).id();
    assert!(read(&app, actor).is_none());
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(read(&app, collider_only).is_none());
    assert!(read(&app, parent).is_none());
    for remove in 0..3 {
        match remove {
            0 => app.world.get_mut::<RigidBody2D>(actor).unwrap().enabled = false,
            1 => { app.world.entity_mut(actor).remove::<RigidBody2D>(); }
            _ => { app.world.entity_mut(parent).insert(SceneActive(false)); }
        }
        check(&app, actor, "MP2-05 before retirement", CENTERED);
        sync_bodies_and_colliders_2d(&mut app.world);
        assert!(read(&app, actor).is_none());
        app.world.entity_mut(actor).insert(RigidBody2D::default());
        app.world.entity_mut(parent).insert(SceneActive(true));
        sync_bodies_and_colliders_2d(&mut app.world);
        check(&app, actor, "MP2-05 restored binding", CENTERED);
    }

    let replacement = app.world.despawn_no_free(actor).unwrap();
    assert!(read(&app, actor).is_none());
    app.world.spawn_at(replacement, (LocalTransform::from_translation(Vec3::new(-4.0, 5.0, 0.0)), RigidBody2D::default(),
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [1.0; 2] }, density: 1.0, ..Default::default() })).unwrap();
    assert_eq!(actor.index(), replacement.index());
    assert_ne!(actor, replacement);
    assert!(read(&app, replacement).is_none());
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(read(&app, actor).is_none());
    check(&app, replacement, "MP2-05 recycled index", [4.0, 0.0, 0.0, -4.0, 5.0, 8.0 / 3.0]);
    reset_physics_2d(&mut app.world, SETTINGS);
    assert!(read(&app, replacement).is_none());

    let zero = app.world.spawn((LocalTransform::from_translation(Vec3::new(2.0, -3.0, 0.0)), RigidBody2D::default())).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    check(&app, zero, "MP2-06 zero", [0.0, 0.0, 0.0, 2.0, -3.0, 0.0]);
}

struct Source(&'static str);

impl ScriptSourceLoader for Source {
    fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
        Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [1; 32], executable_js: self.0.into() })
    }
}

fn start(app: &mut App, actor: Entity, mut options: ScriptSessionOptions, js: &'static str) {
    app.world.entity_mut(actor).insert(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/mp2.js".into(), ..Default::default() }], 2));
    options.loader = Some(Arc::new(Source(js)));
    me_script::begin_play_session(&mut app.world, options.with_adapter(SceneScriptHost)).unwrap();
}

fn script_report(app: &mut App, expected: &[&str]) {
    let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
    let labels: Vec<_> = logs.iter().map(|log| {
        println!("{}", log.message);
        log.message.split(' ').next().unwrap()
    }).collect();
    assert_eq!(labels, expected);
}

#[test]
fn mp2_quickjs_fixed_step_and_startup_replay() {
    for startup_write in [false, true] {
        let mut app = app();
        let actor = compound(&mut app, std::f32::consts::FRAC_PI_2);
        app.world.spawn((LocalTransform::from_translation(Vec3::new(10.0, 20.0, 0.0)),
            Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, is_sensor: true, ..Default::default() }));
        sync_bodies_and_colliders_2d(&mut app.world);
        let options = if startup_write { ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), None) }
            else { ScriptSessionOptions::editor(env!("CARGO_MANIFEST_DIR"), None) };
        start(&mut app, actor, options, r#"
            if (ME.getBodyMassProperties2D() !== null) throw Error("module has no current entity");
            const initial = [8, 1.5, 0, 10, 21.5, 70/3];
            const updated = [16, .75, 0, 10, 20.75, 113/3];
            function check(ctx, label, value, expected, report = true) {
                if (!value || Object.keys(value).sort().join() !== "inertia,localCenterOfMass,mass,worldCenterOfMass"
                    || value.localCenterOfMass.length !== 2 || value.worldCenterOfMass.length !== 2) throw Error(label + ": return shape");
                const got = [value.mass, ...value.localCenterOfMass, ...value.worldCenterOfMass, value.inertia];
                const errors = got.map((v, i) => Math.abs(v - expected[i]));
                if (errors.some((v, i) => !(v <= (i === 0 || i === 5 ? 1e-4 : 1e-5)))) throw Error(label + ": " + got);
                if (report) ctx.log.info(label + " expected=" + expected + " actual=" + got + " max_error=" + Math.max(...errors));
            }
            export default {
                onAwake(ctx) {
                    check(ctx, "MP2-08/Awake", ctx.getBodyMassProperties2D(), initial);
                    const a = ctx.getBodyMassProperties2D();
                    const b = ME.getBodyMassProperties2D();
                    if (a === b || a.localCenterOfMass === b.localCenterOfMass || a.worldCenterOfMass === b.worldCenterOfMass) throw Error("aliased results");
                    a.mass = 0; a.localCenterOfMass[0] = -1; a.worldCenterOfMass[1] = -1;
                    for (const value of [ctx.getBodyMassProperties2D(), ctx.getBodyMassProperties2D(ctx.entity), ME.getBodyMassProperties2D(undefined), ME.getBodyMassProperties2D(ctx.entity)])
                        check(ctx, "MP2-07/copy", value, initial, false);
                    for (const bad of [null, 42, {}, {lo: "0", hi: 1}, {lo: -1, hi: 1}, {get lo() {throw Error("reference");}}])
                        if (ctx.getBodyMassProperties2D(bad) !== null || ME.getBodyMassProperties2D(bad) !== null) throw Error("invalid target");
                    if (ctx.getBodyMassProperties2D(ctx.entity, undefined) !== null || ME.getBodyMassProperties2D(undefined, undefined) !== null) throw Error("extra argument");
                    check(ctx, "MP2-07/repeat", ctx.getBodyMassProperties2D(), initial);
                },
                onStart(ctx) {
                    const value = ctx.getBodyMassProperties2D();
                    if (Math.abs(value.mass - initial[0]) <= 1e-4) check(ctx, "MP2-08/StartInitial", value, initial);
                    else check(ctx, "MP2-08/StartUpdated", value, updated);
                },
                onFixedUpdate(ctx) { check(ctx, "MP2-04/Fixed", ME.getBodyMassProperties2D(), initial); },
                onTriggerEnter2D(ctx, sensor) {
                    if (ME.getBodyMassProperties2D(sensor) !== null) throw Error("collider-only entity");
                    check(ctx, "MP2-04/Enter", ctx.getBodyMassProperties2D(), updated);
                },
                onUpdate(ctx) { check(ctx, "MP2-04/Update", ctx.getBodyMassProperties2D(), updated); }
            };
        "#);
        script_report(&mut app, &["MP2-08/Awake", "MP2-07/repeat"]);
        if startup_write {
            app.world.get_mut::<Collider2D>(actor).unwrap().density = 3.0;
            check(&app, actor, "MP2-08 before startup sync", ROTATED);
            sync_bodies_and_colliders_2d(&mut app.world);
            check(&app, actor, "MP2-08 after startup sync", UPDATED);
            app.tick(0.0);
            script_report(&mut app, &["MP2-08/StartUpdated", "MP2-04/Update"]);
            assert_eq!(sample_physics_2d(&app.world, &[], &[], &[]).fixed_step, 0);
        } else {
            app.add_systems(Stage::FixedUpdate, (move |world: &mut World| {
                let before = SceneScriptHost.get_body_mass_properties_2d(world, actor).unwrap();
                assert!((before.mass - ROTATED[0]).abs() <= 1e-4);
                world.get_mut::<Collider2D>(actor).unwrap().density = 3.0;
                assert!(SceneScriptHost.get_body_mass_properties_2d(world, actor) == Some(before));
            }).after(ScriptFixedUpdate).before(PhysicsFixedUpdate));
            app.tick_fixed_once();
            script_report(&mut app, &["MP2-08/StartInitial", "MP2-04/Fixed", "MP2-04/Enter", "MP2-04/Update"]);
            app.tick(0.0);
            script_report(&mut app, &["MP2-04/Update"]);
        }
    }
}

#[test]
fn mp2_body_types_and_display_read_isolation() {
    for (kind, lock, freeze) in [(BodyKind::Fixed, false, false), (BodyKind::KinematicPosition, false, false),
        (BodyKind::Dynamic, true, false), (BodyKind::Dynamic, false, true)] {
        let mut app = app();
        let actor = rect(&mut app, [2.0, -3.0], 0.0, 2.0);
        app.world.entity_mut(actor).insert(RigidBody2D { kind, lock_rotation: lock, ..Default::default() });
        sync_bodies_and_colliders_2d(&mut app.world);
        if freeze { app.world.resource_mut::<PhysicsWorld2D>().set_body_frozen(actor, true); }
        app.tick_fixed_once();
        check(&app, actor, "MP2-06 body kind/constraint", CENTERED);
    }

    let mut sleeping = app();
    let sleeper = rect(&mut sleeping, [2.0, -3.0], 0.0, 2.0);
    for _ in 0..180 { sleeping.tick_fixed_once(); }
    assert_eq!(sleeping.world.resource::<PhysicsWorld2D>().body_is_sleeping(sleeper), Some(true));
    for _ in 0..16 { assert!(read(&sleeping, sleeper).is_some()); }
    check(&sleeping, sleeper, "MP2-06 sleeping", CENTERED);
    assert_eq!(sleeping.world.resource::<PhysicsWorld2D>().body_is_sleeping(sleeper), Some(true));

    let mut app = app();
    let actor = compound(&mut app, std::f32::consts::FRAC_PI_2);
    let mut body = app.world.get_mut::<RigidBody2D>(actor).unwrap();
    body.interpolation = RigidBodyInterpolation2D::Interpolate;
    body.linear_velocity = [12.0, 0.0];
    sync_bodies_and_colliders_2d(&mut app.world);
    app.tick_fixed_once();
    let display = app.world.resource::<PhysicsWorld2D>().display_sample(actor).unwrap();
    let published = read(&app, actor).unwrap();
    assert!((published.world_center_of_mass[0] - display.current.position.x).abs() <= 1e-5);
    assert!((published.world_center_of_mass[0] - display.previous.interpolate(display.current, 0.5).position.x).abs() > 1e-3);
    let before = sample_physics_2d(&app.world, &[], &[], &[actor]);
    for _ in 0..16 { assert!(read(&app, actor) == Some(published)); }
    let after = sample_physics_2d(&app.world, &[], &[], &[actor]);
    assert_eq!((before.fixed_step, before.events.triggers, before.events.collisions), (after.fixed_step, after.events.triggers, after.events.collisions));
}
