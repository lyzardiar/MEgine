use super::*;
use crate::tool_state::LightingTab;
use me_render::{DirectionalLight, PointLight};

fn hit(input: &mut EditorInputController, tree: &UiTree, app: &mut App, state: &mut EditorState, id: &str) {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let p = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, p[0], p[1]), id);
    click(input, tree, app, state, p, MouseButton::Left);
}

#[test]
fn inspector_point_shadow_controls_hit_and_undo() {
    let (mut app, mut state) = setup();
    let mut input = EditorInputController::default();
    command(&mut app, &mut state, "Create_PointLight2D");
    let entity = state.selected.unwrap();
    for (id, value) in [("Input_Light2dHeight", "2.5"), ("Input_Light2dFalloff", "3.5")] {
        let before = app.world.get::<Light2D>(entity).unwrap().clone();
        let history = undo_count(&app);
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 340.0, 1200.0);
        tree.set_root(root); tree.compute_layout(340.0, 1200.0);
        hit(&mut input, &tree, &mut app, &mut state, id);
        assert!(state.numeric_field.is_some());
        state.numeric_draft = value.into();
        key(&mut input, &mut app, &mut state, KeyCode::Enter);
        let changed = app.world.get::<Light2D>(entity).unwrap().clone();
        if id.contains("Height") { assert_eq!(changed.height, 2.5); }
        else { assert_eq!(changed.falloff_exponent, 3.5); }
        assert_eq!(undo_count(&app), history + 1);
        state.undo(&mut app); assert_eq!(app.world.get::<Light2D>(entity).unwrap(), &before);
        state.redo(&mut app); assert_eq!(app.world.get::<Light2D>(entity).unwrap(), &changed);
    }
    let before = app.world.get::<Light2D>(entity).unwrap().shadows_enabled;
    let history = undo_count(&app);
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 340.0, 1200.0);
    tree.set_root(root); tree.compute_layout(340.0, 1200.0);
    hit(&mut input, &tree, &mut app, &mut state, "Chk_Light2dShadowsEnabled");
    assert_eq!(app.world.get::<Light2D>(entity).unwrap().shadows_enabled, !before);
    assert_eq!(undo_count(&app), history + 1);
    state.undo(&mut app); assert_eq!(app.world.get::<Light2D>(entity).unwrap().shadows_enabled, before);
    state.redo(&mut app); assert_eq!(app.world.get::<Light2D>(entity).unwrap().shadows_enabled, !before);
}

#[test]
fn realtime_lighting_create_buttons_remain_clickable_with_existing_lights() {
    let (mut app, mut state) = setup();
    state.scene_is_2d = false;
    state.tools.light_tab = LightingTab::RealtimeLights;
    state.tools.light_folded.insert("LightSec_Sun".into());
    let mut input = EditorInputController::default();
    for (button, directional) in [("CreateDirLightBtn", true), ("CreateDirLightBtn", true), ("CreateLightBtn", false)] {
        let mut tree = UiTree::new();
        let root = crate::lighting_panel::build_lighting_panel(&mut tree, &app, &state, 400.0, 1000.0);
        tree.set_root(root); tree.compute_layout(400.0, 1000.0);
        let history = undo_count(&app);
        hit(&mut input, &tree, &mut app, &mut state, button);
        let entity = state.selected.unwrap();
        assert_eq!(app.world.get::<DirectionalLight>(entity).is_some(), directional);
        assert_eq!(app.world.get::<PointLight>(entity).is_some(), !directional);
        assert_eq!(undo_count(&app), history + 1);
        let name = app.world.get::<me_scene::SceneName>(entity).unwrap().0.clone();
        state.undo(&mut app); assert!(app.world.get_entity(entity).is_err());
        state.redo(&mut app);
        let restored = app.world.query::<(Entity, &me_scene::SceneName)>().iter(&app.world)
            .find(|(_, candidate)| candidate.0 == name).unwrap().0;
        assert_eq!(app.world.get::<DirectionalLight>(restored).is_some(), directional);
        assert_eq!(app.world.get::<PointLight>(restored).is_some(), !directional);
    }
}
