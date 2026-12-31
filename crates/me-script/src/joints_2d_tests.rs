use super::*;

#[path = "joints_2d_write_tests.rs"]
mod native_writes;

#[derive(Component)]
struct JointScene(u64);

#[derive(Component)]
struct Joints(ScriptFixedJoint2D, ScriptHingeJoint2D);

impl Default for Joints {
    fn default() -> Self {
        let joint = ScriptFixedJoint2D {
            enabled: true, connected_entity: None, collide_connected: true, auto_configure: false,
            local_anchor_a: [1.0, 2.0], local_anchor_b: [3.0, 4.0], reference_angle_deg: 15.0, is_active: false,
        };
        Self(joint, ScriptHingeJoint2D {
            joint: ScriptFixedJoint2D { is_active: true, ..joint },
            use_limits: false, min_angle_deg: -45.0, max_angle_deg: 45.0,
            use_motor: false, motor_speed_deg: 0.0, max_torque: 1000.0,
            current_angle_deg: Some(-12.0), current_speed_deg: Some(40.0),
        })
    }
}

struct JointAdapter;

impl ScriptHostAdapter for JointAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }
    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> { TestAdapter.entity_stable_id(world, entity) }
    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.get_text(world, entity) }
    fn set_text(&self, world: &mut World, entity: Entity, value: String) { TestAdapter.set_text(world, entity, value); }
    fn runtime_scene_owner(&self, world: &World, entity: Option<Entity>) -> Option<u64> { Some(world.get::<JointScene>(entity?).map_or(1, |scene| scene.0)) }
    fn get_fixed_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptFixedJoint2D> { Some(world.get::<Joints>(entity)?.0) }
    fn get_hinge_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptHingeJoint2D> { Some(world.get::<Joints>(entity)?.1) }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        let Some(mut joints) = world.get_mut::<Joints>(entity) else { return; };
        match command {
            ScriptRuntimeCommand::FixedJointEnabled(enabled) => joints.0.enabled = enabled,
            ScriptRuntimeCommand::FixedJointConnectedBody(body) => {
                joints.0.connected_entity = body.map(|(body, stable_id)| {
                    assert_eq!(stable_id, 42);
                    body
                });
            }
            ScriptRuntimeCommand::HingeJointEnabled(enabled) => joints.1.joint.enabled = enabled,
            ScriptRuntimeCommand::JointBody2D { fixed, body } => {
                let joint = if fixed { &mut joints.0 } else { &mut joints.1.joint };
                joint.connected_entity = body.map(|(body, id)| {
                    assert_eq!(id, 42);
                    body
                });
            }
            ScriptRuntimeCommand::JointCollision2D { fixed, collide } => {
                let joint = if fixed { &mut joints.0 } else { &mut joints.1.joint };
                joint.collide_connected = collide;
            }
            ScriptRuntimeCommand::HingeJointLimits { enabled, min_deg, max_deg } => {
                joints.1.use_limits = enabled;
                joints.1.min_angle_deg = min_deg;
                joints.1.max_angle_deg = max_deg;
            }
            ScriptRuntimeCommand::HingeJointMotor { enabled, speed_deg, max_torque } => {
                joints.1.use_motor = enabled;
                joints.1.motor_speed_deg = speed_deg;
                joints.1.max_torque = max_torque;
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn joint_2d_ctx_and_me_read_committed_readonly_state_and_write_defaults() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        let stale;
        globalThis.remember = (lo, hi) => { stale = {lo, hi}; };
        globalThis.changeJoints = () => {
            const fixed = ME.getFixedJoint2D();
            const hinge = ME.getHingeJoint2D();
            const body = ME.findEntityByName("body");
            if (!fixed.enabled || fixed.connectedEntity !== null || fixed.isActive) throw Error("initial fixed state");
            if (!fixed.collideConnected || fixed.autoConfigure || fixed.referenceAngleDeg !== 15 ||
                fixed.localAnchorA.join() !== "1,2" || fixed.localAnchorB.join() !== "3,4") throw Error("fixed fields");
            if (!hinge.isActive || hinge.currentAngleDeg !== -12 || hinge.currentSpeedDeg !== 40) throw Error("live telemetry");
            const inactive = ME.getHingeJoint2D(ME.findEntityByName("inactive"));
            if (inactive.isActive || inactive.currentAngleDeg !== null || inactive.currentSpeedDeg !== null) throw Error("inactive telemetry");
            if (!Object.isFrozen(fixed) || !Object.isFrozen(hinge) ||
                !Object.isFrozen(fixed.localAnchorA) || !Object.isFrozen(hinge.localAnchorB)) throw Error("mutable view");
            for (const target of [null, stale, body]) {
                if (ME.getFixedJoint2D(target) !== null || ME.getHingeJoint2D(target) !== null) throw Error("missing joint");
                ME.setFixedJointEnabled(target, true);
                ME.setHingeJointEnabled(target, false);
            }
            ME.setFixedJointEnabled(0);
            ME.setFixedJointConnectedBody(body);
            ME.setFixedJointConnectedBody(stale);
            ME.setHingeJointLimits({ enabled: true, minDeg: -20, maxDeg: 30 });
            if (!ME.getFixedJoint2D().enabled || ME.getHingeJoint2D().useLimits) throw Error("uncommitted read");
        };
    "#);
    project.write("assets/joints.js", r#"
        export default {
            onCanvasClick(ctx) {
                const body = ctx.findEntityByName("body");
                const fixed = ctx.getFixedJoint2D();
                const hinge = ctx.getHingeJoint2D(ctx.entity);
                if (fixed.enabled || fixed.connectedEntity?.lo !== body.lo || fixed.connectedEntity?.hi !== body.hi ||
                    !Object.isFrozen(fixed.connectedEntity)) throw Error("fixed commit");
                if (!hinge.enabled || !hinge.useLimits || hinge.minAngleDeg !== -20 || hinge.maxAngleDeg !== 30 ||
                    hinge.useMotor || hinge.motorSpeedDeg !== 0 || hinge.maxTorque !== 1000) throw Error("hinge commit");
                ctx.setFixedJointConnectedBody(ctx.entity, null);
                ctx.setHingeJointEnabled("");
                ctx.setHingeJointMotor(ctx.entity, { enabled: true, speedDeg: -60, maxTorque: 0 });
                ctx.setText("checked");
            },
        };
    "#);
    let mut app = app();
    let target = app.world.spawn((TestScene::new("joints", 1), Joints::default(), ScriptComponents::from_slots(vec![slot(1, "assets/joints.js")], 2))).id();
    app.world.spawn(TestScene::new("body", 42));
    let mut inactive = Joints::default();
    inactive.1.joint.is_active = false;
    inactive.1.current_angle_deg = None;
    inactive.1.current_speed_deg = None;
    app.world.spawn((TestScene::new("inactive", 43), inactive));
    let stale = app.world.spawn((TestScene::new("stale", 2), Joints::default())).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(JointAdapter)).unwrap();
    call_canvas_global_callback(&mut app.world, stale, "remember", 1).unwrap();
    assert!(app.world.despawn(stale));
    dispatch_canvas_click(&mut app.world, target, 1, Some("changeJoints")).unwrap();
    assert_eq!(app.world.get::<TestScene>(target).unwrap().text, "checked");
    let joints = app.world.get::<Joints>(target).unwrap();
    assert!(!joints.0.enabled);
    assert!(joints.0.connected_entity.is_none());
    assert!(!joints.1.joint.enabled);
    assert!(joints.1.use_limits);
    assert!(joints.1.use_motor);
    assert_eq!((joints.1.motor_speed_deg, joints.1.max_torque), (-60.0, 0.0));
}

#[test]
fn joint_2d_validation_exceptions_and_timeout_rollback_entire_callback() {
    let project = Project::new();
    let invalid = r#"
        const cases = [
            [() => ctx.setFixedJointConnectedBody(ctx.entity), "self-connected joint"],
            [() => ME.setHingeJointLimits({minDeg: NaN, maxDeg: 20}), "invalid hinge limits"],
            [() => ctx.setHingeJointLimits({minDeg: 0, maxDeg: Infinity}), "invalid hinge limits"],
            [() => ctx.setHingeJointLimits({minDeg: 1 + Number.EPSILON, maxDeg: 1}), "invalid hinge limits"],
            [() => ctx.setHingeJointLimits({minDeg: "0", maxDeg: 1}), "invalid hinge limits"],
            [() => ctx.setHingeJointMotor({speedDeg: 0, maxTorque: -Number.MIN_VALUE}), "invalid hinge motor"],
            [() => ctx.setHingeJointMotor({speedDeg: 0, maxTorque: Infinity}), "invalid hinge motor"],
            [() => ctx.setHingeJointMotor({speedDeg: 1e100, maxTorque: 1}), "invalid hinge motor"],
        ];
        for (const [call, message] of cases) {
            let error;
            try { call(); } catch (caught) { error = caught; }
            if (!(error instanceof RangeError) || error.message !== message) throw Error("wrong validation: " + error);
        }
        ctx.log.info("validated");
    "#;
    let mut app = app();
    app.world.spawn(TestScene::new("body", 42));
    let mut actors = Vec::new();
    for (name, failure, expected) in [
        ("invalid", invalid, ScriptFaultKind::RuntimeException),
        ("throw", "throw Error('joint callback failed');", ScriptFaultKind::RuntimeException),
        ("timeout", "while (true) {}", ScriptFaultKind::ExecutionTimeout),
    ] {
        let path = format!("assets/{name}.js");
        project.write(&path, &format!(r#"
            export default {{ onCanvasClick(ctx) {{
                ctx.setText("must roll back");
                ctx.setFixedJointEnabled(false);
                ctx.setFixedJointConnectedBody(ctx.findEntityByName("body"));
                ME.setHingeJointEnabled(false);
                ctx.setHingeJointLimits({{enabled: true, minDeg: -20, maxDeg: 30}});
                ctx.setHingeJointMotor({{enabled: true, speedDeg: 20, maxTorque: 10}});
                {failure}
            }} }};
        "#));
        let entity = app.world.spawn((TestScene::new(name, 1), Joints::default(), ScriptComponents::from_slots(vec![slot(1, &path)], 2))).id();
        actors.push((entity, expected));
    }
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(JointAdapter)).unwrap();
    for (entity, expected) in actors {
        dispatch_canvas_click(&mut app.world, entity, 1, None).unwrap();
        let host = app.world.non_send::<ScriptHost>();
        assert_eq!(host.slot_status(entity, 1).unwrap().fault.as_ref().unwrap().kind, expected);
        let joints = app.world.get::<Joints>(entity).unwrap();
        assert!(joints.0.enabled && joints.1.joint.enabled);
        assert!(joints.0.connected_entity.is_none());
        assert!(!joints.1.use_limits && !joints.1.use_motor);
        assert_eq!((joints.1.min_angle_deg, joints.1.max_angle_deg), (-45.0, 45.0));
        assert_eq!((joints.1.motor_speed_deg, joints.1.max_torque), (0.0, 1000.0));
        assert!(app.world.get::<TestScene>(entity).unwrap().text.is_empty());
    }
    let trace = trace(&mut app.world);
    assert!(trace.iter().any(|message| message == "validated"), "{trace:?}");
    assert!(trace.iter().any(|message| message.contains("invalid host write")), "{trace:?}");
}
