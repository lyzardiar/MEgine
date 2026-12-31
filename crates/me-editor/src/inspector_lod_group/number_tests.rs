use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_ecs::LocalTransform;
use me_scene::TransactionLog;
use me_ui::FlexDir;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const THRESHOLD: &str = "LodGroup_Threshold_0";
const DIAMETER: &str = "LodGroup_Diameter";
const X: &str = "LodGroup_Center_0";
const Y: &str = "LodGroup_Center_1";

struct Editor {
    input: EditorInputController,
    state: EditorState,
    app: App,
    owner: Entity,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let owner = app.world.spawn((LocalTransform::IDENTITY, LodGroup::default())).id();
        let mut state = EditorState::default();
        state.select_entity(Some(owner), &app);
        Self { input: EditorInputController::default(), state, app, owner }
    }

    fn tree(&self) -> UiTree {
        let mut tree = UiTree::new();
        if self.state.inspected_entities().len() > 1 {
            let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, 240.0, 1600.0);
            tree.set_root(root);
            tree.compute_layout(240.0, 1600.0);
            return tree;
        }
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle {
            width: Some(240.0), height: Some(1600.0), direction: FlexDir::Column, ..Default::default()
        });
        tree.set_root(root);
        self.state.lod_inspector.clear_layout();
        build(&mut tree, &self.app, &self.state, root, self.state.inspected_entity().unwrap(), 240.0);
        let other = kit::search_box(&mut tree, "OtherInspectorField", "", "", false, "");
        tree.set_style(other, UiStyle { width: Some(240.0), height: Some(24.0), ..Default::default() });
        tree.add_child(root, other);
        tree.compute_layout(240.0, 1600.0);
        tree
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let r = find_rect(&tree, id).unwrap();
        self.input.cursor_px = [r.x + r.width * 0.5, r.y + r.height * 0.5];
        let [x, y] = self.input.cursor_px;
        assert_eq!(hover_name(&tree, x, y), id);
        for event in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, event, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn type_text(&mut self, text: &str) {
        self.input.handle_ime_commit(text, &mut self.state);
        assert_eq!(self.state.lod_inspector.draft.as_ref().unwrap().text, text);
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), text: None, pressed, repeat: false }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn undo_count(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn group(&self) -> &LodGroup { self.app.world.get(self.owner).unwrap() }
}

mod fade_tests;
mod lod_tab;

fn shared_editor() -> (Editor, Entity) {
    let mut e = Editor::new();
    e.member();
    let mut peer_group = LodGroup { local_center: [-1.0, 4.0, 6.0], local_diameter: 2.0, ..Default::default() };
    peer_group.levels.truncate(2);
    peer_group.levels[0].min_screen_height = 0.8;
    peer_group.levels[0].members.push(LodMemberRef::Missing(900));
    peer_group.levels[1].min_screen_height = 0.4;
    let peer = e.app.world.spawn((LocalTransform::IDENTITY, peer_group)).id();
    e.state.select_entities(crate::selection::Selection::group(vec![e.owner, peer]), &e.app);
    (e, peer)
}

#[test]
fn lod_group_multiedit_threshold_checks_each_neighbor_and_preserves_groups_through_history() {
    let (mut e, peer) = shared_editor();
    let before = [e.group().clone(), e.app.world.get::<LodGroup>(peer).unwrap().clone()];
    e.state.inspector_locked = true;
    e.state.locked_entity = Some(peer);
    e.state.selections.locked = e.state.capture_selection();
    e.command(MENU);
    assert_eq!(e.state.open_menu, crate::state::OpenMenu::None);
    let tree = e.tree();
    assert!(find_rect(&tree, "LodGroup_Threshold_1").is_some());
    for id in ["LodGroup_Threshold_2", ADD_LEVEL, PREVIEW, MENU] {
        assert!(find_rect(&tree, id).is_none());
    }
    e.click(THRESHOLD);
    assert_eq!(e.state.lod_inspector.draft.as_ref().unwrap().text, "—");
    e.type_text("30");
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert!(e.tree().iter().any(|(_, node)| node.name.starts_with("LodGroup_Threshold_0::error")));
    assert_eq!(e.group(), &before[0]);
    assert_eq!(e.app.world.get::<LodGroup>(peer), Some(&before[1]));
    assert_eq!(e.undo_count(), 0);
    e.click(THRESHOLD);
    e.type_text("70");
    e.key(KeyCode::Enter, ModifiersState::empty());
    let mut after = before.clone();
    for group in &mut after { group.levels[0].min_screen_height = 0.7; }
    assert_eq!(e.group(), &after[0]);
    assert_eq!(e.app.world.get::<LodGroup>(peer), Some(&after[1]));
    assert_eq!(e.undo_count(), 1);
    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group(), &before[0]);
    assert_eq!(e.app.world.get::<LodGroup>(peer), Some(&before[1]));
    e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(e.group(), &after[0]);
    assert_eq!(e.app.world.get::<LodGroup>(peer), Some(&after[1]));
}

