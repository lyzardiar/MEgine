//! Native offscreen checks for narrow editor controls and Canvas interaction.

use super::{BUTTON, Verification, VerifyResult, copy_sample};
use crate::compositor::GameFrameStats;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::scene_document::CANVAS_SAMPLE;
use crate::state::{AssetTypeFilter, EditorLayout, FocusPanel, FocusedInput};
use me_render::SpriteRenderer;
use me_scene::{RectTransform, UiCanvas};
use me_ui::{UiRect, UiTree};
use std::path::Path;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn verify(output: &Path) -> VerifyResult {
    std::fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let fixture = output.join("project");
    copy_sample(&std::env::current_dir()?, &fixture)?;
    for size in [[1024, 720], [880, 640]] {
        let mut editor = Verification::with_dimensions(&fixture, size)?;
        let [w, h] = size;
        println!("Canvas narrow {w}x{h}");
        let images = output.join(format!("{w}x{h}"));
        std::fs::create_dir_all(&images)?;
        verify_layouts(&mut editor, &fixture, &images)?;
        verify_empty(&mut editor, &fixture, &images)?;
    }
    Ok(())
}

fn verify_layouts(editor: &mut Verification, fixture: &Path, output: &Path) -> VerifyResult {
    editor.state.open_scene_document(&fixture.join(CANVAS_SAMPLE), &mut editor.app)?;
    for (layout, name) in [(EditorLayout::Default, "default"), (EditorLayout::TwoByThree, "2by3")] {
        println!("Canvas layout {name}");
        editor.state.apply_layout(layout);
        editor.state.select_by_name(&mut editor.app, BUTTON);
        if editor.state.canvas_fields_folded.contains("Fold_RectAnchors") { editor.click("Fold_RectAnchors"); }
        let entity = editor.entity(BUTTON);
        assert_control(&editor.tree(), "PlayButton");
        assert_control(&editor.tree(), "Scene2DBtn");
        assert_control(&editor.tree(), "HandlePivotBtn");
        let tree = editor.tree();
        let mut minimum_field = f32::INFINITY;
        for name in ["AnchorMinX", "AnchorMinY", "AnchorMaxX", "AnchorMaxY", "PivotX", "PivotY"] {
            let rect = assert_control(&tree, &format!("CanvasEdit_{name}"));
            assert!(rect.width >= 64.0, "{name} number field is only {} px wide", rect.width);
            minimum_field = minimum_field.min(rect.width);
        }
        let original = *editor.app.world.get::<RectTransform>(entity).unwrap();
        editor.click("CanvasEdit_PivotX");
        assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
        editor.controls.handle_ime_commit("0.375", &mut editor.state);
        editor.click("CanvasEdit_PivotY");
        assert_eq!(editor.app.world.get::<RectTransform>(entity).unwrap().pivot[0], 0.375);
        press(editor, KeyCode::Escape, ModifiersState::default());
        assert!(editor.state.undo(&mut editor.app).is_some());
        assert_eq!(editor.app.world.get::<RectTransform>(entity), Some(&original));

        editor.state.open_folder(fixture.join("assets/canvas-2d-mvp/Textures"));
        let tree = editor.tree();
        let search = assert_control(&tree, "ProjectSearchInput");
        assert!(search.width >= 96.0, "Project Search is only {} px wide", search.width);
        if name == "2by3" { assert!(find_named_rect(&tree, "Slider_ProjZoom").is_none()); }
        editor.capture(&output.join(format!("{name}-scene.png")))?;
        let rect_output = output.join(name);
        std::fs::create_dir_all(&rect_output)?;
        verify_rect(editor, &rect_output)?;
        if name == "default" { editor.state.open_dock_panel("game_view", "Game", &["scene_view"]); }
        let tree = editor.tree();
        for control in ["GameAspectBtn", "GameMaxOnPlayBtn", "GameStatsBtn", "GameGizmosBtn"] { assert_control(&tree, control); }
        editor.click("GameGizmosBtn");
        assert!(editor.state.game_show_gizmos);
        editor.click("GameGizmosBtn");
        editor.click("GameStatsBtn");
        assert!(editor.state.game_show_stats);
        editor.capture(&output.join(format!("{name}-game.png")))?;
        let frame = editor.app.world.resource::<GameFrameStats>().0.expect("Game frame was rendered");
        assert_eq!((frame.world.batches, frame.world.quads), (1, 4));
        assert!(frame.overlay.batches > 0 && frame.overlay.quads > 6);
        let tree = editor.tree();
        assert_control(&tree, "GameStatsBtn");
        assert_label(&tree, "GameStats::world2d::value", "1 draw · 4 prim");
        let unit = if frame.overlay.batches == 1 { "draw" } else { "draws" };
        assert_label(&tree, "GameStats::canvas::value", &format!("{} {unit} · {} prim", frame.overlay.batches, frame.overlay.quads));
        editor.capture(&output.join(format!("{name}-stats.png")))?;
        println!("{name}: Scene/Inspector/Project/Game controls hit; narrowest numeric field {minimum_field:.1}px, Project Search {:.1}px; world {} batches/{} quads; UI {} batches/{} quads",
            search.width, frame.world.batches, frame.world.quads, frame.overlay.batches, frame.overlay.quads);
        editor.click("GameStatsBtn");
        verify_keys(editor);
    }
    Ok(())
}

