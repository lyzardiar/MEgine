use super::*;
use me_ecs::SceneRecordId;
use me_physics::{ColliderShape2D, CompositeBuildError2D, PhysicsPlugin, QueryFilter2D, sync_bodies_and_colliders_2d};
use me_ui::{UiStyle, UiTree, WidgetKind};

fn fixture() -> (App, EditorState, Entity) {
    let mut app = App::new();
    app.add_plugin(me_app::CorePlugin).add_plugin(PhysicsPlugin);
    let group = app.world.spawn((LocalTransform::IDENTITY, SceneName("Union".into()), SceneRecordId(100), CompositeCollider2D::default())).id();
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.cam_target = me_base::Vec3::new(2.0, 2.0, 0.0);
    state.cam_distance = 10.0;
    state.selected = Some(group);
    (app, state, group)
}

fn source(app: &mut App, group: Entity, id: u64, min: [f32; 2], max: [f32; 2]) -> Entity {
    let (min, max) = (Vec2::from_array(min), Vec2::from_array(max));
    let shape = ColliderShape2D::Cuboid { half_extents: ((max - min) * 0.5).to_array() };
    app.world.spawn((LocalTransform::from_translation(min.midpoint(max).extend(0.0)), SceneName("Source".into()), SceneRecordId(id),
        Collider2D { shape, ..Default::default() }, CompositeMember2D { group: RuntimeBodyBinding::Entity { entity: group, stable_id: 100 } })).id()
}

fn overlay(app: &App, state: &EditorState, model: &SceneOutline) -> (UiTree, me_ui::UiNodeId) {
    let mut tree = UiTree::new();
    let root = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle {
        width: Some(500.0), height: Some(400.0), clip_children: true, ..Default::default()
    });
    tree.set_root(root);
    model.draw(&mut tree, root, app, state, [500.0, 400.0]);
    tree.compute_layout(500.0, 400.0);
    crate::rect_tool_layout::finalize_strokes(&mut tree);
    (tree, root)
}

