use super::{actions, sprites};
use crate::{control_actions::handle_unity_command, state::{EditorState, OpenMenu}, workspace::find_rect};
use crate::controls::scene_2d_gizmo_input::sprite_shape_gizmo as gizmo;
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform};
use me_render::SpriteShape2D;
use me_scene::{RectTransform, TransactionLog};
use me_ui::{UiRect, UiTree};

#[cfg(test)]
#[path = "tests/paste_menu.rs"]
mod paste_menu;

fn setup() -> (App, EditorState) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    (app, state)
}

fn command(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "unrouted operation {id}");
}

fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

fn create(state: &mut EditorState, app: &mut App) -> Entity {
    state.open_menu = OpenMenu::SceneContext;
    state.scene_ctx_point_2d = Some(Vec3::new(5.0, -7.0, 0.0));
    command(state, app, actions::CREATE);
    state.selected.unwrap()
}

fn ui(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    let pane = crate::inspector_panel::build_inspector(&mut tree, app, state, 200.0, 640.0);
    tree.set_root(pane);
    tree.compute_layout(200.0, 640.0);
    tree
}

#[test]
fn sprite_shape_inspector_create_and_attachment_guards() {
    let (mut app, mut state) = setup();
    let initial = history(&app);
    let shape = create(&mut state, &mut app);
    assert_eq!(history(&app), initial + 1);
    assert_eq!(app.world.get::<LocalTransform>(shape).unwrap().translation, [5.0, -7.0, 0.0]);
    assert_eq!(app.world.get::<SpriteShape2D>(shape), Some(&SpriteShape2D::default()));
    assert_eq!(actions::selected_point(&state, &app, shape), Some(0));
    command(&mut state, &mut app, actions::ADD);
    assert_eq!(history(&app), initial + 1);

    let canvas = app.world.spawn(RectTransform::default()).id();
    state.select_entity(Some(canvas), &app);
    command(&mut state, &mut app, actions::ADD);
    assert!(app.world.get::<SpriteShape2D>(canvas).is_none());
    let target = app.world.spawn(LocalTransform::default()).id();
    state.select_entity(Some(target), &app);
    state.locked_entities.insert(target.to_bits());
    command(&mut state, &mut app, actions::ADD);
    state.locked_entities.remove(&target.to_bits());
    state.is_playing = true;
    command(&mut state, &mut app, actions::ADD);
    assert_eq!(history(&app), initial + 1);
    state.is_playing = false;
    command(&mut state, &mut app, actions::ADD);
    assert!(app.world.get::<SpriteShape2D>(target).is_some());
    assert_eq!(history(&app), initial + 2);
}

#[test]
fn sprite_shape_inspector_narrow_layout_and_preview_history() {
    let (mut app, mut state) = setup();
    let owner = create(&mut state, &mut app);
    assert!(gizmo::select(&mut state, &app, owner, Some(2)));
    command(&mut state, &mut app, "Btn_ShapeNextPoint");
    assert_eq!(gizmo::selected_point(&state, &app, owner), Some(3));
    command(&mut state, &mut app, "Seg_ShapeMode_Broken");
    let tree = ui(&state, &app);
    let rect = |id| find_rect(&tree, id).unwrap_or_else(|| panic!("Missing {id}"));
    let body = rect("Fold_SpriteShape2DBody");
    for (x, y) in [("Input_ShapePtPosX", "Input_ShapePtPosY"), ("Input_ShapeLeftTanX", "Input_ShapeLeftTanY"), ("Input_ShapeRightTanX", "Input_ShapeRightTanY"), ("Input_ShapeFillUvOffX", "Input_ShapeFillUvOffY")] {
        let [a, b] = [rect(x), rect(y)];
        assert!(a.width >= 68.0 && b.width >= 68.0 && a.y + a.height <= b.y, "{x} {a:?}, {y} {b:?}");
    }
    let buttons = [rect("Seg_ShapeMode_Linear"), rect("Seg_ShapeMode_Cont"), rect("Seg_ShapeMode_Broken")];
    assert_eq!(buttons[2].x + buttons[2].width - buttons[0].x, 174.0);
    for siblings in tree.iter().filter(|(_, node)| node.name.starts_with("Shape") || node.name.ends_with("Row")) {
        let row = siblings.1;
        let controls = row.children.iter().filter_map(|&id| tree.get(id)).filter(|node| matches!(node.kind, me_ui::WidgetKind::Button { .. })).collect::<Vec<_>>();
        for (index, control) in controls.iter().enumerate() {
            let UiRect { x, y, width, height } = control.computed_rect;
            if y < body.y || y >= body.y + body.height { continue; }
            assert!(x >= body.x && x + width <= body.x + body.width && width >= 20.0 && height >= 20.0, "{} {x} {width}", control.name);
            assert!(controls[index + 1..].iter().all(|other| x + width <= other.computed_rect.x), "{} overlaps a sibling", control.name);
        }
    }

    let field = rect("Slider_ShapeEdgeWidth");
    let initial = history(&app);
    let thumb = rect("Slider_ShapeDetailTol::Thumb");
    let mut input = crate::controls::EditorInputController::default();
    input.cursor_px = [thumb.x + thumb.width * 0.5, thumb.y + thumb.height * 0.5];
    assert_eq!(crate::controls::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), "Slider_ShapeDetailTol");
    let tolerance = app.world.get::<SpriteShape2D>(owner).unwrap().spline_detail_tolerance;
    for phase in [winit::event::ElementState::Pressed, winit::event::ElementState::Released] {
        input.handle_mouse_button(winit::event::MouseButton::Left, phase, &tree, &mut state, &mut app, None);
        assert_eq!(app.world.get::<SpriteShape2D>(owner).unwrap().spline_detail_tolerance, tolerance);
        assert_eq!(history(&app), initial);
    }
    let old = app.world.get::<SpriteShape2D>(owner).unwrap().edge_width;
    assert!(super::fields::Slider::press(&mut state, &mut app, field, "Slider_ShapeEdgeWidth", field.x + field.width * 0.5, None));
    assert!(!gizmo::begin(&mut state, &app, owner));
    assert_ne!(app.world.get::<SpriteShape2D>(owner).unwrap().edge_width, old);
    assert_eq!(history(&app), initial);
    assert!(crate::controls::scene_2d_gizmo_input::cancel_sprite_shape(&mut state, &mut app));
    assert_eq!(app.world.get::<SpriteShape2D>(owner).unwrap().edge_width, old);
    assert!(super::fields::Slider::press(&mut state, &mut app, field, "Slider_ShapeEdgeWidth", field.x + field.width, None));
    assert!(super::fields::Slider::finish(&mut state, &mut app, true));
    assert_eq!(history(&app), initial + 1);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<SpriteShape2D>(owner).unwrap().edge_width, old);
}

