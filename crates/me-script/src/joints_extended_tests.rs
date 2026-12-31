use super::*;
use crate::{
    ScriptAnimatorState3D, ScriptConfigurableAxis3D, ScriptConfigurableJoint3D,
    ScriptDistanceJoint2D, ScriptDistanceJoint3D, ScriptJoint2DExtendedCommand,
    ScriptJoint3DCommand, ScriptJoint3DState, ScriptJointDrive3D, ScriptJointMotion3D,
    ScriptJointSpringModel, ScriptPrismaticJoint2D, ScriptPrismaticJoint3D,
    ScriptSpringJoint2D, ScriptSpringJoint3D,
};

#[derive(Component)]
struct ExtendedJoints {
    dist2: ScriptDistanceJoint2D,
    spring2: ScriptSpringJoint2D,
    prism2: ScriptPrismaticJoint2D,
    dist3: ScriptDistanceJoint3D,
    spring3: ScriptSpringJoint3D,
    prism3: ScriptPrismaticJoint3D,
    cfg3: ScriptConfigurableJoint3D,
    anim: ScriptAnimatorState3D,
    foot_ik: Option<f32>,
    rig_weights: Vec<(usize, f32)>,
}

impl Default for ExtendedJoints {
    fn default() -> Self {
        let joint3 = ScriptJoint3DState {
            enabled: true,
            connected_entity: None,
            collide_connected: false,
            auto_configure: true,
            local_anchor_a: [1.0, 2.0, 3.0],
            local_anchor_b: [0.0; 3],
            is_active: true,
        };
        let drive = ScriptJointDrive3D {
            stiffness: 10.0,
            damping: 2.0,
            max_force: 100.0,
            model: ScriptJointSpringModel::ForceBased,
        };
        Self {
            dist2: ScriptDistanceJoint2D {
                enabled: true,
                connected_entity: None,
                collide_connected: false,
                auto_configure_connected_anchor: true,
                local_anchor_a: [1.0, 2.0],
                local_anchor_b: [0.0; 2],
                auto_configure_distance: true,
                distance: 5.0,
                max_distance_only: false,
                current_distance: Some(4.5),
                is_active: true,
            },
            spring2: ScriptSpringJoint2D {
                enabled: true,
                connected_entity: None,
                collide_connected: false,
                auto_configure_connected_anchor: true,
                local_anchor_a: [0.5, 1.5],
                local_anchor_b: [0.0; 2],
                auto_configure_distance: false,
                rest_length: 3.0,
                stiffness: 50.0,
                damping: 5.0,
                spring_model: ScriptJointSpringModel::ForceBased,
                current_distance: Some(3.25),
                is_active: true,
            },
            prism2: ScriptPrismaticJoint2D {
                enabled: true,
                connected_entity: None,
                collide_connected: false,
                auto_configure_connected_anchor: true,
                local_anchor_a: [0.0; 2],
                local_anchor_b: [0.0; 2],
                local_axis_a: [1.0, 0.0],
                local_axis_b: [1.0, 0.0],
                reference_angle_deg: 0.0,
                use_limits: false,
                min_distance: -2.0,
                max_distance: 2.0,
                use_motor: false,
                motor_speed: 0.0,
                max_force: 25.0,
                current_position: Some(0.5),
                current_speed: Some(-1.0),
                is_active: true,
            },
            dist3: ScriptDistanceJoint3D {
                joint: joint3,
                auto_configure_distance: true,
                distance: 4.0,
                max_distance_only: false,
                current_distance: Some(3.75),
            },
            spring3: ScriptSpringJoint3D {
                joint: joint3,
                auto_configure_distance: true,
                rest_length: 2.5,
                stiffness: 40.0,
                damping: 4.0,
                spring_model: ScriptJointSpringModel::AccelerationBased,
                current_distance: Some(2.75),
            },
            prism3: ScriptPrismaticJoint3D {
                joint: joint3,
                local_axis_a: [0.0, 1.0, 0.0],
                local_axis_b: [0.0, 1.0, 0.0],
                reference_angle_deg: 10.0,
                use_limits: false,
                min_distance: -1.0,
                max_distance: 3.0,
                use_motor: false,
                motor_speed: 0.0,
                max_force: 50.0,
                current_position: Some(0.25),
                current_speed: Some(1.5),
            },
            cfg3: ScriptConfigurableJoint3D {
                joint: joint3,
                local_axis_a: [1.0, 0.0, 0.0],
                local_secondary_axis_a: [0.0, 1.0, 0.0],
                local_axis_b: [1.0, 0.0, 0.0],
                local_secondary_axis_b: [0.0, 1.0, 0.0],
                x_motion: ScriptJointMotion3D::Free,
                y_motion: ScriptJointMotion3D::Locked,
                z_motion: ScriptJointMotion3D::Limited,
                angular_x_motion: ScriptJointMotion3D::Locked,
                angular_y_motion: ScriptJointMotion3D::Free,
                angular_z_motion: ScriptJointMotion3D::Limited,
                linear_limit_x: [-1.0, 1.0],
                linear_limit_y: [0.0, 0.0],
                linear_limit_z: [-2.0, 2.0],
                angular_limit_x_deg: [0.0, 0.0],
                angular_limit_y_deg: [-45.0, 45.0],
                angular_limit_z_deg: [-30.0, 30.0],
                target_position: [0.0; 3],
                target_velocity: [0.0; 3],
                target_rotation_deg: [0.0; 3],
                target_angular_velocity_deg: [0.0; 3],
                x_drive: drive,
                y_drive: drive,
                z_drive: drive,
                angular_x_drive: drive,
                angular_y_drive: drive,
                angular_z_drive: drive,
                limit_stiffness: 100.0,
                limit_damping: 10.0,
                break_force: 500.0,
                break_torque: 250.0,
                current_linear_offset: Some([0.1, 0.2, 0.3]),
                current_angular_offset_deg: Some([1.0, 2.0, 3.0]),
                current_force: 12.0,
                current_torque: 3.0,
                is_broken: false,
            },
            anim: ScriptAnimatorState3D {
                current_state: "Run".into(),
                state_time: 0.75,
                normalized_time: 0.5,
                sub_state_path: vec!["Locomotion".into(), "Ground".into()],
            },
            foot_ik: None,
            rig_weights: Vec::new(),
        }
    }
}

