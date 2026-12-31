use super::*;

#[test]
fn script_scene_gizmos_are_bounded_transactional_and_frame_local() {
    let project = Project::new();
    project.write("assets/gizmos.js", r#"
        export default {
            onUpdate(ctx) {
                ctx.gizmos.line([0, 0, 0], [1, 0, 0], [2, 0, 0, 1]);
                ctx.gizmos.rect2D([0, 0, 0], [1, 1, 0]);
                ctx.gizmos.circle2D([0, 0, 0], 1);
                for (let i = 0; i < 512; ++i) ctx.gizmos.line([0, 0, 0], [0, 1, 0]);
            },
        };
    "#);
    project.write("assets/fault.js", r#"
        export default {
            onUpdate(ctx) {
                ctx.gizmos.line([99, 0, 0], [1, 0, 0]);
                throw Error("gizmo rollback");
            },
        };
    "#);
    let mut app = app();
    app.world.insert_resource(ScriptSceneGizmos::default());
    app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![
        slot(1, "assets/fault.js"), slot(2, "assets/gizmos.js"),
    ], 3)));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    app.tick(0.01);
    let lines = app.world.resource::<ScriptSceneGizmos>().lines();
    assert_eq!(lines.len(), 512);
    assert_eq!(lines[0], ScriptGizmoLine { from: [0.0; 3], to: [1.0, 0.0, 0.0], color: [1.0, 0.0, 0.0, 1.0] });
    assert_eq!(lines[4].to, [0.0, 0.0, 0.0]);
    assert_eq!(lines[5].from, [1.0, 0.0, 0.0]);
    assert_eq!(lines[28].to, [1.0, 0.0, 0.0]);
    ScriptSceneGizmos::begin_frame(&mut app.world);
    assert!(app.world.resource::<ScriptSceneGizmos>().lines().is_empty());
    app.tick(0.01);
    assert_eq!(app.world.resource::<ScriptSceneGizmos>().lines().len(), 512);
    end_play_session(&mut app.world);
    assert!(app.world.resource::<ScriptSceneGizmos>().lines().is_empty());
}
