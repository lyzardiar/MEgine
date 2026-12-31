use super::*;
use crate::{ScriptFixedJoint3D, ScriptHingeJoint3D, ScriptJoint3DCommand, ScriptJoint3DState};

#[derive(Component)]
struct Joints3D(ScriptFixedJoint3D, ScriptHingeJoint3D);

impl Default for Joints3D {
    fn default() -> Self {
        let joint = ScriptJoint3DState { enabled: true, connected_entity: None, collide_connected: false,
            auto_configure: true, local_anchor_a: [1.0, 2.0, 3.0], local_anchor_b: [0.0; 3], is_active: true };
        Self(ScriptFixedJoint3D { joint, reference_rotation: [0.0, 0.0, 0.0, 1.0] },
            ScriptHingeJoint3D { joint, local_axis_a: [1.0, 0.0, 0.0], local_axis_b: [1.0, 0.0, 0.0],
                reference_angle_deg: 5.0, use_limits: false, min_angle_deg: -45.0, max_angle_deg: 45.0,
                use_motor: false, motor_speed_deg: 0.0, max_torque: 1000.0,
                current_angle_deg: Some(-12.0), current_speed_deg: Some(40.0) })
    }
}

struct Joint3DAdapter;
impl ScriptHostAdapter for Joint3DAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }
    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> { TestAdapter.entity_stable_id(world, entity) }
    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.get_text(world, entity) }
    fn set_text(&self, world: &mut World, entity: Entity, text: String) { TestAdapter.set_text(world, entity, text); }
    fn get_fixed_joint_3d(&self, world: &World, entity: Entity) -> Option<ScriptFixedJoint3D> { Some(world.get::<Joints3D>(entity)?.0) }
    fn get_hinge_joint_3d(&self, world: &World, entity: Entity) -> Option<ScriptHingeJoint3D> { Some(world.get::<Joints3D>(entity)?.1) }
    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        use ScriptJoint3DCommand::*;
        let ScriptRuntimeCommand::Joint3D(command) = command else { return; };
        let Some(mut joints) = world.get_mut::<Joints3D>(entity) else { return; };
        match command {
            FixedEnabled(value) => joints.0.joint.enabled = value,
            FixedBody(body) => joints.0.joint.connected_entity = body.map(|(body, _)| body),
            FixedCollideConnected(value) => joints.0.joint.collide_connected = value,
            HingeEnabled(value) => joints.1.joint.enabled = value,
            HingeBody(body) => joints.1.joint.connected_entity = body.map(|(body, _)| body),
            HingeCollideConnected(value) => joints.1.joint.collide_connected = value,
            HingeLimits { enabled, min_deg, max_deg } => {
                (joints.1.use_limits, joints.1.min_angle_deg, joints.1.max_angle_deg) = (enabled, min_deg, max_deg);
            }
            HingeMotor { enabled, speed_deg, max_torque } => {
                (joints.1.use_motor, joints.1.motor_speed_deg, joints.1.max_torque) = (enabled, speed_deg, max_torque);
            }
            _ => {}
        }
    }
}

