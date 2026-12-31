use crate::{NoScriptHostAdapter, ScriptCapsuleAxis3D, ScriptCharacterMovement3D, ScriptHostAdapter, ScriptOverlapHit3D, ScriptQueryShape3D,
    ScriptRagdollBone, ScriptRuntimeCommand, ScriptShapeCastHit3D, ScriptShapeQuery3D, web_value, web_vm::WebJsVm};
use js_sys::Function;
use me_ecs::{Component, Entity, LocalTransform, World};
use std::cell::RefCell;
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};

#[derive(Component)]
struct Movement([f32; 3]);

struct Adapter {
    sensor: Entity,
    stale: Entity,
    ragdoll: RefCell<Vec<(Entity, ScriptRuntimeCommand)>>,
}

impl ScriptHostAdapter for Adapter {
    fn shape_cast_3d(&self, _: &World, query: ScriptShapeQuery3D, direction: [f32; 3], max_distance: f32) -> Option<ScriptShapeCastHit3D> {
        assert_eq!(query.shape, ScriptQueryShape3D::Capsule { half_height: 0.0, radius: 0.5, axis: ScriptCapsuleAxis3D::Z });
        assert_eq!(query.origin, [1.0, 2.0, 3.0]);
        assert_eq!(query.rotation, [0.0, 0.0, 0.0, 2.0]);
        assert_eq!((query.layer_mask, query.include_sensors, query.include_solids), (0x8000_0000, true, false));
        assert!(query.exclude_entity.is_some());
        assert_eq!((direction, max_distance), ([1.0, 0.0, 0.0], 2.0));
        Some(ScriptShapeCastHit3D { entity: self.sensor, distance: 1.0, center: [2.0, 2.0, 3.0], point: [2.5, 2.0, 3.0], normal: [-1.0, 0.0, 0.0], is_sensor: true })
    }

    fn overlap_shape_3d(&self, _: &World, query: ScriptShapeQuery3D) -> Vec<ScriptOverlapHit3D> {
        assert_eq!(query.shape, ScriptQueryShape3D::Box { half_extents: [0.5, 1.0, 2.0] });
        assert_eq!((query.layer_mask, query.include_sensors, query.include_solids, query.exclude_entity), (u32::MAX, false, true, None));
        vec![ScriptOverlapHit3D { entity: self.sensor, is_sensor: false }, ScriptOverlapHit3D { entity: self.stale, is_sensor: false }]
    }

    fn has_character_controller_3d(&self, _: &World, entity: Entity) -> bool { entity != self.sensor }

    fn get_character_movement_3d(&self, world: &World, entity: Entity) -> Option<ScriptCharacterMovement3D> {
        let translation = world.get::<Movement>(entity)?.0;
        Some(ScriptCharacterMovement3D { translation, grounded: true, sliding_down_slope: false })
    }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        use ScriptRuntimeCommand::*;
        match command {
            MoveCharacter3D(displacement) => { world.entity_mut(entity).insert(Movement(displacement)); }
            EnableRagdoll3D | DisableRagdoll3D { .. } | ApplyRagdollImpulse3D { .. } => self.ragdoll.borrow_mut().push((entity, command)),
            _ => panic!("unexpected command"),
        }
    }
}