struct ExtendedJointAdapter;
impl ScriptHostAdapter for ExtendedJointAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        TestAdapter.entity_name(world, entity)
    }
    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> {
        TestAdapter.entity_stable_id(world, entity)
    }
    fn is_runtime_scene_entity(&self, world: &World, entity: Entity) -> bool {
        TestAdapter.is_runtime_scene_entity(world, entity)
    }
    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        TestAdapter.get_text(world, entity)
    }
    fn set_text(&self, world: &mut World, entity: Entity, text: String) {
        TestAdapter.set_text(world, entity, text);
    }
    fn get_distance_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptDistanceJoint2D> {
        Some(world.get::<ExtendedJoints>(entity)?.dist2)
    }
    fn get_spring_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptSpringJoint2D> {
        Some(world.get::<ExtendedJoints>(entity)?.spring2)
    }
    fn get_prismatic_joint_2d(&self, world: &World, entity: Entity) -> Option<ScriptPrismaticJoint2D> {
        Some(world.get::<ExtendedJoints>(entity)?.prism2)
    }
    fn get_distance_joint_3d(&self, world: &World, entity: Entity) -> Option<ScriptDistanceJoint3D> {
        Some(world.get::<ExtendedJoints>(entity)?.dist3)
    }
    fn get_spring_joint_3d(&self, world: &World, entity: Entity) -> Option<ScriptSpringJoint3D> {
        Some(world.get::<ExtendedJoints>(entity)?.spring3)
    }
    fn get_prismatic_joint_3d(&self, world: &World, entity: Entity) -> Option<ScriptPrismaticJoint3D> {
        Some(world.get::<ExtendedJoints>(entity)?.prism3)
    }
    fn get_configurable_joint_3d(&self, world: &World, entity: Entity) -> Option<ScriptConfigurableJoint3D> {
        Some(world.get::<ExtendedJoints>(entity)?.cfg3)
    }
    fn get_animator_state_3d(&self, world: &World, entity: Entity) -> Option<ScriptAnimatorState3D> {
        Some(world.get::<ExtendedJoints>(entity)?.anim.clone())
    }
    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        let Some(mut data) = world.get_mut::<ExtendedJoints>(entity) else { return; };
        match command {
            ScriptRuntimeCommand::Joint2DExtended(cmd) => apply_2d(&mut data, cmd),
            ScriptRuntimeCommand::Joint3D(cmd) => apply_3d(&mut data, cmd),
            ScriptRuntimeCommand::SetFootIkWeight3D(w) => data.foot_ik = Some(w),
            ScriptRuntimeCommand::SetRigConstraintWeight3D { index, weight } => data.rig_weights.push((index, weight)),
            _ => {}
        }
    }
}