#[test]
fn joint_3d_ctx_and_me_read_and_commit_native_joint_values() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.editJoints = () => {
            const fixed = ME.getFixedJoint3D(), hinge = ME.getHingeJoint3D();
            const body = ME.findEntityByName("pivot");
            if (fixed.localAnchorA.join() !== "1,2,3" || fixed.referenceRotation.join() !== "0,0,0,1" ||
                !Object.isFrozen(fixed) || !Object.isFrozen(fixed.referenceRotation)) throw Error("fixed view");
            if (!hinge.isActive || hinge.currentAngleDeg !== -12 || hinge.currentSpeedDeg !== 40 ||
                !Object.isFrozen(hinge.localAxisA) || ME.getFixedJoint3D(body) !== null) throw Error("hinge view");
            ME.setFixedJoint3DEnabled(false);
            ME.setFixedJoint3DConnectedBody(body);
            ME.setFixedJoint3DCollideConnected(true);
            ME.setHingeJoint3DEnabled(false);
            ME.setHingeJoint3DConnectedBody(body);
            ME.setHingeJoint3DCollideConnected(true);
            ME.setHingeJoint3DLimits({enabled: true, minDeg: -180, maxDeg: 180});
            ME.setHingeJoint3DMotor({enabled: true, speedDeg: -120, maxTorque: 0});
            if (!ME.getFixedJoint3D().enabled) throw Error("read uncommitted command");
        };
    "#);
    project.write("assets/3d.js", r#"
        export default { onCanvasClick(ctx) {
            const fixed = ctx.getFixedJoint3D(), hinge = ctx.getHingeJoint3D(ctx.entity);
            if (fixed.enabled || !fixed.collideConnected || fixed.connectedEntity === null ||
                !Object.isFrozen(fixed.connectedEntity)) throw Error("fixed commit");
            if (hinge.enabled || !hinge.collideConnected || hinge.connectedEntity === null ||
                !hinge.useLimits || hinge.minAngleDeg !== -180 || hinge.maxAngleDeg !== 180 ||
                !hinge.useMotor || hinge.motorSpeedDeg !== -120 || hinge.maxTorque !== 0) throw Error("hinge commit");
            ctx.setHingeJoint3DConnectedBody(ctx.entity, null);
            ctx.setText("checked");
        } };
    "#);
    let mut app = app();
    let pivot = app.world.spawn((TestScene::new("pivot", 42), me_ecs::LocalTransform::default())).id();
    let actor = app.world.spawn((TestScene::new("joint", 1), me_ecs::LocalTransform::default(), Joints3D::default(), ScriptComponents::from_slots(vec![slot(1, "assets/3d.js")], 2))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(Joint3DAdapter)).unwrap();
    dispatch_canvas_click(&mut app.world, actor, 1, Some("editJoints")).unwrap();
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "checked");
    let joints = app.world.get::<Joints3D>(actor).unwrap();
    assert_eq!(joints.0.joint.connected_entity, Some(pivot));
    assert_eq!(joints.1.joint.connected_entity, None);
}

#[test]
fn joint_3d_range_error_rolls_back_only_the_invalid_slot() {
    let project = Project::new();
    project.write("assets/invalid.js", r#"
        export default { onCanvasClick(ctx) {
            ctx.setText("rolled back");
            ctx.setFixedJoint3DEnabled(false);
            for (const edit of [
                () => ctx.setFixedJoint3DConnectedBody(ctx.entity),
                () => ME.setHingeJoint3DConnectedBody(ctx.entity),
                () => ctx.setHingeJoint3DLimits({enabled: true, minDeg: 20, maxDeg: 10}),
                () => ctx.setHingeJoint3DLimits({enabled: true, minDeg: -181, maxDeg: 10}),
                () => ctx.setHingeJoint3DLimits({enabled: true, minDeg: NaN, maxDeg: 10}),
                () => ctx.setHingeJoint3DMotor({enabled: true, speedDeg: 1e100, maxTorque: 3}),
                () => ctx.setHingeJoint3DMotor({enabled: true, speedDeg: 3, maxTorque: -Number.MIN_VALUE}),
                () => ctx.setHingeJoint3DEnabled(1),
            ]) {
                let error;
                try { edit(); } catch (caught) { error = caught; }
                if (!(error instanceof RangeError)) throw Error("expected RangeError: " + error);
            }
            ctx.log.info("validated 3D joint ranges");
        } };
    "#);
    project.write("assets/valid.js", r#"
        export default { onCanvasClick(ctx) {
            if (!ctx.getFixedJoint3D().enabled) throw Error("neighbor slot leaked");
            ctx.setHingeJoint3DCollideConnected(true);
            ctx.setText("valid slot committed");
        } };
    "#);
    let mut app = app();
    let actor = app.world.spawn((TestScene::new("joint", 1), Joints3D::default(),
        ScriptComponents::from_slots(vec![slot(1, "assets/invalid.js"), slot(2, "assets/valid.js")], 3))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(Joint3DAdapter)).unwrap();
    let _ = dispatch_canvas_click(&mut app.world, actor, 1, None);
    assert!(logs(&mut app.world).iter().any(|log| log.message == "validated 3D joint ranges"));
    assert!(app.world.non_send::<ScriptHost>().slot_status(actor, 1).unwrap().fault.is_some());
    assert!(app.world.get::<Joints3D>(actor).unwrap().0.joint.enabled);
    assert_ne!(app.world.get::<TestScene>(actor).unwrap().text, "rolled back");
    dispatch_canvas_click(&mut app.world, actor, 2, None).unwrap();
    assert!(app.world.get::<Joints3D>(actor).unwrap().1.joint.collide_connected);
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "valid slot committed");
}
