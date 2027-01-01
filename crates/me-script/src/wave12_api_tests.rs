use super::*;
use crate::ScriptRuntimeComponent;
use crate::host_api::{HostBridge, entity_object};
use me_ecs::World;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct StubWave12Adapter {
    components: RefCell<Vec<(Entity, ScriptRuntimeComponent)>>,
    blackboard: RefCell<HashMap<(Entity, String), ScriptBlackboardValue>>,
    noise_events: RefCell<Vec<(Option<Entity>, [f32; 3], f32, f32, u32)>>,
    actions: RefCell<HashMap<Entity, Vec<ScriptBehaviorAction>>>,
    vehicle_inputs: RefCell<HashMap<Entity, ScriptVehicleInput>>,
    cloth_winds: RefCell<HashMap<Entity, ([f32; 3], Option<f32>)>>,
    soft_impulses: RefCell<Vec<(Entity, [f32; 3])>>,
}

impl StubWave12Adapter {
    fn grant_all(&self, entity: Entity) {
        let mut comps = self.components.borrow_mut();
        for component in [
            ScriptRuntimeComponent::BehaviorTreeAgent3D,
            ScriptRuntimeComponent::Vehicle3D,
            ScriptRuntimeComponent::Cloth3D,
            ScriptRuntimeComponent::SoftBody3D,
        ] {
            comps.push((entity, component));
        }
    }
}

impl crate::ScriptHostAdapter for StubWave12Adapter {
    fn has_runtime_component(
        &self,
        _world: &World,
        target: Entity,
        component: ScriptRuntimeComponent,
    ) -> bool {
        self.components.borrow().contains(&(target, component))
    }

    fn set_blackboard_value(
        &self,
        _world: &mut World,
        entity: Entity,
        key: &str,
        value: Option<ScriptBlackboardValue>,
    ) -> Result<bool, String> {
        let mut bb = self.blackboard.borrow_mut();
        match value {
            Some(v) => {
                bb.insert((entity, key.to_owned()), v);
            }
            None => {
                bb.remove(&(entity, key.to_owned()));
            }
        }
        Ok(true)
    }

    fn get_blackboard_value(
        &self,
        _world: &World,
        entity: Entity,
        key: &str,
    ) -> Option<ScriptBlackboardValue> {
        self.blackboard.borrow().get(&(entity, key.to_owned())).cloned()
    }

    fn get_perceived_target(
        &self,
        _world: &World,
        entity: Entity,
    ) -> Option<ScriptPerceivedTarget> {
        Some(ScriptPerceivedTarget {
            target: Some(entity),
            last_known_pos: [1.0, 2.0, 3.0],
            awareness: 0.75,
            visible: true,
            heard: false,
        })
    }

    fn emit_ai_noise(
        &self,
        _world: &mut World,
        source: Option<Entity>,
        position: [f32; 3],
        radius: f32,
        loudness: f32,
        team_id: u32,
    ) -> Result<bool, String> {
        self.noise_events
            .borrow_mut()
            .push((source, position, radius, loudness, team_id));
        Ok(true)
    }

    fn peek_behavior_actions(
        &self,
        _world: &World,
        entity: Entity,
    ) -> Vec<ScriptBehaviorAction> {
        self.actions.borrow().get(&entity).cloned().unwrap_or_default()
    }

    fn clear_behavior_actions(
        &self,
        _world: &mut World,
        entity: Entity,
    ) -> Result<(), String> {
        self.actions.borrow_mut().remove(&entity);
        Ok(())
    }

    fn set_vehicle_input(
        &self,
        _world: &mut World,
        entity: Entity,
        input: ScriptVehicleInput,
    ) -> Result<bool, String> {
        self.vehicle_inputs.borrow_mut().insert(entity, input);
        Ok(true)
    }

    fn get_vehicle_telemetry(
        &self,
        _world: &World,
        _entity: Entity,
    ) -> Option<ScriptVehicleTelemetry> {
        Some(ScriptVehicleTelemetry {
            speed_mps: 12.5,
            grounded_wheels: 4,
            wheel_count: 4,
        })
    }