fn apply_2d(data: &mut ExtendedJoints, cmd: ScriptJoint2DExtendedCommand) {
    use ScriptJoint2DExtendedCommand::*;
    match cmd {
        DistanceEnabled(v) => data.dist2.enabled = v,
        DistanceBody(b) => data.dist2.connected_entity = b.map(|(e, _)| e),
        DistanceCollideConnected(v) => data.dist2.collide_connected = v,
        DistanceSettings { auto_configure_distance, distance, max_distance_only } => {
            if let Some(a) = auto_configure_distance { data.dist2.auto_configure_distance = a; }
            data.dist2.distance = distance;
            data.dist2.max_distance_only = max_distance_only;
        }
        SpringEnabled(v) => data.spring2.enabled = v,
        SpringBody(b) => data.spring2.connected_entity = b.map(|(e, _)| e),
        SpringCollideConnected(v) => data.spring2.collide_connected = v,
        SpringSettings { auto_configure_distance, rest_length, stiffness, damping, spring_model } => {
            if let Some(a) = auto_configure_distance { data.spring2.auto_configure_distance = a; }
            data.spring2.rest_length = rest_length;
            data.spring2.stiffness = stiffness;
            data.spring2.damping = damping;
            if let Some(m) = spring_model { data.spring2.spring_model = m; }
        }
        PrismaticEnabled(v) => data.prism2.enabled = v,
        PrismaticBody(b) => data.prism2.connected_entity = b.map(|(e, _)| e),
        PrismaticCollideConnected(v) => data.prism2.collide_connected = v,
        PrismaticLimits { enabled, min_distance, max_distance } => {
            (data.prism2.use_limits, data.prism2.min_distance, data.prism2.max_distance) = (enabled, min_distance, max_distance);
        }
        PrismaticMotor { enabled, speed, max_force } => {
            (data.prism2.use_motor, data.prism2.motor_speed, data.prism2.max_force) = (enabled, speed, max_force);
        }
    }
}

