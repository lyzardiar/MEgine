use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::menu_engine::MenuEntry;
use crate::state::EditorLayout;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_scene::{SceneActive, SceneLayer, SceneName, SiblingIndex, TransactionLog, UiCanvas, UiTextAlignH, UiTextAlignV};
use winit::event::{ElementState, MouseButton};

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state, input: EditorInputController::default() }
    }

    fn mouse(&mut self, name: &str, button: MouseButton) {
        let tree = build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 900.0);
        let rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(&tree, x, y), name);
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for action in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(button, action, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn click(&mut self, name: &str) { self.mouse(name, MouseButton::Left); }
    fn command(&mut self, name: &str) { assert!(crate::control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None), "{name}"); }
    fn undo_len(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn selected(&self) -> Entity { self.state.selected.unwrap() }
    fn object_count(&mut self) -> usize { self.app.world.query::<&SceneName>().iter(&self.app.world).count() }
}

fn child(world: &World, parent: Entity, name: &str, order: u32) -> Entity {
    let e = world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id())
        .find(|&e| parent_of(world, e) == Some(parent) && world.get::<SceneName>(e).is_some_and(|n| n.0 == name))
        .unwrap_or_else(|| panic!("missing {name} under {parent:?}"));
    assert_eq!(world.get::<SiblingIndex>(e).unwrap().0, order);
    assert_eq!(world.get::<SceneLayer>(e).unwrap().0, 5);
    e
}

fn assert_slider(world: &World, root: Entity) {
    assert_eq!(*world.get::<RectTransform>(root).unwrap(), RectTransform { size_delta: [200.0, 28.0], ..Default::default() });
    let slider = world.get::<UiSlider>(root).unwrap();
    assert_eq!((slider.min_value, slider.max_value, slider.value), (0.0, 1.0, 0.0));
    let background = child(world, root, "Background", 0);
    let area = child(world, root, "Fill Area", 1);
    let fill = child(world, area, "Fill", 0);
    let slide = child(world, root, "Handle Slide Area", 2);
    let handle = child(world, slide, "Handle", 0);
    for e in [background, area] {
        let rect = world.get::<RectTransform>(e).unwrap();
        assert_eq!((rect.anchor_min, rect.anchor_max, rect.size_delta), ([0.0, 0.25], [1.0, 0.75], [0.0, 0.0]));
    }
    assert_eq!(world.get::<RectTransform>(slide).unwrap().size_delta, [-20.0, 0.0]);
    for (e, size) in [(fill, [0.0, 0.0]), (handle, [20.0, 0.0])] {
        let rect = world.get::<RectTransform>(e).unwrap();
        assert_eq!((rect.anchor_min, rect.anchor_max, rect.size_delta), ([0.0, 0.0], [0.0, 1.0], size));
    }
    assert_eq!(Slot::SliderFill.resolve(world, root), Ok(fill));
    assert_eq!(Slot::SliderHandle.resolve(world, root), Ok(handle));
    assert_eq!(Slot::SliderTargetGraphic.resolve(world, root), Ok(handle));
}

mod drag_drop_routes;

#[test]
fn standard_control_creation_game_object_slider_roundtrip() {
    let mut editor = Editor::new();
    let tx = editor.undo_len();
    let count = editor.object_count();
    editor.state.collapsed_nodes.insert(crate::panels::SCENE_ROOT_KEY);
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-ui");
    editor.click("Menu_CreateUiSlider");
    let root = editor.selected();
    let canvas = canvas_ancestor(&editor.app.world, root).unwrap();
    assert_eq!(editor.app.world.get::<SceneName>(canvas).unwrap().0, "Canvas");
    assert_eq!(editor.app.world.get::<UiCanvas>(canvas).unwrap().render_mode, CanvasRenderMode::ScreenSpaceOverlay);
    assert_eq!(editor.object_count(), count + 7);
    assert_eq!(editor.undo_len(), tx + 1);
    for key in [crate::panels::SCENE_ROOT_KEY, canvas.to_bits(), root.to_bits()] { assert!(!editor.state.collapsed_nodes.contains(&key)); }
    assert_slider(&editor.app.world, root);

    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Slider"));
    assert_eq!(editor.object_count(), count);
    assert!(editor.app.world.get_entity(canvas).is_err());
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Create Slider"));
    let (restored, _) = editor.app.world.query::<(Entity, &UiSlider)>().single(&editor.app.world).unwrap();
    assert_slider(&editor.app.world, restored);
}

