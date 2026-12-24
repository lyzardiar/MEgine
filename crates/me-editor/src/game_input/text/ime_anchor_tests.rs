use super::*;
use crate::canvas_color::CanvasColor;
use crate::color_picker::{self, wheel};
use crate::controls_ctx::find_named_rect;
use crate::game_input::editor_anchor;
use crate::keyboard::EditorKeyInput;
use me_scene::UiImage;
use me_ui::{FlexDir, UiRect, UiStyle, UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode as NativeKey;

fn panel_tree(names: &[&str]) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("root", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column,
        width: Some(600.0),
        height: Some(600.0),
        ..Default::default()
    });
    for name in names {
        let node = tree.spawn(*name, WidgetKind::Panel, UiStyle {
            width: Some(180.0),
            height: Some(24.0),
            ..Default::default()
        });
        tree.add_child(root, node);
    }
    tree.set_root(root);
    tree.compute_layout(600.0, 600.0);
    tree
}

fn rect_array(tree: &UiTree, name: &str) -> [f32; 4] {
    let r = find_named_rect(tree, name).unwrap_or_else(|| panic!("missing node {name}"));
    [r.x, r.y, r.width, r.height]
}

fn picker_tree(app: &App, state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("root", WidgetKind::Panel, UiStyle {
        width: Some(800.0),
        height: Some(600.0),
        ..Default::default()
    });
    tree.set_root(root);
    wheel::attach(&mut tree, root, app, state, UiRect { x: 420.0, y: 120.0, width: 80.0, height: 24.0 }, [800.0, 600.0]);
    tree.compute_layout(800.0, 600.0);
    tree
}

fn key_press(state: &mut EditorState, app: &mut App, code: NativeKey) {
    wheel::key(state, app, EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, false, false);
}

#[test]
fn editor_anchor_resolves_all_core_inputs() {
    let tree = panel_tree(&[
        "HierarchySearchInput",
        "ProjectSearchInput",
        "ConsoleSearchInput",
        "InspEntityName",
        "Scrub_Pos_X::inp",
        "AgentPromptInput",
        "HierRenameInput",
        "ProjRenameInput",
        "AssetSearchInput",
        "TilePaletteSearch",
        "TileCreateName",
        "Input_FdSearch",
        "Input_FdRgSearch",
        "ScriptMenuSearchInput",
        "P2ConnectedBodySearch",
        "P2MatPickerSearch",
    ]);
    let mut state = EditorState::default();
    let cases = [
        (FocusedInput::HierarchySearch, "HierarchySearchInput"),
        (FocusedInput::ProjectSearch, "ProjectSearchInput"),
        (FocusedInput::ConsoleSearch, "ConsoleSearchInput"),
        (FocusedInput::InspectorName, "InspEntityName"),
        (FocusedInput::AgentPrompt, "AgentPromptInput"),
        (FocusedInput::HierarchyRename, "HierRenameInput"),
        (FocusedInput::ProjectRename, "ProjRenameInput"),
        (FocusedInput::AssetSearch, "AssetSearchInput"),
        (FocusedInput::TilePaletteSearch, "TilePaletteSearch"),
        (FocusedInput::TileCreateName, "TileCreateName"),
        (FocusedInput::FrameDebugSearch, "Input_FdSearch"),
        (FocusedInput::FrameDebugGraphSearch, "Input_FdRgSearch"),
        (FocusedInput::ScriptMenuSearch, "ScriptMenuSearchInput"),
        (FocusedInput::PhysicsBodySearch, "P2ConnectedBodySearch"),
        (FocusedInput::PhysicsMaterialSearch, "P2MatPickerSearch"),
    ];
    for (focus, node_name) in cases {
        state.focused_input = focus;
        assert_eq!(editor_anchor(&tree, &state), Some(rect_array(&tree, node_name)), "{focus:?}");
    }

    state.focused_input = FocusedInput::InspectorNumber;
    state.numeric_field = Some("Scrub_Pos_X".into());
    assert_eq!(editor_anchor(&tree, &state), Some(rect_array(&tree, "Scrub_Pos_X::inp")));

    state.numeric_field = Some("MissingField".into());
    assert_eq!(editor_anchor(&tree, &state), None);
}