fn apply_3d(data: &mut ExtendedJoints, cmd: ScriptJoint3DCommand) {
    use ScriptJoint3DCommand::*;
    match cmd {
        DistanceEnabled(v) => data.dist3.joint.enabled = v,
        DistanceBody(b) => data.dist3.joint.connected_entity = b.map(|(e, _)| e),
        DistanceCollideConnected(v) => data.dist3.joint.collide_connected = v,
        DistanceSettings { auto_configure_distance, distance, max_distance_only } => {
            if let Some(a) = auto_configure_distance { data.dist3.auto_configure_distance = a; }
            data.dist3.distance = distance;
            data.dist3.max_distance_only = max_distance_only;
        }
        SpringEnabled(v) => data.spring3.joint.enabled = v,
        SpringBody(b) => data.spring3.joint.connected_entity = b.map(|(e, _)| e),
        SpringCollideConnected(v) => data.spring3.joint.collide_connected = v,
        SpringSettings { auto_configure_distance, rest_length, stiffness, damping, spring_model } => {
            if let Some(a) = auto_configure_distance { data.spring3.auto_configure_distance = a; }
            data.spring3.rest_length = rest_length;
            data.spring3.stiffness = stiffness;
            data.spring3.damping = damping;
            if let Some(m) = spring_model { data.spring3.spring_model = m; }
        }
        PrismaticEnabled(v) => data.prism3.joint.enabled = v,
        PrismaticBody(b) => data.prism3.joint.connected_entity = b.map(|(e, _)| e),
        PrismaticCollideConnected(v) => data.prism3.joint.collide_connected = v,
        PrismaticLimits { enabled, min_distance, max_distance } => {
            (data.prism3.use_limits, data.prism3.min_distance, data.prism3.max_distance) = (enabled, min_distance, max_distance);
        }
        PrismaticMotor { enabled, speed, max_force } => {
            (data.prism3.use_motor, data.prism3.motor_speed, data.prism3.max_force) = (enabled, speed, max_force);
        }
        ConfigurableEnabled(v) => data.cfg3.joint.enabled = v,
        ConfigurableBody(b) => data.cfg3.joint.connected_entity = b.map(|(e, _)| e),
        ConfigurableCollideConnected(v) => data.cfg3.joint.collide_connected = v,
        ConfigurableMotion { x, y, z, angular_x, angular_y, angular_z } => {
            if let Some(m) = x { data.cfg3.x_motion = m; }
            if let Some(m) = y { data.cfg3.y_motion = m; }
            if let Some(m) = z { data.cfg3.z_motion = m; }
            if let Some(m) = angular_x { data.cfg3.angular_x_motion = m; }
            if let Some(m) = angular_y { data.cfg3.angular_y_motion = m; }
            if let Some(m) = angular_z { data.cfg3.angular_z_motion = m; }
        }
        ConfigurableLimits { linear_x, linear_y, linear_z, angular_x_deg, angular_y_deg, angular_z_deg } => {
            if let Some(l) = linear_x { data.cfg3.linear_limit_x = l; }
            if let Some(l) = linear_y { data.cfg3.linear_limit_y = l; }
            if let Some(l) = linear_z { data.cfg3.linear_limit_z = l; }
            if let Some(l) = angular_x_deg { data.cfg3.angular_limit_x_deg = l; }
            if let Some(l) = angular_y_deg { data.cfg3.angular_limit_y_deg = l; }
            if let Some(l) = angular_z_deg { data.cfg3.angular_limit_z_deg = l; }
        }
        ConfigurableDrive { axis, drive } => match axis {
            ScriptConfigurableAxis3D::LinearX => data.cfg3.x_drive = drive,
            ScriptConfigurableAxis3D::LinearY => data.cfg3.y_drive = drive,
            ScriptConfigurableAxis3D::LinearZ => data.cfg3.z_drive = drive,
            ScriptConfigurableAxis3D::AngularX => data.cfg3.angular_x_drive = drive,
            ScriptConfigurableAxis3D::AngularY => data.cfg3.angular_y_drive = drive,
            ScriptConfigurableAxis3D::AngularZ => data.cfg3.angular_z_drive = drive,
        },
        ConfigurableTarget { position, velocity, rotation_deg, angular_velocity_deg } => {
            if let Some(v) = position { data.cfg3.target_position = v; }
            if let Some(v) = velocity { data.cfg3.target_velocity = v; }
            if let Some(v) = rotation_deg { data.cfg3.target_rotation_deg = v; }
            if let Some(v) = angular_velocity_deg { data.cfg3.target_angular_velocity_deg = v; }
        }
        ConfigurableBreak { break_force, break_torque } => {
            (data.cfg3.break_force, data.cfg3.break_torque) = (break_force, break_torque);
        }
        _ => {}
    }
}

