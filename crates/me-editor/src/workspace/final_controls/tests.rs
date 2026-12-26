use super::*;
use crate::state::EditorState;
use me_ui::{UiStyle, WidgetKind};

fn state() -> EditorState {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/particles-3d");
    EditorState::for_project(root.clone(), root.join("assets"))
}

fn rect(y: f32, h: f32) -> UiRect {
    UiRect {
        x: 4.0,
        y,
        width: 120.0,
        height: h,
    }
}

fn add(tree: &mut UiTree, parent: UiNodeId, name: &str, bounds: UiRect, button: bool) -> UiNodeId {
    let widget = if button {
        WidgetKind::Button {
            label: String::new(),
            hovered: false,
            pressed: false,
        }
    } else {
        WidgetKind::Panel
    };
    let id = tree.spawn(name, widget, UiStyle::default());
    tree.add_child(parent, id);
    tree.get_mut(id).unwrap().computed_rect = bounds;
    id
}

#[test]
fn workspace_finalize_focus_includes_popup_and_floating_controls_and_clears_hidden_orders() {
    let mut state = state();
    let mut world = me_ecs::World::new();
    let owner = world.spawn_empty().id();
    state.selected = Some(owner);
    let mut tree = UiTree::new();
    let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    tree.get_mut(root).unwrap().computed_rect = rect(0.0, 500.0);
    let body = add(&mut tree, root, "InspectorBody", rect(18.0, 400.0), false);
    let floating = add(&mut tree, root, "FloatingWindow", rect(120.0, 250.0), false);
    // Duplicate bodies keep the first match, as find_rect does.
    add(
        &mut tree,
        floating,
        "InspectorBody",
        rect(148.0, 210.0),
        false,
    );
    let popup = add(&mut tree, root, "CurvePopup", rect(30.0, 110.0), false);
    tree.get_mut(popup).unwrap().style.popup = true;
    let curve = add(
        &mut tree,
        popup,
        "Particle2DCurveApply",
        rect(90.0, 18.0),
        true,
    );
    let three = add(
        &mut tree,
        floating,
        "Particle3DLoop",
        rect(184.0, 16.0),
        true,
    );
    add(
        &mut tree,
        popup,
        "Particle2DCurveApply::label",
        rect(90.0, 12.0),
        false,
    );
    add(
        &mut tree,
        floating,
        "NavPanelScroll",
        rect(140.0, 100.0),
        false,
    );
    add(
        &mut tree,
        floating,
        "NavPanelContent",
        rect(110.0, 200.0),
        false,
    );
    // Navigation fields can also live in Inspector when the dock is closed.
    add(&mut tree, body, "NavAgent_Speed", rect(58.0, 12.0), true);
    add(
        &mut tree,
        floating,
        "NavField_AgentHeight",
        rect(32.0, 12.0),
        true,
    );
    add(
        &mut tree,
        body,
        crate::nav_actions::link::FOLD,
        rect(82.0, 12.0),
        true,
    );
    let disabled = add(
        &mut tree,
        body,
        &format!("NavLinkStart_X@{}", owner.to_bits()),
        rect(94.0, 12.0),
        true,
    );
    tree.get_mut(disabled).unwrap().style.hit_test_transparent = true;
    let cost = format!("NavLinkCost@{}", owner.to_bits());
    add(&mut tree, body, &cost, rect(106.0, 12.0), true);
    add(
        &mut tree,
        body,
        "NavLinkDirection@123",
        rect(119.0, 14.0),
        true,
    );
    for i in 0..64 {
        add(
            &mut tree,
            root,
            &format!("ProjItem_{i}"),
            rect(250.0, 40.0),
            true,
        );
    }
    let controls = FinalControls::collect_and_finalize_strokes(&mut tree);
    assert_eq!(controls.root, Some(rect(0.0, 500.0)));
    assert_eq!(controls.inspector, Some(rect(18.0, 400.0)));
    assert_eq!(
        controls
            .particle_2d
            .iter(&tree)
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        [curve]
    );
    assert_eq!(
        controls
            .particle_3d
            .iter(&tree)
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        [three]
    );
    crate::nav_panel::register_focus(&tree, &state, &controls);
    crate::nav_actions::link::input::register_focus(&tree, &state, &controls);
    assert_eq!(
        state.nav.focus_order.borrow().as_slice(),
        ["NavField_AgentHeight", "NavAgent_Speed"]
    );
    assert_eq!(state.nav.scroll_max.get(), 100.0);
    assert_eq!(
        state
            .nav
            .link
            .order
            .borrow()
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>(),
        [crate::nav_actions::link::FOLD, cost.as_str()]
    );

    let next = UiTree::new();
    let controls = FinalControls::collect(&next);
    crate::nav_panel::register_focus(&next, &state, &controls);
    crate::nav_actions::link::input::register_focus(&next, &state, &controls);
    assert!(state.nav.focus_order.borrow().is_empty());
    assert_eq!(state.nav.scroll_max.get(), 0.0);
    assert!(state.nav.link.order.borrow().is_empty());
    assert_eq!(state.nav.link.viewport.get(), None);
}

