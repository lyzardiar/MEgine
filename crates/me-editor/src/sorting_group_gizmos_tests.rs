use super::*;
use crate::state::FocusPanel;
use me_ecs::{ParentEntity, SceneActive, WorldTransform};

fn find<'a>(tree: &'a UiTree, name: &str) -> Option<&'a me_ui::UiNode> {
    tree.iter().find_map(|(_, node)| (node.name == name).then_some(node))
}

fn view(id: u32, [w, h]: [f32; 2]) -> (UiTree, UiNodeId) {
    let mut tree = UiTree::new();
    let root = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: id, title: String::new() },
        UiStyle { width: Some(w), height: Some(h), clip_children: true, ..Default::default() });
    tree.set_root(root);
    (tree, root)
}

#[test]
fn sorting_group_geometry_has_exact_patterns_and_clips_long_edges() {
    assert_eq!(clipped_segments(0.0, 25.0, 26.0, Mark::Root).collect::<Vec<_>>(), [(0.0, 6.0), (12.0, 6.0), (24.0, 1.0)]);
    assert_eq!(clipped_segments(-24.0, 40.0, 15.0, Mark::Nested).collect::<Vec<_>>(), [(0.0, 6.0), (12.0, 3.0)]);
    assert_eq!(clipped_segments(0.0, 25.0, 26.0, Mark::Escaped).collect::<Vec<_>>(), [(0.0, 8.0), (12.0, 8.0), (24.0, 1.0)]);
    assert_eq!(clipped_segments(0.0, 25.0, 26.0, Mark::Disabled).collect::<Vec<_>>(), [(4.0, 2.0), (12.0, 2.0), (20.0, 1.0)]);
}

#[test]
fn sorting_group_world_bounds_expand_three_pixels_and_escape_guards_extend_six() {
    let mut app = App::new();
    let group = app.world.spawn(SortingGroup::default()).id();
    let mut state = EditorState::default();
    state.selected = Some(group);
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 6.0 / 0.9;
    let size = [420.0, 300.0];
    let (mut tree, root) = view(0, size);
    let viewport = UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] };
    let points = [Vec3::new(-1.0, -2.0, 0.0), Vec3::new(1.0, -2.0, 0.0), Vec3::new(1.0, 2.0, 0.0), Vec3::new(-1.0, 2.0, 0.0)];
    draw_bounds(&mut tree, root, &state, viewport, group, Bounds::from_corners(points), Vec3::ZERO, Mark::Escaped, "Root Escape", pk::IC_LIGHT);
    let key = format!("SortingGroupBounds_{}", group.to_bits());
    let corner: Vec<_> = tree.iter().filter_map(|(_, node)| (node.name == format!("{key}::corner")).then_some(node)).collect();
    assert_eq!(corner.len(), 8);
    let corner_pos = Vec2::from_array(corner[0].style.absolute_pos.unwrap());
    assert!(corner_pos.distance(Vec2::new(157.0, 47.0)) < 1e-4);
    assert_eq!((corner[0].style.width, corner[0].style.height), (Some(6.0), Some(1.5)));
    assert!(corner.iter().all(|item| item.style.corner_radius == 0.0 && item.style.fill_color == pk::IC_LIGHT));
}

