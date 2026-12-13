use super::*;
use crate::{
    Collider2D, ComputedTileColliderChunks2D, PhysicsEventKind, PhysicsEvents2D, PhysicsPlugin,
    PhysicsSettings2D, PhysicsWorld2D, RigidBody2D, SceneLayer, TileChunkCollisionShape2D,
    TileColliderChunk2D, TilemapCollider2D, reset_physics_2d, sync_bodies_and_colliders_2d,
};
use me_app::App;
use me_base::{PhysicsMaterialCombine2D::*, Vec3};
use me_ecs::{Entity, LocalTransform};
use rapier2d::prelude::{ColliderHandle, InteractionGroups};

const ID: AssetGuid = AssetGuid([1; 16]);
const OTHER: AssetGuid = AssetGuid([2; 16]);
const SHARED: PhysicsMaterial2DData = PhysicsMaterial2DData {
    friction: 0.25, restitution: 0.75,
    friction_combine: Minimum, restitution_combine: Maximum,
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app
}

fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }
fn events(app: &App) -> &PhysicsEvents2D { app.world.resource() }

fn handle(app: &App, entity: Entity) -> ColliderHandle {
    physics(app).collider_handles(entity).next().unwrap()
}

fn check_surface(app: &App, handle: ColliderHandle, expected: PhysicsMaterial2DData) {
    let collider = &physics(app).collider_set[handle];
    assert_eq!(collider.friction().to_bits(), expected.friction.to_bits());
    assert_eq!(collider.restitution().to_bits(), expected.restitution.to_bits());
    assert_eq!(collider.friction_combine_rule(), solver_rule(expected.friction_combine));
    assert_eq!(collider.restitution_combine_rule(), solver_rule(expected.restitution_combine));
}

#[test]
fn combines_all_sixteen_pairs_symmetrically() {
    let modes = [Average, Minimum, Multiply, Maximum];
    let expected = [
        [0.50, 0.20, 0.16, 0.80],
        [0.20, 0.20, 0.16, 0.80],
        [0.16, 0.16, 0.16, 0.80],
        [0.80, 0.80, 0.80, 0.80],
    ];
    for (i, a) in modes.map(solver_rule).into_iter().enumerate() {
        for (j, b) in modes.map(solver_rule).into_iter().enumerate() {
            let value = CoefficientCombineRule::combine(0.2, 0.8, a, b);
            assert!((value - expected[i][j]).abs() < 1e-6, "{a:?}, {b:?}: {value}");
            assert_eq!(value.to_bits(), CoefficientCombineRule::combine(0.8, 0.2, b, a).to_bits());
        }
    }
    assert_eq!(CoefficientCombineRule::combine(100.0, 100.0, solver_rule(Multiply), solver_rule(Average)), 10_000.0);
}

#[test]
fn invalid_and_unbound_surfaces_use_sanitized_inline_values() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -3.0, -0.0, 1.25, 250.0] {
        for tilemap in [false, true] {
            let data = effective_surface_material_2d(Some(ID), value, value, tilemap, None);
            let (f, e): (f32, f32) = if !value.is_finite() {
                (0.5, if tilemap { 0.0 } else { 0.1 })
            } else if value <= 0.0 {
                (0.0, 0.0)
            } else {
                (value.min(100.0), 1.0)
            };
            assert_eq!(data.friction.to_bits(), f.to_bits());
            assert_eq!(data.restitution.to_bits(), e.to_bits());
            assert_eq!((data.friction_combine, data.restitution_combine), (Average, Average));
        }
    }
    let mut registry = PhysicsMaterial2DRegistry::default();
    registry.insert(AssetGuid::ZERO, SHARED);
    assert_eq!(registry.revision(), 0);
    assert_eq!(registry.get(AssetGuid::ZERO), None);
    registry.insert(ID, SHARED);
    registry.insert(ID, PhysicsMaterial2DData { friction: f32::NAN, ..SHARED });
    assert_eq!(registry.get(ID), None);
    registry.insert(ID, PhysicsMaterial2DData { restitution: -0.0, ..SHARED });
    assert_eq!(registry.get(ID).unwrap().restitution.to_bits(), 0);
}

