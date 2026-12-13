use super::*;
use crate::controls::EditorInputController;
use crate::inspector_actions::light3d::LightKind;
use crate::workspace::find_rect;
use me_scene::TransactionLog;
use winit::event::{ElementState, MouseButton};

fn setup() -> (App, EditorState, Entity, Entity) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    state.scene_is_2d = false;
    state.tools.light_tab = LightingTab::RealtimeLights;
    let mut light = |active| app.world.spawn((
        SceneName("Twin".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY,
        SceneActive(active), DirectionalLight::default(), PointLight::default(),
    )).id();
    let sun = light(true);
    let other = light(false);
    app.tick_edit_only();
    assert_eq!(find_sun_entity(&app), Some(sun));
    (app, state, sun, other)
}

fn handoff(app: &mut App, sun: Entity, other: Entity) {
    app.world.entity_mut(sun).insert(SceneActive(false));
    app.world.entity_mut(other).insert(SceneActive(true));
    app.tick_edit_only();
    assert_eq!(find_sun_entity(app), Some(other));
}

fn history(app: &App) -> usize {
    app.world.resource::<TransactionLog>().undo_len()
}

fn rgb(app: &App, entity: Entity) -> [f32; 3] {
    app.world.get::<DirectionalLight>(entity).unwrap().color
}

fn picker(app: &App, state: &EditorState) -> UiTree {
    assert_eq!(state.open_menu, OpenMenu::ColorPicker);
    let mut tree = UiTree::new();
    let root = tree.spawn("Window", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    let anchor = me_ui::UiRect { x: 400.0, y: 80.0, width: 80.0, height: 22.0 };
    crate::color_picker::attach_color_picker(&mut tree, root, app, state, anchor, [640.0, 480.0]);
    tree.compute_layout(640.0, 480.0);
    for id in ["Slider_ColorR", "Slider_ColorG", "Slider_ColorB"] {
        assert!(find_rect(&tree, id).is_some());
    }
    assert!(find_rect(&tree, "Slider_ColorA").is_none());
    tree
}

#[test]
fn audit_route_locked_directional_picker_drag_is_one_edit_and_preserves_point() {
    let (mut app, mut state, sun, other) = setup();
    state.select_entity(Some(sun), &app);
    assert!(handle_unity_command("InspLockBtn", &mut state, &mut app, None));
    state.select_entity(Some(other), &app);
    assert_eq!(state.inspected_entity(), Some(sun));
    let mut input = EditorInputController::default();
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 420.0, 1800.0);
    tree.set_root(root);
    tree.compute_layout(420.0, 1800.0);
    click_lighting(&mut input, &tree, &mut app, &mut state, "OpenColor_PointLight");
    assert_eq!(state.color_target, Some(ColorTarget::LightColor(sun, LightKind::Point)));
    picker(&app, &state);
    state.close_menus();
    click_lighting(&mut input, &tree, &mut app, &mut state, "OpenColor_DirLight");
    assert_eq!(state.color_target, Some(ColorTarget::LightColor(sun, LightKind::Directional)));
    let picker = picker(&app, &state);
    let before = rgb(&app, sun);
    let n = history(&app);
    let r = find_rect(&picker, "Slider_ColorR").unwrap();
    let y = r.y + r.height * 0.5;
    input.handle_cursor_moved(r.x + r.width * 0.5, y, Some(&picker), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &picker, &mut state, &mut app, None);
    assert_eq!(rgb(&app, sun)[0], 0.5);
    input.handle_cursor_moved(r.x + r.width * 0.25, y, Some(&picker), &mut state, &mut app);
    assert_eq!(history(&app), n);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &picker, &mut state, &mut app, None);
    let after = [0.25, before[1], before[2]];
    assert_eq!(rgb(&app, sun), after);
    assert_eq!(history(&app), n + 1);
    assert_eq!(rgb(&app, other), before);
    assert_eq!(app.world.get::<PointLight>(sun).unwrap().color, PointLight::default().color);
    state.close_menus();
    state.undo(&mut app).unwrap();
    assert_eq!(rgb(&app, sun), before);
    state.redo(&mut app).unwrap();
    assert_eq!(rgb(&app, sun), after);
}

#[test]
fn audit_route_sun_picker_stays_bound_across_source_change() {
    let (mut app, mut state, sun, other) = setup();
    state.select_entity(Some(other), &app);
    assert!(handle_unity_command("InspLockBtn", &mut state, &mut app, None));
    let tree = laid_out_lighting(&app, &state, 420.0, 900.0);
    let mut input = EditorInputController::default();
    click_lighting(&mut input, &tree, &mut app, &mut state, "OpenColor_Sun");
    assert_eq!(state.color_target, Some(ColorTarget::SunColor(sun)));
    let picker = picker(&app, &state);
    let before = rgb(&app, sun);
    let n = history(&app);
    click_lighting(&mut input, &picker, &mut app, &mut state, "Slider_ColorG");
    let after = [before[0], 0.5, before[2]];
    assert_eq!(rgb(&app, sun), after);
    assert_eq!(history(&app), n + 1);
    assert_eq!(state.inspected_entity(), Some(other));
    handoff(&mut app, sun, other);
    click_lighting(&mut input, &picker, &mut app, &mut state, "Slider_ColorB");
    assert_eq!(rgb(&app, sun), after);
    assert_eq!(rgb(&app, other), before);
    assert_eq!(history(&app), n + 1);
    state.close_menus();
    state.undo(&mut app).unwrap();
    assert_eq!(rgb(&app, sun), before);
    state.redo(&mut app).unwrap();
    assert_eq!(rgb(&app, sun), after);
    assert_eq!(rgb(&app, other), before);
}

#[test]
fn audit_route_sun_row_tracks_source_but_inventory_tracks_component() {
    let (mut app, mut state, sun, other) = setup();
    let mut input = EditorInputController::default();
    let old = laid_out_lighting(&app, &state, 420.0, 900.0);
    let source = format!("LightingSunSelect_{}", sun.to_bits());
    let row = format!("LightingSelect_Directional_{}", sun.to_bits());
    let n = history(&app);
    click_lighting(&mut input, &old, &mut app, &mut state, &source);
    assert_eq!(state.selected, Some(sun));
    assert_eq!(state.script_ui.reveal_hierarchy.get(), Some(sun));
    handoff(&mut app, sun, other);
    let current = laid_out_lighting(&app, &state, 420.0, 900.0);
    assert!(find_rect(&current, &source).is_none());
    let replacement = format!("LightingSunSelect_{}", other.to_bits());
    click_lighting(&mut input, &current, &mut app, &mut state, &replacement);
    assert_eq!(state.selected, Some(other));
    state.script_ui.reveal_hierarchy.set(None);
    click_lighting(&mut input, &old, &mut app, &mut state, &source);
    assert_eq!(state.selected, Some(other));
    assert_eq!(state.script_ui.reveal_hierarchy.get(), None);
    click_lighting(&mut input, &old, &mut app, &mut state, &row);
    assert_eq!(state.selected, Some(sun));
    assert_eq!(state.script_ui.reveal_hierarchy.get(), Some(sun));
    state.select_entity(Some(other), &app);
    app.world.entity_mut(sun).remove::<DirectionalLight>();
    click_lighting(&mut input, &old, &mut app, &mut state, &row);
    assert_eq!(state.selected, Some(other));
    assert_eq!(history(&app), n);
}
