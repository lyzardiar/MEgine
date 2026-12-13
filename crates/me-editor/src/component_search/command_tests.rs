use super::*;
use crate::control_actions::handle_unity_command;
use me_ecs::{Component, Entity, LocalTransform};
use me_render::{LodGroup, MeshRenderer, SortingGroup, SpriteRenderer, SpriteSkin2D};
use me_scene::{CanvasScaler, LayoutGroupKind, RectTransform, ScrollRect, TransactionLog, UiCanvas,
    UiImage, UiLayoutElement, UiLayoutGroup, UiRawImage, UiText};
use std::fmt::Debug;

struct Editor {
    state: EditorState,
    app: App,
    selected: Entity,
    pinned: Entity,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let selected = app.world.spawn(LocalTransform::IDENTITY).id();
        let pinned = app.world.spawn(LocalTransform::IDENTITY).id();
        let mut state = EditorState::default();
        state.select_entity(Some(selected), &app);
        state.inspector_locked = true;
        state.locked_entity = Some(pinned);
        Self { state, app, selected, pinned }
    }

    fn open(&mut self, menu: OpenMenu) {
        self.state.close_menus();
        self.state.open_menu = menu;
        if menu == OpenMenu::AddComponent { reset(&mut self.state); }
    }

    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }

    fn press(&mut self, id: &str) {
        assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn add(&mut self, menu: OpenMenu, id: &str) {
        self.open(menu);
        if menu == OpenMenu::Component { self.press(id); }
        else { activate(id, &mut self.state, &mut self.app, None); }
    }

    fn available(&mut self, menu: OpenMenu, id: &str) -> bool {
        self.open(menu);
        if menu == OpenMenu::Component {
            top_entry(id, &self.state, &self.app) == Some(true)
        } else {
            matches(crate::menus::add_component_entries(&self.state, &self.app), id)
                .iter().any(|entry| enabled_id(entry) == Some(id))
        }
    }

    fn undo(&mut self) { self.state.undo(&mut self.app).unwrap(); }
    fn redo(&mut self) { self.state.redo(&mut self.app).unwrap(); }
}

// The same ID is delivered by two menus with different owners, even while the Inspector is pinned.
fn check_add<T: Component + Debug + Default + PartialEq>(
    id: &str,
    check: impl Fn(&Editor, Entity, bool),
) {
    let mut editor = Editor::new();
    for (menu, owner, other) in [(OpenMenu::Component, editor.selected, editor.pinned),
        (OpenMenu::AddComponent, editor.pinned, editor.selected)] {
        let count = editor.history();
        let nodes = editor.app.world.entities().len();
        editor.state.locked_entities.insert(owner.to_bits());
        assert!(!editor.available(menu, id));
        editor.add(menu, id);
        assert_eq!(editor.history(), count);
        assert!(editor.app.world.get::<T>(owner).is_none());
        editor.state.locked_entities.remove(&owner.to_bits());
        assert!(editor.available(menu, id), "{id}");
        editor.add(menu, id);
        assert_eq!(editor.history(), count + 1, "{id}");
        assert_eq!(editor.app.world.get::<T>(owner), Some(&T::default()));
        assert!(editor.app.world.get::<T>(other).is_none());
        assert_eq!(editor.app.world.entities().len(), nodes);
        check(&editor, owner, true);
        assert!(!editor.available(menu, id), "duplicate {id}");
        editor.add(menu, id);
        assert_eq!(editor.history(), count + 1);
        editor.undo();
        assert!(editor.app.world.get::<T>(owner).is_none());
        check(&editor, owner, false);
        editor.redo();
        assert_eq!(editor.app.world.get::<T>(owner), Some(&T::default()));
        check(&editor, owner, true);
        editor.undo();
    }
}

#[test]
fn sprite_and_skin_adds_follow_the_menu_owner_and_preserve_world_transforms() {
    check_add::<SpriteRenderer>("Add2D_Sprite", |ed, e, _| {
        assert!(ed.app.world.get::<RectTransform>(e).is_none());
    });
    check_add::<SpriteSkin2D>("AddComp_SpriteSkin2D", |ed, e, _| {
        assert!(ed.app.world.get::<SpriteRenderer>(e).is_none());
        assert!(ed.app.world.get::<RectTransform>(e).is_none());
    });
}