#[test]
fn composite_scene_hole_islands_and_screen_strokes_match_one_publication() {
    let (mut app, mut state, group) = fixture();
    for (index, (min, max)) in [
        ([0.0, 0.0], [4.0, 1.0]), ([0.0, 3.0], [4.0, 4.0]), ([0.0, 1.0], [1.0, 3.0]), ([3.0, 1.0], [4.0, 3.0]),
        ([4.0, 4.0], [5.0, 5.0]),
    ].into_iter().enumerate() { source(&mut app, group, 101 + index as u64, min, max); }
    refresh_edit_snapshot(&mut app, &state);
    let published = frame(&app, &state).unwrap();
    let rings = &published.composite_snapshot(group).unwrap().rings;
    assert_eq!((rings.iter().filter(|ring| !ring.is_hole).count(), rings.iter().filter(|ring| ring.is_hole).count()), (2, 1));
    assert!(published.intersect_point(Vec2::splat(2.0), QueryFilter2D::default()).is_empty());
    assert_eq!(published.intersect_point(Vec2::splat(4.0), QueryFilter2D::default()), [group]);
    drop(published);
    let model = SceneOutline::collect(&app, &state);
    assert_eq!(model.suppressed.len(), 5);
    assert_eq!(model.outlines.iter().filter_map(|outline| outline.label.as_deref()).filter(|name| name.starts_with("Island ")).count(), 2);
    let (tree, root) = overlay(&app, &state, &model);
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("scene_view::composite_")) {
        assert!(node.style.hit_test_transparent, "{}", node.name);
        let rect = node.computed_rect;
        assert_eq!(tree.hit_test(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), Some(root));
        if node.name.contains("::composite_stroke::Hole") { assert!(!rect.contains(250.0, 200.0)); }
    }
    assert_eq!(tree.hit_test(250.0, 200.0), Some(root));
    assert!(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Island 2")));
    assert!(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Hole")));
    let dash_width = |tree: &UiTree| {
        tree.iter().filter(|(_, node)| node.name == "scene_view::composite_stroke::Hole")
            .map(|(_, node)| node.computed_rect.width.max(node.computed_rect.height)).fold(0.0, f32::max)
    };
    assert!((dash_width(&tree) - 5.0).abs() < 0.01);
    state.cam_distance *= 0.8;
    let (zoomed, _) = overlay(&app, &state, &model);
    assert!((dash_width(&zoomed) - 5.0).abs() < 0.01);
}

#[test]
fn composite_scene_withdraws_failed_rings_and_uses_registered_sources() {
    let (mut app, mut state, group) = fixture();
    let a = source(&mut app, group, 101, [0.0, 0.0], [2.0, 1.0]);
    let b = source(&mut app, group, 102, [2.0, 0.0], [4.0, 1.0]);
    state.selected = Some(a);
    refresh_edit_snapshot(&mut app, &state);
    let preview = SceneOutline::collect(&app, &state);
    let [ring] = preview.outlines.as_slice() else { panic!("expected only one effective ring"); };
    assert!(ring.points.iter().zip(ring.points.iter().cycle().skip(1)).all(|(a, b)| a.x != 2.0 || b.x != 2.0));
    assert!(!authored_source_visible(&state, a));
    assert!(set_authored_source_visible(&app, &state, a, true));
    assert!(SceneOutline::collect(&app, &state).outlines.iter().any(|outline| outline.kind == Kind::Authored));
    let get_generation = |app: &App, state: &EditorState| frame(app, state).unwrap().composite_snapshot(group).unwrap().generation;
    let prior = get_generation(&app, &state);
    let seq = frame(&app, &state).unwrap().composite_publication();
    refresh_edit_snapshot(&mut app, &state);
    assert_eq!(get_generation(&app, &state), prior);
    assert!(frame(&app, &state).unwrap().composite_publication() > seq);
    assert_eq!(app.world.resource::<PhysicsWorld2D>().composite_publication(), 0);

    let saved = app.world.get::<Collider2D>(b).unwrap().shape.clone();
    app.world.get_mut::<Collider2D>(b).unwrap().shape = ColliderShape2D::Ball { radius: 100.0 };
    refresh_edit_snapshot(&mut app, &state);
    let failed = SceneOutline::collect(&app, &state);
    assert_eq!(failed.outlines.iter().map(|outline| outline.kind).collect::<Vec<_>>(), [Kind::Fallback; 2]);
    assert_eq!(failed.outlines.iter().map(|outline| outline.label.as_deref()).collect::<Vec<_>>(), [Some("#101 Source"), Some("#102 Source")]);
    assert!(matches!(frame(&app, &state).unwrap().composite_group_issue(group), Some(CompositeIssue2D::BuildFailed(CompositeBuildError2D::CurveLimit { .. }))));
    app.world.get_mut::<Collider2D>(b).unwrap().enabled = false;
    app.world.get_mut::<CompositeCollider2D>(group).unwrap().enabled = false;
    refresh_edit_snapshot(&mut app, &state);
    let disabled = SceneOutline::collect(&app, &state);
    assert_eq!(disabled.outlines.len(), 1);
    assert!(disabled.notes.iter().any(|note| note.contains("Collider disabled")));
    app.world.get_mut::<Collider2D>(b).unwrap().enabled = true;
    app.world.get_mut::<Collider2D>(b).unwrap().shape = saved;
    app.world.get_mut::<CompositeCollider2D>(group).unwrap().enabled = true;
    refresh_edit_snapshot(&mut app, &state);
    assert!(get_generation(&app, &state) > prior);
    assert_eq!(frame(&app, &state).unwrap().composite_member_status(a), Some(CompositeMemberStatus2D::Consumed { group }));
    assert!(SceneOutline::collect(&app, &state).outlines.iter().all(|outline| outline.kind != Kind::Fallback));

    sync_bodies_and_colliders_2d(&mut app.world);
    state.is_playing = true;
    state.is_paused = true;
    let live = frame(&app, &state).unwrap().composite_publication();
    app.world.get_mut::<CompositeCollider2D>(group).unwrap().enabled = false;
    refresh_edit_snapshot(&mut app, &state);
    assert_eq!(frame(&app, &state).unwrap().composite_publication(), live);
    assert_eq!(SceneOutline::collect(&app, &state).outlines[0].kind, Kind::Outer);
    assert!(!authored_source_visible(&state, a));
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(SceneOutline::collect(&app, &state).outlines[0].kind, Kind::Fallback);

    state.is_playing = false;
    state.is_paused = false;
    app.world.despawn(group);
    let replacement = app.world.spawn((LocalTransform::IDENTITY, SceneName("Union".into()), SceneRecordId(200), CompositeCollider2D::default())).id();
    refresh_edit_snapshot(&mut app, &state);
    let missing = frame(&app, &state).unwrap();
    assert_eq!(missing.composite_member_status(a), Some(CompositeMemberStatus2D::Fallback { group: None, issue: CompositeIssue2D::MissingGroup(100) }));
    assert_eq!(missing.composite_group_issue(replacement), Some(CompositeIssue2D::Empty));
    assert_eq!(app.world.get::<CompositeMember2D>(a).unwrap().group, RuntimeBodyBinding::Entity { entity: group, stable_id: 100 });
}