fn verify_rect(editor: &mut Verification, output: &Path) -> VerifyResult {
    let entity = editor.entity(BUTTON);
    let authored = *editor.app.world.get::<RectTransform>(entity).unwrap();
    editor.click("Fold_RectAnchors");
    let folded = editor.tree();
    assert!(find_named_rect(&folded, "CanvasEdit_AnchorMinX").is_none());
    assert!(find_named_rect(&folded, "CanvasEdit_PivotX").is_some());
    editor.click("Fold_RectAnchors");
    assert!(find_named_rect(&editor.tree(), "CanvasEdit_AnchorMinX").is_some());
    editor.click("RectAnchorPresetBtn");
    let tree = editor.tree();
    assert!(find_named_rect(&tree, "RectAnchorPresetPopover").is_some());
    let rows = [[0, 1, 2, 7], [9, 3, 10, 11], [4, 5, 6, 12], [13, 14, 15, 8]].map(|indices| {
        indices.map(|index| assert_control(&tree, &format!("CanvasPick_RectAnchorPresetBtn_{index}")))
    });
    for row in &rows {
        assert!(row.windows(2).all(|pair| (pair[0].y - pair[1].y).abs() < 0.5 && pair[0].x + pair[0].width <= pair[1].x + 0.5));
    }
    assert!(rows.windows(2).all(|pair| {
        pair[0].iter().zip(pair[1]).all(|(upper, lower)| {
            upper.y + upper.height <= lower.y + 0.5 && (upper.x - lower.x).abs() < 0.5
        })
    }));
    for (index, cell) in rows.iter().flatten().enumerate() {
        let [x, y] = center(*cell);
        let id = hover_name(&tree, x, y);
        let preset: usize = id.strip_prefix("CanvasPick_RectAnchorPresetBtn_").unwrap().parse().unwrap();
        let (_, min, max) = crate::inspector_2d_actions::ANCHORS[preset];
        let (left, right) = [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (0.0, 1.0)][index % 4];
        let (bottom, top) = [(1.0, 1.0), (0.5, 0.5), (0.0, 0.0), (0.0, 1.0)][index / 4];
        assert_eq!((min, max), ([left, bottom], [right, top]));
    }
    editor.capture(&output.join("anchor-presets.png"))?;
    editor.controls.modifiers = ModifiersState::SHIFT;
    editor.click("CanvasPick_RectAnchorPresetBtn_0");
    let top_left = *editor.app.world.get::<RectTransform>(entity).unwrap();
    assert_eq!((top_left.anchor_min, top_left.anchor_max, top_left.pivot), ([0.0, 1.0], [0.0, 1.0], [0.0, 1.0]));
    assert_eq!(top_left.anchored_position, authored.anchored_position);
    editor.click("RectAnchorPresetBtn");
    editor.controls.modifiers = ModifiersState::ALT;
    editor.click("CanvasPick_RectAnchorPresetBtn_8");
    editor.controls.modifiers = ModifiersState::default();
    let stretch = *editor.app.world.get::<RectTransform>(entity).unwrap();
    assert_eq!((stretch.anchor_min, stretch.anchor_max, stretch.pivot), ([0.0; 2], [1.0; 2], top_left.pivot));
    assert_eq!((stretch.anchored_position, stretch.size_delta), ([0.0; 2], [0.0; 2]));
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<RectTransform>(entity), Some(&authored));

    verify_anchor_insets(editor, output)?;

    editor.app.world.get_mut::<RectTransform>(entity).unwrap().size_delta[0] = -1.0;
    editor.capture(&output.join("rect-clamped.png"))?;
    let tree = editor.tree();
    assert!(find_named_rect(&tree, "RectClampedWidth").is_some());
    let marker = find_named_rect(&tree, "scene_view::rect_recover").expect("zero-width RectTool recovery marker");
    let start = center(marker);
    editor.pointer(start, ElementState::Pressed);
    let end = [start[0] + 14.0, start[1] - 8.0];
    editor.move_cursor(end);
    editor.pointer(end, ElementState::Released);
    let recovered = editor.app.world.get::<RectTransform>(entity).unwrap().size_delta[0];
    assert!(recovered > 0.0, "zero-width drag produced {recovered}");
    assert!(find_named_rect(&editor.tree(), "RectClampedWidth").is_none());
    editor.capture(&output.join("rect-recovered.png"))?;
    *editor.app.world.get_mut::<RectTransform>(entity).unwrap() = authored;
    println!("Anchor grid/Shift pivot/Alt offsets/Undo and zero-width marker drag passed ({recovered:.2} px)");
    Ok(())
}