#[test]
fn sorting_group_empty_target_is_transparent_and_scene_only() {
    let mut app = App::new();
    let mut state = EditorState::default();
    let group = app.world.spawn(SortingGroup::default()).id();
    state.selected = Some(group);
    state.scene_is_2d = true;
    state.show_gizmos = true;
    let size = [480.0, 320.0];
    let (mut tree, root) = view(0, size);
    draw(&mut tree, root, &app, &state, size);
    tree.compute_layout(size[0], size[1]);

    let id = format!("SortingGroupBounds_{}", group.to_bits());
    assert!(!find(&tree, &id).unwrap().style.overlay);
    let targets: Vec<_> = tree.iter().filter_map(|(_, node)| (node.name == format!("{id}::target")).then_some(node)).collect();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].style.width, Some(12.0));
    assert_eq!(targets[1].style.height, Some(12.0));
    assert!(targets.iter().all(|node| node.style.corner_radius == 0.0));
    let painted = me_ui::UiPainter::collect(&tree);
    assert_eq!(painted.overlay_sdf_rects.iter().filter(|rect| rect.fill_color == pk::IC_IMAGE && rect.corner_radii == [0.0; 4]).count(), 2);
    let center = rect_tool::screen_at(&state, Vec3::ZERO, UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] });
    let hit = tree.hit_test(center.x, center.y).unwrap();
    assert_eq!(crate::controls_ctx::resolve_hit(&tree, hit).unwrap().0, "scene_view");
    assert!(focus(&mut state, &app, group));
    assert!((state.cam_distance * 0.9 - 6.0).abs() < 1e-6);
    assert_eq!(state.cam_target, app.world.get::<WorldTransform>(group).unwrap().translation());

    for id in [2, 1] {
        let (mut tree, root) = view(id, size);
        draw(&mut tree, root, &app, &state, size);
        assert_eq!(tree.iter().count(), 1);
    }
    state.tools.frame_dbg.target = crate::tool_state::frame_debugger_actions::Target::Scene;
    state.tools.frame_dbg.status = crate::tool_state::frame_debugger_actions::Status::Frozen;
    let (mut tree, root) = view(0, size);
    draw(&mut tree, root, &app, &state, size);
    assert_eq!(tree.iter().count(), 1);
}

#[test]
fn sorting_group_stack_anchors_collapses_and_scrolls() {
    let mut app = App::new();
    let mut state = EditorState::default();
    let group = app.world.spawn(SortingGroup::default()).id();
    let mut slots = Vec::new();
    for i in 0..7 {
        let entity = app.world.spawn_empty().id();
        slots.push(Slot { entity, step: World2dSortStep { key: (0, 0, 0, i), entity_bits: entity.to_bits(), step_kind: World2dStepKind::Sprite },
            caption: "Default:0".into(), is_self: false });
    }
    let build = |state: &EditorState, size: [f32; 2], hint| {
        let (mut tree, root) = view(0, size);
        stack(&mut tree, root, &app, state, size, group, "Group", pk::IC_IMAGE, &slots, hint);
        tree.compute_layout(size[0], size[1]);
        tree
    };
    let tree = build(&state, [520.0, 280.0], true);
    let wide = find(&tree, "SortingStackOverlay").unwrap().computed_rect;
    assert_eq!((wide.width, wide.height), (480.0, 124.0));
    assert_eq!(520.0 - wide.x - wide.width, 12.0);
    assert_eq!(280.0 - wide.y - wide.height, 40.0);
    assert_eq!(find(&tree, SCROLL).unwrap().computed_rect.height, 100.0);
    assert_eq!(tree.iter().filter(|(_, node)| node.name.starts_with(ROW) && !node.name.contains("::")).count(), 5);
    scroll(&state, -1.0);
    let tree = build(&state, [520.0, 280.0], false);
    assert!(find(&tree, "Btn_SgPillRow_0").is_none());
    assert!(find(&tree, "Btn_SgPillRow_6").is_some());

    state.hovered = "SortingStackPill".into();
    let tree = build(&state, [479.0, 280.0], false);
    let pill = find(&tree, "SortingStackPill").unwrap().computed_rect;
    assert_eq!(pill.height, 24.0);
    assert!(find(&tree, "SortingStackTooltip").is_some());
    assert!(find(&tree, "SortingStackOverlay").is_none());
    for size in [[179.0, 100.0], [320.0, 95.0]] {
        let tree = build(&state, size, false);
        assert_eq!(tree.iter().count(), 1);
        assert!(state.sorting_scene.status.borrow().as_deref().is_some_and(|s| s.ends_with("(7)")));
    }
}

#[test]
fn sorting_group_uses_strict_parent_for_selection_and_passes_disabled_owner() {
    let mut app = App::new();
    let outer = app.world.spawn(SortingGroup::default()).id();
    let inner = app.world.spawn((SortingGroup { enabled: false, sort_at_root: true, ..Default::default() }, ParentEntity(outer))).id();
    let leaf = app.world.spawn(ParentEntity(inner)).id();
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.focus_panel = FocusPanel::Scene;
    state.selected = Some(leaf);

    assert_eq!(data::display_group(&app.world, leaf), Some(inner));
    assert_eq!(data::parent_group(&app.world, leaf, true), Some(outer));
    assert!(shortcut(&mut state, &app, false, false));
    assert_eq!(state.selected, Some(inner));
    assert!(shortcut(&mut state, &app, false, false));
    assert_eq!(state.selected, Some(outer));
    assert!(!state.scene_dirty);

    app.world.entity_mut(inner).insert(SceneActive(false));
    assert!(!data::visible(&app, &state, leaf));
    app.world.entity_mut(inner).remove::<SceneActive>();
    state.hidden_entities.insert(leaf.to_bits());
    assert!(!data::visible(&app, &state, leaf));
}

