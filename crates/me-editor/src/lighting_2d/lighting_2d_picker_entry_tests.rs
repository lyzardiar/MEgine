use super::*;
use crate::menu_engine::MenuEntry;

// Narrow Inspectors expose the popover. Wide layouts use inline checkboxes.
const WIDTH: f32 = 200.0;
const HEIGHT: f32 = 1000.0;
const LAYERS: [(&str, &str); 5] = [
    ("Background", "-100"),
    ("Default", "0"),
    ("Gameplay", "100"),
    ("Foreground", "200"),
    ("Overlay2D", "300"),
];

fn form(app: &mut App, state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, WIDTH, HEIGHT);
    tree.set_root(root);
    tree.compute_layout(WIDTH, HEIGHT);
    crate::menus::attach_active_popover(&mut tree, root, app, state, WIDTH, HEIGHT);
    tree.compute_layout(WIDTH, HEIGHT);
    tree
}

fn click_row(
    control: &mut EditorInputController,
    tree: &UiTree,
    app: &mut App,
    state: &mut EditorState,
    id: &str,
) {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, point[0], point[1]), id);
    click(control, tree, app, state, point, MouseButton::Left);
}

fn check_rows(app: &App, state: &EditorState, picker: &str, prefix: &str, bits: u8) {
    let entries = crate::inspector_2d_actions::picker_entries(state, app);
    assert_eq!(state.canvas_picker.as_deref(), Some(picker));
    assert_eq!(entries.len(), LAYERS.len());
    for (index, (entry, (expected_name, expected_rank))) in entries.iter().zip(LAYERS).enumerate() {
        assert!(
            matches!(entry, MenuEntry::Item { id, label, shortcut, enabled: true, checked, .. }
            if id == &format!("{prefix}{index}")
            && label == expected_name && shortcut == expected_rank
            && *checked == (bits & (1 << index) != 0)),
            "{picker} row {index}"
        );
    }
}

fn mask(app: &App, entity: Entity, shadow: bool) -> &SortingLayerMask2D {
    if shadow {
        &app.world
            .get::<ShadowCaster2D>(entity)
            .unwrap()
            .target_sorting_layers
    } else {
        &app.world
            .get::<Light2D>(entity)
            .unwrap()
            .target_sorting_layers
    }
}

#[test]
fn lighting_2d_layer_picker_rows_toggle_only_one_component_and_restore_checks() {
    let (mut app, mut state) = setup();
    let mut input = EditorInputController::default();
    command(&mut app, &mut state, "Create_PointLight2D");
    let owner = state.selected.unwrap();
    command(&mut app, &mut state, "AddComp_ShadowCaster2D");
    let initial_history = undo_count(&app);

    for (shadow, picker, prefix, label) in [
        (
            false,
            "Drop_Light2dLayers",
            "Chk_Light2dLayer_",
            "Edit Light 2D",
        ),
        (
            true,
            "Drop_Shadow2dLayers",
            "Chk_Shadow2dLayer_",
            "Edit Shadow Caster 2D",
        ),
    ] {
        for index in 0..LAYERS.len() {
            let before = form(&mut app, &state);
            let body = find_rect(&before, "InspectorBody").unwrap();
            let content = find_rect(&before, "InspectorContent").unwrap();
            let target = find_rect(&before, picker).expect(picker);
            crate::panels::set_scroll_max(&mut state, 3, content.height - body.height + 16.0);
            let dy = target.y + target.height * 0.5 - (body.y + body.height * 0.5);
            crate::controls_ctx::route_wheel_scroll(
                [body.x + body.width * 0.5, body.y + body.height * 0.5],
                winit::event::MouseScrollDelta::LineDelta(0.0, -dy / 66.0),
                Some(&before), &mut state, &mut app,
            );
            let inspector = form(&mut app, &state);
            click_row(&mut input, &inspector, &mut app, &mut state, picker);
            let popup = form(&mut app, &state);
            check_rows(&app, &state, picker, prefix, 0b11111);
            let choice = format!("{prefix}{index}");
            if index == LAYERS.len() - 1 {
                key(&mut input, &mut app, &mut state, KeyCode::End);
                assert_eq!(
                    state.menu_navigation.focus.as_deref(),
                    Some(choice.as_str())
                );
                key(&mut input, &mut app, &mut state, KeyCode::Enter);
            } else {
                click_row(&mut input, &popup, &mut app, &mut state, &choice);
            }
            let changed = 0b11111 ^ (1 << index);
            assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
            check_rows(&app, &state, picker, prefix, changed);
            assert_eq!(mask(&app, owner, shadow).bits(), changed);
            assert_eq!(mask(&app, owner, !shadow), &SortingLayerMask2D::All);
            assert_eq!(undo_count(&app), initial_history + 1);
            state.close_menus();
            assert_eq!(state.undo(&mut app).as_deref(), Some(label));
            assert_eq!(mask(&app, owner, shadow), &SortingLayerMask2D::All);
            command(&mut app, &mut state, picker);
            check_rows(&app, &state, picker, prefix, 0b11111);
            state.close_menus();
        }
    }

    command(&mut app, &mut state, "Drop_Shadow2dLayers");
    let stale = form(&mut app, &state);
    app.world.entity_mut(owner).remove::<ShadowCaster2D>();
    click_row(
        &mut input,
        &stale,
        &mut app,
        &mut state,
        "Chk_Shadow2dLayer_0",
    );
    assert!(app.world.get::<ShadowCaster2D>(owner).is_none());
    assert_eq!(mask(&app, owner, false), &SortingLayerMask2D::All);
    assert_eq!(undo_count(&app), initial_history);
}