fn verify_anchor_insets(editor: &mut Verification, output: &Path) -> VerifyResult {
    let entity = editor.entity(BUTTON);
    let authored = *editor.app.world.get::<RectTransform>(entity).unwrap();
    let insets = [("RectLeft", "12"), ("RectRight", "28"), ("RectBottom", "16"), ("RectTop", "24")];
    editor.click("RectAnchorPresetBtn");
    editor.controls.modifiers = ModifiersState::ALT;
    editor.click("CanvasPick_RectAnchorPresetBtn_8");
    editor.controls.modifiers = ModifiersState::default();
    for (field, value) in insets {
        let id = format!("CanvasEdit_{field}");
        assert_control(&editor.tree(), &id);
        editor.click(&id);
        assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
        editor.controls.handle_ime_commit(value, &mut editor.state);
    }
    editor.click("RectAnchorPresetBtn"); // Click-away commits the final inset.
    key(editor, KeyCode::Escape, true, false, ModifiersState::default());
    key(editor, KeyCode::Escape, false, false, ModifiersState::default());
    let stretched = *editor.app.world.get::<RectTransform>(entity).unwrap();
    assert_eq!((stretched.anchored_position, stretched.size_delta), ([-8.0, 16.0], [-40.0; 2]));
    let [width, height] = crate::canvas_layout_actions::frame(&editor.app.world).unwrap()
        .node(entity).unwrap().effective_parent_rect.size().to_array().map(crate::insp_widgets::fmt_num);
    let point = [("RectPosX", "-8"), ("RectPosY", "16"), ("RectWidth", width.as_str()), ("RectHeight", height.as_str())];
    assert_rect_fields(&editor.tree(), &insets, &point);
    editor.capture(&output.join("anchor-insets.png"))?;
    editor.click("RectAnchorPresetBtn");
    editor.click("CanvasPick_RectAnchorPresetBtn_5");
    assert_rect_fields(&editor.tree(), &point, &insets);
    editor.capture(&output.join("anchor-point-values.png"))?;
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<RectTransform>(entity), Some(&stretched));
    assert_rect_fields(&editor.tree(), &insets, &point);
    for _ in 0..5 { assert!(editor.state.undo(&mut editor.app).is_some()); }
    assert_eq!(editor.app.world.get::<RectTransform>(entity), Some(&authored));
    println!("Anchor insets L12/R28/B16/T24 -> point [-8, 16, {width}, {height}] -> Undo restored authored RectTransform");
    Ok(())
}

fn assert_rect_fields(tree: &UiTree, visible: &[(&str, &str)], hidden: &[(&str, &str)]) {
    for (field, value) in visible { assert_label(tree, &format!("CanvasEdit_{field}::value"), value); }
    for (field, _) in hidden { assert!(find_named_rect(tree, &format!("CanvasEdit_{field}")).is_none()); }
}

fn verify_empty(editor: &mut Verification, fixture: &Path, output: &Path) -> VerifyResult {
    editor.state.open_dock_panel("project", "Project", &["console"]);
    editor.state.open_folder(fixture.join("assets/canvas-2d-mvp/Textures"));
    editor.click("ProjectSearchInput");
    assert_eq!(editor.state.focused_input, FocusedInput::ProjectSearch);
    editor.controls.handle_ime_commit("no-such-sprite-fixture", &mut editor.state);
    editor.state.project_type_filter = AssetTypeFilter::Scenes;
    assert!(editor.state.project_items().is_empty());
    assert_control(&editor.tree(), "ProjectClearFilterBtn");
    editor.capture(&output.join("project-no-results.png"))?;
    editor.click("ProjectClearFilterBtn");
    assert!(editor.state.project_search.is_empty() && editor.state.project_type_filter == AssetTypeFilter::All);
    assert!(!editor.state.project_items().is_empty());

    let empty = fixture.join("assets/Empty.mscene.ron");
    std::fs::write(&empty, "(schema_version: 3, name: \"Empty\", entities: [])")?;
    editor.state.open_scene_document(&empty, &mut editor.app)?;
    let tree = editor.tree();
    for button in ["HierEmptyCreateSpriteBtn", "HierEmptyCreateCanvasBtn"] { assert_control(&tree, button); }
    editor.capture(&output.join("hierarchy-empty.png"))?;
    editor.click("HierEmptyCreateSpriteBtn");
    assert_selected::<SpriteRenderer>(editor);
    assert!(editor.state.undo(&mut editor.app).is_some());
    editor.click("HierEmptyCreateCanvasBtn");
    assert_selected::<UiCanvas>(editor);
    println!("Empty Hierarchy shortcuts and Project Clear Filter passed");
    Ok(())
}