#[test]
fn raw_image_conflicts_protect_mask_repair_and_reverse_mounts() {
    use crate::inspector_2d::inspector_ui_mask_actions as mask;
    use crate::inspector_actions::multi_components::can_paste_new;
    use crate::{selection::Selection, state::CompKind};
    use me_scene::{UiButton, UiMask, UiRawImage};

    let mut editor = Editor::new();
    editor.command("CreateUiRawImageBtn");
    let owner = editor.selected();
    let raw = editor.app.world.get::<UiRawImage>(owner).unwrap().clone();
    let tx = editor.undo_len();
    assert!(matches!(mask::add_entry(&editor.app.world, Some(owner), true), MenuEntry::Item { enabled: false, shortcut, .. } if shortcut.contains("Raw Image")));
    editor.command(mask::ADD);
    assert!(editor.app.world.get::<UiMask>(owner).is_none());
    editor.app.world.entity_mut(owner).insert(UiMask::default());
    for id in ["Btn_UiMaskAddUiImage", "Btn_UiMaskAddAndPickSprite"] { editor.command(id); }
    assert!(editor.app.world.get::<UiImage>(owner).is_none());
    assert_eq!(editor.app.world.get::<UiRawImage>(owner), Some(&raw));
    assert_eq!(editor.undo_len(), tx);
    editor.command("Btn_UiMaskConvertToRectMask");
    assert!(editor.app.world.get::<me_scene::RectMask2D>(owner).is_some());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.app.world.get::<UiMask>(owner).is_some());
    assert_eq!(editor.app.world.get::<UiRawImage>(owner), Some(&raw));
    assert!(editor.state.redo(&mut editor.app).is_some());

    editor.state.spawn_gameobject("Empty target", None, &mut editor.app);
    let empty = editor.selected();
    editor.state.spawn_gameobject("Mask source", None, &mut editor.app);
    editor.command(mask::ADD);
    editor.command(mask::MENU);
    editor.command("CompCtx_Copy");
    assert!(matches!(editor.state.copied_multi_component.as_ref(), Some((CompKind::UiMask, _))));
    editor.state.select_entities(Selection::group(vec![empty, owner]), &editor.app);
    let tx = editor.undo_len();
    assert!(!can_paste_new(&editor.state, &editor.app));
    for id in [mask::ADD, "CompMenu_Transform", "CompCtx_PasteNew"] { editor.command(id); }
    assert!([empty, owner].into_iter().all(|e| editor.app.world.get::<UiMask>(e).is_none()));
    assert_eq!(editor.undo_len(), tx);

    editor.state.select_entities(Selection::single(Some(owner)), &editor.app);
    editor.command("CompMenu_UiRawImage");
    editor.command("CompCtx_Copy");
    assert!(matches!(editor.state.copied_multi_component.as_ref(), Some((CompKind::UiRawImage, _))));

    for button in [true, false] {
        editor.state.spawn_gameobject("Image owner", None, &mut editor.app);
        let owner = editor.selected();
        if button { editor.app.world.entity_mut(owner).insert(UiButton::default()); }
        else { editor.app.world.entity_mut(owner).insert(UiMask::default()); }
        let reason = crate::inspector_raw_image::add_reason(&editor.state, &editor.app, Some(owner));
        assert_eq!(reason, if button { "Button requires Image" } else { "Mask requires Image" });
        let tx = editor.undo_len();
        editor.command("Add2D_RawImage");
        assert!(editor.app.world.get::<UiRawImage>(owner).is_none());
        editor.state.select_entities(Selection::group(vec![empty, owner]), &editor.app);
        assert!(!can_paste_new(&editor.state, &editor.app));
        for id in ["Add2D_RawImage", "CompMenu_Transform", "CompCtx_PasteNew"] { editor.command(id); }
        assert!([empty, owner].into_iter().all(|e| editor.app.world.get::<UiRawImage>(e).is_none()));
        assert_eq!(editor.undo_len(), tx);
        editor.state.select_entities(Selection::single(Some(owner)), &editor.app);
        editor.command("Add2D_Image");
        assert!(editor.app.world.get::<UiImage>(owner).is_some());
        assert_eq!(editor.undo_len(), tx + 1);
    }
}

