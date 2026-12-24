use super::*;
use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use crate::menu_engine::MenuEntry;
use crate::state::{FocusPanel, OpenMenu};
use me_base::Quat;
use me_ecs::ParentEntity;
use me_physics::{BodyKind, RigidBody2D, SurfaceEffector2D, sample_physics_2d};
use me_scene::{SceneActive, SceneName, SceneOp, TransactionBatch, TransactionLog};
use winit::keyboard::KeyCode;

const SPEED: &str = "CanvasEdit_P2_SurfaceSpeed_0";
const SIZE: [f32; 2] = [900.0, 624.0];

fn fixture() -> (App, EditorState, Entity) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 20.0;
    state.show_gizmos = true;
    let entity = app.world.spawn((SceneName("Conveyor".into()), LocalTransform::IDENTITY, Collider2D { offset: [1.0, 0.0], ..Default::default() })).id();
    state.sync_after_scene_edit(&mut app);
    state.select_entity(Some(entity), &app);
    (app, state, entity)
}

fn value(app: &App, entity: Entity) -> SurfaceEffector2D { surface_effector::get(&app.world, entity).unwrap() }
fn depths(app: &App) -> [usize; 2] {
    let log = app.world.resource::<TransactionLog>();
    [log.undo_len(), log.redo_len()]
}

fn key(input: &mut EditorInputController, app: &mut App, state: &mut EditorState, code: KeyCode) {
    for pressed in [true, false] {
        input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, state, app, None);
    }
}

fn enter_speed(app: &mut App, state: &mut EditorState, input: &mut EditorInputController, text: &str, end: KeyCode) {
    assert!(super::super::begin_field(SPEED, state, app));
    input.handle_ime_commit(text, state);
    key(input, app, state, end);
}