    fn set_cloth_wind(
        &self,
        _world: &mut World,
        entity: Entity,
        wind: [f32; 3],
        turbulence: Option<f32>,
    ) -> Result<bool, String> {
        self.cloth_winds.borrow_mut().insert(entity, (wind, turbulence));
        Ok(true)
    }

    fn add_soft_body_impulse(
        &self,
        _world: &mut World,
        entity: Entity,
        impulse: [f32; 3],
    ) -> Result<bool, String> {
        self.soft_impulses.borrow_mut().push((entity, impulse));
        Ok(true)
    }
}

#[test]
fn wave12_handles_is_write_and_component_parsing() {
    let writes = [
        "setBlackboardValue",
        "emitAiNoise",
        "drainBehaviorActions",
        "setVehicleInput",
        "setClothWind",
        "addSoftBodyImpulse",
    ];
    let reads = [
        "getBlackboardValue",
        "getPerceivedTarget",
        "getVehicleTelemetry",
    ];
    for op in writes {
        assert!(handles(op), "{op} should be handled");
        assert!(is_write(op), "{op} should be a write");
    }
    for op in reads {
        assert!(handles(op), "{op} should be handled");
        assert!(!is_write(op), "{op} should be a read");
    }
    assert!(!handles("sampleTerrainHeight"));
    assert!(!handles("findPath3D"));

    for name in [
        "BehaviorTreeAgent3D",
        "AiPerception3D",
        "AiStimulusSource3D",
        "Vehicle3D",
        "Cloth3D",
        "SoftBody3D",
    ] {
        let parsed = ScriptRuntimeComponent::parse(name).expect(name);
        assert_eq!(parsed.as_str(), name);
    }
}

