use super::*;

#[test]
fn line_menu_remove_clears_point_tool_and_undo_restores_authored_line() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let original = LineRenderer2D {
        points: vec![[-1.0, 0.0], [0.0, 2.0], [3.0, 0.0]],
        closed: true,
        width: 0.375,
        ..Default::default()
    };
    let a = app.world.spawn((LocalTransform::IDENTITY, original.clone())).id();
    let b = app.world.spawn((LocalTransform::IDENTITY, LineRenderer2D::default())).id();
    let run = |state: &mut EditorState, app: &mut App, id: &str| {
        assert!(crate::control_actions::handle_unity_command(id, state, app, None), "{id}");
    };
    let history = |app: &App| app.world.resource::<me_scene::TransactionLog>().undo_len();
    let before = history(&app);
    state.select_entity(Some(a), &app);
    run(&mut state, &mut app, MENU);
    state.select_entity(Some(b), &app);
    run(&mut state, &mut app, REMOVE);
    assert_eq!(app.world.get::<LineRenderer2D>(b), Some(&LineRenderer2D::default()));
    assert_eq!(history(&app), before);
    state.select_entity(Some(a), &app);
    run(&mut state, &mut app, EDIT);
    assert!(state.line_renderer_2d.edit_points);
    run(&mut state, &mut app, MENU);
    state.locked_entities.insert(a.to_bits());
    run(&mut state, &mut app, REMOVE);
    assert_eq!(app.world.get::<LineRenderer2D>(a), Some(&original));
    assert_eq!(history(&app), before);
    state.locked_entities.remove(&a.to_bits());
    run(&mut state, &mut app, MENU);
    run(&mut state, &mut app, REMOVE);
    assert!(app.world.get::<LineRenderer2D>(a).is_none());
    assert!(!state.line_renderer_2d.edit_points);
    assert!(state.line_renderer_2d.selected.is_none());
    assert_eq!(history(&app), before + 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Remove Line Renderer 2D"));
    assert_eq!(app.world.get::<LineRenderer2D>(a), Some(&original));
}