#[test]
fn registry_overrides_survive_reimport_until_session_reset() {
    let mut app = app();
    let mut registry = app.world.resource_mut::<PhysicsMaterial2DRegistry>();
    registry.insert(ID, SHARED);
    registry.insert(ID, SHARED);
    registry.remove(OTHER);
    assert_eq!(registry.revision(), 1);
    let runtime = PhysicsMaterial2DData { friction: 3.5, ..SHARED };
    registry.set_play_override(ID, runtime).unwrap();
    assert!(registry.set_play_override(ID, PhysicsMaterial2DData { restitution: 1.1, ..runtime }).is_err());
    registry.remove(ID);
    assert_eq!(registry.get(ID), Some(runtime));
    assert_eq!(registry.get_authored(ID), None);
    registry.replace_authored(BTreeMap::from([(ID, SHARED)]));
    assert_eq!(registry.get(ID), Some(runtime));
    assert_eq!(registry.revision(), 4);
    assert!(registry.has_play_override(ID));
    reset_physics_2d(&mut app.world, PhysicsSettings2D::default());
    let registry = app.world.resource::<PhysicsMaterial2DRegistry>();
    assert!(!registry.has_play_override(ID));
    assert_eq!(registry.get(ID), Some(SHARED));
    assert_eq!(registry.revision(), 5);
}

#[test]
fn shared_and_inline_surfaces_update_all_slots_without_rebuilding() {
    let mut app = app();
    let chunks = ComputedTileColliderChunks2D {
        chunks: [0, 1].map(|i| ([i, 0], TileColliderChunk2D {
            revision: 3,
            shape: TileChunkCollisionShape2D::Rectangles(vec![([i as f32 * 2.0, 0.0], [0.5; 2])]),
        })).into(),
    };
    let single = Collider2D {
        material: Some(ID), friction: 0.7, restitution: 0.2, density: 2.0, collision_mask: 7,
        ..Default::default()
    };
    let tiles = TilemapCollider2D {
        material: Some(ID), friction: 0.9, restitution: 0.4, is_sensor: true, collision_mask: 16,
        ..Default::default()
    };
    let entity = app.world.spawn((single.clone(), tiles, chunks, SceneLayer(3))).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let handles: Vec<_> = physics(&app).collider_handles(entity).collect();
    assert_eq!(handles.len(), 3);
    let inline = |f, e| PhysicsMaterial2DData { friction: f, restitution: e, ..Default::default() };
    let single_inline = inline(single.friction, single.restitution);
    let tile_inline = inline(tiles.friction, tiles.restitution);
    let check = |app: &App, regular, tile| {
        assert_eq!(physics(app).collider_handles(entity).collect::<Vec<_>>(), handles);
        for (i, &h) in handles.iter().enumerate() {
            check_surface(app, h, if i == 0 { regular } else { tile });
            let collider = &physics(app).collider_set[h];
            assert_eq!(collider.is_sensor(), i != 0);
            assert_eq!(collider.density(), if i == 0 { 2.0 } else { 1.0 });
            assert_eq!(collider.collision_groups().memberships.bits(), 8);
            assert_eq!(collider.collision_groups().filter.bits(), if i == 0 { 7 } else { 16 });
        }
    };
    check(&app, single_inline, tile_inline);
    app.world.resource_mut::<PhysicsMaterial2DRegistry>().insert(ID, SHARED);
    sync_bodies_and_colliders_2d(&mut app.world);
    check(&app, SHARED, SHARED);
    app.world.resource_mut::<PhysicsMaterial2DRegistry>().remove(ID);
    sync_bodies_and_colliders_2d(&mut app.world);
    check(&app, single_inline, tile_inline);
    assert_eq!(app.world.get::<Collider2D>(entity), Some(&single));
    assert_eq!(app.world.get::<TilemapCollider2D>(entity), Some(&tiles));
    app.world.resource_mut::<PhysicsMaterial2DRegistry>().insert(ID, SHARED);
    app.world.get_mut::<Collider2D>(entity).unwrap().material = None;
    sync_bodies_and_colliders_2d(&mut app.world);
    check(&app, single_inline, SHARED);
    app.world.get_mut::<TilemapCollider2D>(entity).unwrap().material = None;
    sync_bodies_and_colliders_2d(&mut app.world);
    check(&app, single_inline, tile_inline);
}