#[test]
fn drag_drop_diagnostic_repairs_raw_image_raycast_in_one_undo() {
    use crate::inspector_drag_drop_actions as drag;
    use me_scene::UiRawImage;

    let mut editor = Editor::new();
    editor.command("CreateUiRawImageBtn");
    let owner = editor.selected();
    editor.command("Add2D_DragSource");
    let raw = UiRawImage { raycast_target: false, tint: [0.5; 4], ..Default::default() };
    editor.app.world.entity_mut(owner).insert(raw.clone());
    let tx = editor.undo_len();
    assert_eq!(drag::raycast(&editor.app.world, owner), (false, Some(owner)));
    editor.command(drag::FIX);
    assert_eq!(drag::raycast(&editor.app.world, owner), (true, Some(owner)));
    assert_eq!(editor.undo_len(), tx + 1);
    assert!(editor.app.world.get::<UiImage>(owner).is_none());
    let repaired = UiRawImage { raycast_target: true, ..raw.clone() };
    assert_eq!(editor.app.world.get::<UiRawImage>(owner), Some(&repaired));
    editor.command(drag::FIX);
    assert_eq!(editor.undo_len(), tx + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiRawImage>(owner), Some(&raw));
}

#[test]
fn drag_drop_diagnostic_preserves_a_locked_child_graphic() {
    use crate::inspector_drag_drop_actions as drag;
    use me_ecs::{LocalTransform, ParentEntity};
    use me_scene::UiRawImage;

    let mut editor = Editor::new();
    editor.command("Menu_CreateUiDragItem");
    let owner = editor.selected();
    editor.app.world.entity_mut(owner).remove::<UiImage>();
    let raw = UiRawImage { raycast_target: false, tint: [0.5; 4], ..Default::default() };
    let graphic = editor.app.world.spawn((
        SceneName("Graphic".into()),
        ParentEntity(owner),
        LocalTransform::IDENTITY,
        RectTransform::default(),
        raw.clone(),
    )).id();
    assert_eq!(drag::raycast(&editor.app.world, owner), (false, Some(graphic)));

    let theme = crate::theme_ext::build_ide_theme();
    let tree = build_editor_ui_tree(&theme, &mut editor.app, &editor.state, 1600.0, 900.0);
    assert!(find_rect(&tree, drag::FIX).is_some());

    editor.state.locked_entities.insert(graphic.to_bits());
    let locked = build_editor_ui_tree(&theme, &mut editor.app, &editor.state, 1600.0, 900.0);
    assert!(find_rect(&locked, "DragDropRaycastLocked").is_some());
    assert!(find_rect(&locked, drag::FIX).is_none());
    let tx = editor.undo_len();
    editor.command(drag::FIX);
    assert_eq!(editor.state.status_message, drag::FIX_LOCKED);
    assert_eq!(editor.undo_len(), tx);
    assert_eq!(editor.app.world.get::<UiRawImage>(graphic), Some(&raw));
    assert!(editor.app.world.get::<UiImage>(owner).is_none());

    editor.state.locked_entities.remove(&graphic.to_bits());
    editor.command(drag::FIX);
    let repaired = UiRawImage { raycast_target: true, ..raw.clone() };
    assert_eq!(editor.app.world.get::<UiRawImage>(graphic), Some(&repaired));
    assert_eq!(editor.undo_len(), tx + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiRawImage>(graphic), Some(&raw));
}