#[test]
fn sprite_shape_inspector_missing_fill_does_not_change_edge() {
    let (mut app, mut state) = setup();
    let owner = create(&mut state, &mut app);
    actions::edit(&mut state, &mut app, owner, |shape| {
        shape.fill_sprite_path = "assets/missing-shape-fill.png".into();
        shape.fill_sprite_slice_id = 53;
    });
    let shape = app.world.get::<SpriteShape2D>(owner).unwrap();
    let fill = sprites::Slot::Fill.get(shape);
    assert!(sprites::feedback(&app, &state, sprites::Slot::Fill, &fill).error.is_some());
    let edge = sprites::Slot::Edge.get(shape);
    assert!(sprites::feedback(&app, &state, sprites::Slot::Edge, &edge).error.is_none());
    command(&mut state, &mut app, "ShapeFillClearBtn");
    let shape = app.world.get::<SpriteShape2D>(owner).unwrap();
    assert_eq!(sprites::Slot::Fill.get(shape), Default::default());
    assert_eq!(sprites::Slot::Edge.get(shape), edge);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(sprites::Slot::Fill.get(app.world.get::<SpriteShape2D>(owner).unwrap()), fill);
}

#[test]
fn sprite_shape_inspector_prefab_fields_have_independent_hits() {
    let (mut app, mut state) = setup();
    let mut source: me_scene::EntityRecord = ron::from_str(r#"(stable_id: 10, name: "Shape", tag: "", translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))"#).unwrap();
    source.sprite_shape_2d = Some(SpriteShape2D::default());
    let keys = me_scene::prefab_diff::prefab_field_ids(&source).into_iter().filter(|id| id.as_str().starts_with("sprite_shape_2d.")).map(|id| id.to_string()).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(keys.len(), 23);
    let prefab = me_scene::PrefabAsset { schema_version: me_scene::format::SCENE_SCHEMA_VERSION, name: "Shape".into(), entities: vec![source] };
    let source_ref = me_scene::PrefabSourceRef { guid: None, path: "assets/Shape.prefab.ron".into() };
    let owner = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source_ref, Vec3::ZERO).unwrap()[0];
    state.select_entity(Some(owner), &app);
    actions::edit(&mut state, &mut app, owner, |shape| { shape.fill_enabled = false; shape.edge_width = 0.5; });
    command(&mut state, &mut app, "RevertField_sprite_shape_2d.edge_width");
    let shape = app.world.get::<SpriteShape2D>(owner).unwrap();
    assert!(!shape.fill_enabled);
    assert_eq!(shape.edge_width, SpriteShape2D::default().edge_width);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<SpriteShape2D>(owner).unwrap().edge_width, 0.5);

    // Open the spline so End Cap and Cap Length controls render alongside all other 21 fields.
    app.world.get_mut::<SpriteShape2D>(owner).unwrap().is_closed = false;
    app.world.get_mut::<me_scene::PrefabInstanceNode>(owner).unwrap().overridden_fields = keys.clone();
    let tree = ui(&state, &app);
    let hits = state.prefab_ui.field_hits.borrow();
    let shown = hits.iter().filter(|(_, key)| keys.contains(key)).map(|(_, key)| key.clone()).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(shown, keys);
    for (id, key) in [("Btn_SpriteShapeEditSpline", "control_points"), ("ShapeFillSpritePickBtn", "fill_sprite"), ("ShapeEdgeSpritePickBtn", "edge_sprite"), ("Input_ShapeFillUvOffY", "fill_uv_offset")] {
        assert_eq!(hits.iter().filter(|(hit, _)| hit == id).map(|(_, key)| key.as_str()).collect::<Vec<_>>(), [format!("sprite_shape_2d.{key}")]);
    }
    for id in ["ShapeEditSplineRow::ovr_bar", "Chk_SpriteShapeEnabled::ovr_bar"] {
        let bar = tree.iter().find(|(_, node)| node.name == id).unwrap().1;
        assert_eq!((bar.style.width, bar.style.corner_radius, bar.style.fill_color), (Some(2.0), 0.0, crate::theme_ext::pk::IC_CANVAS));
    }
}

#[cfg(test)]
#[path = "tests/sprite_menu.rs"]
mod sprite_menu;
