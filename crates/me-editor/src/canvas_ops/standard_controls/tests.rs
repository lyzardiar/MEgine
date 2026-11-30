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