#[test]
fn sorting_group_uses_shared_steps_for_nested_rows_and_escape_isolation() {
    let mut app = App::new();
    let outer = app.world.spawn(SortingGroup::default()).id();
    let middle = app.world.spawn((SortingGroup::default(), ParentEntity(outer))).id();
    let escaped = app.world.spawn((SortingGroup { sort_at_root: true, ..Default::default() }, ParentEntity(middle))).id();
    let leaf = app.world.spawn(ParentEntity(escaped)).id();
    let step = |e: Entity, step_kind| World2dSortStep { key: (0, 0, 0, e.index_u32()), entity_bits: e.to_bits(), step_kind };
    let root_step = step(outer, World2dStepKind::Group);
    let middle_step = step(middle, World2dStepKind::Group);
    let escape_step = step(escaped, World2dStepKind::Group);
    let leaf_step = step(leaf, World2dStepKind::Sprite);
    let path = [root_step, middle_step, escape_step, leaf_step];
    assert_eq!(data::authored_slot(&app.world, outer, leaf, leaf_step, false, &path), Some(middle_step));
    assert_eq!(data::authored_slot(&app.world, middle, leaf, leaf_step, false, &path), Some(escape_step));
    assert_eq!(data::authored_slot(&app.world, outer, leaf, leaf_step, false, &path[2..]), None);
    assert_eq!(data::authored_slot(&app.world, middle, leaf, leaf_step, true, &path[2..]), None);
    assert_eq!(data::authored_slot(&app.world, escaped, leaf, leaf_step, false, &path[2..]), Some(leaf_step));
}

#[test]
fn sorting_group_scene_clicks_cycle_leaf_and_container() {
    let mut app = App::new();
    let group = app.world.spawn(SortingGroup::default()).id();
    let leaf = app.world.spawn((me_render::SpriteRenderer::default(), ParentEntity(group))).id();
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    let point = Vec2::new(50.0, 50.0);
    let click = |state: &mut EditorState, p, alt_shift| input::select_hit(state, &app, leaf, p, alt_shift);
    assert!(click(&mut state, point, false));
    assert_eq!(state.selected, Some(leaf));
    assert!(click(&mut state, point + Vec2::X * 2.0, false));
    assert_eq!(state.selected, Some(leaf));
    assert!(click(&mut state, point + Vec2::X * 2.0, false));
    assert_eq!(state.selected, Some(group));
    assert!(click(&mut state, point, false));
    assert_eq!(state.selected, Some(leaf));
    assert!(click(&mut state, point + Vec2::X * 10.0, true));
    assert_eq!(state.selected, Some(group));
    assert!(!state.scene_dirty);
}

#[test]
fn sorting_group_reports_all_six_decision_levels() {
    let base = World2dSortStep { key: (0, 0, 0, 0), entity_bits: 1, step_kind: World2dStepKind::Tilemap };
    for (next, expected, tint) in [
        (World2dSortStep { key: (100, 1, 0, 1), ..base }, "Layer", pk::INFO),
        (World2dSortStep { key: (0, 1, 0, 1), ..base }, "Order", pk::OK),
        (World2dSortStep { key: (0, 0, 1, 1), ..base }, "Z", pk::IC_MESH),
        (World2dSortStep { key: (0, 0, 0, 7), ..base }, "Hierarchy #7", pk::WARN),
        (World2dSortStep { entity_bits: 2, ..base }, "Entity", pk::MUTED),
        (World2dSortStep { step_kind: World2dStepKind::Sprite, ..base }, "Kind: Spr", pk::PINK),
    ] {
        assert_eq!(reason(base, next), (expected.into(), tint));
    }
}
