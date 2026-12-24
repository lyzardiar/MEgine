use super::*;
use crate::controls::EditorInputController;
use crate::controls_ctx::hover_name;
use crate::inspector_canvas_control_actions::FieldDrag;
use crate::workspace::find_rect;
use me_app::App;
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::{RectTransform, SceneName, TransactionLog, UiButton, UiCanvas, UiImage};
use me_ui::UiRect;
use winit::event::{ElementState, MouseButton};

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state, input: EditorInputController::default() }
    }

    fn canvas(&mut self) -> Entity {
        self.app.world.spawn((SceneName("CG Canvas".into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id()
    }

    fn node(&mut self, parent: Entity, name: &str) -> Entity {
        self.app.world.spawn((SceneName(name.into()), LocalTransform::IDENTITY, ParentEntity(parent), RectTransform::default(), UiImage::default(), UiButton::default())).id()
    }

    fn select(&mut self, entity: Entity) { self.state.select_entity(Some(entity), &self.app); }
    fn command(&mut self, id: &str) { assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}"); }
    fn tx(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn group(&self, entity: Entity) -> Option<CanvasGroup> { self.app.world.get::<CanvasGroup>(entity).copied() }

    fn inspector(&self, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, 1600.0);
        tree.set_root(root);
        tree.compute_layout(width, 1600.0);
        tree
    }

    fn alpha(&mut self, field: &str, draft: &str) {
        self.command(&format!("CanvasEdit_{field}"));
        assert_eq!(self.state.numeric_field.as_deref(), Some(field));
        self.state.numeric_draft = draft.into();
        crate::inspector_2d_actions::commit_field(&mut self.state, &mut self.app);
    }
}

fn bounds(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }
fn hit(tree: &UiTree, id: &str) {
    let rect = bounds(tree, id);
    assert_eq!(hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
}

fn labels(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter(|(_, node)| node.name.starts_with(prefix)).filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

#[test]
fn canvas_group_mount_reset_remove_and_numeric_commit() {
    let mut ed = Editor::new();
    let root = ed.canvas();
    let owner = ed.app.world.spawn((SceneName("Empty CG".into()), LocalTransform::IDENTITY, ParentEntity(root))).id();
    ed.select(owner);
    let before = ed.tx();
    ed.state.locked_entities.insert(owner.to_bits());
    ed.command(actions::ADD);
    assert_eq!(ed.group(owner), None);
    ed.state.locked_entities.remove(&owner.to_bits());
    ed.command(actions::ADD);
    ed.command(actions::ADD);
    assert_eq!(ed.tx(), before + 1);
    assert_eq!(ed.group(owner), Some(CanvasGroup::default()));
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Add Canvas Group"));
    assert!(ed.group(owner).is_none() && ed.app.world.get::<RectTransform>(owner).is_none());
    assert_eq!(ed.state.redo(&mut ed.app).as_deref(), Some("Add Canvas Group"));
    use crate::menu_engine::MenuEntry;
    let entry = crate::inspector_actions::multi_components::entry(&ed.state, &ed.app, actions::ADD, ic::LAYERS, crate::state::CompKind::CanvasGroup);
    assert!(matches!(entry, MenuEntry::Item { enabled: false, shortcut, .. } if shortcut == "Already added"));

    ed.alpha(actions::ALPHA, "0.125");
    assert_eq!(ed.group(owner).unwrap().alpha, 0.125);
    ed.alpha(actions::ALPHA, "1.5");
    assert_eq!(ed.group(owner).unwrap().alpha, 1.0);
    ed.alpha(actions::ALPHA, "-0.2");
    assert_eq!(ed.group(owner).unwrap().alpha.to_bits(), 0);
    let before = ed.tx();
    ed.alpha(actions::ALPHA, "-0.0");
    ed.alpha(actions::ALPHA, "abc");
    assert_eq!(ed.tx(), before);
    assert_eq!(ed.group(owner).unwrap().alpha.to_bits(), 0);
    assert!(ed.state.canvas_controls.flash.as_ref().is_some_and(|(entity, field, _)| *entity == owner && field == actions::ALPHA));

    ed.command("Reset2D_CanvasGroup");
    assert_eq!(ed.group(owner), Some(CanvasGroup::default()));
    ed.command("Remove2D_CanvasGroup");
    assert!(ed.group(owner).is_none() && ed.app.world.get::<RectTransform>(owner).is_some());
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Remove Canvas Group"));
    assert_eq!(ed.group(owner), Some(CanvasGroup::default()));
}

#[test]
fn canvas_group_inheritance_recovery_geometry_and_binding() {
    let mut ed = Editor::new();
    let root = ed.canvas();
    let outer = ed.node(root, "Outer");
    let inner = ed.node(outer, "Inner");
    let child = ed.node(inner, "Child");
    ed.app.world.entity_mut(outer).insert(CanvasGroup { alpha: 0.5, interactable: false, blocks_raycasts: false, ..Default::default() });
    ed.app.world.entity_mut(inner).insert(CanvasGroup { alpha: 0.5, ..Default::default() });
    ed.select(inner);
    let tree = ed.inspector(200.0);
    for id in [actions::MENU, actions::SLIDER, "CanvasEdit_CanvasGroupAlpha", actions::PING, actions::QUICK_EXEMPT, actions::RESTORE] { hit(&tree, id); }
    let slider = bounds(&tree, actions::SLIDER);
    let number = bounds(&tree, "CanvasEdit_CanvasGroupAlpha");
    assert!(slider.width >= 184.0 && slider.y >= number.y + number.height && 200.0 - slider.x - slider.width >= 6.0);
    assert_eq!(number.width, 64.0);
    let mut capsules = tree.iter().filter(|(_, node)| node.name.starts_with(HINT) && node.style.height == Some(20.0) && matches!(node.kind, WidgetKind::Label { .. })).map(|(_, node)| node.computed_rect);
    assert_eq!(capsules.by_ref().filter(|rect| rect.width >= 88.0).count(), 4);
    assert!(labels(&tree, HINT).contains("Visible: 0.25"));
    assert!(labels(&tree, HINT).contains("Local Interactable is On, but overridden to Disabled by 'Outer'"));

    ed.select(child);
    assert!(labels(&ed.inspector(200.0), BANNER).contains("Inherited Canvas Group State"));
    let before = ed.tx();
    ed.command(actions::PING);
    assert_eq!(ed.state.selected, Some(inner));
    assert_eq!(ed.tx(), before);
    ed.select(child);
    ed.command(actions::ADD_EXEMPT);
    assert!(ed.group(child).unwrap().ignore_parent_groups);
    assert_eq!(feedback(&ed.app.world, child).effective, IDENTITY);
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Exempt From Parent Canvas Groups"));
    assert!(ed.group(child).is_none());

    ed.command("UiBtnActionPickBtn");
    ed.command("CanvasPick_UiBtnActionPickBtn_6");
    // The binding can be below the visible body when narrow property rows stack.
    let mut tree = ed.inspector(200.0);
    let body = bounds(&tree, "InspectorBody");
    let content = bounds(&tree, "InspectorContent");
    crate::panels::set_scroll_max(&ed.state, 3, content.height - body.height + 16.0);
    ed.input.handle_cursor_moved(body.x + body.width * 0.5, body.y + body.height * 0.5, Some(&tree), &mut ed.state, &mut ed.app);
    let mut target = bounds(&tree, actions::OVERRIDE_ALPHA);
    while target.y + target.height > body.y + body.height {
        let before = ed.state.insp_scroll;
        ed.input.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -1.0), Some(&tree), &mut ed.state, &mut ed.app);
        assert!(ed.state.insp_scroll > before, "binding must be reachable by scrolling the Inspector");
        tree = ed.inspector(200.0);
        target = bounds(&tree, actions::OVERRIDE_ALPHA);
    }
    assert!(target.y >= body.y);
    hit(&tree, actions::OVERRIDE_ALPHA);
    ed.alpha("ActionTarget", "Outer");
    ed.command(actions::OVERRIDE_ALPHA);
    ed.alpha(actions::ACTION_ALPHA, "0.125");
    ed.command(actions::BOOLS[0].0);
    ed.command(actions::BOOLS[2].0);
    ed.command(actions::BOOLS[2].1);
    let binding = &ed.app.world.get::<UiButton>(child).unwrap().on_click;
    assert_eq!(*binding, ButtonClickBinding::SetCanvasGroupState {
        target_name: "Outer".into(), alpha: Some(0.125), interactable: Some(false), blocks_raycasts: None, ignore_parent_groups: Some(true),
    });
}

#[test]
fn canvas_group_alpha_preview_cancels_and_commits_once() {
    let mut ed = Editor::new();
    let root = ed.canvas();
    let owner = ed.node(root, "Drag");
    ed.app.world.entity_mut(owner).insert(CanvasGroup::default());
    ed.select(owner);
    let tree = ed.inspector(200.0);
    let slider = bounds(&tree, actions::SLIDER);
    let before = ed.tx();
    let (x, y) = (slider.x + slider.width * 0.5, slider.y + slider.height * 0.5);
    let thumb = bounds(&tree, "CanvasGroupAlphaSlider::Handle");
    ed.input.handle_cursor_moved(thumb.x + 6.0, y, Some(&tree), &mut ed.state, &mut ed.app);
    for phase in [ElementState::Pressed, ElementState::Released] {
        ed.input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut ed.state, &mut ed.app, None);
        assert_eq!((ed.group(owner).unwrap().alpha, ed.tx()), (1.0, before));
    }
    ed.input.handle_cursor_moved(x, y, Some(&tree), &mut ed.state, &mut ed.app);
    ed.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut ed.state, &mut ed.app, None);
    assert_eq!(ed.group(owner).unwrap().alpha, 0.5);
    ed.input.handle_cursor_moved(slider.x + slider.width * 0.25, y + 900.0, Some(&tree), &mut ed.state, &mut ed.app);
    assert_eq!(ed.group(owner).unwrap().alpha, 0.25);
    assert_eq!(ed.tx(), before);
    ed.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut ed.state, &mut ed.app, None);
    assert_eq!(ed.tx(), before + 1);
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Edit Canvas Group Alpha"));
    assert_eq!(ed.group(owner).unwrap().alpha, 1.0);

    let drag = FieldDrag::begin(actions::SLIDER, slider, x, &ed.state, &ed.app).unwrap();
    drag.update(x, false, &ed.state, &mut ed.app);
    ed.select(root);
    drag.finish(x, false, &mut ed.state, &mut ed.app, true);
    assert_eq!(ed.group(owner).unwrap().alpha, 1.0);
    assert_eq!(ed.tx(), before);
}

