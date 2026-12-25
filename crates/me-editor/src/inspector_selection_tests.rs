use super::*;
use me_scene::SceneName;

#[path = "inspector_hierarchy_tests.rs"]
mod hierarchy_clipboard;
#[path = "inspector_gizmo_tests.rs"]
mod gizmo_selection;
#[path = "inspector_multi_tests.rs"]
mod multi_components;

#[test]
fn scene_selection_frames_world_bounds_in_portrait_and_outlines_visible_meshes() {
    use crate::{selection::Selection, state::HandlePivot};
    use me_base::{Quat, Vec3};
    use me_ecs::{ParentEntity, WorldTransform};
    let mut p = Probe::empty(320.0);
    let (a, b, root) = (p.entity, p.object("Second"), p.object("Container"));
    let parent = LocalTransform::from_trs(Vec3::new(5.0, -2.0, 1.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(-2.0, 3.0, 1.0));
    p.app.world.entity_mut(root).insert(parent);
    p.app.world.entity_mut(a).insert((ParentEntity(root), LocalTransform::from_translation(Vec3::Y), MeshRenderer { mesh_id: 0, ..Default::default() }));
    p.app.world.entity_mut(b).insert((LocalTransform::from_translation(Vec3::new(-6.0, 1.0, 0.0)), MeshRenderer { mesh_id: 0, ..Default::default() }));
    p.app.tick_edit_only();
    p.state.select_entities(Selection::group(vec![a, b]), &p.app);
    p.state.handle_pivot = HandlePivot::Center;
    p.state.show_gizmos = true;
    p.state.rect_tool = false;
    p.state.focus_panel = FocusPanel::Scene;
    let center = Vec3::new(-1.5, -0.75, 0.5);
    let overlay = crate::overlay_cfg(&p.app, &p.state);
    assert!(overlay.gizmo_origin.unwrap().abs_diff_eq(center, 1e-4));
    assert_eq!(overlay.other_selections.len(), 1);
    assert_eq!(overlay.other_selections[0].model, p.app.world.get::<WorldTransform>(a).unwrap().to_mat4());
    p.state.hidden_entities.insert(a.to_bits());
    assert!(crate::overlay_cfg(&p.app, &p.state).other_selections.is_empty());
    p.state.hidden_entities.clear();
    p.state.handle_pivot = HandlePivot::Pivot;
    assert_eq!(crate::overlay_cfg(&p.app, &p.state).gizmo_origin, Some(Vec3::new(-6.0, 1.0, 0.0)));
    for iso in [false, true] {
        p.state.scene_is_iso = iso;
        p.state.sorting_scene.viewport.set(Some([320.0, 800.0]));
        p.tap(KeyCode::KeyF);
        assert!(p.state.cam_target.abs_diff_eq(center, 1e-4));
        let camera = p.state.build_scene_camera(0.4);
        for e in [a, b] {
            let matrix = camera.proj * camera.view * p.app.world.get::<WorldTransform>(e).unwrap().to_mat4();
            for corner in 0..8 {
                let v = Vec3::from_array(std::array::from_fn(|axis| if corner & (1 << axis) != 0 { 0.5 } else { -0.5 }));
                let projected = matrix.project_point3(v);
                assert!(projected.truncate().abs().max_element() < 1.0, "{projected:?}");
            }
        }
    }
    p.state.select_entity(Some(root), &p.app);
    p.state.focus_selected(&mut p.app);
    assert!(p.state.cam_target.abs_diff_eq(Vec3::new(2.75, -2.0, 1.0), 1e-4));
    assert_eq!(p.history(), (0, 0));
}

#[test]
fn scene_selection_frames_rotated_overlay_controls_and_sprites_together() {
    use me_base::Vec3;
    use me_ecs::ParentEntity;
    let mut p = Probe::empty(320.0);
    let (a, b, root) = (p.entity, p.object("Other"), p.object("Canvas"));
    p.state.scene_is_2d = true;
    p.state.select_entities(crate::selection::Selection::group(vec![a, b]), &p.app);
    for (e, sign) in [(a, -1.0), (b, 1.0)] {
        p.app.world.entity_mut(e).insert((me_render::SpriteRenderer::default(), LocalTransform::from_translation(Vec3::X * sign * 5.0)));
    }
    p.app.tick_edit_only();
    p.state.focus_selected(&mut p.app);
    assert!(p.state.cam_target.abs_diff_eq(Vec3::ZERO, 1e-4));
    assert!(p.state.cam_distance > 10.0);
    p.app.world.entity_mut(root).insert((me_scene::UiCanvas::default(), crate::canvas_ops::stretch_rect()));
    for (e, x) in [(a, -190.0), (b, 190.0)] {
        let rect = me_scene::RectTransform { anchored_position: [x, 15.0], size_delta: [80.0, 65.0], rotation_degrees: 30.0, ..Default::default() };
        p.app.world.entity_mut(e).insert((ParentEntity(root), rect));
    }
    p.state.focus_selected(&mut p.app);
    let (group, distance) = (p.state.cam_target, p.state.cam_distance);
    let centers = [a, b].map(|e| {
        p.state.select_entity(Some(e), &p.app);
        p.state.focus_selected(&mut p.app);
        assert!(p.state.cam_distance < distance);
        p.state.cam_target
    });
    assert!(group.abs_diff_eq((centers[0] + centers[1]) * 0.5, 1e-4));
}

#[test]
fn scene_selection_view_commands_apply_to_the_group_and_respect_locked_members() {
    use crate::{context_menus::build_scene_context_menu, control_actions::handle_unity_command, menu_engine::MenuEntry, selection::Selection};
    use me_base::Vec3;
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    let initial = [LocalTransform::IDENTITY, LocalTransform::from_translation(Vec3::X * 2.0)];
    for (entity, transform) in [a, b].into_iter().zip(initial) { p.app.world.entity_mut(entity).insert(transform); }
    p.app.tick_edit_only();
    p.state.set_scene_2d(false, &mut p.app);
    p.state.select_entities(Selection::group(vec![a, b]), &p.app);
    let target = Vec3::new(5.0, 7.0, 9.0);
    p.state.cam_target = target;
    p.state.scene_ctx_ground = Some(target);
    let enabled = |p: &Probe, name: &str| build_scene_context_menu(&p.app, &p.state).iter()
        .any(|item| matches!(item, MenuEntry::Item { id, enabled: true, .. } if id == name));
    assert!(enabled(&p, "MoveToViewBtn"));
    assert!(enabled(&p, "AlignWithViewBtn"));
    assert!(!enabled(&p, "SceneCtx_MoveHere"));
    assert!(handle_unity_command("MoveToViewBtn", &mut p.state, &mut p.app, None));
    assert_eq!(p.transform(a).translation, (target - Vec3::X * 2.0).to_array());
    assert_eq!(p.transform(b).translation, target.to_array());
    assert_eq!(p.history(), (1, 0));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!([p.transform(a), p.transform(b)], initial);
    p.state.locked_entities.insert(a.to_bits());
    assert!(!enabled(&p, "MoveToViewBtn"));
    assert!(!enabled(&p, "AlignWithViewBtn"));
    assert!(handle_unity_command("AlignWithViewBtn", &mut p.state, &mut p.app, None));
    assert_eq!([p.transform(a), p.transform(b)], initial);
    assert_eq!(p.history(), (0, 1));
}

#[test]
fn scene_selection_preserves_group_gizmos_in_3d_and_returns_to_translate_in_2d() {
    use me_render::GizmoMode;
    let mut p = Probe::empty(320.0);
    let other = p.object("Other");
    for mode in [GizmoMode::Rotate, GizmoMode::Scale] {
        p.state.set_scene_2d(false, &mut p.app);
        p.state.select_entity(Some(p.entity), &p.app);
        p.state.select_scene_gizmo(mode, &mut p.app);
        p.state.toggle_entity_selection(other, &p.app);
        assert_eq!(p.state.gizmo_mode, mode);
        p.state.set_scene_2d(true, &mut p.app);
        assert_eq!(p.state.gizmo_mode, GizmoMode::Translate);
        p.state.select_entity(Some(p.entity), &p.app);
        p.state.select_scene_gizmo(mode, &mut p.app);
        p.state.toggle_entity_selection(other, &p.app);
        assert_eq!(p.state.gizmo_mode, GizmoMode::Translate);
    }
    p.state.set_scene_2d(false, &mut p.app);
    p.state.select_scene_gizmo(GizmoMode::Scale, &mut p.app);
    p.command("P2AddCircle");
    assert!(p.state.scene_is_2d);
    assert_eq!(p.state.gizmo_mode, GizmoMode::Translate);
    assert!([p.entity, other].iter().all(|&entity| p.app.world.get::<me_physics::Collider2D>(entity).is_some()));
}

fn text<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    let WidgetKind::Label { text, .. } = &node(tree, id).kind else { panic!("{id}") };
    text
}

