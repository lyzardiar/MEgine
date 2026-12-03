//! Windowless AF-04 checks on laid-out Scene and Game overlays.

use super::*;
use crate::theme_ext::pk;
use me_base::Quat;
use me_ecs::ParentEntity;
use me_scene::{CanvasComponentEdit, SceneActive, SceneName, SceneOp, TransactionBatch, TransactionLog};
use me_ui::{DockTab, UiRect};

const SIZE: [f32; 2] = [900.0, 624.0];
const FORCE: AreaDirectionalForce2D = AreaDirectionalForce2D { enabled: true, direction_degrees: 30.0, force_newtons: 60.0, affected_layers: 1 };

fn fixture(mirrored: bool) -> (App, EditorState, Entity, Option<Entity>) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 20.0;
    state.show_gizmos = true;
    let transform = LocalTransform { translation: [3.0, 4.0, 0.0], rotation: Quat::from_rotation_z(FRAC_PI_2).to_array(), ..Default::default() };
    let parent = mirrored.then(|| app.world.spawn((SceneName("Mirrored parent".into()), LocalTransform { scale: [-2.0, 3.0, 1.0], ..transform })).id());
    let collider = Collider2D { is_sensor: true, offset: if mirrored { [1.0, 0.0] } else { [1.0, -0.5] }, ..Default::default() };
    let entity = app.world.spawn((SceneName("Area".into()), if mirrored { LocalTransform::IDENTITY } else { transform }, collider, FORCE)).id();
    if let Some(parent) = parent { app.world.entity_mut(entity).insert(ParentEntity(parent)); }
    state.sync_after_scene_edit(&mut app);
    state.select_entity(Some(entity), &app);
    (app, state, entity, parent)
}

fn scene(app: &mut App, state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let pane = crate::viewport_tabs::build_scene_pane(&mut tree, app, state, SIZE[0], SIZE[1]);
    tree.set_root(pane);
    tree.compute_layout(SIZE[0], SIZE[1]);
    tree
}

fn strokes(tree: &UiTree) -> impl Iterator<Item = &me_ui::UiNode> { tree.iter().filter_map(|(_, n)| (n.name == AREA_ARROW).then_some(n)) }

fn verify_arrow(tree: &UiTree, zoom: f32, center: Vec2, degrees: f32, ready: bool) {
    let vp = tree.iter().find(|(_, n)| matches!(n.kind, WidgetKind::ViewportSlot { view_id: 0, .. })).unwrap().1.computed_rect;
    let parts: Vec<_> = strokes(tree).collect();
    assert!(!parts.is_empty());
    let color = if ready { [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 1.0] } else { pk::MUTED };
    assert!(parts.iter().all(|n| n.style.fill_color == color && n.style.hit_test_transparent && n.style.overlay));
    // Verify the submitted logical geometry before layout rounds it to pixel edges.
    let logical_rect = |n: &&me_ui::UiNode| {
        let [x, y] = n.style.absolute_pos.unwrap();
        UiRect { x, y, width: n.style.width.unwrap(), height: n.style.height.unwrap() }
    };
    let origin = Vec2::new(vp.width, vp.height) * 0.5 + Vec2::new(center.x, -center.y) * (vp.height / (0.9 * zoom));
    let direction = Vec2::from_angle(-degrees.to_radians());
    let tip = origin + direction * 36.0;
    let contains = |point: Vec2| parts.iter().any(|n| logical_rect(n).contains(point.x, point.y));
    if ready {
        let order = |p: &Vec2, q: &Vec2| p.dot(direction).total_cmp(&q.dot(direction));
        let centers = || parts.iter().map(logical_rect).map(|r| Vec2::new(r.x + r.width / 2.0, r.y + r.height / 2.0));
        let actual_origin = centers().min_by(order).unwrap();
        let actual_tip = centers().max_by(order).unwrap();
        assert!(actual_origin.distance(origin) < 0.01 && actual_tip.distance(tip) < 0.01, "expected {origin:?} → {tip:?}, got {actual_origin:?} → {actual_tip:?}");
        assert!((actual_origin.distance(actual_tip) - 36.0).abs() < 0.01);
        println!("AF-04 world ({:.3}, {:.3})/{degrees:.0}°, zoom {zoom:.0}: ({:.3}, {:.3}) → ({:.3}, {:.3}) logical px", center.x, center.y, actual_origin.x, actual_origin.y, actual_tip.x, actual_tip.y);
    }
    assert!(contains(origin + direction * 2.5));
    assert_eq!(contains(origin + direction * 7.0), ready);
    assert!(contains(origin + direction * 11.0));
    assert!(contains(tip));
    for angle in [-PI / 6.0, PI / 6.0] { assert!(contains(tip - Vec2::from_angle(angle).rotate(direction) * 7.0)); }
}

#[test]
fn projects_offset_and_mirrored_parent_at_two_zooms() {
    for (mirrored, center, angle) in [(false, Vec2::new(3.5, 5.0), 120.0), (true, Vec2::new(3.0, 2.0), 300.0)] {
        let (mut app, mut state, _, _) = fixture(mirrored);
        for zoom in [20.0, 40.0] {
            state.cam_distance = zoom;
            verify_arrow(&scene(&mut app, &state), zoom, center, angle, true);
        }
    }
}