#[test]
fn canvas_group_three_gates_are_independent() {
    for (alpha, inter, block, (click, shield, focus)) in [
        (0.0, true, true, (true, true, true)),
        (0.6, false, true, (false, true, false)),
        (0.5, false, false, (false, false, false)),
        (1.0, true, false, (false, false, true)),
    ] {
        let mut ed = Editor::new();
        let root = ed.canvas();
        let owner = ed.node(root, "Group");
        ed.app.world.entity_mut(owner).insert(CanvasGroup { alpha, interactable: inter, blocks_raycasts: block, ..Default::default() });
        let group = feedback(&ed.app.world, owner);
        let c = conditions(&ed.app.world, owner, &group);
        assert_eq!((group.effective.effective_alpha, c.clickable, c.blocks, c.focusable), (alpha, click, shield, focus));
    }
}

#[test]
fn canvas_group_scene_pick_and_navigation_overlay_stay_in_scene() {
    use me_scene::{NavigationMode, RuntimeCanvasEntityBinding, UiNavigation};
    let mut ed = Editor::new();
    let root = ed.canvas();
    let source = ed.node(root, "Source");
    let ghost = ed.node(root, "Ghost");
    ed.app.world.get_mut::<RectTransform>(source).unwrap().anchored_position = [-140.0, 0.0];
    ed.app.world.get_mut::<RectTransform>(ghost).unwrap().anchored_position = [140.0, 0.0];
    ed.app.world.entity_mut(ghost).insert(CanvasGroup { alpha: 0.0, interactable: false, blocks_raycasts: false, ..Default::default() });
    let target = RuntimeCanvasEntityBinding::bind_in_world(&ed.app.world, ghost);
    ed.app.world.entity_mut(source).insert(UiNavigation { mode: NavigationMode::Explicit, select_on_right: target, ..Default::default() });
    ed.app.tick_edit_only();
    ed.select(source);
    ed.state.canvas_nav.visualize = true;
    let mut scene = UiTree::new();
    crate::viewport_tabs::build_scene_pane(&mut scene, &mut ed.app, &ed.state, 640.0, 480.0);
    assert!(scene.iter().any(|(_, n)| n.name == "scene_view::nav_group_disabled"));
    let viewport = UiRect { x: 0.0, y: 0.0, width: 640.0, height: 460.0 };
    let frame = crate::rect_tool::viewport_frame(&mut ed.app, viewport, &ed.state);
    let rect = frame.clipped_screen_rect(ghost).unwrap();
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(crate::rect_tool::pick_in_frame(&ed.app.world, &ed.state, &frame, point, |_| true), Some(ghost));
    ed.select(ghost);
    let mut scene = UiTree::new();
    crate::viewport_tabs::build_scene_pane(&mut scene, &mut ed.app, &ed.state, 640.0, 480.0);
    assert!(scene.iter().any(|(_, n)| n.name == "scene_view::cg_tag"));
    assert!(scene.iter().any(|(_, n)| n.style.fill_color == pk::RECT_OUTLINE && n.style.corner_radius == 0.0));
    let mut game = UiTree::new();
    crate::viewport_tabs::build_game_pane(&mut game, &mut ed.app, &ed.state, 640.0, 480.0);
    assert!(!game.iter().any(|(_, n)| matches!(n.name.as_str(), "scene_view::cg_tag" | "scene_view::nav_group_disabled")));
}

