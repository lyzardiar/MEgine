//! Integration tests for Wave 1 extended 2D/3D joints and 3D Animator state via QuickJS.

use super::*;
use crate::scene_switch::SceneInstance;
use me_anim::controller::{
    AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode, ConditionOp,
    GraphScope3D, GraphSource3D, GraphTarget3D, ParamCondition,
};
use me_app::App;
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_physics::{
    BodyKind, Collider2D, Collider3D, ConfigurableJoint3D, DistanceJoint2D, DistanceJoint3D,
    JointMotion3D, JointSpringModel, PhysicsPlugin, PhysicsWorld3D, PrismaticJoint2D,
    PrismaticJoint3D, RigidBody3D, RuntimeBodyBinding, SpringJoint2D, SpringJoint3D,
    sync_bodies_and_colliders_2d, sync_bodies_and_colliders_3d,
};
use me_script::{
    LoadedScriptModule, ScriptComponents, ScriptError, ScriptPlugin, ScriptSessionOptions,
    ScriptSlot, ScriptSourceLoader, begin_play_session, call_canvas_entity_click, end_play_session,
};
use std::sync::Arc;

struct V107Loader;

impl ScriptSourceLoader for V107Loader {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let source = match path {
            "assets/joints2d_ext.js" => r#"
                export default {
                    onCanvasClick(ctx, count) {
                        const d = ctx.getDistanceJoint2D();
                        const s = ctx.getSpringJoint2D();
                        const p = ctx.getPrismaticJoint2D();
                        if (count === 1) {
                            if (!d.isActive || Math.abs(d.currentDistance - 2) > 1e-3)
                                throw Error("d2 telemetry: " + JSON.stringify(d));
                            if (!s.isActive || s.springModel !== "force" || Math.abs(s.currentDistance - 2) > 1e-3)
                                throw Error("s2 telemetry: " + JSON.stringify(s));
                            if (!p.isActive || Math.abs(p.currentPosition - 2) > 1e-3 || p.currentSpeed === null)
                                throw Error("p2 telemetry: " + JSON.stringify(p));
                            ctx.setDistanceJoint2DCollideConnected(true);
                            ctx.setDistanceJoint2DSettings({ autoConfigureDistance: false, distance: 3.5, maxDistanceOnly: true });
                            ctx.setSpringJoint2DSettings({ autoConfigureDistance: false, restLength: 1.5, stiffness: 80, damping: 8, springModel: "acceleration" });
                            ctx.setPrismaticJoint2DLimits({ enabled: true, minDistance: -1, maxDistance: 5 });
                            ctx.setPrismaticJoint2DMotor({ enabled: true, speed: 2.5, maxForce: 40 });
                            ctx.setText("2d-written");
                        } else if (count === 2) {
                            if (!d.collideConnected || d.distance !== 3.5 || !d.maxDistanceOnly || d.autoConfigureDistance)
                                throw Error("d2 commit: " + JSON.stringify(d));
                            if (s.springModel !== "acceleration" || s.restLength !== 1.5 || s.stiffness !== 80 || s.damping !== 8)
                                throw Error("s2 commit: " + JSON.stringify(s));
                            if (!p.useLimits || p.minDistance !== -1 || p.maxDistance !== 5 || !p.useMotor || p.motorSpeed !== 2.5 || p.maxForce !== 40)
                                throw Error("p2 commit: " + JSON.stringify(p));
                            ctx.setDistanceJoint2DEnabled(false);
                            ctx.setSpringJoint2DEnabled(false);
                            ctx.setPrismaticJoint2DEnabled(false);
                            ctx.setText("2d-disabled");
                        }
                    }
                };
            "#,
            "assets/joints3d_ext.js" => r#"
                export default {
                    onCanvasClick(ctx, count) {
                        const d = ctx.getDistanceJoint3D();
                        const s = ctx.getSpringJoint3D();
                        const p = ctx.getPrismaticJoint3D();
                        const c = ctx.getConfigurableJoint3D();
                        if (count === 1) {
                            if (!d.isActive || !s.isActive || !p.isActive || !c.isActive)
                                throw Error("3d active flags");
                            if (c.currentLinearOffset === null || c.currentAngularOffsetDeg === null)
                                throw Error("cfg offsets missing");
                            if (c.xMotion !== "limited" || c.isBroken)
                                throw Error("cfg initial state: " + JSON.stringify(c));
                            ctx.setDistanceJoint3DSettings({ autoConfigureDistance: false, distance: 4.5, maxDistanceOnly: true });
                            ctx.setSpringJoint3DSettings({ autoConfigureDistance: false, restLength: 2.25, stiffness: 60, damping: 6, springModel: "acceleration" });
                            ctx.setPrismaticJoint3DLimits({ enabled: true, minDistance: -2, maxDistance: 6 });
                            ctx.setPrismaticJoint3DMotor({ enabled: true, speed: -1.5, maxForce: 90 });
                            ctx.setConfigurableJoint3DMotion({ y: "locked", angularZ: "limited" });
                            ctx.setConfigurableJoint3DLimits({ linearX: [-3, 3], angularZDeg: [-60, 60] });
                            ctx.setConfigurableJoint3DDrive({ axis: "x", stiffness: 25, damping: 4, maxForce: 150, model: "acceleration" });
                            ctx.setConfigurableJoint3DTarget({ position: [1, 0, 0], velocity: [0, 2, 0], rotationDeg: [0, 0, 15], angularVelocityDeg: [0, 0, 5] });
                            ctx.setConfigurableJoint3DBreak({ breakForce: 120, breakTorque: 80 });
                            ctx.setText("3d-written");
                        } else if (count === 2) {
                            if (d.distance !== 4.5 || !d.maxDistanceOnly || s.springModel !== "acceleration" || s.restLength !== 2.25)
                                throw Error("d3/s3 commit");
                            if (!p.useLimits || p.maxDistance !== 6 || !p.useMotor || p.motorSpeed !== -1.5 || p.maxForce !== 90)
                                throw Error("p3 commit");
                            if (c.yMotion !== "locked" || c.angularZMotion !== "limited" || c.linearLimitX[1] !== 3 || c.angularLimitZDeg[0] !== -60)
                                throw Error("c3 motion/limits commit");
                            if (c.xDrive.model !== "acceleration" || c.xDrive.stiffness !== 25 || c.targetPosition[0] !== 1 || c.breakForce !== 120 || c.breakTorque !== 80)
                                throw Error("c3 drive/target/break commit");
                            ctx.setText("3d-verified");
                        } else if (count === 3) {
                            if (!c.isBroken || c.isActive || !(c.currentForce > 0))
                                throw Error("expected broken cfg telemetry: " + JSON.stringify(c));
                            ctx.setConfigurableJoint3DBreak({ breakForce: 0, breakTorque: 0 });
                            ctx.setConfigurableJoint3DEnabled(true);
                            ctx.setText("3d-reenabled");
                        } else if (count === 4) {
                            if (c.isBroken || !c.isActive)
                                throw Error("expected restored cfg joint: " + JSON.stringify(c));
                            ctx.setText("3d-restored");
                        }
                    }
                };
            "#,
            "assets/anim_state_3d.js" => r#"
                export default {
                    onCanvasClick(ctx) {
                        const state = ctx.getAnimatorState3D();
                        if (!state) throw Error("missing animator state 3d");
                        if (state.currentState !== "B1" || state.subStatePath.join("/") !== "GroupA/GroupB")
                            throw Error("bad subStatePath: " + JSON.stringify(state));
                        ctx.setText(state.subStatePath.join("/") + ":" + state.currentState);
                    }
                };
            "#,
            _ => return Err(ScriptError::Js(format!("unexpected script {path}"))),
        };
        Ok(LoadedScriptModule {
            module_specifier: path.into(),
            executable_js: source.into(),
            source_map_v3: None,
            content_blake3: [107; 32],
        })
    }
}

