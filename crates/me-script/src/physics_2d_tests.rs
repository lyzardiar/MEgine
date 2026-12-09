use super::*;
use me_ecs::Resource;

#[derive(Resource)]
struct TestPhysicsSnapshot(Entity);

struct CapsuleAdapter;

impl ScriptHostAdapter for CapsuleAdapter {
    fn capsule_cast_2d(&self, world: &World, query: ScriptCapsuleCastQuery2D) -> Option<ScriptCapsuleCastHit2D> {
        let entity = world.get_resource::<TestPhysicsSnapshot>()?.0;
        assert_eq!(query.sweep.origin, [0.0, 0.0]);
        assert_eq!(query.sweep.direction, [2.0, 0.0]);
        assert_eq!(query.sweep.angle_degrees, 45.0);
        let (size, distance) = match query.axis {
            ScriptCapsuleAxis2D::Horizontal => ([4.0, 2.0], 3.5),
            ScriptCapsuleAxis2D::Vertical => ([2.0, 4.0], 4.5),
        };
        assert_eq!(query.sweep.size, size);
        let is_sensor = query.sweep.layer_mask == 0x80000000;
        let included = if is_sensor { query.sweep.include_sensors } else { query.sweep.include_solids };
        if !included || query.sweep.layer_mask == 0 || query.sweep.exclude_entity == Some(entity) || query.sweep.max_distance < distance { return None; }
        Some(ScriptCapsuleCastHit2D { entity, distance, center: [distance, 0.0], normal: [-1.0, 0.0], is_sensor })
    }

    fn box_cast_2d(&self, world: &World, _: ScriptBoxCastQuery2D) -> Option<ScriptBoxCastHit2D> {
        let entity = world.get_resource::<TestPhysicsSnapshot>()?.0;
        Some(ScriptBoxCastHit2D { entity, distance: 7.0, center: [7.0, 0.0], normal: [-1.0, 0.0], is_sensor: false })
    }

    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { Some(world.get::<TestScene>(entity)?.name) }
}

#[test]
fn capsule_cast_2d_ctx_and_me_share_read_only_hits_and_null_results() {
    let project = Project::new();
    project.write("assets/check.js", r#"
        export default { onCanvasClick(ctx, count) {
            const origin = [0,0], size = [4,2], direction = [2,0];
            const target = ctx.findEntityByName('target');
            const args = [origin, size, 'horizontal', 45, direction, 10];
            for (const api of [ctx, ME]) {
                const cast = api.capsuleCast2D;
                const hit = cast(...args);
                if (count === 2) {
                    if (hit !== null) throw Error('missing snapshot');
                    continue;
                }
                if (hit?.distance !== 3.5 || hit.entity.lo !== target.lo || hit.entity.hi !== target.hi ||
                    hit.center.join() !== '3.5,0' || hit.normal.join() !== '-1,0' || hit.isSensor !== false ||
                    ![hit, hit.entity, hit.center, hit.normal].every(Object.isFrozen)) throw Error('horizontal hit');
                if (cast(origin, [2,4], 'vertical', 45, direction, 10)?.distance !== 4.5 ||
                    cast(...args, {excludeSelf:true, excludeEntity:ctx.entity})?.distance !== 3.5 ||
                    cast(...args, {layerMask:0x80000000, includeSensors:true, includeSolids:false})?.isSensor !== true)
                    throw Error('vertical or filtered hit');
                for (const miss of [
                    [origin, size, 'horizontal', 45, direction, 3],
                    [origin, size], [origin, size, 0, 45, direction, 10],
                    [origin, size, 'Horizontal', 45, direction, 10],
                    [origin, size, '\ud800', 45, direction, 10],
                    [[NaN,0], size, 'horizontal', 45, direction, 10],
                    [origin, [4,Infinity], 'horizontal', 45, direction, 10],
                    [origin, size, 'horizontal', Infinity, direction, 10],
                    [origin, size, 'horizontal', 45, [1e40,0], 10],
                    [origin, size, 'horizontal', 45, direction, -Infinity],
                    [origin, ['4',2], 'horizontal', 45, direction, 10],
                    [...args, []], [...args, null],
                    [...args, {layerMask:0}], [...args, {layerMask:0x100000000}],
                    [...args, {includeSensors:'true'}], [...args, {excludeEntity:target}],
                    [...args, {excludeEntity:{lo:0, hi:0}}],
                    [...args, {excludeSelf:true, excludeEntity:target}],
                ]) if (cast(...miss) !== null) throw Error('expected null');
                if (api.boxCast2D(origin, size, 45, direction, 10)?.distance !== 7) throw Error('box hit');
                let invalidBoxThrew = false;
                try { api.boxCast2D(origin, size, 45, direction, 10, {layerMask:-1}); } catch (_) { invalidBoxThrew = true; }
                if (!invalidBoxThrew) throw Error('invalid box mask');
            }
            ctx.log.info(count === 1 ? 'hit and miss' : 'no snapshot');
        } };
    "#);
    let mut app = app();
    let owner = app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(1, "assets/check.js")], 2))).id();
    let target = app.world.spawn(TestScene::new("target", 1)).id();
    app.world.insert_resource(TestPhysicsSnapshot(target));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(CapsuleAdapter)).unwrap();
    call_canvas_entity_click(&mut app.world, owner, 1);
    assert_eq!(trace(&mut app.world), ["hit and miss"]);
    app.world.remove_resource::<TestPhysicsSnapshot>();
    call_canvas_entity_click(&mut app.world, owner, 2);
    assert_eq!(trace(&mut app.world), ["no snapshot"]);
}