#[test]
fn mixed_transform_exact_edit_is_explicit_axis_local_and_undoable() {
    for width in [200.0, 320.0, 440.0] {
        let (mut p, [a, b, c, ..]) = Probe::hierarchy(width);
        let first = LocalTransform { translation: [1.0, 2.0, -3.0], scale: [2.0, 3.0, -4.0], ..LocalTransform::IDENTITY };
        let last = LocalTransform { translation: [9.0, 2.0, 4.0], scale: [1.0, 5.0, 0.0], ..LocalTransform::IDENTITY };
        p.app.world.entity_mut(a).insert(first);
        p.app.world.entity_mut(b).insert(last);
        p.pick(a, ModifiersState::empty());
        p.pick(b, ModifiersState::CONTROL);
        let tree = p.tree();
        label_fits(&tree, "InspSelectionCount");
        assert_eq!(text(&tree, "Scrub_Pos_X::v"), "—");
        assert_ne!(text(&tree, "Scrub_Pos_Y::v"), "—");
        assert_eq!(text(&tree, "Scrub_Pos_Z::v"), "—");
        assert!(!tree.iter().any(|(_, n)| n.name == "InspEntityName"));
        p.click("Scrub_Pos_X");
        assert_ne!(node(&p.tree(), "Scrub_Pos_X").style.border_color, pk::ERR);
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (0, 0));
        assert_eq!(p.transform(a), first);
        p.click("InspLockBtn");
        p.pick(c, ModifiersState::empty());
        p.click("Scrub_Pos_X");
        p.replace_number("9");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        assert_eq!(p.transform(a).translation, [9.0, 2.0, -3.0]);
        assert_eq!(p.transform(b), last);
        p.click("InspUniformScaleBtn");
        p.click("Scrub_Scale_X");
        p.replace_number("-4");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (2, 0));
        assert_eq!(p.transform(a).scale, [-4.0, -6.0, 8.0]);
        assert_eq!(p.transform(b).scale, [-4.0, -20.0, 0.0]);
        assert_eq!(p.transform(c), LocalTransform::IDENTITY);
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(p.transform(a).scale, first.scale);
        assert_eq!(p.transform(b), last);
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(p.transform(a), first);
        p.state.redo(&mut p.app).unwrap();
        assert_eq!(p.transform(a).translation, [9.0, 2.0, -3.0]);
    }
}