#[test]
fn workspace_finalize_strokes_keep_pre_update_parent_rects() {
    let mut tree = UiTree::new();
    let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    tree.get_mut(root).unwrap().computed_rect = rect(0.0, 500.0);
    let floating = add(&mut tree, root, "FloatingWindow", rect(40.0, 200.0), false);
    let outer = add(&mut tree, floating, "scene_view::nav_stroke", rect(10.0, 20.0), false);
    let nested = add(&mut tree, outer, "scene_view::polygon_edge", rect(12.0, 20.0), false);
    let label = add(&mut tree, outer, "scene_view::polygon_label", rect(15.0, 20.0), false);
    for id in [outer, nested, label] {
        tree.set_style(id, UiStyle { absolute_pos: Some([0.25, 0.5]), width: Some(3.75), height: Some(1.25), ..Default::default() });
    }

    let controls = FinalControls::collect_and_finalize_strokes(&mut tree);
    assert_eq!(controls.root, Some(rect(0.0, 500.0)));
    let expected = |y| UiRect { x: 4.25, y, width: 3.75, height: 1.25 };
    assert_eq!(tree.get(outer).unwrap().computed_rect, expected(40.5));
    assert_eq!(tree.get(nested).unwrap().computed_rect, expected(10.5));
    assert_eq!(tree.get(label).unwrap().computed_rect, rect(15.0, 20.0));
}

#[test]
fn workspace_finalize_sprite_scroll_uses_only_the_current_frame_and_keeps_clamp_order() {
    use crate::sprite_authoring_ui as sprite;
    let state = state();
    let mut tree = UiTree::new();
    sprite::begin_frame(&state);
    let viewport = tree.spawn(
        sprite::ASSET_SCROLL[1],
        WidgetKind::Panel,
        UiStyle::default(),
    );
    let content = sprite::content(
        &mut tree,
        &state,
        viewport,
        "SpriteImporterBody",
        200.0,
        500.0,
        4.0,
    );
    tree.get_mut(viewport).unwrap().computed_rect = rect(40.0, 110.0);
    tree.get_mut(content).unwrap().computed_rect = rect(-460.0, 330.0);
    assert!(sprite::clamp_scroll(&mut tree, &state));
    assert_eq!(
        tree.get(content).unwrap().style.absolute_pos,
        Some([0.0, -220.0])
    );
    assert_eq!(state.scroll_max.get()[3], 220.0);
    tree.get_mut(content).unwrap().computed_rect = rect(-180.0, 330.0);
    assert!(!sprite::clamp_scroll(&mut tree, &state));
    // The published tree can still exist while a different workspace is built.
    sprite::begin_frame(&state);
    tree.get_mut(content).unwrap().computed_rect = rect(-460.0, 330.0);
    assert!(!sprite::clamp_scroll(&mut tree, &state));
}