#[test]
fn standard_control_creation_hierarchy_toggle_and_dropdown_roundtrip() {
    let mut editor = Editor::new();
    editor.command("CreateUiCanvasBtn");
    editor.command("CreateUiPanelBtn");
    let panel = editor.selected();
    editor.state.collapsed_nodes.insert(panel.to_bits());
    let tx = editor.undo_len();
    editor.click("Hier_Create");
    editor.click("MenuSub_go-ui");
    editor.click("Menu_CreateUiToggle");
    let toggle = editor.selected();
    assert_eq!(child(&editor.app.world, panel, "Toggle", 0), toggle);
    assert!(!editor.state.collapsed_nodes.contains(&panel.to_bits()));
    assert_eq!(editor.undo_len(), tx + 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Toggle"));
    assert!(editor.app.world.get_entity(toggle).is_err());
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Create Toggle"));

    let world = &editor.app.world;
    let toggle = child(world, panel, "Toggle", 0);
    let background = child(world, toggle, "Background", 0);
    let mark = child(world, background, "Checkmark", 0);
    let label = child(world, toggle, "Label", 1);
    assert_eq!(world.get::<RectTransform>(toggle).unwrap().size_delta, [200.0, 32.0]);
    assert!(!world.get::<UiToggle>(toggle).unwrap().is_on);
    assert!(EditorState::is_entity_active(&editor.app, mark));
    assert_eq!(Slot::ToggleGraphic.resolve(world, toggle), Ok(mark));
    assert_eq!(Slot::ToggleTargetGraphic.resolve(world, toggle), Ok(background));
    let text = world.get::<UiText>(label).unwrap();
    assert_eq!((text.text.as_str(), text.font_size, text.h_align, text.v_align, text.raycast_target), ("Toggle", 18.0, UiTextAlignH::Left, UiTextAlignV::Middle, true));

    editor.mouse(&format!("EntityRow_{}", panel.to_bits()), MouseButton::Right);
    editor.click("MenuSub_go-ui");
    editor.click("Menu_CreateUiDropdown");
    let dropdown = editor.selected();
    assert_eq!(child(&editor.app.world, panel, "Dropdown", 1), dropdown);
    assert_eq!(editor.undo_len(), tx + 2);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Dropdown"));
    assert!(editor.app.world.get_entity(dropdown).is_err());
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Create Dropdown"));

    let world = &editor.app.world;
    let dropdown = child(world, panel, "Dropdown", 1);
    let image = child(world, dropdown, "CaptionImage", 0);
    let text = child(world, dropdown, "CaptionText", 1);
    let arrow = child(world, dropdown, "Arrow", 2);
    assert_eq!(world.get::<RectTransform>(dropdown).unwrap().size_delta, [220.0, 40.0]);
    assert_eq!(world.get::<RectTransform>(arrow).unwrap().size_delta, [12.0, 8.0]);
    assert!(world.get::<UiImage>(image).unwrap().preserve_aspect);
    assert_eq!(world.get::<UiText>(text).unwrap().text, "Option A");
    assert_eq!(Slot::DropdownCaptionImage.resolve(world, dropdown), Ok(image));
    assert_eq!(Slot::DropdownCaptionText.resolve(world, dropdown), Ok(text));
    assert_eq!(Slot::DropdownTargetGraphic.resolve(world, dropdown), Ok(dropdown));
    let control = world.get::<UiDropdown>(dropdown).unwrap();
    assert_eq!(control.options.iter().map(|option| option.text.as_str()).collect::<Vec<_>>(), ["Option A", "Option B", "Option C"]);
    assert_eq!((control.value, control.placeholder_text.as_str(), control.max_visible_items, control.item_height), (0, "Select...", 6, 32.0));
}

#[test]
fn standard_control_creation_fallback_uses_active_overlay() {
    let mut editor = Editor::new();
    editor.command("CreateUiCanvasBtn");
    let inactive = editor.selected();
    editor.app.world.entity_mut(inactive).insert(SceneActive(false));
    editor.command("CreateUiCanvasBtn");
    let world_space = editor.selected();
    editor.app.world.get_mut::<UiCanvas>(world_space).unwrap().render_mode = CanvasRenderMode::WorldSpace;
    editor.state.select_entity(Some(inactive), &editor.app);
    editor.command("Menu_CreateUiSlider");
    let overlay = canvas_ancestor(&editor.app.world, editor.selected()).unwrap();
    assert_ne!(overlay, inactive);
    assert_ne!(overlay, world_space);
    assert_eq!(editor.app.world.get::<UiCanvas>(overlay).unwrap().render_mode, CanvasRenderMode::ScreenSpaceOverlay);

    editor.state.select_entity(None, &editor.app);
    let count = editor.object_count();
    editor.command("Menu_CreateUiToggle");
    assert_eq!(parent_of(&editor.app.world, editor.selected()), Some(overlay));
    assert_eq!(editor.object_count(), count + 4);

    editor.state.select_entity(Some(world_space), &editor.app);
    editor.command("Menu_CreateUiDropdown");
    assert_eq!(parent_of(&editor.app.world, editor.selected()), Some(world_space));
}

#[test]
fn standard_control_creation_add_component_duplicate_and_roundtrip() {
    let mut editor = Editor::new();
    editor.command("CreateUiCanvasBtn");
    let canvas = editor.selected();
    for kind in StandardControl::ALL {
        editor.state.spawn_gameobject("empty", Some(canvas), &mut editor.app);
        let owner = editor.selected();
        let tx = editor.undo_len();
        let count = editor.object_count();
        let needs_rect = kind != StandardControl::ToggleGroup;
        editor.click("OpenAddCompBtn");
        editor.click("MenuSub_comp-ui");
        editor.click(kind.add_id());
        assert!(kind.present(&editor.app.world, owner));
        assert_eq!(editor.app.world.get::<RectTransform>(owner).is_some(), needs_rect);
        assert_eq!(editor.object_count(), count);

        let [_, ui, _] = crate::canvas_menus::component_entries(&editor.app, Some(owner), true, &editor.state);
        let MenuEntry::Submenu { children, .. } = ui else { panic!("missing UI submenu"); };
        assert!(children.iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: false, shortcut, .. } if id == kind.add_id() && shortcut == "Already added")));
        editor.command(kind.add_id());
        assert_eq!(editor.undo_len(), tx + 1);
        assert!(editor.state.undo(&mut editor.app).is_some());
        assert!(!kind.present(&editor.app.world, owner));
        assert!(editor.app.world.get::<RectTransform>(owner).is_none());
        assert!(editor.state.redo(&mut editor.app).is_some());
        assert!(kind.present(&editor.app.world, owner));
        assert_eq!(editor.app.world.get::<RectTransform>(owner).is_some(), needs_rect);
    }
}