#[test]
fn capsule_cast_2d_sdk_requires_the_axis_on_the_shared_host_api() {
    let sdk = generate_sdk_dts(&me_base::TypeRegistry::default());
    let (_, host) = sdk.split_once("export interface ScriptHostApi {").unwrap();
    let (host, _) = host.split_once("export interface ScriptContext extends ScriptHostApi {").unwrap();
    assert!(sdk.contains("export type CapsuleAxis2D = \"horizontal\" | \"vertical\";"));
    assert!(host.contains("capsuleCast2D(origin: Readonly<ScriptVec2>, size: Readonly<ScriptVec2>, axis: CapsuleAxis2D, angleDegrees: number, direction: Readonly<ScriptVec2>, maxDistance: number, options?: ScriptBoxCastOptions2D): ScriptBoxCastHit2D | null;"));
    assert!(sdk.contains("const ME: ScriptGlobalHostApi;"));
}

struct DistanceAdapter;

impl ScriptHostAdapter for DistanceAdapter {
    fn collider_distance_ref_2d(&self, world: &World, entity: Entity) -> Option<ScriptColliderDistanceRef2D> {
        world.get_entity(entity).ok().map(|_| ScriptColliderDistanceRef2D::new(entity))
    }

    fn collider_distance_2d(&self, world: &World, a: &ScriptColliderDistanceRef2D, b: &ScriptColliderDistanceRef2D) -> ScriptColliderDistance2D {
        let (Some(&a), Some(&b)) = (a.downcast_ref::<Entity>(), b.downcast_ref::<Entity>()) else { return Default::default(); };
        let Some(&TestPhysicsSnapshot(target)) = world.get_resource::<TestPhysicsSnapshot>() else { return Default::default(); };
        if a == b || world.get_entity(a).is_err() || world.get_entity(b).is_err() { return Default::default(); }
        let (point_a, point_b, normal) = if b == target { ([1.0, 0.0], [3.0, 0.0], [-1.0, 0.0]) } else { ([3.0, 0.0], [1.0, 0.0], [1.0, 0.0]) };
        ScriptColliderDistance2D { is_valid: true, is_overlapped: false, point_a, point_b, normal, distance: 2.0 }
    }

    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { Some(world.get::<TestScene>(entity)?.name) }
}