#[test]
fn lod_group_multiedit_center_and_diameter_use_click_blur_escape_and_atomic_history() {
    let (mut e, peer) = shared_editor();
    e.click(X);
    e.type_text("-3");
    e.click(DIAMETER);
    assert_eq!(e.undo_count(), 1);
    assert_eq!(e.group().local_center, [-3.0, 1.0, 3.0]);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().local_center, [-3.0, 4.0, 6.0]);
    e.type_text("4");
    e.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(e.group().local_diameter, 5.0);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().local_diameter, 2.0);
    e.click(DIAMETER);
    e.type_text("0");
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.undo_count(), 1);
    assert_eq!(e.state.lod_inspector.error.as_ref().unwrap().0, DIAMETER);
    e.click(DIAMETER);
    e.type_text("4");
    e.input.handle_window_focus_lost(&mut e.state, &mut e.app);
    assert_eq!(e.undo_count(), 2);
    assert_eq!(e.group().local_diameter, 4.0);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().local_diameter, 4.0);
    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group().local_diameter, 5.0);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().local_diameter, 2.0);
    e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(e.group().local_diameter, 4.0);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().local_diameter, 4.0);
}

#[test]
fn lod_group_multiedit_rejects_changed_groups_locks_play_and_changed_selection() {
    let (mut e, peer) = shared_editor();
    e.click(X);
    e.type_text("7");
    e.app.world.get_mut::<LodGroup>(peer).unwrap().levels[1].members.push(LodMemberRef::Missing(901));
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert!(e.state.lod_inspector.error.as_ref().unwrap().1.contains("changed"));
    e.click(X);
    e.type_text("7");
    e.state.locked_entities.insert(peer.to_bits());
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert!(find_rect(&e.tree(), X).is_none());
    assert!(find_rect(&e.tree(), "LodGroup_ReadOnly::label").is_some());
    e.state.locked_entities.clear();
    e.click(X);
    e.type_text("7");
    e.state.is_playing = true;
    e.input.handle_window_focus_lost(&mut e.state, &mut e.app);
    assert!(find_rect(&e.tree(), X).is_none());
    e.state.is_playing = false;
    e.click(X);
    e.type_text("7");
    let replacement = e.app.world.spawn((LocalTransform::IDENTITY, LodGroup::default())).id();
    e.state.select_entities(crate::selection::Selection::group(vec![replacement, peer]), &e.app);
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().local_center[0], 2.0);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().local_center[0], -1.0);
    assert_eq!(e.app.world.get::<LodGroup>(replacement).unwrap().local_center[0], 0.0);
    assert_eq!(e.undo_count(), 0);
    e.app.world.entity_mut(replacement).remove::<LodGroup>();
    assert!(find_rect(&e.tree(), HEADER).is_none());
}

#[test]
fn lod_number_click_switch_commits_once_then_undo_redo_uses_the_real_history() {
    let mut e = Editor::new();
    e.click(THRESHOLD);
    e.type_text("60");
    e.click(THRESHOLD);
    assert_eq!(e.undo_count(), 0);
    e.click(DIAMETER);
    assert_eq!(e.group().levels[0].min_screen_height, 0.6);
    assert_eq!(e.undo_count(), 1);
    assert!(e.state.scene_dirty);
    e.type_text("3");
    e.click(X);
    assert_eq!(e.group().local_diameter, 3.0);
    assert_eq!(e.undo_count(), 2);
    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group().local_diameter, 1.0);
    assert_eq!(e.group().levels[0].min_screen_height, 0.6);
    e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(e.group().local_diameter, 3.0);
    e.click(X);
    e.type_text("-2.5");
    e.click("OtherInspectorField");
    assert_eq!(e.group().local_center[0], -2.5);
    assert_eq!(e.undo_count(), 3);
}

