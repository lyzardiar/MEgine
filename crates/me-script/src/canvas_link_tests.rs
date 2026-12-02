use super::*;

#[test]
fn canvas_link_dispatches_root_then_entity_once_in_slot_id_order() {
    let project = Project::new();
    project.write("assets/root.js", r#"
        export default { recordLink(ctx, id, span, count) {
            ctx.log.info(`root:${ctx.slotId}:${id}:${span}:${count}`);
        } };
    "#);
    project.write("assets/link.js", r#"
        export default {
            recordLink(ctx) { ctx.log.error("binding visited the link entity"); },
            onCanvasClick(ctx) { ctx.log.error("button hook fired"); },
            onCanvasLinkClick(ctx, id, span, count) {
                if (typeof id !== "string" || typeof span !== "number" || typeof count !== "number") throw Error("wrong argument types");
                ctx.log.info(`entity:${ctx.slotId}:${id}:${span}:${count}`);
            },
        };
    "#);
    let mut app = app();
    let canvas = app.world.spawn(ScriptComponents::from_slots(vec![slot(7, "assets/root.js"), slot(2, "assets/root.js")], 8)).id();
    let mut disabled = slot(4, "assets/link.js");
    disabled.enabled = false;
    let entity = app.world.spawn(ScriptComponents::from_slots(vec![slot(9, "assets/link.js"), disabled, slot(3, "assets/link.js")], 10)).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();

    assert!(!dispatch_canvas_link_click(&mut app.world, canvas, entity, "Quest_北", 0, u32::MAX, Some("recordLink")));
    assert_eq!(trace(&mut app.world), [
        "root:2:Quest_北:0:4294967295", "root:7:Quest_北:0:4294967295",
        "entity:3:Quest_北:0:4294967295", "entity:9:Quest_北:0:4294967295",
    ]);

    assert!(!dispatch_canvas_link_click(&mut app.world, entity, entity, "Quest_北", 1, 2, Some("onCanvasLinkClick")));
    assert_eq!(trace(&mut app.world), ["entity:3:Quest_北:1:2", "entity:9:Quest_北:1:2"]);
}

#[test]
fn canvas_link_rolls_back_faulting_slots_and_continues_to_healthy_slots() {
    let project = Project::new();
    project.write("assets/bad_root.js", r#"
        export default { recordLink(ctx) {
            ctx.setText(ctx.findEntityByName("Link"), "dirty root");
            throw Error("root failed");
        } };
    "#);
    project.write("assets/bad_link.js", r#"
        export default { onCanvasLinkClick(ctx) {
            ctx.setText("dirty link");
            ctx.setPosition([8, 0, 0]);
            throw Error("link failed");
        } };
    "#);
    project.write("assets/healthy.js", r#"
        export default { onCanvasLinkClick(ctx, id) { ctx.log.info(`${id}:${ctx.getText()}:${ctx.getTransform().position[0]}`); } };
    "#);
    let mut app = app();
    let canvas = app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/bad_root.js")], 2)).id();
    let entity = app.world.spawn((TestScene::new("Link", 10), LocalTransform::IDENTITY, ScriptComponents::from_slots(
        vec![slot(2, "assets/healthy.js"), slot(1, "assets/bad_link.js")], 3,
    ))).id();
    app.world.get_mut::<TestScene>(entity).unwrap().text = "original".into();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();

    assert!(!dispatch_canvas_link_click(&mut app.world, canvas, entity, "quest", 3, 1, Some("recordLink")));
    let entries = logs(&mut app.world);
    assert_eq!(entries.len(), 3, "{entries:?}");
    assert_eq!(entries[0].origin.hook, "recordLink");
    assert_eq!(entries[0].fault_kind, Some(ScriptFaultKind::RuntimeException));
    assert!(entries[0].message.contains("root failed"));
    assert_eq!(entries[1].origin.hook, "onCanvasLinkClick");
    assert_eq!(entries[1].origin.slot_id, Some(1));
    assert!(entries[1].message.contains("link failed"));
    assert_eq!(entries[2].message, "quest:original:0");
    assert_eq!(app.world.get::<TestScene>(entity).unwrap().text, "original");
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, [0.0; 3]);
}

#[test]
fn canvas_link_reports_committed_text_and_activation_per_dispatch() {
    let project = Project::new();
    project.write("assets/root.js", r#"
        export default { updateLink(ctx, id) { ctx.setText(ctx.findEntityByName("Link"), id); } };
    "#);
    project.write("assets/link.js", r#"
        export default { onCanvasLinkClick(ctx, id, span) {
            if (span === 0 && ctx.getText() !== id) throw Error("binding order");
            if (span === 1) ctx.setActive(ctx.findEntityByName("Target"), false);
        } };
    "#);
    let mut app = app();
    let canvas = app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/root.js")], 2)).id();
    let entity = app.world.spawn((TestScene::new("Link", 10), ScriptComponents::from_slots(vec![slot(1, "assets/link.js")], 2))).id();
    let target = app.world.spawn(TestScene::new("Target", 11)).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();

    assert!(dispatch_canvas_link_click(&mut app.world, canvas, entity, "new text", 0, 1, Some("updateLink")));
    assert_eq!(app.world.get::<TestScene>(entity).unwrap().text, "new text");
    assert!(!dispatch_canvas_link_click(&mut app.world, canvas, entity, "new text", 0, 2, Some("updateLink")));
    assert!(dispatch_canvas_link_click(&mut app.world, canvas, entity, "new text", 1, 1, None));
    assert!(!app.world.get::<SceneActive>(target).unwrap().0);
    assert!(!dispatch_canvas_link_click(&mut app.world, canvas, entity, "new text", 1, 2, None));
    assert!(logs(&mut app.world).is_empty());
}