#[wasm_bindgen]
pub fn run_physics_3d_web_bridge() -> Result<(), JsValue> {
    let mut world = World::new();
    let owner = world.spawn(LocalTransform::IDENTITY).id();
    let sensor = world.spawn_empty().id();
    let stale = world.spawn_empty().id();
    assert!(world.despawn(stale));
    let adapter = Adapter { sensor, stale, ragdoll: RefCell::default() };
    let mut vm = WebJsVm::new().map_err(|error| JsValue::from_str(&error.to_string()))?;
    let invoke = |vm: &mut WebJsVm, world: &mut World, adapter: &dyn ScriptHostAdapter, source: &str| {
        let host = &mut vm.script.host;
        let token = host.begin(world, adapter, Some(owner));
        let result = host.with_raycast(world, adapter, || {
            let ctx = vm.context.call4(&JsValue::UNDEFINED, &token.into(), &web_value::entity(owner), &1.into(), &JsValue::NULL)?;
            let script: Function = js_sys::eval(source)?.dyn_into()?;
            script.call3(&JsValue::UNDEFINED, &ctx, &vm.global_api, &web_value::entity(sensor))
        });
        result.map(|_| host.finish())
    };
    let empty = invoke(&mut vm, &mut world, &NoScriptHostAdapter, r#"((ctx) => {
        const shape = {kind:'sphere', radius:1};
        if (ctx.shapeCast3D(shape,[0,0,0],[0,0,0,1],[1,0,0],1) !== null ||
            ctx.overlapShape3D(shape,[0,0,0],[0,0,0,1]).length !== 0 ||
            ctx.hasCharacterController3D() !== false || ctx.getCharacterMovement3D() !== null) throw Error('missing physics must return empty results');
    })"#)?;
    assert_eq!(empty.operation_count(), 0);
    let invocation = invoke(&mut vm, &mut world, &adapter, r#"((ctx, ME, sensor) => {
        if (!ctx.hasCharacterController3D() || ME.hasCharacterController3D(sensor)) throw Error('wrong character component lookup');
        if (!ctx.hasNativeComponent(ctx.entity, 'CharacterController3D') || ME.hasNativeComponent(sensor, 'CharacterController3D') ||
            ctx.hasNativeComponent(ctx.entity, 'Text') || ME.hasNativeComponent(null, 'CharacterController3D') ||
            ME.hasNativeComponent({...ctx.entity, __meWorld: 'foreign'}, 'CharacterController3D')) throw Error('wrong native component lookup');
        const origin = [1,2,3], rotation = [0,0,0,2], box = {kind:'box', halfExtents:[.5,1,2]};
        const cast = (shape, direction = [4,0,0], distance = 2, options = {layerMask:0x80000000, includeSensors:true, includeSolids:false, excludeSelf:true}) =>
            ctx.shapeCast3D(shape, origin, rotation, direction, distance, options);
        const capsule = {kind:'capsule', halfHeight:0, radius:.5, axis:'z'};
        const same = (a,b) => a.lo === b.lo && a.hi === b.hi;
        const hit = cast(capsule);
        if (!hit?.isSensor || !same(hit.entity,sensor) || hit.distance !== 1 || hit.center.join() !== '2,2,3' ||
            hit.point.join() !== '2.5,2,3' || hit.normal.join() !== '-1,0,0' ||
            ![hit,hit.entity,hit.center,hit.point,hit.normal].every(Object.isFrozen)) throw Error('invalid shape cast payload');
        const hits = ctx.overlapShape3D(box, origin, rotation);
        if (hits.length !== 1 || hits[0].isSensor || !same(hits[0].entity,sensor) ||
            ![hits,hits[0],hits[0].entity].every(Object.isFrozen)) throw Error('invalid overlap payload');
        const rejects = (errorType, run) => {
            try { run(); } catch (error) { if (error instanceof errorType) return; throw error; }
            throw Error('invalid query accepted');
        };
        rejects(RangeError, () => cast({...capsule, radius:1e-80}));
        rejects(RangeError, () => cast({...capsule, halfHeight:-1e-80}));
        rejects(TypeError, () => cast({...capsule, axis:'w'}));
        rejects(RangeError, () => cast(capsule, [0,0,0]));
        rejects(RangeError, () => cast(capsule, [4,0,0], Infinity));
        rejects(RangeError, () => cast(capsule, [4,0,0], 2, {layerMask:1.5}));
        rejects(TypeError, () => cast(capsule, [4,0,0], 2, {excludeSelf:true, excludeEntity:sensor}));
        rejects(RangeError, () => ctx.overlapShape3D(box, origin, [0,0,0,0]));
        const displacement = [1,2,3];
        displacement[Symbol.iterator] = function* () { yield Infinity; };
        ctx.moveCharacter3D(displacement);
        ME.moveCharacter3D(ctx.entity, [3,2,1]);
        if (ctx.getCharacterMovement3D() !== null) throw Error('movement escaped staging');
    })"#)?;
    assert_eq!(invocation.invalid(), None);
    assert_eq!(invocation.operation_count(), 2);
    vm.script.host.commit(invocation, &mut world, &adapter, None);
    let invalid = invoke(&mut vm, &mut world, &adapter, r#"((ctx) => {
        const movement = ctx.getCharacterMovement3D();
        if (movement?.translation.join() !== '3,2,1' || !movement.grounded || movement.slidingDownSlope ||
            !Object.isFrozen(movement) || !Object.isFrozen(movement.translation)) throw Error('invalid character movement payload');
        try { ctx.moveCharacter3D([1,2,Infinity]); } catch (error) {
            if (error instanceof RangeError && error.message === 'non-finite character displacement') return;
            throw error;
        }
        throw Error('invalid movement accepted');
    })"#)?;
    assert_eq!(invalid.invalid(), Some("invalid host write in moveCharacter3D"));
    assert_eq!(invalid.operation_count(), 0);

    let ragdoll = invoke(&mut vm, &mut world, &adapter, r#"((ctx, ME, sensor) => {
        ctx.enableRagdoll();
        ME.enableRagdoll(sensor);
        const impulse = [1,2,3];
        impulse[Symbol.iterator] = function* () { yield Infinity; };
        ctx.applyRagdollImpulse('hip', impulse);
        ME.applyRagdollImpulse(sensor, 2, [3,2,1], [4,5,6]);
        ctx.disableRagdoll();
        ME.disableRagdoll(sensor, .25);
    })"#)?;
    assert_eq!(ragdoll.invalid(), None);
    assert_eq!(ragdoll.operation_count(), 6);
    assert!(adapter.ragdoll.borrow().is_empty());
    vm.script.host.commit(ragdoll, &mut world, &adapter, None);
    use ScriptRuntimeCommand::*;
    let applied = adapter.ragdoll.borrow();
    assert_eq!(applied.len(), 6);
    assert!(matches!(&applied[0], (target, EnableRagdoll3D) if *target == owner));
    assert!(matches!(&applied[1], (target, EnableRagdoll3D) if *target == sensor));
    assert!(matches!(&applied[2], (target, ApplyRagdollImpulse3D { bone: ScriptRagdollBone::Name(name), impulse, world_point: None })
        if *target == owner && name == "hip" && *impulse == [1.0, 2.0, 3.0]));
    assert!(matches!(&applied[3], (target, ApplyRagdollImpulse3D { bone: ScriptRagdollBone::Index(2), impulse, world_point: Some(point) })
        if *target == sensor && *impulse == [3.0, 2.0, 1.0] && *point == [4.0, 5.0, 6.0]));
    assert!(matches!(&applied[4], (target, DisableRagdoll3D { blend_duration: None }) if *target == owner));
    assert!(matches!(&applied[5], (target, DisableRagdoll3D { blend_duration: Some(0.25) }) if *target == sensor));

    for (operation, args) in [
        ("disableRagdoll", "-1e-80"),
        ("disableRagdoll", "1e40"),
        ("applyRagdollImpulse", "2.5, [1,2,3]"),
        ("applyRagdollImpulse", "4294967296, [1,2,3]"),
        ("applyRagdollImpulse", "'hip', [1,2,Infinity]"),
        ("applyRagdollImpulse", "'hip', [1,2,3], [1,2]"),
    ] {
        let source = format!("((ctx, ME) => {{ try {{ ME.{operation}(null, {args}); }} catch (error) {{ if (error instanceof RangeError) return; throw error; }} throw Error('invalid ragdoll write accepted'); }})");
        let invocation = invoke(&mut vm, &mut world, &adapter, &source)?;
        assert_eq!(invocation.invalid(), Some(format!("invalid host write in {operation}").as_str()));
        assert_eq!(invocation.operation_count(), 0);
    }
    Ok(())
}