#[test]
fn lod_number_tab_escape_and_confirmation_preserve_the_expected_axis() {
    let mut e = Editor::new();
    e.click(X);
    e.type_text("2");
    e.key(KeyCode::Tab, ModifiersState::empty());
    assert_eq!(e.state.lod_inspector.focus.as_deref(), Some(Y));
    e.type_text("-1");
    e.key(KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(e.state.lod_inspector.focus.as_deref(), Some(X));
    e.type_text("8");
    e.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(e.group().local_center, [2.0, -1.0, 0.0]);
    assert_eq!(e.undo_count(), 2);
    for code in [KeyCode::Enter, KeyCode::NumpadEnter] {
        e.click(DIAMETER);
        e.type_text("4");
        e.key(code, ModifiersState::empty());
        assert_eq!(e.group().local_diameter, 4.0);
        assert_eq!(e.undo_count(), 3);
    }
}

#[test]
fn lod_number_invalid_blur_reverts_only_the_field_and_keeps_feedback() {
    let mut e = Editor::new();
    e.click(THRESHOLD);
    e.type_text("20");
    e.click(DIAMETER);
    assert_eq!(e.state.lod_inspector.error.as_ref().unwrap().0, THRESHOLD);
    assert!(e.tree().iter().any(|(_, node)| node.name.starts_with("LodGroup_Threshold_0::error")));
    e.type_text("0");
    e.input.handle_window_focus_lost(&mut e.state, &mut e.app);
    assert_eq!(e.state.lod_inspector.error.as_ref().unwrap().0, DIAMETER);
    assert!(e.state.lod_inspector.draft.is_none());
    assert_eq!(e.group(), &LodGroup::default());
    assert!(!e.state.scene_dirty && e.undo_count() == 0);
    e.click(DIAMETER);
    e.type_text("NaN");
    e.click(ADD_LEVEL);
    assert_eq!(e.group(), &LodGroup::default());
    assert_eq!(e.undo_count(), 0, "invalid blur must not also add a level");
    e.click(DIAMETER);
    e.type_text("2");
    e.input.handle_window_focus_lost(&mut e.state, &mut e.app);
    assert_eq!(e.group().local_diameter, 2.0);
    assert_eq!(e.undo_count(), 1);
}

#[test]
fn lod_number_locks_the_owner_and_rejects_stale_or_read_only_drafts() {
    let mut e = Editor::new();
    let other = e.app.world.spawn((LocalTransform::IDENTITY, LodGroup::default())).id();
    e.state.inspector_locked = true;
    e.state.locked_entity = Some(e.owner);
    e.click(DIAMETER);
    e.type_text("3");
    e.state.select_entity(Some(other), &e.app);
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().local_diameter, 3.0);
    assert_eq!(e.app.world.get::<LodGroup>(other).unwrap(), &LodGroup::default());
    e.click(DIAMETER);
    e.type_text("7");
    e.app.world.get_mut::<LodGroup>(e.owner).unwrap().local_diameter = 5.0;
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().local_diameter, 5.0);
    e.click(X);
    e.type_text("1");
    e.state.locked_entities.insert(e.owner.to_bits());
    e.input.handle_window_focus_lost(&mut e.state, &mut e.app);
    assert_eq!(e.group().local_center, [0.0; 3]);
    e.state.locked_entities.clear();
    e.click(X);
    e.type_text("2");
    e.state.inspector_locked = false;
    e.click(DIAMETER);
    assert_eq!(e.group().local_center, [0.0; 3]);
    assert_eq!(e.app.world.get::<LodGroup>(other).unwrap(), &LodGroup::default());
    assert_eq!(e.undo_count(), 1);
}

impl Editor {
    fn command(&mut self, name: &str) {
        assert!(crate::control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None), "{name}");
    }

    fn member(&mut self) -> Entity {
        use me_ecs::{ParentEntity, SceneRecordId};
        self.app.world.entity_mut(self.owner).insert(SceneRecordId(310));
        let child = self.app.world.spawn((LocalTransform::IDENTITY, ParentEntity(self.owner), SceneRecordId(311), MeshRenderer::default())).id();
        let mut group = self.app.world.get_mut::<LodGroup>(self.owner).unwrap();
        group.local_diameter = 5.0;
        group.local_center = [2.0, 1.0, 3.0];
        group.levels[0].members.push(LodMemberRef::Resolved { entity: child, stable_id: 311 });
        group.levels[1].members.push(LodMemberRef::Missing(990));
        child
    }
}