#[test]
fn extended_joints_and_anim_ik_read_write_and_stage_snapshots() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.editAll = () => {
            const body = ME.findEntityByName("pivot");
            const d2 = ME.getDistanceJoint2D(), s2 = ME.getSpringJoint2D(), p2 = ME.getPrismaticJoint2D();
            if (d2.distance !== 5 || s2.springModel !== "force" || p2.currentPosition !== 0.5 || !Object.isFrozen(d2.localAnchorA))
                throw Error("2d initial view");
            const d3 = ME.getDistanceJoint3D(), s3 = ME.getSpringJoint3D(), p3 = ME.getPrismaticJoint3D(), c3 = ME.getConfigurableJoint3D();
            if (d3.distance !== 4 || s3.springModel !== "acceleration" || p3.referenceAngleDeg !== 10 ||
                c3.zMotion !== "limited" || !Object.isFrozen(c3.xDrive) || !Object.isFrozen(c3.currentLinearOffset))
                throw Error("3d initial view");
            const anim = ME.getAnimatorState3D();
            if (anim.currentState !== "Run" || anim.subStatePath.join("/") !== "Locomotion/Ground" || !Object.isFrozen(anim.subStatePath))
                throw Error("anim state view");

            ME.setDistanceJoint2DEnabled(false);
            ME.setDistanceJoint2DConnectedBody(body);
            ME.setDistanceJoint2DCollideConnected(true);
            ME.setDistanceJoint2DSettings({ autoConfigureDistance: false, distance: 7.5, maxDistanceOnly: true });
            ME.setSpringJoint2DSettings({ restLength: 1.5, stiffness: 80, damping: 6, springModel: "acceleration" });
            ME.setPrismaticJoint2DLimits({ enabled: true, minDistance: -3, maxDistance: 4 });
            ME.setPrismaticJoint2DMotor({ enabled: true, speed: 2.5, maxForce: 60 });

            ME.setDistanceJoint3DSettings({ autoConfigureDistance: false, distance: 9, maxDistanceOnly: true });
            ME.setSpringJoint3DSettings({ restLength: 2, stiffness: 90, damping: 8, springModel: "force" });
            ME.setPrismaticJoint3DLimits({ enabled: true, minDistance: -4, maxDistance: 5 });
            ME.setPrismaticJoint3DMotor({ enabled: true, speed: -3, maxForce: 75 });
            ME.setConfigurableJoint3DEnabled(false);
            ME.setConfigurableJoint3DConnectedBody(body);
            ME.setConfigurableJoint3DCollideConnected(true);
            ME.setConfigurableJoint3DMotion({ x: "locked", angularY: "limited" });
            ME.setConfigurableJoint3DLimits({ linearX: [-5, 5], angularYDeg: [-90, 90] });
            ME.setConfigurableJoint3DDrive({ axis: "angularY", stiffness: 20, damping: 3, maxForce: 200, model: "acceleration" });
            ME.setConfigurableJoint3DTarget({ position: [1, 2, 3], rotationDeg: [0, 45, 0] });
            ME.setConfigurableJoint3DBreak({ breakForce: 1000, breakTorque: 500 });

            if (!ME.getDistanceJoint2D().enabled) throw Error("uncommitted write leaked");
        };
    "#);
    project.write("assets/verify.js", r#"
        export default { onCanvasClick(ctx) {
            const d2 = ctx.getDistanceJoint2D(), s2 = ctx.getSpringJoint2D(), p2 = ctx.getPrismaticJoint2D();
            if (d2.enabled || !d2.collideConnected || d2.connectedEntity === null || d2.distance !== 7.5 || !d2.maxDistanceOnly)
                throw Error("d2 commit");
            if (s2.restLength !== 1.5 || s2.stiffness !== 80 || s2.damping !== 6 || s2.springModel !== "acceleration")
                throw Error("s2 commit");
            if (!p2.useLimits || p2.minDistance !== -3 || p2.maxDistance !== 4 || !p2.useMotor || p2.motorSpeed !== 2.5 || p2.maxForce !== 60)
                throw Error("p2 commit");
            const d3 = ctx.getDistanceJoint3D(), s3 = ctx.getSpringJoint3D(), p3 = ctx.getPrismaticJoint3D(), c3 = ctx.getConfigurableJoint3D();
            if (d3.distance !== 9 || !d3.maxDistanceOnly || d3.autoConfigureDistance) throw Error("d3 commit");
            if (s3.restLength !== 2 || s3.springModel !== "force") throw Error("s3 commit");
            if (!p3.useLimits || p3.minDistance !== -4 || !p3.useMotor || p3.maxForce !== 75) throw Error("p3 commit");
            if (c3.enabled || !c3.collideConnected || c3.connectedEntity === null || c3.xMotion !== "locked" || c3.angularYMotion !== "limited")
                throw Error("c3 motion commit");
            if (c3.linearLimitX[0] !== -5 || c3.angularLimitYDeg[1] !== 90 || c3.angularYDrive.model !== "acceleration" || c3.breakForce !== 1000)
                throw Error("c3 limits/drive/break commit");
            ctx.setFootIkWeight3D(0.75);
            ctx.setRigConstraintWeight3D(2, 0.5);
            ctx.setText("extended-ok");
        } };
    "#);
    let mut app = app();
    let pivot = app.world.spawn((TestScene::new("pivot", 42), me_ecs::LocalTransform::default())).id();
    let actor = app.world.spawn((
        TestScene::new("actor", 1),
        ExtendedJoints::default(),
        ScriptComponents::from_slots(vec![slot(1, "assets/verify.js")], 2),
    )).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(ExtendedJointAdapter)).unwrap();
    dispatch_canvas_click(&mut app.world, actor, 1, Some("editAll")).unwrap();
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "extended-ok");
    let data = app.world.get::<ExtendedJoints>(actor).unwrap();
    assert_eq!(data.dist2.connected_entity, Some(pivot));
    assert_eq!(data.cfg3.joint.connected_entity, Some(pivot));
    assert_eq!(data.foot_ik, Some(0.75));
    assert_eq!(data.rig_weights, vec![(2, 0.5)]);
}