#[test]
fn surface_effector_authoring_transactions() {
    let (mut app, mut state, entity) = fixture();
    let mut input = EditorInputController::default();
    let initial = depths(&app)[0];
    state.open_menu = OpenMenu::AddComponent;
    crate::component_search::reset(&mut state);
    input.handle_ime_commit("surface effector", &mut state);
    assert_eq!(crate::component_search::focused(&state, &app).as_deref(), Some(surface_effector::ADD));
    assert!(crate::menus::add_component_entries(&state, &app).iter().any(|item|
        matches!(item, MenuEntry::Item { id, label, enabled: true, .. } if id == surface_effector::ADD && label == "Surface Effector 2D")));
    assert!(super::super::handle_command(surface_effector::ADD, &mut state, &mut app));
    assert_eq!(depths(&app)[0], initial + 1);
    let before = value(&app, entity);
    assert!(before.enabled && before.speed == 0.0 && before.affect_layers == u32::MAX);

    assert!(super::super::begin_field(SPEED, &mut state, &app));
    for text in ["-", "1", ".", "2", "5"] { input.handle_ime_commit(text, &mut state); }
    assert_eq!(value(&app, entity).speed, 0.0);
    assert_eq!(depths(&app)[0], initial + 1);
    key(&mut input, &mut app, &mut state, KeyCode::Enter);
    assert_eq!(value(&app, entity).speed, -1.25);
    assert_eq!(depths(&app)[0], initial + 2);
    enter_speed(&mut app, &mut state, &mut input, "+7.25", KeyCode::Escape);
    assert_eq!(value(&app, entity).speed, -1.25);
    assert_eq!(depths(&app)[0], initial + 2);

    for (name, exit) in [("P2PopupCancel", false), ("P2PopupApply", true)] {
        for command in [surface_effector::MASK, "P2PopupNothing", "P2PopupLayer_31"] {
            assert!(super::super::popup_press(command, &mut state, &mut app));
        }
        assert_eq!(value(&app, entity).affect_layers, u32::MAX);
        assert!(super::super::popup_press(name, &mut state, &mut app));
        assert_eq!(value(&app, entity).affect_layers, if exit { 1 << 31 } else { u32::MAX });
    }
    assert_eq!(depths(&app)[0], initial + 3);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(value(&app, entity).affect_layers, u32::MAX);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(value(&app, entity).speed, 0.0);
    assert!(state.redo(&mut app).is_some());
    assert!(state.redo(&mut app).is_some());
    assert_eq!(value(&app, entity).speed, -1.25);
    assert_eq!(value(&app, entity).affect_layers, 1 << 31);

    let mut tree = UiTree::new();
    let parent = tree.spawn("Inspector", WidgetKind::Panel, UiStyle::default());
    super::super::build_inspector(&mut tree, &app, &state, parent, entity, 240.0);
    assert!(tree.iter().any(|(_, node)| node.name == SPEED));
    assert!(tree.iter().any(|(_, node)| node.name == surface_effector::MASK));
    let shown = |tree: &UiTree, prefix: &str| tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with(prefix) => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ");
    assert!(shown(&tree, "P2SurfaceSpeedRow").contains("Speed (units/s)"));
    assert!(shown(&tree, surface_effector::MASK).contains("Affect Layers"));

    assert!(super::super::handle_command("P2SurfaceEffectorEnabled", &mut state, &mut app));
    let edited = value(&app, entity);
    assert!(!edited.enabled);
    assert!(super::super::popup_press(surface_effector::MENU, &mut state, &mut app));
    assert!(super::super::popup_press(surface_effector::REMOVE, &mut state, &mut app));
    assert!(surface_effector::get(&app.world, entity).is_none());
    assert_eq!(depths(&app)[0], initial + 5);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(value(&app, entity), edited);

    let parent = app.world.spawn((SceneName("Belt root".into()), LocalTransform::IDENTITY)).id();
    app.world.entity_mut(entity).insert(ParentEntity(parent));
    state.commit_tx(&mut app, TransactionBatch { label: "Delete belt subtree".into(), ops: vec![SceneOp::Despawn { entity_bits: entity.to_bits() }, SceneOp::Despawn { entity_bits: parent.to_bits() }] }).unwrap();
    assert!(app.world.get_entity(entity).is_err());
    assert!(state.undo(&mut app).is_some());
    let recovered = app.world.query::<&SurfaceEffector2D>().single(&app.world).unwrap();
    assert_eq!(*recovered, edited);
}

#[test]
fn surface_effector_play_restores_edit_snapshot_and_history() {
    let (mut app, mut state, entity) = fixture();
    let mut input = EditorInputController::default();
    super::super::handle_command(surface_effector::ADD, &mut state, &mut app);
    enter_speed(&mut app, &mut state, &mut input, "-2.5", KeyCode::Enter);
    enter_speed(&mut app, &mut state, &mut input, "+4.25", KeyCode::Enter);
    assert!(state.undo(&mut app).is_some());
    let edit_value = value(&app, entity);
    let edit_local = *app.world.get::<LocalTransform>(entity).unwrap();
    let edit_history = depths(&app);
    let edit_dirty = state.scene_dirty;
    assert_eq!(edit_value.speed, -2.5);
    assert_eq!(edit_history[1], 1);

    state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
    assert!(state.is_playing);
    assert_eq!(sample_physics_2d(&app.world, &[], &[], &[]).fixed_step, 0);
    state.focus_panel = FocusPanel::Inspector;
    enter_speed(&mut app, &mut state, &mut input, "+8.75", KeyCode::Enter);
    for name in [surface_effector::MASK, "P2PopupNothing", "P2PopupApply"] {
        assert!(super::super::popup_press(name, &mut state, &mut app));
    }
    assert!(super::super::handle_command("P2SurfaceEffectorEnabled", &mut state, &mut app));
    let runtime = value(&app, entity);
    assert_eq!((runtime.enabled, runtime.speed, runtime.affect_layers), (false, 8.75, 0));
    app.world.spawn((SceneName("Play contact witness".into()), LocalTransform { translation: [1.0, 0.65, 0.0], ..LocalTransform::IDENTITY },
        RigidBody2D { enabled: true, kind: BodyKind::Dynamic, ..Default::default() }, Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, ..Default::default() }));
    app.tick_fixed_once();
    let stepped = sample_physics_2d(&app.world, &[], &[], &[]);
    assert_eq!(stepped.fixed_step, 1);
    assert!(!stepped.contacts.is_empty());
    app.world.get_mut::<LocalTransform>(entity).unwrap().translation = [5.0, 2.0, 0.0];
    state.exit_play_mode(&mut app);
    let restored = state.selected.unwrap();
    assert_eq!(value(&app, restored), edit_value);
    let transform = app.world.get::<LocalTransform>(restored).unwrap();
    assert_eq!((transform.translation, transform.rotation, transform.scale), (edit_local.translation, edit_local.rotation, edit_local.scale));
    assert_eq!(depths(&app), edit_history);
    assert_eq!(state.scene_dirty, edit_dirty);
    assert!(state.redo(&mut app).is_some());
    assert_eq!(value(&app, restored).speed, 4.25);

    state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
    assert!(state.is_playing);
    let at_start = sample_physics_2d(&app.world, &[], &[], &[]);
    assert_eq!(at_start.fixed_step, 0);
    assert!(at_start.contacts.is_empty());
    state.exit_play_mode(&mut app);
}