#[test]
fn standard_control_creation_scrollbar_menu_roundtrip() {
    let mut editor = Editor::new();
    let (tx, count) = (editor.undo_len(), editor.object_count());
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-ui");
    editor.click(scrollbar::CREATE);
    let root = editor.selected();
    let assert_template = |world: &World, root| {
        let bar = world.get::<UiScrollbar>(root).unwrap();
        assert_eq!(*bar, UiScrollbar { axis: ScrollbarAxis::Horizontal, handle_rect: bar.handle_rect, ..Default::default() });
        let handle = child(world, root, "Handle", 0);
        assert_eq!(Slot::ScrollbarHandle.resolve(world, root), Ok(handle));
        assert_eq!(*world.get::<RectTransform>(root).unwrap(), RectTransform { size_delta: [200.0, 24.0], ..Default::default() });
        let handle_rect = world.get::<RectTransform>(handle).unwrap();
        assert_eq!((handle_rect.anchor_min, handle_rect.anchor_max, handle_rect.pivot, handle_rect.size_delta), ([0.0, 0.0], [0.0, 1.0], [0.0, 0.5], [50.0, 0.0]));
        let track_image = world.get::<UiImage>(root).unwrap();
        let handle_image = world.get::<UiImage>(handle).unwrap();
        assert_eq!((track_image.color, track_image.corner_radius, track_image.raycast_target), (super::super::rgba(0x262A31FF), 3.0, true));
        assert_eq!((handle_image.color, handle_image.corner_radius, handle_image.raycast_target), (super::super::rgba(0xB8C2D0FF), 3.0, false));
        assert!(world.get::<me_scene::UiNavigation>(handle).is_none());
        handle
    };
    let world = &editor.app.world;
    let canvas = canvas_ancestor(world, root).unwrap();
    let handle = assert_template(world, root);
    assert_eq!(parent_of(world, root), Some(canvas));
    assert_eq!(world.get::<UiCanvas>(canvas).unwrap().render_mode, CanvasRenderMode::ScreenSpaceOverlay);
    assert_eq!((editor.undo_len(), editor.object_count()), (tx + 1, count + 3));

    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Scrollbar"));
    assert_eq!(editor.object_count(), count);
    for e in [canvas, root, handle] { assert!(editor.app.world.get_entity(e).is_err()); }
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Create Scrollbar"));
    let restored = editor.app.world.query_filtered::<Entity, me_ecs::With<UiScrollbar>>().single(&editor.app.world).unwrap();
    assert_ne!(assert_template(&editor.app.world, restored), handle);

    let (root, handle) = scrollbar::scrollbar_template_rects(ScrollbarAxis::Vertical);
    assert_eq!(root.size_delta, [24.0, 200.0]);
    assert_eq!((handle.anchor_min, handle.anchor_max, handle.pivot, handle.size_delta), ([0.0, 1.0], [1.0, 1.0], [0.5, 1.0], [0.0, 50.0]));
}

