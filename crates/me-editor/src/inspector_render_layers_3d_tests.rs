use super::*;
use crate::{control_actions::handle_unity_command, selection::Selection, state::FocusPanel};
use me_ecs::LocalTransform;
use me_scene::TransactionLog;
use me_ui::WidgetKind;

fn inspector(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    crate::inspector_panel::build_inspector(&mut tree, app, state, 420.0, 1800.0);
    tree
}

fn id(tree: &UiTree, action: &str) -> String {
    tree.iter().find_map(|(_, node)| {
        (node.name.strip_prefix(EDIT).and_then(|name| name.split_once('@')).is_some_and(|(_, a)| a == action))
            .then(|| node.name.clone())
    }).unwrap()
}

fn press(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "{id}");
}

fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

#[test]
fn mixed_light_and_decal_masks_keep_other_bits_and_share_history() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let high = 1u32 << 31;
    let directional = app.world.spawn((LocalTransform::IDENTITY, DirectionalLight::default(), RenderTargetLayers3D { mask: high | 2 })).id();
    let point = app.world.spawn((LocalTransform::IDENTITY, PointLight::default(), RenderTargetLayers3D { mask: 2 })).id();
    let spot = app.world.spawn((LocalTransform::IDENTITY, SpotLight::default(), RenderTargetLayers3D { mask: high | 6 })).id();
    let decal = app.world.spawn((LocalTransform::IDENTITY, DecalProjector::default())).id();
    let owners = [directional, point, spot, decal];
    let masks = |app: &App| owners.map(|owner| current(app, owner));
    let before = [high | 2, 2, high | 6, u32::MAX];
    assert_eq!(masks(&app), before);
    state.select_entities(Selection::group(owners.to_vec()), &app);
    press(&mut state, &mut app, FOLD);

    let tree = inspector(&state, &app);
    let bit = id(&tree, "31");
    let mixed = format!("{bit}::mixed");
    let checked = format!("{}::ck", id(&tree, "1"));
    assert!(tree.iter().any(|(_, node)| node.name == mixed));
    assert!(tree.iter().any(|(_, node)| node.name == checked));
    let count = history(&app);
    press(&mut state, &mut app, &bit);
    assert_eq!(masks(&app), [high | 2, high | 2, high | 6, u32::MAX]);
    assert_eq!(history(&app), count + 1);
    assert!(app.world.get::<RenderTargetLayers3D>(decal).is_none());

    let tree = inspector(&state, &app);
    assert_eq!(id(&tree, "31"), bit);
    assert!(!tree.iter().any(|(_, node)| node.name == mixed));
    press(&mut state, &mut app, &bit);
    assert_eq!(masks(&app), [2, 2, 6, !high]);
    assert_eq!(history(&app), count + 2);
    state.undo(&mut app).unwrap();
    assert_eq!(masks(&app), [high | 2, high | 2, high | 6, u32::MAX]);
    assert!(app.world.get::<RenderTargetLayers3D>(decal).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(masks(&app), before);
    state.redo(&mut app).unwrap();
    state.redo(&mut app).unwrap();
    assert_eq!(masks(&app), [2, 2, 6, !high]);

    let tree = inspector(&state, &app);
    for (action, mask, steps) in [("all", u32::MAX, 3), ("none", 0, 4)] {
        let button = id(&tree, action);
        press(&mut state, &mut app, &button);
        assert_eq!(masks(&app), [mask; 4]);
        press(&mut state, &mut app, &button);
        assert_eq!(history(&app), count + steps);
    }
}

#[test]
fn stale_mask_commands_cannot_edit_another_selection_or_a_hidden_section() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let first = app.world.spawn((LocalTransform::IDENTITY, DirectionalLight::default())).id();
    let second = app.world.spawn((LocalTransform::IDENTITY, SpotLight::default())).id();
    let other = app.world.spawn((LocalTransform::IDENTITY, PointLight::default())).id();
    let select = |state: &mut EditorState, app: &App, target| state.select_entities(Selection::group(vec![first, target]), app);
    state.select_entity(Some(first), &app);
    press(&mut state, &mut app, FOLD);
    let stale_single = id(&inspector(&state, &app), "none");
    select(&mut state, &app, second);
    let stale = id(&inspector(&state, &app), "none");
    let count = history(&app);
    press(&mut state, &mut app, &stale_single);
    select(&mut state, &app, other);
    press(&mut state, &mut app, &stale);
    select(&mut state, &app, second);
    press(&mut state, &mut app, &stale);
    assert_eq!(history(&app), count);

    let latest = id(&inspector(&state, &app), "none");
    assert_ne!(latest, stale);
    state.locked_entities.insert(second.to_bits());
    press(&mut state, &mut app, &latest);
    let locked = inspector(&state, &app);
    let bit = id(&locked, "0");
    assert!(locked.iter().any(|(_, node)| node.name == bit && matches!(&node.kind, WidgetKind::Panel)));
    state.locked_entities.remove(&second.to_bits());
    app.world.entity_mut(second).remove::<SpotLight>();
    press(&mut state, &mut app, &latest);
    assert!(!inspector(&state, &app).iter().any(|(_, node)| node.name == FOLD));
    app.world.entity_mut(second).insert(SpotLight::default());
    press(&mut state, &mut app, &latest);
    assert_eq!(history(&app), count);

    let latest = id(&inspector(&state, &app), "none");
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some("assets/preview.txt".into());
    assert!(!inspector(&state, &app).iter().any(|(_, node)| node.name == FOLD));
    state.focus_panel = FocusPanel::Inspector;
    press(&mut state, &mut app, &latest);
    let restored = id(&inspector(&state, &app), "none");
    assert_ne!(restored, latest);
    assert_eq!(history(&app), count);

    press(&mut state, &mut app, "InspLockBtn");
    state.select_entity(Some(other), &app);
    press(&mut state, &mut app, &restored);
    assert_eq!([first, second, other].map(|owner| current(&app, owner)), [0, 0, u32::MAX]);
    assert_eq!(history(&app), count + 1);
}
