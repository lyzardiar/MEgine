use super::*;

#[test]
fn native_joint_2d_writes_commit_for_ctx_and_me() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.editJoints = () => {
            const body = ME.findEntityByName("body");
            ME.setFixedJoint2DEnabled(false);
            ME.setFixedJoint2DConnectedBody(body);
            ME.setFixedJoint2DCollideConnected(false);
            ME.setHingeJoint2DEnabled(false);
            ME.setHingeJoint2DConnectedBody(body);
            ME.setHingeJoint2DCollideConnected(false);
            ME.setHingeJoint2DLimits({enabled: true, minDeg: -240, maxDeg: 360});
            ME.setHingeJoint2DMotor({enabled: true, speedDeg: -120, maxTorque: 0});
            ME.setFixedJoint2DEnabled(body, false);
            if (!ME.getFixedJoint2D().enabled || ME.getHingeJoint2D().useMotor ||
                ME.getFixedJoint2D(body) !== null) throw Error("uncommitted write");
        };
    "#);
    project.write("assets/joints.js", r#"
        export default { onCanvasClick(ctx) {
            const fixed = ctx.getFixedJoint2D(), hinge = ctx.getHingeJoint2D(ctx.entity);
            const body = ctx.findEntityByName("body");
            for (const joint of [fixed, hinge]) {
                if (joint.enabled || joint.collideConnected || joint.connectedEntity?.lo !== body.lo ||
                    joint.connectedEntity?.hi !== body.hi) throw Error("missing committed joint state");
            }
            if (!hinge.useLimits || hinge.minAngleDeg !== -240 || hinge.maxAngleDeg !== 360 ||
                !hinge.useMotor || hinge.motorSpeedDeg !== -120 || hinge.maxTorque !== 0) throw Error("missing committed hinge settings");
            ctx.setFixedJoint2DConnectedBody(ctx.entity, null);
            ctx.setHingeJoint2DConnectedBody(null);
            ctx.setHingeJoint2DCollideConnected(ctx.entity, true);
            ctx.setText("committed");
        } };
    "#);
    let mut app = app();
    app.world.spawn((TestScene::new("body", 42), LocalTransform::default()));
    let actor = app.world.spawn((TestScene::new("joints", 1), Joints::default(), ScriptComponents::from_slots(vec![slot(1, "assets/joints.js")], 2))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(JointAdapter)).unwrap();
    dispatch_canvas_click(&mut app.world, actor, 1, Some("editJoints")).unwrap();
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "committed");
    let joints = app.world.get::<Joints>(actor).unwrap();
    assert!(!joints.0.enabled && !joints.0.collide_connected && joints.0.connected_entity.is_none());
    assert!(!joints.1.joint.enabled && joints.1.joint.collide_connected && joints.1.joint.connected_entity.is_none());
}

#[test]
fn native_joint_2d_writes_reject_invalid_values_and_rollback() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.rememberJointBody = (lo, hi) => { globalThis.staleBody = {lo, hi}; };
    "#);
    project.write("assets/invalid.js", r#"
        export default { onCanvasClick(ctx) {
            const body = ctx.findEntityByName("body");
            const crossScene = ctx.findEntityByName("cross-scene");
            ctx.setFixedJoint2DEnabled(false);
            ctx.setHingeJoint2DCollideConnected(false);
            ctx.setText("must roll back");
            if (!ctx.destroyEntity(body).ok) throw Error("missing test destroy");
            for (const write of [
                () => ctx.setHingeJoint2DConnectedBody(body),
                () => ME.setFixedJoint2DConnectedBody(crossScene),
                () => ctx.setFixedJoint2DConnectedBody(ctx.entity),
                () => ctx.setHingeJoint2DConnectedBody(globalThis.staleBody),
                () => ctx.setHingeJoint2DConnectedBody({lo: body.lo, hi: body.hi, __meWorld: "foreign"}),
                () => ctx.setFixedJoint2DEnabled(1),
                () => ctx.setHingeJoint2DCollideConnected("false"),
                () => ctx.setHingeJoint2DLimits({enabled: "true", minDeg: -30, maxDeg: 10}),
                () => ctx.setHingeJoint2DLimits({enabled: true, minDeg: 1 + Number.EPSILON, maxDeg: 1}),
                () => ctx.setHingeJoint2DLimits({enabled: true, minDeg: NaN, maxDeg: 10}),
                () => ctx.setHingeJoint2DMotor({enabled: true, speedDeg: 1e100, maxTorque: 1}),
                () => ctx.setHingeJoint2DMotor({enabled: true, speedDeg: 1, maxTorque: -Number.MIN_VALUE}),
            ]) {
                let caught;
                try { write(); } catch (error) { caught = error; }
                if (!(caught instanceof RangeError)) throw Error("expected RangeError: " + caught);
            }
            ctx.log.info("validated native 2D joint writes");
        } };
    "#);
    project.write("assets/throw.js", r#"
        export default { onCanvasClick(ctx) {
            ctx.setFixedJoint2DEnabled(false);
            ME.setHingeJoint2DCollideConnected(false);
            throw Error("rollback");
        } };
    "#);
    let mut app = app();
    let body = app.world.spawn((TestScene::new("body", 42), LocalTransform::default())).id();
    app.world.spawn((TestScene::new("cross-scene", 43), JointScene(2), LocalTransform::default()));
    let stale = app.world.spawn((TestScene::new("stale", 44), LocalTransform::default())).id();
    let actor = app.world.spawn((TestScene::new("joints", 1), Joints::default(), LocalTransform::default(),
        ScriptComponents::from_slots(vec![slot(1, "assets/invalid.js"), slot(2, "assets/throw.js")], 3))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(JointAdapter)).unwrap();
    call_canvas_global_callback(&mut app.world, stale, "rememberJointBody", 1).unwrap();
    assert!(app.world.despawn(stale));
    for slot in [1, 2] {
        dispatch_canvas_click(&mut app.world, actor, slot, None).unwrap();
        assert!(app.world.non_send::<ScriptHost>().slot_status(actor, slot).unwrap().fault.is_some());
        let joints = app.world.get::<Joints>(actor).unwrap();
        assert!(joints.0.enabled && joints.1.joint.collide_connected);
        assert!(joints.0.connected_entity.is_none() && joints.1.joint.connected_entity.is_none());
        assert!(app.world.get::<TestScene>(actor).unwrap().text.is_empty());
    }
    assert!(app.world.get_entity(body).is_ok());
    assert!(logs(&mut app.world).iter().any(|log| log.message == "validated native 2D joint writes"));
}