#[test]
fn canvas_group_play_restores_snapshot_and_edit_undo_stack() {
    let mut ed = Editor::new();
    let root = ed.canvas();
    let owner = ed.node(root, "Play CG");
    ed.select(owner);
    ed.command(actions::ADD);
    let before = ed.tx();
    ed.state.scene_dirty = false;
    let rect = UiRect { x: 0.0, y: 0.0, width: 184.0, height: 18.0 };
    let drag = FieldDrag::begin(actions::SLIDER, rect, 92.0, &ed.state, &ed.app).unwrap();
    drag.update(92.0, false, &ed.state, &mut ed.app);
    assert_eq!(ed.group(owner).unwrap().alpha, 0.5);
    ed.state.enter_play_mode(&mut ed.app);
    assert_eq!(ed.group(owner).unwrap().alpha, 1.0);
    assert_eq!(ed.tx(), 0);
    ed.alpha(actions::ALPHA, "0.25");
    ed.command(actions::CHECKS[0]);
    assert_eq!(ed.group(owner).unwrap().alpha, 0.25);
    assert!(!ed.group(owner).unwrap().interactable);
    assert_eq!(ed.tx(), 0);
    assert!(!ed.state.scene_dirty);
    ed.state.exit_play_mode(&mut ed.app);
    ed.state.select_by_name(&mut ed.app, "Play CG");
    assert_eq!(ed.group(ed.state.selected.unwrap()), Some(CanvasGroup::default()));
    assert!(!ed.state.scene_dirty);
    assert_eq!(ed.tx(), before);
}