#[test]
fn button_rejects_raw_image_in_category_search_and_dispatched_command() {
    let mut editor = Editor::new();
    editor.command("CreateUiRawImageBtn");
    let owner = editor.selected();
    let raw = editor.app.world.get::<me_scene::UiRawImage>(owner).unwrap().clone();
    let rect = *editor.app.world.get::<RectTransform>(owner).unwrap();
    let tx = editor.undo_len();
    editor.state.scene_dirty = false;

    editor.state.open_menu = crate::state::OpenMenu::Component;
    let [_, ui, _] = crate::canvas_menus::component_entries(&editor.app, Some(owner), true, &editor.state);
    let MenuEntry::Submenu { children, .. } = ui else { panic!("missing UI submenu"); };
    let disabled = |entry: &MenuEntry| matches!(entry, MenuEntry::Item { id, enabled: false, shortcut, .. }
        if id == "Add2D_Button" && shortcut.contains("Raw Image"));
    assert!(children.iter().any(disabled));

    editor.state.open_menu = crate::state::OpenMenu::AddComponent;
    crate::component_search::reset(&mut editor.state);
    assert!(crate::component_search::text(&mut editor.state, "Button"));
    let entries = crate::menus::add_component_entries(&editor.state, &editor.app);
    let (results, focus) = crate::component_search::presentation(&editor.state, entries, f32::MAX);
    assert!(results.iter().any(disabled));
    assert_ne!(focus.as_deref(), Some("Add2D_Button"));
    crate::component_search::activate("Add2D_Button", &mut editor.state, &mut editor.app, None);

    editor.state.close_menus();
    let logs = editor.state.console_logs.len();
    editor.command("Add2D_Button");
    assert_eq!(editor.state.console_logs.len(), logs, "incompatible command reached a transaction");
    assert_eq!(editor.undo_len(), tx);
    assert!(!editor.state.scene_dirty);
    assert_eq!(editor.app.world.get::<me_scene::UiRawImage>(owner), Some(&raw));
    assert_eq!(editor.app.world.get::<RectTransform>(owner), Some(&rect));
    assert!(editor.app.world.get::<UiImage>(owner).is_none());
    assert!(editor.app.world.get::<me_scene::UiButton>(owner).is_none());
}