#[test]
fn lighting_2d_layer_picker_rejects_the_same_row_from_an_old_owner() {
    let (mut app, mut state) = setup();
    let mut input = EditorInputController::default();
    let mut spawn = |name: &str| {
        app.world
            .spawn((
                me_scene::SceneName(name.into()),
                me_ecs::LocalTransform::IDENTITY,
                Light2D::default(),
                ShadowCaster2D::default(),
            ))
            .id()
    };
    let first = spawn("First Light");
    let second = spawn("Second Light");
    let initial_history = undo_count(&app);
    for (shadow, picker, id) in [
        (false, "Drop_Light2dLayers", "Chk_Light2dLayer_2"),
        (true, "Drop_Shadow2dLayers", "Chk_Shadow2dLayer_2"),
    ] {
        state.select_entity(Some(first), &app);
        command(&mut app, &mut state, picker);
        let stale = form(&mut app, &state);
        state.select_entity(Some(second), &app);
        click_row(&mut input, &stale, &mut app, &mut state, id);
        assert_eq!(mask(&app, first, shadow), &SortingLayerMask2D::All);
        assert_eq!(mask(&app, second, shadow), &SortingLayerMask2D::All);

        command(&mut app, &mut state, picker);
        let live = form(&mut app, &state);
        click_row(&mut input, &stale, &mut app, &mut state, id);
        assert_eq!(mask(&app, second, shadow), &SortingLayerMask2D::All);
        assert_eq!(undo_count(&app), initial_history);

        click_row(&mut input, &live, &mut app, &mut state, id);
        assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
        assert_eq!(mask(&app, first, shadow), &SortingLayerMask2D::All);
        assert_eq!(mask(&app, second, shadow).bits(), 0b11011);
        assert_eq!(undo_count(&app), initial_history + 1);
        state.close_menus();
        state.undo(&mut app).unwrap();
        assert_eq!(mask(&app, second, shadow), &SortingLayerMask2D::All);
    }

    // The Inspector also presents direct checkboxes when it has enough width.
    let mut wide = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut wide, &app, &state, 460.0, HEIGHT);
    wide.set_root(root);
    wide.compute_layout(460.0, HEIGHT);
    click_row(
        &mut input,
        &wide,
        &mut app,
        &mut state,
        "Chk_Light2dLayer_Inline_2",
    );
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(mask(&app, first, false), &SortingLayerMask2D::All);
    assert_eq!(mask(&app, second, false).bits(), 0b11011);
}