fn start_session(world: &mut World) {
    let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), None).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(V107Loader));
    begin_play_session(world, options).unwrap();
}

fn slot(path: &str) -> ScriptComponents {
    ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: path.into(), ..Default::default() }], 2)
}

#[test]
fn extended_2d_joints_read_write_and_enforce_scene_ownership() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin).add_plugin(ScriptPlugin);
    let scene = |generation, local_id| SceneInstance { generation, local_id };
    let support = app.world.spawn((
        SceneRecordId(10), scene(1, 10), LocalTransform::default(),
        RigidBody2D { kind: BodyKind::Fixed, ..Default::default() }, Collider2D::default(),
    )).id();
    let foreign = app.world.spawn((
        SceneRecordId(20), scene(2, 20), LocalTransform::default(),
        RigidBody2D { kind: BodyKind::Fixed, ..Default::default() }, Collider2D::default(),
    )).id();
    let binding = RuntimeBodyBinding::Entity { entity: support, stable_id: 10 };
    let actor = app.world.spawn((
        SceneRecordId(1), scene(1, 1), LocalTransform::from_translation(Vec3::X * 2.0),
        RigidBody2D { gravity_scale: 0.0, ..Default::default() }, Collider2D::default(),
        DistanceJoint2D { connected_body: binding, auto_configure_distance: false, distance: 2.0, ..Default::default() },
        SpringJoint2D { connected_body: binding, auto_configure_distance: false, rest_length: 2.0, ..Default::default() },
        PrismaticJoint2D { connected_body: binding, auto_configure_connected_anchor: false, ..Default::default() },
        UiText::default(), slot("assets/joints2d_ext.js"),
    )).id();
    sync_bodies_and_colliders_2d(&mut app.world);

    let host = SceneScriptHost;
    host.apply_runtime_command(&mut app.world, actor, ScriptRuntimeCommand::Joint2DExtended(
        me_script::ScriptJoint2DExtendedCommand::DistanceBody(Some((foreign, 20))),
    ));
    assert_eq!(app.world.get::<DistanceJoint2D>(actor).unwrap().connected_body, binding);

    start_session(&mut app.world);
    call_canvas_entity_click(&mut app.world, actor, 1);
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "2d-written");
    call_canvas_entity_click(&mut app.world, actor, 2);
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "2d-disabled");
    assert!(!app.world.get::<DistanceJoint2D>(actor).unwrap().enabled);
    assert!(!app.world.get::<SpringJoint2D>(actor).unwrap().enabled);
    assert!(!app.world.get::<PrismaticJoint2D>(actor).unwrap().enabled);
    assert_eq!(app.world.get::<SpringJoint2D>(actor).unwrap().spring_model, JointSpringModel::AccelerationBased);
    end_play_session(&mut app.world);
}