#[test]
fn extended_joints_and_ik_reject_invalid_inputs_and_isolate_rollback() {
    let project = Project::new();
    project.write("assets/bad.js", r#"
        export default { onCanvasClick(ctx) {
            ctx.setDistanceJoint2DEnabled(false);
            for (const edit of [
                () => ctx.setDistanceJoint2DConnectedBody(ctx.entity),
                () => ctx.setDistanceJoint2DSettings({ distance: -1, maxDistanceOnly: false }),
                () => ctx.setSpringJoint2DSettings({ restLength: 1, stiffness: 1, damping: 1, springModel: "invalid" }),
                () => ctx.setPrismaticJoint2DLimits({ enabled: true, minDistance: 3, maxDistance: 1 }),
                () => ctx.setPrismaticJoint2DMotor({ enabled: true, speed: 1, maxForce: -0.1 }),
                () => ctx.setDistanceJoint3DConnectedBody(ctx.entity),
                () => ctx.setSpringJoint3DSettings({ restLength: NaN, stiffness: 1, damping: 1 }),
                () => ctx.setConfigurableJoint3DMotion({ x: "floating" }),
                () => ctx.setConfigurableJoint3DLimits({ angularXDeg: [-181, 0] }),
                () => ctx.setConfigurableJoint3DLimits({ linearY: [5, -5] }),
                () => ctx.setConfigurableJoint3DDrive({ axis: "bad", stiffness: 1, damping: 1, maxForce: 1, model: "force" }),
                () => ctx.setConfigurableJoint3DDrive({ axis: "x", stiffness: 1, damping: 1, maxForce: 1, model: "impulse" }),
                () => ctx.setConfigurableJoint3DBreak({ breakForce: -1, breakTorque: 1 }),
                () => ctx.setFootIkWeight3D(1.5),
                () => ctx.setFootIkWeight3D(-0.1),
                () => ctx.setRigConstraintWeight3D(-1, 0.5),
                () => ctx.setRigConstraintWeight3D(1.5, 0.5),
                () => ctx.setRigConstraintWeight3D(0, NaN),
            ]) {
                let error;
                try { edit(); } catch (caught) { error = caught; }
                if (!(error instanceof RangeError)) throw Error("expected RangeError, got " + error);
            }
            ctx.log.info("all extended validations passed");
        } };
    "#);
    project.write("assets/good.js", r#"
        export default { onCanvasClick(ctx) {
            if (!ctx.getDistanceJoint2D().enabled) throw Error("neighbor leaked");
            ctx.setText("isolated");
        } };
    "#);
    let mut app = app();
    let actor = app.world.spawn((
        TestScene::new("actor", 1),
        ExtendedJoints::default(),
        ScriptComponents::from_slots(vec![slot(1, "assets/bad.js"), slot(2, "assets/good.js")], 3),
    )).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(ExtendedJointAdapter)).unwrap();
    let _ = dispatch_canvas_click(&mut app.world, actor, 1, None);
    assert!(logs(&mut app.world).iter().any(|log| log.message == "all extended validations passed"));
    assert!(app.world.non_send::<ScriptHost>().slot_status(actor, 1).unwrap().fault.is_some());
    assert!(app.world.get::<ExtendedJoints>(actor).unwrap().dist2.enabled);
    dispatch_canvas_click(&mut app.world, actor, 2, None).unwrap();
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "isolated");
}