#[test]
fn canvas_add_includes_missing_scaler_and_stretch_rect_in_one_undo() {
    check_add::<UiCanvas>("Add2D_Canvas", |ed, e, added| {
        assert_eq!(ed.app.world.get::<CanvasScaler>(e).copied(), added.then(CanvasScaler::default));
        assert_eq!(ed.app.world.get::<RectTransform>(e).copied(), added.then(crate::canvas_ops::stretch_rect));
    });
    let mut ed = Editor::new();
    let original = RectTransform { size_delta: [71.0, 39.0], ..Default::default() };
    ed.app.world.entity_mut(ed.selected).insert(original);
    ed.add(OpenMenu::Component, "Add2D_Canvas");
    assert!(ed.app.world.get::<UiCanvas>(ed.selected).is_some());
    assert_eq!(ed.app.world.get::<RectTransform>(ed.selected), Some(&original));
    ed.undo();
    assert_eq!(ed.app.world.get::<RectTransform>(ed.selected), Some(&original));
}

#[test]
fn image_and_raw_image_attach_defaults_and_block_the_other_graphic() {
    fn verify(ed: &Editor, owner: Entity, added: bool, other: &str) {
        assert_eq!(ed.app.world.get::<RectTransform>(owner).copied(), added.then(RectTransform::default));
        let rows = crate::canvas_menus::component_entries(&ed.app, Some(owner), true, &ed.state);
        assert_eq!(matches(Vec::from(rows), other).iter().any(|entry| enabled_id(entry) == Some(other)), !added);
    }
    check_add::<UiImage>("Add2D_Image", |ed, owner, added| verify(ed, owner, added, "Add2D_RawImage"));
    check_add::<UiRawImage>("Add2D_RawImage", |ed, owner, added| verify(ed, owner, added, "Add2D_Image"));
}

#[test]
fn text_and_scroll_rect_add_defaults_and_rect_without_spawning_children() {
    let verify = |ed: &Editor, owner, added: bool| {
        assert_eq!(ed.app.world.get::<RectTransform>(owner).copied(), added.then(RectTransform::default));
        if added { assert!(ed.state.rect_tool); }
    };
    check_add::<UiText>("Add2D_Text", verify);
    check_add::<ScrollRect>("AddComp_ScrollRect", verify);
}

#[test]
fn mesh_filter_and_renderer_add_to_the_menu_owner_in_one_undo_step() {
    // Both Inspector sections are backed by the same MeshRenderer component.
    check_add::<MeshRenderer>("AddComp_Mesh", |ed, owner, added| {
        assert_eq!(ed.app.world.get::<LocalTransform>(owner), Some(&LocalTransform::IDENTITY));
        if added { assert!(ed.state.scene_dirty); }
    });
}

#[test]
fn mesh_add_rejects_play_missing_transform_and_existing_authored_mesh() {
    for menu in [OpenMenu::Component, OpenMenu::AddComponent] {
        let mut ed = Editor::new();
        let owner = if menu == OpenMenu::Component { ed.selected } else { ed.pinned };
        let count = ed.history();
        ed.state.scene_dirty = false;
        ed.state.is_playing = true;
        assert!(!ed.available(menu, "AddComp_Mesh"));
        ed.add(menu, "AddComp_Mesh");
        assert!(ed.app.world.get::<MeshRenderer>(owner).is_none());
        ed.state.is_playing = false;

        ed.app.world.entity_mut(owner).remove::<LocalTransform>();
        assert!(!ed.available(menu, "AddComp_Mesh"));
        ed.add(menu, "AddComp_Mesh");
        assert!(ed.app.world.get::<MeshRenderer>(owner).is_none());
        assert!(ed.app.world.get::<LocalTransform>(owner).is_none());

        let authored = MeshRenderer { mesh_id: 3, enabled: false, metallic: 0.7, ..Default::default() };
        ed.app.world.entity_mut(owner).insert((LocalTransform::IDENTITY, authored));
        assert!(!ed.available(menu, "AddComp_Mesh"));
        ed.add(menu, "AddComp_Mesh");
        assert_eq!(ed.app.world.get::<MeshRenderer>(owner), Some(&authored));
        assert_eq!(ed.history(), count);
        assert!(!ed.state.scene_dirty);
    }
}