#[test]
fn button_add_roundtrip_preserves_existing_image_and_undoes_only_new_dependencies() {
    for existing in [false, true] {
        let mut editor = Editor::new();
        editor.state.spawn_gameobject("Button owner", None, &mut editor.app);
        let owner = editor.selected();
        let image = UiImage { color: [0.25, 0.5, 0.75, 1.0], raycast_target: false, ..Default::default() };
        let rect = RectTransform { size_delta: [173.0, 51.0], ..Default::default() };
        if existing { editor.app.world.entity_mut(owner).insert((image.clone(), rect)); }
        let tx = editor.undo_len();
        editor.command("Add2D_Button");
        let expected_image = if existing { image } else { UiImage::default() };
        let expected_rect = if existing { rect } else { RectTransform::default() };
        assert_eq!(editor.undo_len(), tx + 1);
        assert!(editor.app.world.get::<me_scene::UiButton>(owner).is_some());
        assert_eq!(editor.app.world.get::<UiImage>(owner), Some(&expected_image));
        assert_eq!(editor.app.world.get::<RectTransform>(owner), Some(&expected_rect));
        assert_eq!(crate::inspector_2d_actions::button_add_reason(&editor.state, &editor.app, Some(owner)), "Already added");
        editor.command("Add2D_Button");
        assert_eq!(editor.undo_len(), tx + 1);

        assert!(editor.state.undo(&mut editor.app).is_some());
        assert!(editor.app.world.get::<me_scene::UiButton>(owner).is_none());
        assert_eq!(editor.app.world.get::<UiImage>(owner), existing.then_some(&expected_image));
        assert_eq!(editor.app.world.get::<RectTransform>(owner), existing.then_some(&expected_rect));
        assert!(editor.state.redo(&mut editor.app).is_some());
        assert!(editor.app.world.get::<me_scene::UiButton>(owner).is_some());
        assert_eq!(editor.app.world.get::<UiImage>(owner), Some(&expected_image));
        assert_eq!(editor.app.world.get::<RectTransform>(owner), Some(&expected_rect));
    }
}

#[test]
fn standard_control_creation_scrollbar_add_conflicts_match_menu() {
    let mut editor = Editor::new();
    editor.command("CreateUiCanvasBtn");
    let canvas = editor.selected();
    let input_commands = ["Add2D_Button", "AddComp_UiInputField", "AddComp_UiSlider", "AddComp_UiToggle", "AddComp_UiDropdown"];
    let assert_disabled = |editor: &Editor, id, hint| {
        let [_, ui, _] = crate::canvas_menus::component_entries(&editor.app, Some(editor.selected()), true, &editor.state);
        let MenuEntry::Submenu { children, .. } = ui else { panic!("missing UI submenu"); };
        assert!(children.iter().any(|entry| matches!(entry, MenuEntry::Item { id: entry_id, enabled: false, shortcut, .. } if entry_id == id && shortcut == hint)));
    };
    for command in input_commands {
        editor.state.spawn_gameobject("input owner", Some(canvas), &mut editor.app);
        editor.command(command);
        let before = editor.undo_len();
        assert_disabled(&editor, scrollbar::ADD, "Conflicts with an existing input control");
        editor.command(scrollbar::ADD);
        assert_eq!(editor.undo_len(), before);
        assert!(editor.app.world.get::<UiScrollbar>(editor.selected()).is_none());
    }

    editor.state.spawn_gameobject("scrollbar owner", Some(canvas), &mut editor.app);
    let owner = editor.selected();
    let custom = RectTransform { size_delta: [42.0, 99.0], ..Default::default() };
    editor.app.world.entity_mut(owner).insert(custom);
    let count = editor.object_count();
    let before = editor.undo_len();
    editor.state.locked_entities.insert(owner.to_bits());
    assert_disabled(&editor, scrollbar::ADD, "Entity is locked");
    editor.command(scrollbar::ADD);
    editor.state.locked_entities.remove(&owner.to_bits());
    editor.state.is_playing = true;
    assert_disabled(&editor, scrollbar::ADD, "Read-only while playing");
    editor.command(scrollbar::ADD);
    editor.command(scrollbar::CREATE);
    editor.state.is_playing = false;
    assert_eq!((editor.undo_len(), editor.object_count()), (before, count));

    editor.command(scrollbar::ADD);
    assert_eq!((editor.undo_len(), editor.object_count()), (before + 1, count));
    assert_eq!(editor.app.world.get::<UiScrollbar>(owner), Some(&UiScrollbar::default()));
    assert_eq!(editor.app.world.get::<RectTransform>(owner), Some(&custom));
    assert!(editor.app.world.get::<UiImage>(owner).is_none());
    for command in input_commands {
        assert_disabled(&editor, command, "Conflicts with Scrollbar");
        editor.command(command);
    }
    assert_eq!(editor.undo_len(), before + 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Add Scrollbar"));
    assert!(editor.app.world.get::<UiScrollbar>(owner).is_none());
    assert_eq!(editor.app.world.get::<RectTransform>(owner), Some(&custom));
}