#[test]
fn wave12_quickjs_dispatch_stages_commits_and_guards() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let bare = world.spawn_empty().id();
    let adapter = StubWave12Adapter::default();
    adapter.grant_all(entity);
    adapter.blackboard.borrow_mut().insert(
        (entity, "score".into()),
        ScriptBlackboardValue::Number(99.0),
    );
    adapter.actions.borrow_mut().insert(
        entity,
        vec![ScriptBehaviorAction {
            name: "Attack".into(),
            payload: "target".into(),
        }],
    );

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(entity));
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("ent", entity_object(&ctx, entity).unwrap()).unwrap();
            ctx.globals().set("bare", entity_object(&ctx, bare).unwrap()).unwrap();
            assert!(ctx.eval::<bool, _>(r#"
                const ok1 = ME.setBlackboardValue(ent, 'alert', true);
                const ok2 = ME.setBlackboardValue(ent, 'score', 42.5);
                const ok3 = ME.setBlackboardValue(ent, 'state', 'chase');
                const ok4 = ME.setBlackboardValue(ent, 'pos', { x: 1, y: 2, z: 3 });
                const midScore = ME.getBlackboardValue(ent, 'score');
                const badKey = ME.setBlackboardValue(ent, 'x'.repeat(129), 1);
                const badNum = ME.setBlackboardValue(ent, 'nan', NaN);
                const missingComp = ME.setBlackboardValue(bare, 'k', 1) ||
                    ME.setVehicleInput(bare, { throttle: 0.5 }) ||
                    ME.setClothWind(bare, { x: 1, y: 0, z: 0 }) ||
                    ME.addSoftBodyImpulse(bare, { x: 1, y: 0, z: 0 });
                const badTurb = ME.setClothWind(ent, { x: 1, y: 0, z: 0 }, -0.1);
                const pos = ME.getBlackboardValue(ent, 'pos');
                const cleared = ME.setBlackboardValue(ent, 'score', null);
                const perceived = ME.getPerceivedTarget(ent);
                const noiseOk = ME.emitAiNoise({ x: 4, y: 5, z: 6 }, 15, 0.8, 2);
                const acts1 = ME.drainBehaviorActions(ent);
                const acts2 = ME.drainBehaviorActions(ent);
                const vehOk = ME.setVehicleInput(ent, { throttle: 0.7, handbrake: false });
                const tel = ME.getVehicleTelemetry(ent);
                const clothOk = ME.setClothWind(ent, { x: 2, y: 0, z: -1 }, 0.5);
                const softOk = ME.addSoftBodyImpulse(ent, { x: 0, y: 9, z: 0 });
                ok1 && ok2 && ok3 && ok4 && midScore === 42.5 &&
                    !badKey && !badNum && !missingComp && !badTurb && cleared &&
                    ME.getBlackboardValue(ent, 'alert') === true &&
                    ME.getBlackboardValue(ent, 'score') === null &&
                    ME.getBlackboardValue(ent, 'state') === 'chase' &&
                    pos.x === 1 && pos.y === 2 && pos.z === 3 &&
                    perceived.awareness === 0.75 && perceived.visible === true && perceived.heard === false &&
                    perceived.lastKnownPos.z === 3 &&
                    noiseOk &&
                    acts1.length === 1 && acts1[0].name === 'Attack' && acts1[0].payload === 'target' &&
                    acts2.length === 0 &&
                    vehOk && tel.speedMps === 12.5 && tel.groundedWheels === 4 && tel.wheelCount === 4 &&
                    clothOk && softOk
            "#).unwrap());
            bridge
        })
    });
    let invocation = host.finish();

    // Nothing has mutated the world before commit.
    assert_eq!(adapter.blackboard.borrow().get(&(entity, "score".into())), Some(&ScriptBlackboardValue::Number(99.0)));
    assert!(!adapter.blackboard.borrow().contains_key(&(entity, "alert".into())));
    assert!(adapter.noise_events.borrow().is_empty());
    assert_eq!(adapter.actions.borrow().get(&entity).map(Vec::len), Some(1));
    assert!(adapter.vehicle_inputs.borrow().is_empty());
    assert!(adapter.cloth_winds.borrow().is_empty());
    assert!(adapter.soft_impulses.borrow().is_empty());

    host.commit(invocation, &mut world, &adapter, None);

    assert_eq!(adapter.blackboard.borrow().get(&(entity, "alert".into())), Some(&ScriptBlackboardValue::Bool(true)));
    assert!(!adapter.blackboard.borrow().contains_key(&(entity, "score".into())));
    assert_eq!(adapter.noise_events.borrow().as_slice(), &[(Some(entity), [4.0, 5.0, 6.0], 15.0, 0.8, 2)]);
    assert!(adapter.actions.borrow().get(&entity).is_none());
    assert_eq!(
        adapter.vehicle_inputs.borrow().get(&entity),
        Some(&ScriptVehicleInput { throttle: Some(0.7), brake: None, steer: None, handbrake: Some(false) })
    );
    assert_eq!(adapter.cloth_winds.borrow().get(&entity), Some(&([2.0, 0.0, -1.0], Some(0.5))));
    assert_eq!(adapter.soft_impulses.borrow().as_slice(), &[(entity, [0.0, 9.0, 0.0])]);

    host.read_only_flag().set(true);
    host.begin(&mut world, &adapter, Some(entity));
    host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            assert!(ctx.eval::<bool, _>(r#"
                ME.getVehicleTelemetry(ent).wheelCount === 4 &&
                (() => { try { ME.setClothWind(ent, { x: 1, y: 0, z: 0 }); return false; } catch (e) { return e instanceof TypeError; } })()
            "#).unwrap());
        });
    });
    host.finish();
}