#[test]
fn component_tree_requires_a_selected_target_and_roundtrips_lod_group() {
    let mut ed = Editor::new();
    ed.state.select_entity(None, &ed.app);
    ed.open(OpenMenu::Component);
    let rows = crate::menus::build_component_menu_tree(&ed.state, &ed.app, false);
    assert!(rows.iter().any(|row| matches!(row, MenuEntry::Item { id, label, enabled: false, .. }
        if id == "AddComp_Mesh" && label == "Select a GameObject first")));
    let count = ed.history();
    let nodes = ed.app.world.entities().len();
    ed.press("AddComp_Mesh");
    assert_eq!(ed.history(), count);
    assert_eq!(ed.app.world.entities().len(), nodes);
    assert!(ed.app.world.get::<MeshRenderer>(ed.pinned).is_none());
    check_add::<LodGroup>("AddComp_LodGroup", |_, _, _| {});
}

#[test]
fn no_matching_component_search_has_no_keyboard_or_pointer_action() {
    let mut ed = Editor::new();
    ed.open(OpenMenu::AddComponent);
    assert!(text(&mut ed.state, "absent-component-XYZ"));
    let (rows, focus) = presentation(&ed.state, crate::menus::add_component_entries(&ed.state, &ed.app), 400.0);
    assert!(matches!(rows.as_slice(), [MenuEntry::Item { id, enabled: false, .. }] if id == "AddComp_NoMatches"));
    assert!(focus.is_none());
    let count = ed.history();
    activate("AddComp_NoMatches", &mut ed.state, &mut ed.app, None);
    for code in [KeyCode::ArrowDown, KeyCode::Enter] {
        assert!(key(Some(code), None, false, false, false, &mut ed.state, &mut ed.app, None));
    }
    assert_eq!(ed.state.open_menu, OpenMenu::AddComponent);
    assert_eq!(ed.history(), count);
    assert!(focused(&ed.state, &ed.app).is_none());
}

#[test]
fn shared_skeleton_add_opens_the_requested_owners_library_draft() {
    use me_render::sprite_skin::SharedSpriteSkeleton2D;
    fn shows_library(ed: &Editor, owner: Entity) -> bool {
        let mut tree = UiTree::new();
        let root = tree.spawn("Inspector", WidgetKind::Panel, Default::default());
        crate::inspector_skin2d::swap::root(&mut tree, &ed.state, &ed.app, root, owner, 320.0);
        tree.iter().any(|(_, node)| node.name == "SkinSwapLibrary")
    }
    for menu in [OpenMenu::Component, OpenMenu::AddComponent] {
        let mut ed = Editor::new();
        let (owner, other) = if menu == OpenMenu::Component { (ed.selected, ed.pinned) } else { (ed.pinned, ed.selected) };
        let count = ed.history();
        ed.state.canvas_fields_folded.insert("Fold_SkinSwapRoot");
        ed.state.locked_entities.insert(owner.to_bits());
        ed.add(menu, "AddComp_SharedSpriteSkeleton2D");
        assert!(!shows_library(&ed, owner));
        ed.state.locked_entities.remove(&owner.to_bits());
        ed.add(menu, "AddComp_SharedSpriteSkeleton2D");
        assert_eq!(ed.state.canvas_controls.focus.as_deref(), Some("SkinSwapLibrary"));
        assert!(shows_library(&ed, owner));
        assert!(!shows_library(&ed, other));
        assert!(ed.app.world.get::<SharedSpriteSkeleton2D>(owner).is_none());
        assert_eq!(ed.history(), count);
    }
}