#[test]
fn extended_3d_joints_read_write_and_restore_broken_configurable() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin).add_plugin(ScriptPlugin);
    let support = app.world.spawn((
        SceneRecordId(10), LocalTransform::default(),
        RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }, Collider3D::default(),
    )).id();
    let binding = RuntimeBodyBinding::Entity { entity: support, stable_id: 10 };
    let actor = app.world.spawn((
        SceneRecordId(1), LocalTransform::from_translation(Vec3::new(0.0, 2.0, 0.0)),
        RigidBody3D::default(), Collider3D::default(),
        DistanceJoint3D { connected_body: binding, auto_configure_distance: false, distance: 2.0, ..Default::default() },
        SpringJoint3D { connected_body: binding, auto_configure_distance: false, rest_length: 2.0, ..Default::default() },
        PrismaticJoint3D { connected_body: binding, ..Default::default() },
        ConfigurableJoint3D {
            connected_body: binding,
            x_motion: JointMotion3D::Limited,
            y_motion: JointMotion3D::Limited,
            ..Default::default()
        },
        UiText::default(), slot("assets/joints3d_ext.js"),
    )).id();
    sync_bodies_and_colliders_3d(&mut app.world);

    start_session(&mut app.world);
    call_canvas_entity_click(&mut app.world, actor, 1);
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "3d-written");
    call_canvas_entity_click(&mut app.world, actor, 2);
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "3d-verified");

    // Disable sibling 3D joints so ConfigurableJoint3D carries gravity and breaks cleanly.
    app.world.get_mut::<DistanceJoint3D>(actor).unwrap().enabled = false;
    app.world.get_mut::<SpringJoint3D>(actor).unwrap().enabled = false;
    app.world.get_mut::<PrismaticJoint3D>(actor).unwrap().enabled = false;
    app.world.get_mut::<ConfigurableJoint3D>(actor).unwrap().break_force = 0.5;
    for _ in 0..10 { app.tick_fixed_once(); }
    assert!(app.world.resource::<PhysicsWorld3D>().configurable_reaction(actor).is_some_and(|r| r.broken));
    call_canvas_entity_click(&mut app.world, actor, 3);
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "3d-reenabled");
    sync_bodies_and_colliders_3d(&mut app.world);
    call_canvas_entity_click(&mut app.world, actor, 4);
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "3d-restored");
    end_play_session(&mut app.world);
}

