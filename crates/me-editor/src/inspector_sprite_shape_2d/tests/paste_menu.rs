use super::*;

#[test]
fn sprite_shape_point_and_uv_rows_use_current_picker_and_copy_pastes_one_edit() {
    let (mut app, mut state) = setup();
    let a = create(&mut state, &mut app);
    let b = create(&mut state, &mut app);
    let before_b = app.world.get::<SpriteShape2D>(b).unwrap().clone();
    state.select_entity(Some(a), &app);
    {
        let mut shape = app.world.get_mut::<SpriteShape2D>(a).unwrap();
        shape.control_points[0].position[0] -= 0.25;
        shape.fill_enabled = false;
        shape.edge_width = 0.375;
        shape.edge_uv_mode = me_render::EdgeUvMode::SeamlessStretch;
    }
    let original = app.world.get::<SpriteShape2D>(a).unwrap().clone();
    let before = history(&app);
    command(&mut state, &mut app, "Pick_ShapePoint");
    command(&mut state, &mut app, "ShapePick_1");
    assert_eq!(actions::selected_point(&state, &app, a), Some(1));
    assert_eq!(app.world.get::<SpriteShape2D>(a), Some(&original));
    assert_eq!(history(&app), before);
    command(&mut state, &mut app, "Pick_ShapeEdgeUvMode");
    command(&mut state, &mut app, "ShapePick_1");
    let mut copied = original;
    copied.edge_uv_mode = me_render::EdgeUvMode::ContinuousArcLength;
    assert_eq!(app.world.get::<SpriteShape2D>(a), Some(&copied));
    assert_eq!(actions::selected_point(&state, &app, a), Some(1));
    assert_eq!(history(&app), before + 1);
    command(&mut state, &mut app, "CompMenu_SpriteShape2D");
    command(&mut state, &mut app, "ShapePick_copy");
    assert_eq!(history(&app), before + 1);
    command(&mut state, &mut app, "CompMenu_SpriteShape2D");
    state.select_entity(Some(b), &app);
    command(&mut state, &mut app, "ShapePick_paste");
    assert_eq!(app.world.get::<SpriteShape2D>(b), Some(&before_b));
    assert_eq!(history(&app), before + 1);
    command(&mut state, &mut app, "CompMenu_SpriteShape2D");
    command(&mut state, &mut app, "ShapePick_paste");
    assert_eq!(app.world.get::<SpriteShape2D>(b), Some(&copied));
    assert_eq!(app.world.get::<SpriteShape2D>(a), Some(&copied));
    assert_eq!(actions::selected_point(&state, &app, b), Some(0));
    assert_eq!(history(&app), before + 2);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<SpriteShape2D>(b), Some(&before_b));
    assert_eq!(app.world.get::<SpriteShape2D>(a), Some(&copied));
}