#[test]
fn lod_component_header_reset_remove_and_history_release_preview_and_retain_children() {
    let mut e = Editor::new();
    let member = e.member();
    let original = e.group().clone();
    assert!(e.state.set_lod_scene_preview(&e.app, e.owner, LodScenePreviewMode::Cull));
    e.click(MENU);
    assert_eq!(e.state.open_menu, crate::state::OpenMenu::CanvasPicker);
    assert_eq!(e.state.canvas_picker.as_deref(), Some(MENU));
    use crate::menu_engine::MenuEntry;
    let entries = crate::inspector_2d_actions::picker_entries(&e.state, &e.app);
    assert!(matches!(entries.as_slice(), [
        MenuEntry::Item { id: reset, enabled: true, .. },
        MenuEntry::Item { id: remove, enabled: true, .. },
        MenuEntry::Separator,
        MenuEntry::Item { id: expand, .. },
        MenuEntry::Item { id: collapse, .. },
    ] if reset == context::RESET && remove == context::REMOVE
        && expand == "CompCtx_ExpandAll" && collapse == "CompCtx_CollapseAll"));
    e.command(context::RESET);
    assert_eq!(e.group(), &LodGroup::default());
    assert_eq!(e.state.lod_scene_preview(e.owner), LodScenePreviewMode::Auto);
    assert!(e.state.scene_dirty && e.undo_count() == 1);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.group(), &original);
    assert!(e.state.set_lod_scene_preview(&e.app, e.owner, LodScenePreviewMode::Level(1)));
    e.state.redo(&mut e.app).unwrap();
    assert_eq!(e.state.lod_scene_preview(e.owner), LodScenePreviewMode::Auto);
    e.state.undo(&mut e.app).unwrap();
    e.command(HEADER);
    e.click(MENU);
    e.command(context::REMOVE);
    assert!(e.app.world.get::<LodGroup>(e.owner).is_none());
    assert_eq!(e.app.world.get::<me_ecs::ParentEntity>(member).unwrap().0, e.owner);
    assert!(e.app.world.get::<MeshRenderer>(member).is_some());
    assert!(e.state.lod_inspector.draft.is_none() && e.state.lod_inspector.chooser.is_none());
    assert_eq!(e.undo_count(), 1);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.group(), &original);
    e.state.redo(&mut e.app).unwrap();
    assert!(e.app.world.get::<LodGroup>(e.owner).is_none());
    assert!(me_scene::capture_scene_document(&mut e.app.world, "Removed").entities.iter().all(|row| row.lod_group.is_none()));
}

#[test]
fn lod_component_menu_rejects_stale_ownership_locks_and_changed_authoring() {
    let mut e = Editor::new();
    e.member();
    let other = e.app.world.spawn((LocalTransform::IDENTITY, LodGroup::default())).id();
    e.state.inspector_locked = true;
    e.state.locked_entity = Some(e.owner);
    e.command(MENU);
    e.state.close_menus();
    e.command(context::REMOVE);
    assert!(e.app.world.get::<LodGroup>(e.owner).is_some());
    e.command(MENU);
    e.state.locked_entity = Some(other);
    e.command(context::REMOVE);
    assert!(e.app.world.get::<LodGroup>(other).is_some());
    e.state.locked_entity = Some(e.owner);
    e.command(MENU);
    e.app.world.get_mut::<LodGroup>(e.owner).unwrap().levels[0].members.clear();
    e.command(context::RESET);
    assert_eq!(e.group().local_diameter, 5.0);
    for mode in 0..3 {
        e.command(MENU);
        if mode == 0 { e.state.locked_entities.insert(e.owner.to_bits()); }
        if mode == 1 { e.state.is_playing = true; }
        if mode == 2 { e.state.is_paused = true; }
        e.command(context::REMOVE);
        assert!(e.app.world.get::<LodGroup>(e.owner).is_some());
        e.state.is_playing = false;
        e.state.is_paused = false;
        e.state.locked_entities.clear();
    }
    assert_eq!(e.undo_count(), 0);
    e.state.select_entity(Some(other), &e.app);
    e.command(MENU);
    e.command(context::REMOVE);
    assert!(e.app.world.get::<LodGroup>(e.owner).is_none());
    assert!(e.app.world.get::<LodGroup>(other).is_some());
    e.state.open_menu = crate::state::OpenMenu::AddComponent;
    e.command(ADD_COMPONENT);
    assert_eq!(e.group(), &LodGroup::default());
    assert_eq!(e.undo_count(), 2);
}