#[test]
fn mixed_scrub_is_relative_atomic_cancelable_and_auto_keys_the_group() {
    let (mut p, [a, b, c, ..]) = Probe::hierarchy(320.0);
    p.app.world.get_mut::<LocalTransform>(a).unwrap().translation[0] = 9.0;
    p.pick(a, ModifiersState::empty());
    p.pick(b, ModifiersState::CONTROL);
    for cancel in 0..5 {
        let start = p.press("Scrub_Pos_X");
        p.drag(start, 25.0);
        p.drag(start, 100.0);
        assert_eq!([a, b].map(|e| p.transform(e).translation[0]), [11.0, 2.0]);
        match cancel {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(a.to_bits()); }
            3 => p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None),
            _ => p.state.select_entities(crate::selection::Selection::group(vec![c, b]), &p.app),
        }
        p.release();
        p.state.locked_entities.clear();
        assert_eq!([a, b, c].map(|e| p.transform(e).translation[0]), [9.0, 0.0, 0.0]);
        assert_eq!(p.history(), (0, 0), "cancel {cancel}");
    }
    p.state.select_entities(crate::selection::Selection::group(vec![a, b]), &p.app);
    p.state.tools.tl_auto_key = true;
    let start = p.press("Scrub_Pos_X");
    p.drag(start, -50.0);
    p.release();
    assert_eq!([a, b].map(|e| p.transform(e).translation[0]), [8.0, -1.0]);
    assert_eq!(p.history(), (1, 0));
    for e in [a, b] { assert!(p.app.world.get::<me_anim::TimelinePlayer>(e).is_some()); }
    p.state.undo(&mut p.app).unwrap();
    assert_eq!([a, b].map(|e| p.transform(e).translation[0]), [9.0, 0.0]);
    for e in [a, b] { assert!(p.app.world.get::<me_anim::TimelinePlayer>(e).is_none()); }
}