#[test]
fn animator_state_3d_exposes_nested_sub_state_path() {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let mut ctrl = AnimatorController {
        controller_name: "Nested".into(),
        default_state: "Idle".into(),
        states: vec![AnimatorStateNode::empty("Idle".into(), [0.0; 2])],
        transitions: Vec::new(),
        parameters: vec![
            AnimatorParam { name: "EnterA".into(), value: AnimatorParamValue::Bool(false) },
            AnimatorParam { name: "EnterB".into(), value: AnimatorParamValue::Bool(false) },
        ],
        current_state: "Idle".into(),
        ..Default::default()
    };
    let ssm = ctrl.ensure_sub_state_machine_3d(1).unwrap();
    let idle = ssm.leaves[0].id;
    let group_a = ctrl.add_graph_group_3d("GroupA".into(), GraphScope3D::Root, [100.0, 0.0], 1).unwrap();
    let group_b = ctrl.add_graph_group_3d("GroupB".into(), GraphScope3D::Group(group_a), [200.0, 0.0], 1).unwrap();
    let a1 = ctrl.add_graph_leaf_3d(AnimatorStateNode::empty("A1".into(), [0.0; 2]), GraphScope3D::Group(group_a)).unwrap();
    let _b1 = ctrl.add_graph_leaf_3d(AnimatorStateNode::empty("B1".into(), [0.0; 2]), GraphScope3D::Group(group_b)).unwrap();
    ctrl.add_graph_edge_3d(GraphSource3D::Leaf(idle), GraphTarget3D::GroupEntry(group_a), 0.1, false, 0.0,
        Some(ParamCondition { param: "EnterA".into(), op: ConditionOp::IfTrue, threshold: 1.0 })).unwrap();
    ctrl.add_graph_edge_3d(GraphSource3D::Leaf(a1), GraphTarget3D::GroupEntry(group_b), 0.1, false, 0.0,
        Some(ParamCondition { param: "EnterB".into(), op: ConditionOp::IfTrue, threshold: 1.0 })).unwrap();
    ctrl.set_bool("EnterA", true);
    assert_eq!(ctrl.advance(0.05, None), Some(("A1".into(), 0.1)));
    ctrl.set_bool("EnterB", true);
    assert_eq!(ctrl.advance(0.05, None), Some(("B1".into(), 0.1)));

    let actor = app.world.spawn((ctrl, UiText::default(), slot("assets/anim_state_3d.js"))).id();
    start_session(&mut app.world);
    call_canvas_entity_click(&mut app.world, actor, 1);
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "GroupA/GroupB:B1");
    end_play_session(&mut app.world);
}

#[test]
fn extended_2d_joints_auto_distance_refreshes_on_connect_with_default_anchor() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin).add_plugin(ScriptPlugin);
    let support = app.world.spawn((
        SceneRecordId(10), LocalTransform::default(),
        RigidBody2D { kind: BodyKind::Fixed, ..Default::default() }, Collider2D::default(),
    )).id();
    let actor = app.world.spawn((
        SceneRecordId(1), LocalTransform::from_translation(Vec3::new(3.0, 4.0, 0.0)),
        RigidBody2D { gravity_scale: 0.0, ..Default::default() }, Collider2D::default(),
        DistanceJoint2D::default(), SpringJoint2D::default(),
    )).id();
    sync_bodies_and_colliders_2d(&mut app.world);

    let host = SceneScriptHost;
    host.apply_runtime_command(&mut app.world, actor, ScriptRuntimeCommand::Joint2DExtended(
        me_script::ScriptJoint2DExtendedCommand::DistanceBody(Some((support, 10))),
    ));
    host.apply_runtime_command(&mut app.world, actor, ScriptRuntimeCommand::Joint2DExtended(
        me_script::ScriptJoint2DExtendedCommand::SpringBody(Some((support, 10))),
    ));
    let d = app.world.get::<DistanceJoint2D>(actor).unwrap();
    let s = app.world.get::<SpringJoint2D>(actor).unwrap();
    assert!(!d.auto_configure_connected_anchor && d.auto_configure_distance);
    assert!((d.distance - 5.0).abs() < 1e-4, "expected distance 5.0, got {}", d.distance);
    assert_eq!(d.local_anchor_b, [0.0, 0.0]);
    assert!((s.rest_length - 5.0).abs() < 1e-4, "expected rest_length 5.0, got {}", s.rest_length);
    assert_eq!(s.local_anchor_b, [0.0, 0.0]);
}