#[test]
fn color_picker_ime_anchor_preedit_commit_and_cancel() {
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn(UiImage { color: [1.0, 1.0, 1.0, 1.0], ..Default::default() }).id();
    let mut state = EditorState::default();
    state.selected = Some(entity);
    state.game_window_focus(&mut app, true);
    color_picker::open_canvas_picker(&mut app, &mut state, CanvasColor::Image);

    let initial = picker_tree(&app, &state);
    let red = find_named_rect(&initial, "ColorValueR").unwrap();
    let click = [red.x + red.width * 0.5, red.y + red.height * 0.5];
    assert!(wheel::pointer(&initial, click, MouseButton::Left, ElementState::Pressed, false, &mut state, &mut app));

    let request = app.world.resource::<CanvasRuntime>().nav_ime_request(&app.world);
    let (prev, owner) = state.sync_text_owner(&app, request);
    assert!(prev.is_none());
    assert_eq!(owner, Some(TextOwner::ColorPicker(0)));

    let focused_tree = picker_tree(&app, &state);
    assert_eq!(editor_anchor(&focused_tree, &state), Some(rect_array(&focused_tree, "ColorValueR::caret")));

    state.route_native_ime(&mut app, Ime::Enabled);
    state.route_native_ime(&mut app, Ime::Preedit("128".into(), Some((3, 3))));
    let preedit_tree = picker_tree(&app, &state);
    assert!(preedit_tree.iter().any(|(_, node)| {
        node.name == "ColorValueR"
            && matches!(&node.kind, WidgetKind::TextInput { focused: true, ime_preedit, .. } if ime_preedit == "128")
    }));
    assert!(preedit_tree.iter().any(|(_, node)| node.name == "ColorValueR::preedit"));
    assert!(preedit_tree.iter().any(|(_, node)| {
        node.name == "ColorValueR::value"
            && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "128")
    }));

    // Escape cancels active preedit first without discarding the field draft.
    key_press(&mut state, &mut app, NativeKey::Escape);
    let after_cancel_tree = picker_tree(&app, &state);
    assert!(after_cancel_tree.iter().any(|(_, node)| {
        node.name == "ColorValueR"
            && matches!(&node.kind, WidgetKind::TextInput { focused: true, ime_preedit, value, .. } if ime_preedit.is_empty() && value == "255")
    }));
    assert!(wheel::ime_field(&state) == Some(0));

    // Commit replaces the selected draft text and applies on Enter.
    state.route_native_ime(&mut app, Ime::Preedit("120".into(), Some((3, 3))));
    state.route_native_ime(&mut app, Ime::Commit("128".into()));
    let committed_tree = picker_tree(&app, &state);
    assert!(committed_tree.iter().any(|(_, node)| {
        node.name == "ColorValueR"
            && matches!(&node.kind, WidgetKind::TextInput { focused: true, ime_preedit, value, .. } if ime_preedit.is_empty() && value == "128")
    }));
    key_press(&mut state, &mut app, NativeKey::Enter);
    assert!((app.world.get::<UiImage>(entity).unwrap().color[0] - 128.0 / 255.0).abs() < 0.0001);
    assert!(wheel::ime_field(&state).is_none());

    let request = app.world.resource::<CanvasRuntime>().nav_ime_request(&app.world);
    let (_, owner) = state.sync_text_owner(&app, request);
    assert!(owner.is_none());

    // Second Escape path: closing an active draft after Ime::Disabled leaves color intact.
    let before_g = app.world.get::<UiImage>(entity).unwrap().color[1];
    let green = find_named_rect(&committed_tree, "ColorValueG").unwrap();
    let click_g = [green.x + green.width * 0.5, green.y + green.height * 0.5];
    assert!(wheel::pointer(&committed_tree, click_g, MouseButton::Left, ElementState::Pressed, false, &mut state, &mut app));
    let request = app.world.resource::<CanvasRuntime>().nav_ime_request(&app.world);
    let (_, owner) = state.sync_text_owner(&app, request);
    assert_eq!(owner, Some(TextOwner::ColorPicker(1)));
    state.route_native_ime(&mut app, Ime::Enabled);
    state.route_native_ime(&mut app, Ime::Preedit("50".into(), Some((2, 2))));
    state.route_native_ime(&mut app, Ime::Disabled);
    key_press(&mut state, &mut app, NativeKey::Escape);
    assert!(wheel::ime_field(&state).is_none());
    assert_eq!(app.world.get::<UiImage>(entity).unwrap().color[1], before_g);
}

#[test]
fn high_dpi_scale_factors_align_layout_paint_ime_anchor_and_game_slot() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.ui_scale_factor = scale;
        state.focused_input = FocusedInput::HierarchySearch;
        let phys_w = (1600.0 * scale).round() as u32;
        let phys_h = (900.0 * scale).round() as u32;
        let (tree, paint) = state.build_live_viewport_tree(&mut app, [phys_w, phys_h], me_ui::UiPainter::collect);
        assert!((tree.scale_factor - scale).abs() < 1e-4);
        let root = find_named_rect(&tree, "EditorRoot").unwrap();
        assert!((root.width - 1600.0).abs() < 1.0, "scale={scale} logical root={}", root.width);
        assert!((root.height - 900.0).abs() < 1.0, "scale={scale} logical root={}", root.height);
        let logical_search = find_named_rect(&tree, "HierarchySearchInput").unwrap();
        let anchor = editor_anchor(&tree, &state).unwrap();
        assert!((anchor[0] - logical_search.x * scale).abs() < 0.01);
        assert!((anchor[1] - logical_search.y * scale).abs() < 0.01);
        assert!((anchor[2] - logical_search.width * scale).abs() < 0.01);
        assert!((anchor[3] - logical_search.height * scale).abs() < 0.01);
        let logical_scene = find_named_rect(&tree, "scene_view").unwrap();
        let phys_scene = paint.viewports.iter().find(|v| v.view_id == 0).unwrap().rect;
        assert!((phys_scene.width - logical_scene.width * scale).abs() < 0.05);
        assert!((phys_scene.height - logical_scene.height * scale).abs() < 0.05);
    }
}