#[test]
fn layout_group_add_commands_switch_types_and_restore_both_spacing_drafts() {
    let mut ed = Editor::new();
    let owner = ed.selected;
    let menu = OpenMenu::Component;
    for id in ["Add2D_LayoutHorizontal", "Add2D_LayoutGrid"] {
        assert!(!ed.available(menu, id));
        ed.add(menu, id);
        assert!(ed.app.world.get::<UiLayoutGroup>(owner).is_none());
    }
    ed.app.world.entity_mut(owner).insert(RectTransform::default());
    let count = ed.history();
    ed.add(menu, "Add2D_LayoutHorizontal");
    let mut horizontal = *ed.app.world.get::<UiLayoutGroup>(owner).unwrap();
    let LayoutGroupKind::Horizontal(ref mut linear) = horizontal.kind else { panic!("expected horizontal") };
    linear.spacing = 7.0;
    ed.app.world.entity_mut(owner).insert(horizontal);
    ed.add(menu, "Add2D_LayoutHorizontal");
    assert_eq!(ed.history(), count + 1);
    ed.add(menu, "Add2D_LayoutGrid");
    let mut grid = *ed.app.world.get::<UiLayoutGroup>(owner).unwrap();
    let LayoutGroupKind::Grid(ref mut settings) = grid.kind else { panic!("expected grid") };
    assert_eq!(settings.spacing, [7.0; 2]);
    settings.spacing = [2.0, 3.0];
    ed.app.world.entity_mut(owner).insert(grid);
    ed.add(menu, "Add2D_LayoutHorizontal");
    assert_eq!(ed.app.world.get::<UiLayoutGroup>(owner), Some(&horizontal));
    ed.add(menu, "Add2D_LayoutGrid");
    assert_eq!(ed.app.world.get::<UiLayoutGroup>(owner), Some(&grid));
    assert!(ed.app.world.get::<UiLayoutGroup>(ed.pinned).is_none());
    ed.undo();
    assert_eq!(ed.app.world.get::<UiLayoutGroup>(owner), Some(&horizontal));
    ed.redo();
    assert_eq!(ed.app.world.get::<UiLayoutGroup>(owner), Some(&grid));
}

#[test]
fn layout_element_requires_non_canvas_rect_and_reveals_existing_values() {
    let mut ed = Editor::new();
    let menu = OpenMenu::AddComponent;
    let id = "Add2D_LayoutElement";
    assert!(!ed.available(menu, id));
    ed.app.world.entity_mut(ed.pinned).insert(UiCanvas::default());
    assert!(!ed.available(menu, id));
    ed.add(menu, id);
    assert!(ed.app.world.get::<UiLayoutElement>(ed.pinned).is_none());
    ed.app.world.entity_mut(ed.pinned).remove::<UiCanvas>();
    let count = ed.history();
    assert!(ed.available(menu, id));
    ed.add(menu, id);
    assert_eq!(ed.app.world.get::<UiLayoutElement>(ed.pinned), Some(&UiLayoutElement::default()));
    ed.undo();
    assert!(ed.app.world.get::<UiLayoutElement>(ed.pinned).is_none());
    ed.redo();
    let authored = UiLayoutElement { preferred_width: Some(123.0), ..Default::default() };
    ed.app.world.entity_mut(ed.pinned).insert(authored);
    ed.state.canvas_fields_folded.insert(crate::canvas_layout_actions::ELEMENT_FOLD);
    ed.add(menu, id);
    assert_eq!(ed.history(), count + 1);
    assert_eq!(ed.app.world.get::<UiLayoutElement>(ed.pinned), Some(&authored));
    assert!(!ed.state.canvas_fields_folded.contains(crate::canvas_layout_actions::ELEMENT_FOLD));
    assert!(ed.app.world.get::<UiLayoutElement>(ed.selected).is_none());
}

#[test]
fn sorting_group_menu_resets_only_the_bound_group_and_preserves_undo() {
    let mut ed = Editor::new();
    let original = SortingGroup { order_in_layer: 8, sort_at_root: true, ..Default::default() };
    ed.app.world.entity_mut(ed.pinned).insert(original.clone());
    ed.app.world.entity_mut(ed.selected).insert(original.clone());
    let menu = crate::inspector_sorting_group::MENU;
    ed.press(menu);
    assert_eq!(ed.state.open_menu, OpenMenu::CanvasPicker);
    ed.state.locked_entities.insert(ed.pinned.to_bits());
    ed.press("CompCtx_Reset");
    assert_eq!(ed.app.world.get::<SortingGroup>(ed.pinned), Some(&original));
    ed.state.locked_entities.remove(&ed.pinned.to_bits());
    ed.press(menu);
    let count = ed.history();
    ed.press("CompCtx_Reset");
    assert_eq!(ed.history(), count + 1);
    assert_eq!(ed.app.world.get::<SortingGroup>(ed.pinned), Some(&SortingGroup::default()));
    assert_eq!(ed.app.world.get::<SortingGroup>(ed.selected), Some(&original));
    ed.undo();
    assert_eq!(ed.app.world.get::<SortingGroup>(ed.pinned), Some(&original));
    ed.redo();
    assert_eq!(ed.app.world.get::<SortingGroup>(ed.pinned), Some(&SortingGroup::default()));
}