#[test]
fn extended_joints_global_rig_weight_f64_precision_and_ancestor_destroy() {
    let project = Project::new();
    project.write("assets/regressions.js", r#"
        export default { onCanvasClick(ctx, count) {
            if (count === 1) {
                ME.setRigConstraintWeight3D(0, 0.5);
                ctx.setText("rig-weight-ok");
                return;
            }
            const expectRange = (fn, label) => {
                let error;
                try { fn(); } catch (caught) { error = caught; }
                if (!(error instanceof RangeError)) throw Error(label + ": expected RangeError, got " + error);
            };
            expectRange(() => ctx.setDistanceJoint2DSettings({ distance: -Number.MIN_VALUE, maxDistanceOnly: false }), "dist2 -MIN_VALUE");
            expectRange(() => ctx.setSpringJoint2DSettings({ restLength: 1, stiffness: -Number.MIN_VALUE, damping: 0 }), "spring2 -MIN_VALUE");
            expectRange(() => ctx.setPrismaticJoint2DLimits({ enabled: true, minDistance: 1 + Number.EPSILON, maxDistance: 1 }), "prism2 eps");
            expectRange(() => ctx.setPrismaticJoint3DLimits({ enabled: true, minDistance: 1 + Number.EPSILON, maxDistance: 1 }), "prism3 eps");
            expectRange(() => ctx.setConfigurableJoint3DLimits({ linearX: [1 + Number.EPSILON, 1] }), "cfg linear eps");
            expectRange(() => ctx.setConfigurableJoint3DLimits({ angularXDeg: [-180.000001, 180.000001] }), "cfg angular bounds");
            expectRange(() => ctx.setConfigurableJoint3DBreak({ breakForce: -Number.MIN_VALUE, breakTorque: 0 }), "cfg break -MIN_VALUE");

            const parent = ME.findEntityByName("parent");
            const child = ME.findEntityByName("child");
            if (!ctx.destroyEntity(parent).ok) throw Error("destroyEntity(parent) failed");
            expectRange(() => ctx.setConfigurableJoint3DConnectedBody(child), "cfg connect child of destroyed parent");
            expectRange(() => ctx.setDistanceJoint2DConnectedBody(child), "dist2 connect child of destroyed parent");
            ctx.log.info("regressions-ok");
        } };
    "#);
    let mut app = app();
    let parent = app.world.spawn((TestScene::new("parent", 50), me_ecs::LocalTransform::default())).id();
    let _child = app.world.spawn((TestScene::new("child", 51), me_ecs::ParentEntity(parent), me_ecs::LocalTransform::default())).id();
    let actor = app.world.spawn((
        TestScene::new("actor", 1),
        ExtendedJoints::default(),
        ScriptComponents::from_slots(vec![slot(1, "assets/regressions.js")], 2),
    )).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(ExtendedJointAdapter)).unwrap();
    dispatch_canvas_click(&mut app.world, actor, 1, None).unwrap();
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "rig-weight-ok");
    assert_eq!(app.world.get::<ExtendedJoints>(actor).unwrap().rig_weights, vec![(0, 0.5)]);
    let _ = dispatch_canvas_click(&mut app.world, actor, 2, None);
    assert!(logs(&mut app.world).iter().any(|log| log.message == "regressions-ok"));
    assert!(app.world.non_send::<ScriptHost>().slot_status(actor, 1).unwrap().fault.is_some());
}