#[test]
fn rule_only_edit_wakes_sleeping_contact_and_refreshes_first_step() {
    let mut app = app();
    let initial = PhysicsMaterial2DData { friction: 0.2, restitution: 0.0, ..Default::default() };
    app.world.resource_mut::<PhysicsMaterial2DRegistry>().insert(ID, initial);
    let floor = app.world.spawn(Collider2D { material: Some(ID), ..Default::default() }).id();
    let actor = app.world.spawn((
        LocalTransform::from_translation(Vec3::Y),
        RigidBody2D { lock_rotation: true, ..Default::default() },
        Collider2D { friction: 0.8, restitution: 0.0, ..Default::default() },
    )).id();
    for step in 0..90 {
        app.tick(1.0 / 60.0);
        let collisions = &events(&app).collisions;
        if step == 0 {
            assert_eq!(collisions.len(), 1);
            assert_eq!(collisions[0].kind, PhysicsEventKind::Enter);
        } else {
            assert!(collisions.is_empty());
        }
    }
    let floor_handle = handle(&app, floor);
    let actor_handle = handle(&app, actor);
    let groups = physics(&app).collider_set[floor_handle].solver_groups();
    let contact = |app: &App| {
        let pair = physics(app).narrow_phase.contact_pair(floor_handle, actor_handle).unwrap();
        assert!(pair.has_any_active_contact());
        let manifold = pair.solver_manifolds().iter().find(|m| !m.data.solver_contacts.is_empty()).unwrap();
        (manifold.data.friction, manifold.data.restitution)
    };
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(true));
    assert_eq!(contact(&app), (0.5, 0.0));
    app.world.resource_mut::<PhysicsMaterial2DRegistry>().insert(OTHER, SHARED);
    app.tick(1.0 / 60.0);
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(true));
    let changed = PhysicsMaterial2DData { friction_combine: Minimum, ..initial };
    app.world.resource_mut::<PhysicsMaterial2DRegistry>().insert(ID, changed);
    app.tick(1.0 / 60.0);
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(false));
    assert_eq!(contact(&app), (0.2, 0.0));
    assert_eq!(physics(&app).collider_set[floor_handle].solver_groups(), groups);
    assert!(events(&app).collisions.is_empty());
    app.world.get_mut::<Collider2D>(floor).unwrap().material = Some(OTHER);
    app.tick(1.0 / 60.0);
    assert_eq!(contact(&app), (0.25, 0.75));
    assert_eq!(handle(&app, actor), actor_handle);
    assert_eq!(handle(&app, floor), floor_handle);
    assert!(events(&app).collisions.is_empty());
}

#[test]
fn sensor_hot_reload_preserves_filter_and_overlap_without_trigger_churn() {
    let mut app = app();
    let sensor = app.world.spawn(Collider2D { material: Some(ID), is_sensor: true, ..Default::default() }).id();
    app.world.spawn((RigidBody2D { gravity_scale: 0.0, ..Default::default() }, Collider2D::default()));
    app.tick(1.0 / 60.0);
    assert_eq!(events(&app).triggers.len(), 1);
    assert_eq!(events(&app).triggers[0].kind, PhysicsEventKind::Enter);
    let original = handle(&app, sensor);
    app.world.resource_mut::<PhysicsWorld2D>().collider_set[original].set_solver_groups(InteractionGroups::none());
    for data in [Some(SHARED), None, Some(PhysicsMaterial2DData::default())] {
        let mut registry = app.world.resource_mut::<PhysicsMaterial2DRegistry>();
        match data {
            Some(data) => registry.insert(ID, data),
            None => registry.remove(ID),
        }
        app.tick(1.0 / 60.0);
        assert_eq!(handle(&app, sensor), original);
        assert_eq!(physics(&app).collider_set[original].solver_groups(), InteractionGroups::none());
        assert!(events(&app).triggers.is_empty());
        assert!(events(&app).collisions.is_empty());
    }
}