#[test]
fn inspector_rotation_round_trips_unity_zxy_and_changes_only_the_edited_angle() {
    use crate::state::{euler_deg_to_quat, quat_to_euler_deg};
    use me_base::Quat;
    for angles in [[31.0, -77.0, 19.0], [90.0, 63.0, 121.0], [-90.0, 48.0, 160.0], [179.0, 170.0, -30.0]] {
        let q = euler_deg_to_quat(angles);
        let back = euler_deg_to_quat(quat_to_euler_deg(q));
        assert!(Quat::from_array(q).dot(Quat::from_array(back)).abs() > 0.999999, "{angles:?}");
    }
    let (mut p, [a, b, ..]) = Probe::hierarchy(320.0);
    for (e, angles) in [(a, [31.0, -77.0, 19.0]), (b, [48.0, 86.0, 59.0])] {
        p.app.world.get_mut::<LocalTransform>(e).unwrap().rotation = euler_deg_to_quat(angles);
    }
    p.pick(a, ModifiersState::empty());
    p.pick(b, ModifiersState::CONTROL);
    p.click("Scrub_Rot_Y");
    p.replace_number("20");
    p.tap(KeyCode::Enter);
    for (e, angles) in [(a, [31.0, 20.0, 19.0]), (b, [48.0, 20.0, 59.0])] {
        assert!(Quat::from_array(p.transform(e).rotation).dot(Quat::from_array(euler_deg_to_quat(angles))).abs() > 0.999999);
    }
}

impl Probe {
    fn hierarchy(width: f32) -> (Self, [Entity; 5]) {
        let mut p = Self::new(width, "HeroSphere", None);
        let DockNode::Split { first, .. } = &mut p.state.dock.main else { panic!() };
        **first = DockNode::Tabs { tabs: vec![DockTab::new("hierarchy", "Hierarchy", true)], active: 0 };
        p.state.hierarchy_search = "Pick Test".into();
        let items = std::array::from_fn(|i| p.object(&format!("Pick Test {i}")));
        p.tree();
        assert_eq!(*p.state.visible_hier_order.borrow(), items);
        (p, items)
    }

    fn pick(&mut self, entity: Entity, modifiers: ModifiersState) {
        let tree = self.tree();
        let id = format!("EntityRow_{}", entity.to_bits());
        self.input.modifiers = modifiers;
        self.click_point(&tree, center(rect(&tree, &id)), &id);
        self.input.modifiers = ModifiersState::empty();
    }
}

#[test]
fn mixed_header_toggles_tag_layer_reset_and_paste_respect_all_targets() {
    use crate::inspector_actions::header;
    let (mut p, [a, b, c, ..]) = Probe::hierarchy(320.0);
    p.app.world.entity_mut(a).insert((me_scene::SceneActive(false), me_scene::SceneStatic(true), me_scene::SceneTag("Player".into()), me_scene::SceneLayer(7)));
    p.app.world.get_mut::<LocalTransform>(c).unwrap().translation = [7.5, 3.5, -2.0];
    p.pick(c, ModifiersState::empty());
    p.menu("CompMenu_Transform", "CompCtx_Copy");
    p.pick(a, ModifiersState::empty());
    p.pick(b, ModifiersState::CONTROL);
    let tree = p.tree();
    for id in ["InspActiveToggle::mixed", "InspStaticToggle::mixed"] { node(&tree, id); }
    for id in ["InspTagPick::lbl", "InspLayerPick::lbl"] { assert_eq!(text(&tree, id), "—"); }
    p.click("InspActiveToggle");
    p.click("InspStaticToggle");
    p.menu("InspTagPick", "SetTag_2");
    p.menu("InspLayerPick", "SetLayer_4");
    p.menu("CompMenu_Transform", "CompCtx_Paste");
    for e in [a, b] {
        assert!(header::active(&p.app, e));
        assert!(header::is_static(&p.app, e));
        assert_eq!(header::tag(&p.app, e), crate::state::UNITY_TAGS[2]);
        assert_eq!(header::layer(&p.app, e), crate::state::UNITY_LAYERS[4].0);
        assert_eq!(p.transform(e), p.transform(c));
    }
    assert_eq!(p.history(), (5, 0));
    p.menu("CompMenu_Transform", "CompCtx_ResetPosition");
    assert_eq!([a, b].map(|e| p.transform(e)), [LocalTransform::IDENTITY; 2]);
    p.state.undo(&mut p.app).unwrap();
    p.state.locked_entities.insert(a.to_bits());
    p.command("InspActiveToggle");
    p.command("CompCtx_Reset");
    assert_eq!(p.history(), (5, 1));
    for e in [a, b] { assert!(header::active(&p.app, e)); assert_eq!(p.transform(e), p.transform(c)); }
    for _ in 0..5 { p.state.undo(&mut p.app).unwrap(); }
    assert!(!header::active(&p.app, a));
    assert!(header::active(&p.app, b));
    assert_eq!(header::layer(&p.app, a), 7);
    assert_eq!(header::layer(&p.app, b), 0);
    assert_eq!(header::tag(&p.app, a), "Player");
    assert_eq!(header::tag(&p.app, b), "Untagged");
}