#[test]
fn clips_the_arrow_with_its_anchor_outside_the_viewport() {
    let (mut app, mut state, _, _) = fixture(true);
    state.cam_target.x = 16.65;
    let tree = scene(&mut app, &state);
    let vp = tree.iter().find(|(_, n)| matches!(n.kind, WidgetKind::ViewportSlot { view_id: 0, .. })).unwrap().1.computed_rect;
    let parts: Vec<_> = strokes(&tree).map(|n| n.computed_rect).collect();
    assert!(parts.iter().any(|rect| (rect.x - vp.x).abs() < 0.01));
    assert!(parts.iter().all(|rect| rect.x >= vp.x && rect.y >= vp.y && rect.x + rect.width <= vp.x + vp.width && rect.y + rect.height <= vp.y + vp.height));
}

#[test]
fn refreshes_force_and_sensor_state_with_history() {
    let (mut app, mut state, entity, parent) = fixture(true);
    let center = Vec2::new(3.0, 2.0);
    let edit = |value| TransactionBatch { label: "Area force".into(), ops: vec![SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::AreaDirectionalForce2D(value)),
    }] };
    let log_len = app.world.resource::<TransactionLog>().undo_len();
    let stopped = AreaDirectionalForce2D { direction_degrees: 60.0, affected_layers: 0, ..FORCE };
    state.commit_tx(&mut app, edit(Some(stopped))).unwrap();
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), log_len + 1);
    verify_arrow(&scene(&mut app, &state), 20.0, center, 330.0, false);
    state.undo(&mut app).unwrap();
    verify_arrow(&scene(&mut app, &state), 20.0, center, 300.0, true);
    state.redo(&mut app).unwrap();
    verify_arrow(&scene(&mut app, &state), 20.0, center, 330.0, false);
    for force in [AreaDirectionalForce2D { enabled: false, ..FORCE }, AreaDirectionalForce2D { force_newtons: 0.0, ..FORCE }] {
        state.commit_tx(&mut app, edit(Some(force))).unwrap();
        verify_arrow(&scene(&mut app, &state), 20.0, center, 300.0, false);
    }
    state.commit_tx(&mut app, edit(Some(FORCE))).unwrap();
    let collider = app.world.get::<Collider2D>(entity).unwrap().clone();
    for invalid in [Collider2D { enabled: false, ..collider.clone() }, Collider2D { is_sensor: false, ..collider.clone() }] {
        app.world.entity_mut(entity).insert(invalid);
        assert_eq!(strokes(&scene(&mut app, &state)).count(), 0);
    }
    app.world.entity_mut(entity).remove::<Collider2D>();
    assert_eq!(strokes(&scene(&mut app, &state)).count(), 0);
    app.world.entity_mut(entity).insert(collider);
    let parent = parent.unwrap();
    app.world.entity_mut(parent).insert(SceneActive(false));
    assert_eq!(strokes(&scene(&mut app, &state)).count(), 0);
    app.world.entity_mut(parent).insert(SceneActive(true));
    app.world.get_mut::<LocalTransform>(entity).unwrap().scale[0] = 0.0;
    state.sync_after_scene_edit(&mut app);
    assert_eq!(strokes(&scene(&mut app, &state)).count(), 0);
}

#[test]
fn play_uses_published_pose_and_game_never_builds_the_arrow() {
    let (mut app, mut state, entity, _) = fixture(false);
    assert!(strokes(&scene(&mut app, &state)).next().is_some());
    state.select_entity(None, &app);
    assert_eq!(strokes(&scene(&mut app, &state)).count(), 0);
    state.select_entity(Some(entity), &app);
    state.show_gizmos = false;
    let without_gizmos = scene(&mut app, &state);
    assert_eq!(strokes(&without_gizmos).count(), 0);
    assert!(without_gizmos.iter().any(|(_, n)| n.name == "scene_view::physics_outline"));
    state.show_gizmos = true;
    state.scene_is_2d = false;
    assert_eq!(strokes(&scene(&mut app, &state)).count(), 0);
    state.scene_is_2d = true;

    me_physics::sync_bodies_and_colliders_2d(&mut app.world);
    state.is_playing = true;
    app.world.get_mut::<WorldTransform>(entity).unwrap().matrix = Mat4::from_translation(Vec3::new(-2.0, 0.0, 0.0)).to_cols_array();
    for paused in [false, true] {
        state.is_paused = paused;
        verify_arrow(&scene(&mut app, &state), 20.0, Vec2::new(3.5, 5.0), 120.0, true);
    }
    state.open_dock_panel("game_view", "Game", &["scene_view"]);
    for maximized in [false, true] {
        state.dock.maximized = maximized.then(|| DockTab::new("game_view", "Game", true));
        let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1280.0, 800.0);
        assert!(tree.iter().any(|(_, n)| matches!(n.kind, WidgetKind::ViewportSlot { view_id: 2, .. })));
        assert_eq!(strokes(&tree).count(), 0);
    }
}
