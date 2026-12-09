use super::*;
use crate::workspace::find_rect;
use me_physics::Collider2D;
use me_scene::{SceneName, TransactionLog};

const X: &str = "CanvasEdit_P2_PlatformUp_0";
const Y: &str = "CanvasEdit_P2_PlatformUp_1";
const ARC: &str = "CanvasEdit_P2_PlatformArc_0";

fn inspector(app: &App, state: &EditorState, entity: Entity, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { direction: me_ui::FlexDir::Column, ..Default::default() });
    tree.set_root(root);
    super::super::build_inspector(&mut tree, app, state, root, entity, width);
    tree.compute_layout(width, 1000.0);
    crate::insp_widgets::finalize_sliders(&mut tree);
    tree.compute_layout(width, 1000.0);
    tree
}

fn text(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with(prefix) => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

#[test]
fn platform_effector_authoring_layout_drafts_and_history() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let entity = app.world.spawn((LocalTransform::IDENTITY, SceneName("Platform".into()))).id();
    state.select_entity(Some(entity), &app);
    let undo_len = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let initial = undo_len(&app);
    state.open_menu = OpenMenu::AddComponent;
    crate::inspector_panel::trail::reset_search(&mut state);
    let mut input = crate::controls::EditorInputController::default();
    input.handle_ime_commit("One-Way Platform 2D", &mut state);
    let matching = |state: &EditorState, app: &App| crate::menus::add_component_entries(state, app).iter()
        .filter(|item| matches!(item, MenuEntry::Item { id, label, enabled: true, .. } if id == ADD && label == TITLE)).count();
    assert_eq!(matching(&state, &app), 1);
    assert!(command(ADD, &mut state, &mut app));
    assert_eq!(get(&app.world, entity), Some(OneWayPlatform2D::default()));
    assert_eq!(undo_len(&app), initial + 1);
    assert!(menu_entry(&state, &app, Some(entity)).is_none());
    assert!(text(&inspector(&app, &state, entity, 200.0), "P2PlatformEffectorStatus").contains("Requires an enabled solid 2D collider."));
    app.world.entity_mut(entity).insert(Collider2D { is_sensor: true, ..Default::default() });
    assert!(text(&inspector(&app, &state, entity, 200.0), "P2PlatformEffectorStatus").contains("One-way filtering is skipped while a Trigger is enabled."));
    app.world.get_mut::<Collider2D>(entity).unwrap().is_sensor = false;

    for width in [200.0, 360.0] {
        let tree = inspector(&app, &state, entity, width);
        let rect = |id| find_rect(&tree, id).unwrap();
        for id in [X, Y, SLIDER, ARC, DEPTH, MENU, "P2PlatformUp", "P2PlatformRight"] {
            let bounds = rect(id);
            assert!(bounds.width >= 20.0 && bounds.x >= 0.0 && bounds.x + bounds.width <= width, "{id}: {bounds:?}");
        }
        if width == 200.0 {
            assert!(rect(X).y + rect(X).height <= rect(Y).y);
            assert!(rect(SLIDER).y + rect(SLIDER).height <= rect(ARC).y);
            assert!(rect("P2PlatformUp").y < rect("P2PlatformRight").y);
        } else {
            assert_eq!(rect(X).y, rect(Y).y);
            assert_eq!(rect(X).width, rect(Y).width);
            assert_eq!(rect(SLIDER).y, rect(ARC).y);
            assert_eq!(rect("P2PlatformUp").y, rect("P2PlatformRight").y);
        }
    }

    let tree = inspector(&app, &state, entity, 360.0);
    let rect = find_rect(&tree, SLIDER).unwrap();
    let point = [rect.x + rect.width * 89.0 / 179.0, rect.y + 12.0];
    assert!(pointer(&tree, point, MouseButton::Left, ElementState::Pressed, &mut state, &mut app));
    assert_eq!(preview_value(&state, &app, entity).unwrap().surface_arc_deg, 90.0);
    assert_eq!(undo_len(&app), initial + 1);
    assert!(cancel_drag(&mut state));
    assert_eq!(preview_value(&state, &app, entity).unwrap().surface_arc_deg, 120.0);
    assert!(pointer(&tree, point, MouseButton::Left, ElementState::Pressed, &mut state, &mut app));
    assert!(pointer(&tree, point, MouseButton::Left, ElementState::Released, &mut state, &mut app));
    assert_eq!(get(&app.world, entity).unwrap().surface_arc_deg, 90.0);
    assert_eq!(undo_len(&app), initial + 2);

    let edit = |state: &mut EditorState, app: &App, id, value: &str| {
        assert!(super::super::begin_field(id, state, app));
        state.numeric_draft = value.into();
    };
    for (value, expected) in [("0", 1.0), ("181", 180.0)] {
        edit(&mut state, &app, ARC, value);
        super::super::commit_field(&mut state, &mut app, true);
        assert_eq!(get(&app.world, entity).unwrap().surface_arc_deg, expected);
    }
    edit(&mut state, &app, ARC, "NaN");
    super::super::commit_field(&mut state, &mut app, false);
    assert!(text(&inspector(&app, &state, entity, 200.0), "P2PlatformArcError").contains("Enter a finite number."));
    assert_eq!(preview_value(&state, &app, entity).unwrap().surface_arc_deg, 180.0);
    assert_eq!(undo_len(&app), initial + 4);
    super::super::cancel_draft(&mut state);
    assert!(command("P2PlatformRight", &mut state, &mut app));
    assert_eq!(get(&app.world, entity).unwrap().local_up, [1.0, 0.0]);
    edit(&mut state, &app, X, "2");
    assert!(super::super::same_draft_group(&state, Y));
    edit(&mut state, &app, Y, "2");
    let diagonal = [std::f32::consts::FRAC_1_SQRT_2; 2];
    assert_eq!(preview_value(&state, &app, entity).unwrap().local_up, diagonal);
    super::super::commit_field(&mut state, &mut app, true);
    assert_eq!(get(&app.world, entity).unwrap().local_up, diagonal);
    edit(&mut state, &app, X, "0");
    edit(&mut state, &app, Y, "0");
    super::super::commit_field(&mut state, &mut app, true);
    assert!(text(&inspector(&app, &state, entity, 200.0), "P2PlatformUpError").contains(DIRECTION_ERROR));
    super::super::cancel_draft(&mut state);
    assert_eq!(undo_len(&app), initial + 6);

    assert!(command(ENABLE, &mut state, &mut app));
    let disabled = get(&app.world, entity).unwrap();
    assert!(!disabled.enabled);
    assert!(super::super::popup_press(MENU, &mut state, &mut app));
    assert!(super::super::popup_press(REMOVE, &mut state, &mut app));
    assert_eq!(get(&app.world, entity), None);
    assert_eq!(undo_len(&app), initial + 8);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(get(&app.world, entity), Some(disabled));
    assert!(state.undo(&mut app).is_some());
    assert!(get(&app.world, entity).unwrap().enabled);
    assert!(state.redo(&mut app).is_some());
    assert_eq!(get(&app.world, entity), Some(disabled));
    assert!(state.redo(&mut app).is_some());
    assert_eq!(get(&app.world, entity), None);
}

#[test]
fn platform_effector_authoring_play_reads_snapshot_and_restores_history() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let entity = app.world.spawn((LocalTransform::IDENTITY, SceneName("Platform".into()), Collider2D::default())).id();
    state.sync_after_scene_edit(&mut app);
    state.select_entity(Some(entity), &app);
    assert!(command(ADD, &mut state, &mut app));
    assert!(command(ENABLE, &mut state, &mut app));
    let saved = get(&app.world, entity).unwrap();
    let undo_len = app.world.resource::<TransactionLog>().undo_len();
    state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
    assert!(state.is_playing);
    let entity = state.inspected_entity().unwrap();
    app.world.get_mut::<OneWayPlatform2D>(entity).unwrap().surface_arc_deg = 40.0;
    let tree = inspector(&app, &state, entity, 360.0);
    assert!(find_rect(&tree, ARC).is_none());
    assert_eq!(text(&tree, "P2Readonly::P2_PlatformArc_0"), "120");
    assert!(command(ENABLE, &mut state, &mut app));
    assert!(!get(&app.world, entity).unwrap().enabled);
    state.exit_play_mode(&mut app);
    let entity = state.inspected_entity().unwrap();
    assert_eq!(get(&app.world, entity), Some(saved));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), undo_len);
}