#[test]
fn hierarchy_toggle_extend_shrink_and_filtered_select_all() {
    let (mut p, items @ [a, b, c, d, e]) = Probe::hierarchy(320.0);
    p.pick(c, ModifiersState::empty());
    p.pick(a, ModifiersState::SHIFT);
    assert_eq!(p.state.selected_entities(), &[c, b, a]);
    assert_eq!(p.state.selected, Some(a));
    p.key(KeyCode::ArrowDown, ModifiersState::SHIFT, None);
    assert_eq!(p.state.selected_entities(), &[c, b]);
    p.pick(e, ModifiersState::CONTROL);
    assert_eq!(p.state.selected_entities(), &[c, b, e]);
    p.pick(d, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert_eq!(p.state.selected_entities(), &[c, b, e, d]);
    p.pick(b, ModifiersState::CONTROL);
    assert_eq!(p.state.selected_entities(), &[c, e, d]);
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    assert_eq!(p.state.selected_entities(), &items);
    assert_eq!(p.state.selected, Some(e));
    let tree = p.tree();
    for item in items {
        assert_eq!(node(&tree, &format!("EntityRow_{}", item.to_bits())).style.fill_color, pk::SEL);
    }
    p.pick(e, ModifiersState::empty());
    assert_eq!(p.state.selected_entities(), &[e]);
    p.pick(e, ModifiersState::CONTROL);
    assert_eq!(p.state.selected_entities(), &[]);
    assert_eq!(p.history(), (0, 0));
    assert!(!p.state.scene_dirty);
}

#[test]
fn pinned_inspector_prunes_removed_targets_and_closes_the_old_component_menu() {
    let (mut p, [a, b, c, d, _]) = Probe::hierarchy(320.0);
    p.pick(a, ModifiersState::empty());
    p.pick(b, ModifiersState::CONTROL);
    p.click("InspLockBtn");
    p.pick(c, ModifiersState::empty());
    p.pick(d, ModifiersState::CONTROL);
    p.click("CompMenu_Transform");
    assert_eq!(p.state.open_menu, crate::state::OpenMenu::CompContext);
    p.app.world.despawn(b);
    p.app.world.despawn(c);
    p.state.sync_after_scene_edit(&mut p.app);
    assert_eq!(p.state.inspected_entities(), &[a]);
    assert_eq!(p.state.inspected_entity(), Some(a));
    assert_eq!(p.state.selected_entities(), &[d]);
    assert_eq!(p.state.open_menu, crate::state::OpenMenu::None);
    assert!(p.state.component_menu_owner.is_none());
}

#[test]
fn hierarchy_lock_and_play_restore_both_selections_without_stale_handles() {
    let (mut p, [a, b, c, d, _]) = Probe::hierarchy(320.0);
    p.pick(a, ModifiersState::empty());
    p.pick(b, ModifiersState::CONTROL);
    p.click("InspLockBtn");
    p.pick(c, ModifiersState::empty());
    p.pick(d, ModifiersState::SHIFT);
    assert_eq!(p.state.inspected_entities(), &[a, b]);
    assert_eq!(p.state.selected_entities(), &[c, d]);
    p.state.enter_play_mode(&mut p.app);
    assert!(p.state.is_playing);
    p.state.select_entity(None, &p.app);
    p.state.exit_play_mode(&mut p.app);
    let names = |entities: &[Entity]| entities.iter().map(|&e| p.app.world.get::<SceneName>(e).unwrap().0.clone()).collect::<Vec<_>>();
    assert_eq!(names(p.state.inspected_entities()), ["Pick Test 0", "Pick Test 1"]);
    assert_eq!(names(p.state.selected_entities()), ["Pick Test 2", "Pick Test 3"]);
    p.click("InspLockBtn");
    assert_eq!(p.state.inspected_entities(), p.state.selected_entities());
    let first = p.state.selected_entities()[0];
    p.app.world.despawn(p.state.selected.unwrap());
    p.state.sync_after_scene_edit(&mut p.app);
    assert_eq!(p.state.selected_entities(), &[first]);
    assert_eq!(p.state.selected, Some(first));
}