#[test]
fn wave12_throwing_callback_rolls_back_all_staged_writes() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let adapter = StubWave12Adapter::default();
    adapter.grant_all(entity);
    adapter.blackboard.borrow_mut().insert(
        (entity, "existing".into()),
        ScriptBlackboardValue::Number(10.0),
    );
    adapter.actions.borrow_mut().insert(
        entity,
        vec![ScriptBehaviorAction {
            name: "KeepMe".into(),
            payload: "payload".into(),
        }],
    );
    adapter.vehicle_inputs.borrow_mut().insert(
        entity,
        ScriptVehicleInput { throttle: Some(0.2), brake: None, steer: None, handbrake: None },
    );
    adapter.cloth_winds.borrow_mut().insert(entity, ([1.0, 0.0, 0.0], Some(0.1)));

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(entity));
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("ent", entity_object(&ctx, entity).unwrap()).unwrap();
            let err = ctx.eval::<(), _>(r#"
                ME.setBlackboardValue(ent, 'existing', 999);
                ME.setBlackboardValue(ent, 'newKey', 'dirty');
                ME.emitAiNoise({ x: 9, y: 9, z: 9 }, 20, 1, 3);
                const drained = ME.drainBehaviorActions(ent);
                if (drained.length !== 1 || drained[0].name !== 'KeepMe') {
                    throw new Error('unexpected actions');
                }
                ME.setVehicleInput(ent, { throttle: 1.0, handbrake: true });
                ME.setClothWind(ent, { x: 9, y: 9, z: 9 }, 5.0);
                ME.addSoftBodyImpulse(ent, { x: 3, y: 4, z: 5 });
                throw new Error('abort');
            "#);
            assert!(err.is_err());
            bridge
        })
    });
    let _aborted = host.finish();

    // All world state remains untouched after callback throws.
    assert_eq!(adapter.blackboard.borrow().get(&(entity, "existing".into())), Some(&ScriptBlackboardValue::Number(10.0)));
    assert!(!adapter.blackboard.borrow().contains_key(&(entity, "newKey".into())));
    assert!(adapter.noise_events.borrow().is_empty());
    assert_eq!(adapter.actions.borrow().get(&entity).map(Vec::len), Some(1));
    assert_eq!(adapter.actions.borrow().get(&entity).unwrap()[0].name, "KeepMe");
    assert_eq!(
        adapter.vehicle_inputs.borrow().get(&entity),
        Some(&ScriptVehicleInput { throttle: Some(0.2), brake: None, steer: None, handbrake: None })
    );
    assert_eq!(adapter.cloth_winds.borrow().get(&entity), Some(&([1.0, 0.0, 0.0], Some(0.1))));
    assert!(adapter.soft_impulses.borrow().is_empty());
}

#[test]
fn wave12_propagates_getter_exceptions_and_anonymous_noise_source() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let adapter = StubWave12Adapter::default();
    adapter.grant_all(entity);

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, None);
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("ent", entity_object(&ctx, entity).unwrap()).unwrap();
            let result: String = ctx.eval(r#"
                (() => {
                    const check = (name, fn, msg) => {
                        try {
                            fn();
                            return name + ': did not throw';
                        } catch (e) {
                            return (e && e.message === msg) ? '' : (name + ': got ' + (e && e.message));
                        }
                    };
                    const cases = [
                        check('bb-obj', () => ME.setBlackboardValue(ent, 'k', { get x() { throw new Error('boom-bb'); }, y: 0, z: 0 }), 'boom-bb'),
                        check('bb-arr', () => {
                            const arr = [1, 2, 3];
                            Object.defineProperty(arr, 1, { get() { throw new Error('boom-arr'); } });
                            ME.setBlackboardValue(ent, 'k', arr);
                        }, 'boom-arr'),
                        check('noise-obj', () => ME.emitAiNoise({ get x() { throw new Error('boom-noise'); }, y: 0, z: 0 }, 5, 1), 'boom-noise'),
                        check('noise-arr', () => {
                            const arr = [1, 2, 3];
                            Object.defineProperty(arr, 2, { get() { throw new Error('boom-noise-arr'); } });
                            ME.emitAiNoise(arr, 5, 1);
                        }, 'boom-noise-arr'),
                        check('veh', () => ME.setVehicleInput(ent, { get throttle() { throw new Error('boom-veh'); } }), 'boom-veh'),
                        check('cloth', () => ME.setClothWind(ent, { get x() { throw new Error('boom-cloth'); }, y: 0, z: 0 }), 'boom-cloth'),
                        check('soft', () => ME.addSoftBodyImpulse(ent, { get y() { throw new Error('boom-soft'); }, x: 0, z: 0 }), 'boom-soft'),
                        check('target', () => ME.getBlackboardValue({ get lo() { throw new Error('boom-target'); }, hi: 0 }, 'k'), 'boom-target'),
                    ].filter(Boolean);
                    if (cases.length > 0) return cases.join('; ');
                    return ME.emitAiNoise([1, 2, 3], 8, 0.5, 4) ? 'ok' : 'emit-failed';
                })()
            "#).unwrap();
            assert_eq!(result, "ok");
            bridge
        })
    });
    let invocation = host.finish();
    host.commit(invocation, &mut world, &adapter, None);

    assert_eq!(
        adapter.noise_events.borrow().as_slice(),
        &[(None, [1.0, 2.0, 3.0], 8.0, 0.5, 4)]
    );
}