#[test]
fn lod_component_switch_to_2d_cancels_numeric_and_preview_and_stale_member_choice() {
    let mut e = Editor::new();
    let child = e.app.world.spawn((LocalTransform::IDENTITY, me_ecs::ParentEntity(e.owner), MeshRenderer::default())).id();
    e.click("LodGroup_PickMember_0");
    e.app.world.get_mut::<LodGroup>(e.owner).unwrap().levels[0].min_screen_height = 0.6;
    e.click(&format!("LodGroup_ChooseMember_0_{}", child.to_bits()));
    assert!(e.group().levels[0].members.is_empty());
    e.click(DIAMETER);
    e.type_text("24");
    assert!(e.state.set_lod_scene_preview(&e.app, e.owner, LodScenePreviewMode::Cull));
    e.command("Scene2DBtn");
    assert!(e.state.scene_is_2d);
    assert!(e.state.lod_inspector.draft.is_none());
    assert_eq!(e.state.lod_scene_preview(e.owner), LodScenePreviewMode::Auto);
    assert!(!e.state.set_lod_scene_preview(&e.app, e.owner, LodScenePreviewMode::Level(0)));
    e.command("Scene2DBtn");
    assert_eq!(e.state.lod_scene_preview(e.owner), LodScenePreviewMode::Auto);
    assert_eq!(e.group().local_diameter, 1.0);
    assert_eq!(e.undo_count(), 0);
}

#[test]
fn lod_component_prefab_reset_and_remove_do_not_change_source_or_peer() {
    let mut e = Editor::new();
    e.member();
    let prefab = me_scene::capture_prefab_subtree(&mut e.app.world, e.owner).unwrap().prefab;
    let source = me_scene::PrefabSourceRef { guid: None, path: "assets/Group.prefab.ron".into() };
    let instance = me_scene::instantiate_linked_prefab(&mut e.app.world, &prefab, source.clone(), me_base::Vec3::ZERO).unwrap();
    let peer = me_scene::instantiate_linked_prefab(&mut e.app.world, &prefab, source, me_base::Vec3::ZERO).unwrap();
    let root = instance[0];
    let original = e.app.world.get::<LodGroup>(root).unwrap().clone();
    let overrides = |app: &App| app.world.get::<me_scene::PrefabInstanceNode>(root).unwrap().overridden_fields.clone();
    e.state.select_entity(Some(root), &e.app);
    e.command(MENU);
    e.command(context::RESET);
    assert!(overrides(&e.app).contains("lod_group.levels"));
    assert_eq!(e.app.world.get::<LodGroup>(root), Some(&LodGroup::default()));
    e.state.undo(&mut e.app).unwrap();
    assert!(overrides(&e.app).is_empty());
    e.command(MENU);
    e.command(context::REMOVE);
    assert!(overrides(&e.app).contains("lod_group"));
    assert!(e.app.world.get::<LodGroup>(root).is_none());
    assert!(e.app.world.get::<MeshRenderer>(instance[1]).is_some());
    assert_eq!(e.app.world.get::<LodGroup>(peer[0]).unwrap().local_diameter, 5.0);
    assert_eq!(e.group().local_diameter, 5.0);
    e.state.undo(&mut e.app).unwrap();
    assert!(overrides(&e.app).is_empty());
    assert_eq!(e.app.world.get::<LodGroup>(root), Some(&original));
    assert!(matches!(original.levels[0].members[0], LodMemberRef::Resolved { entity, .. } if entity == instance[1]));
}

#[test]
fn lod_component_nested_remove_releases_ancestor_preview_without_erasing_member_slots() {
    let mut e = Editor::new();
    let member = e.member();
    let nested = e.app.world.spawn((LocalTransform::IDENTITY, me_ecs::ParentEntity(e.owner), LodGroup::default())).id();
    e.app.world.entity_mut(member).insert(me_ecs::ParentEntity(nested));
    let original = e.group().clone();
    let slot = original.levels[0].members[0];
    assert!(lod_member_issue(&e.app.world, e.owner, slot).is_some());
    e.state.inspector_locked = true;
    e.state.locked_entity = Some(nested);
    assert!(e.state.set_lod_scene_preview(&e.app, e.owner, LodScenePreviewMode::Cull));
    e.command(MENU);
    e.command(context::REMOVE);
    assert_eq!(e.state.lod_scene_preview(e.owner), LodScenePreviewMode::Auto);
    assert!(lod_member_issue(&e.app.world, e.owner, slot).is_none());
    assert_eq!(e.group(), &original);
    assert!(e.state.set_lod_scene_preview(&e.app, e.owner, LodScenePreviewMode::Level(0)));
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.state.lod_scene_preview(e.owner), LodScenePreviewMode::Auto);
    assert!(lod_member_issue(&e.app.world, e.owner, slot).is_some());
    assert_eq!(e.group(), &original);
}