fn verify_keys(editor: &mut Verification) {
    editor.click("PlayButton");
    let pixel = editor.button_position("game_view");
    editor.click_position(pixel);
    assert!(editor.state.game_input.captured);
    press(editor, KeyCode::ArrowLeft, ModifiersState::default());
    assert!(editor.state.game_input.platform.is_key_down(me_platform::KeyCode::ArrowLeft));
    key(editor, KeyCode::ArrowLeft, false, false, ModifiersState::default());
    assert!(!editor.state.game_input.platform.is_key_down(me_platform::KeyCode::ArrowLeft));
    press(editor, KeyCode::Space, ModifiersState::SHIFT);
    assert!(editor.state.dock.maximized.as_ref().is_some_and(|tab| tab.id == "game_view"));
    assert!(editor.state.game_input.captured);
    assert!(!editor.state.game_input.platform.is_key_down(me_platform::KeyCode::Space));
    key(editor, KeyCode::Space, true, true, ModifiersState::SHIFT);
    assert!(editor.state.dock.maximized.is_some());
    key(editor, KeyCode::Space, false, false, ModifiersState::default());
    press(editor, KeyCode::Space, ModifiersState::SHIFT);
    assert!(editor.state.dock.maximized.is_none() && editor.state.game_input.captured);
    key(editor, KeyCode::Space, false, false, ModifiersState::SHIFT);
    for (code, panel) in [(KeyCode::Digit1, FocusPanel::Scene), (KeyCode::Digit2, FocusPanel::Game), (KeyCode::Digit3, FocusPanel::Inspector),
        (KeyCode::Digit4, FocusPanel::Hierarchy), (KeyCode::Digit5, FocusPanel::Project)]
    {
        editor.state.open_dock_panel("game_view", "Game", &["scene_view"]);
        let pixel = editor.button_position("game_view");
        editor.click_position(pixel);
        assert!(editor.state.game_input.captured);
        press(editor, code, ModifiersState::CONTROL);
        assert_eq!(editor.state.focus_panel, panel);
        assert_eq!(editor.state.game_input.captured, panel == FocusPanel::Game);
        assert!(!editor.state.game_input.platform.is_key_down(crate::game_input::key_code(code)));
        key(editor, code, false, false, ModifiersState::default());
    }
    let pixel = editor.button_position("game_view");
    editor.click_position(pixel);
    press(editor, KeyCode::Escape, ModifiersState::default());
    key(editor, KeyCode::Escape, false, false, ModifiersState::default());
    editor.state.flush_game_input(&mut editor.app);
    assert!(!editor.state.game_input.captured);
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
    println!("Game captured: Shift+Space, Ctrl+1–5, repeat/release consumption, Esc and ordinary game key passed");
}

fn key(editor: &mut Verification, code: KeyCode, pressed: bool, repeat: bool, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat, text: None }, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
}

fn press(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    key(editor, code, true, false, modifiers);
}

fn assert_selected<T: me_ecs::Component>(editor: &Verification) {
    assert!(editor.state.selected.and_then(|entity| editor.app.world.get::<T>(entity)).is_some());
}

fn assert_control(tree: &UiTree, name: &str) -> UiRect {
    let rect = find_named_rect(tree, name).unwrap_or_else(|| panic!("missing control {name}"));
    let [x, y] = center(rect);
    assert_eq!(hover_name(tree, x, y), name, "center of {name} must be clickable ({rect:?})");
    rect
}

fn assert_label(tree: &UiTree, name: &str, expected: &str) {
    let label = tree.iter().find(|(_, node)| node.name == name).unwrap_or_else(|| panic!("missing label {name}")).1;
    assert!(matches!(&label.kind, me_ui::WidgetKind::Label { text, .. } if text == expected));
}

fn center(rect: UiRect) -> [f32; 2] {
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}