fn scene(app: &mut App, state: &EditorState, [w, h]: [f32; 2]) -> UiTree {
    let mut tree = UiTree::new();
    let pane = crate::viewport_tabs::build_scene_pane(&mut tree, app, state, w, h);
    tree.set_root(pane);
    tree.compute_layout(w, h);
    tree
}

fn preview_text<'a>(tree: &'a UiTree, id: &str) -> Option<(&'a str, f32)> {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id => Some((text.as_str(), node.computed_rect.y)),
        _ => None,
    })
}

fn arrow_contains(tree: &UiTree, point: Vec2, color: [f32; 4]) -> bool {
    tree.iter().any(|(_, node)| {
        if node.name != SURFACE_ARROW || node.style.fill_color != color { return false; }
        assert!(node.style.hit_test_transparent && node.style.overlay);
        let [x, y] = node.style.absolute_pos.unwrap();
        (x..=x + node.style.width.unwrap()).contains(&point.x) && (y..=y + node.style.height.unwrap()).contains(&point.y)
    })
}

#[test]
fn surface_effector_scene_preview_geometry_and_visibility() {
    let (mut app, mut state, entity) = fixture();
    let parent = app.world.spawn(LocalTransform { translation: [3.0, 4.0, 0.0], rotation: Quat::from_rotation_z(FRAC_PI_2).to_array(), ..LocalTransform::IDENTITY }).id();
    app.world.entity_mut(entity).insert((ParentEntity(parent), SurfaceEffector2D::default(), me_physics::OneWayPlatform2D::default()));
    let speed_id = "scene_view::surface_effector_speed";
    let has_arrow = |tree: UiTree| tree.iter().any(|(_, node)| node.name == SURFACE_ARROW);
    for (parent_scale, child_scale, speed, center_y, tip_y) in [
        ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 1.2, 5.0, -36.0),
        ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], -1.2, 5.0, 36.0),
        ([-2.0, 1.0, 1.0], [1.0, 1.0, 1.0], 1.2, 2.0, 36.0),
        ([1.0, 1.0, 1.0], [-2.0, 1.0, 1.0], 1.2, 6.0, 36.0),
        ([1.0, -1.0, 1.0], [1.0, -1.0, 1.0], 1.2, 5.0, -36.0),
        ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 0.0, 5.0, 0.0),
    ] {
        app.world.get_mut::<LocalTransform>(parent).unwrap().scale = parent_scale;
        app.world.get_mut::<LocalTransform>(entity).unwrap().scale = child_scale;
        app.world.get_mut::<SurfaceEffector2D>(entity).unwrap().speed = speed;
        state.sync_after_scene_edit(&mut app);
        let tree = scene(&mut app, &state, SIZE);
        let vp = tree.iter().find(|(_, n)| matches!(n.kind, WidgetKind::ViewportSlot { view_id: 0, .. })).unwrap().1.computed_rect;
        let origin = Vec2::new(vp.width, vp.height) * 0.5 + Vec2::new(3.0, -center_y) * (vp.height / 18.0);
        let color = if speed == 0.0 { crate::theme_ext::pk::MUTED } else { SURFACE_CYAN };
        assert!(arrow_contains(&tree, origin, color));
        assert!(arrow_contains(&tree, origin + Vec2::new(0.0, tip_y), color));
        if speed == 0.0 { assert!(arrow_contains(&tree, origin + Vec2::X * 5.0, color)); }
        else { assert!(!arrow_contains(&tree, origin - Vec2::new(0.0, tip_y * 0.5), color)); }
        let (label, y) = preview_text(&tree, speed_id).unwrap();
        assert_eq!(label, if speed == 0.0 { "0 units/s" } else { "1.2 units/s" });
        let (one_way_label, one_way_y) = preview_text(&tree, "scene_view::one_way_platform_label").unwrap();
        assert!(tree.iter().any(|(_, node)| node.name == ONE_WAY_ARROW));
        assert_eq!(one_way_label, "One Way");
        assert!(one_way_y - y >= 16.0);
    }

    state.cam_target = Vec3::new(3.0, 5.0, 0.0);
    let narrow = scene(&mut app, &state, [100.0, 300.0]);
    assert!(preview_text(&narrow, speed_id).is_none());
    assert!(has_arrow(narrow));
    state.show_gizmos = false;
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    state.show_gizmos = true;
    state.select_entity(None, &app);
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    state.select_entity(Some(entity), &app);
    app.world.get_mut::<SurfaceEffector2D>(entity).unwrap().enabled = false;
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    app.world.entity_mut(entity).insert(SurfaceEffector2D { affect_layers: 0, ..Default::default() });
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    app.world.entity_mut(entity).insert(SurfaceEffector2D::default());
    app.world.entity_mut(parent).insert(SceneActive(false));
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    app.world.entity_mut(parent).remove::<SceneActive>();
    app.world.get_mut::<Collider2D>(entity).unwrap().is_sensor = true;
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    app.world.get_mut::<Collider2D>(entity).unwrap().is_sensor = false;
    app.world.get_mut::<Collider2D>(entity).unwrap().enabled = false;
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    app.world.get_mut::<Collider2D>(entity).unwrap().enabled = true;
    app.world.get_mut::<Collider2D>(entity).unwrap().shape = ColliderShape2D::Edge { vertices: vec![[-1.0, 0.0], [1.0, 0.0]] };
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    app.world.get_mut::<Collider2D>(entity).unwrap().shape = ColliderShape2D::default();
    app.world.entity_mut(entity).insert(RigidBody2D { enabled: true, kind: BodyKind::Dynamic, ..Default::default() });
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    app.world.get_mut::<RigidBody2D>(entity).unwrap().enabled = false;
    assert!(has_arrow(scene(&mut app, &state, SIZE)));
    app.world.get_mut::<LocalTransform>(parent).unwrap().scale[0] = 0.0;
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));
    app.world.get_mut::<LocalTransform>(parent).unwrap().scale[0] = 1.0;
    app.world.entity_mut(entity).remove::<Collider2D>();
    assert!(!has_arrow(scene(&mut app, &state, SIZE)));

    app.world.entity_mut(entity).insert(Collider2D::default());
    assert!(has_arrow(scene(&mut app, &state, SIZE)));
    let mut tree = UiTree::new();
    crate::viewport_tabs::build_game_pane(&mut tree, &mut app, &state, SIZE[0], SIZE[1]);
    assert!(!has_arrow(tree));
}