#[test]
fn collider_distance_2d_ctx_and_me_reuse_frozen_opaque_references() {
    let project = Project::new();
    project.write("assets/distance.js", r#"
        let a, b;
        function invalid(hit) {
            return hit.isValid === false && hit.isOverlapped === false && Object.is(hit.distance, 0) &&
                [hit.pointA, hit.pointB, hit.normal].every(v => v.join() === '0,0');
        }
        export default { onCanvasClick(ctx, count) {
            if (count === 1) {
                a = ctx.colliderDistanceRef2D();
                b = ME.colliderDistanceRef2D(ctx.findEntityByName('target'));
                if (!a || !b || ![a,b].every(Object.isFrozen) || ctx.colliderDistanceRef2D({}) !== null)
                    throw Error('reference issuance');
                for (const api of [ctx, ME]) {
                    const hit = api.colliderDistance2D(a, b);
                    const reverse = api.colliderDistance2D(b, a);
                    if (!hit.isValid || hit.isOverlapped || hit.distance !== 2 || hit.pointA.join() !== '1,0' ||
                        hit.pointB.join() !== '3,0' || hit.normal.join() !== '-1,0' ||
                        ![hit, hit.pointA, hit.pointB, hit.normal].every(Object.isFrozen) ||
                        reverse.pointA.join() !== '3,0' || reverse.pointB.join() !== '1,0' || reverse.normal.join() !== '1,0' ||
                        !invalid(api.colliderDistance2D({}, b)) || !invalid(api.colliderDistance2D(a, a)))
                        throw Error('distance result');
                }
            } else if (count === 2) {
                if (!ME.colliderDistance2D(a, b).isValid) throw Error('reference did not survive callback');
            } else if (!invalid(ctx.colliderDistance2D(a, b))) throw Error('stale reference');
            ctx.log.info('distance callback ' + count);
        } };
    "#);
    let mut app = app();
    let owner = app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(1, "assets/distance.js")], 2))).id();
    let target = app.world.spawn(TestScene::new("target", 1)).id();
    app.world.insert_resource(TestPhysicsSnapshot(target));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(DistanceAdapter)).unwrap();
    for count in 1..=2 { call_canvas_entity_click(&mut app.world, owner, count); }
    assert!(app.world.despawn(target));
    call_canvas_entity_click(&mut app.world, owner, 3);
    assert_eq!(trace(&mut app.world), ["distance callback 1", "distance callback 2", "distance callback 3"]);
}

#[test]
fn ic2_quickjs_host_dispatch() {
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct ColliderAdapter(Arc<Mutex<Vec<(u64, u64, bool)>>>);

    impl ScriptHostAdapter for ColliderAdapter {
        fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { Some(world.get::<TestScene>(entity)?.name) }

        fn get_collider_ref_2d(&self, world: &World, entity: Entity) -> Option<String> {
            world.get_entity(entity).ok().map(|_| entity.to_bits().to_string())
        }

        fn ignore_collision_2d(&self, _: &World, a: &str, b: &str, ignore: bool) -> bool {
            let a = a.parse().unwrap();
            let b = b.parse().unwrap();
            self.0.lock().unwrap().push((a, b, ignore));
            a != b
        }
    }

    let project = Project::new();
    project.write("assets/ic2.js", r#"
        export default {
            onAwake(ctx) {
                this.a = ctx.getColliderRef2D(ctx.entity);
                this.b = ME.getColliderRef2D(ME.findEntityByName("B"));
                if (!this.a || !this.b || !Object.isFrozen(this.a) || Object.keys(this.a).length) throw Error("reference shape");
            },
            onCanvasClick(ctx) {
                const rejects = [
                    () => ME.ignoreCollision2D({...this.a}, this.b),
                    () => ctx.ignoreCollision2D(this.a, this.b, 1),
                    () => ME.getColliderRef2D({lo: -1, hi: 0})
                ];
                for (const invalid of rejects) {
                    let caught = false;
                    try { invalid(); } catch (error) { caught = error instanceof TypeError; }
                    if (!caught) throw Error("TypeError expected");
                }
                if (!ctx.ignoreCollision2D(this.a, this.b) || !ME.ignoreCollision2D(this.b, this.a, false)) throw Error("pair request");
                if (ME.ignoreCollision2D(this.a, ctx.getColliderRef2D(ctx.entity)) !== false) throw Error("self pair");
                ctx.log.info("IC2");
            }
        };
    "#);
    let mut app = app();
    let a = app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(1, "assets/ic2.js")], 2))).id();
    let b = app.world.spawn(TestScene::new("B", 1)).id();
    let adapter = ColliderAdapter::default();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(adapter.clone())).unwrap();
    call_canvas_entity_click(&mut app.world, a, 1);
    assert_eq!(trace(&mut app.world), ["IC2"]);
    assert_eq!(*adapter.0.lock().unwrap(), [(a.to_bits(), b.to_bits(), true), (b.to_bits(), a.to_bits(), false), (a.to_bits(), a.to_bits(), true)]);
}
