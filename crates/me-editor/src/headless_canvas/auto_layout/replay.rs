//! Real Game renderer and pointer replay, Scene picking, and saved Player inputs.

use super::*;
use crate::state::EditorState;
use me_platform::MouseButton;
use me_scene::{SceneActive, load_scene_ron};
use me_ui::pointer::PointerAction;

const GREEN: [u8; 4] = [22, 163, 74, 255];
const PURPLE: [u8; 4] = [124, 58, 237, 255];
pub(super) const CYAN: [u8; 4] = [8, 145, 178, 255];
const BACK: [u8; 4] = [19, 21, 27, 255];
const RED: [u8; 4] = [225, 29, 72, 255];
const BLUE: [u8; 4] = [37, 99, 235, 255];

pub(super) fn game_capture(editor: &mut Verification, output: &Path, evidence: &str, size: [u32; 2], [x, y]: [u32; 2], expected: [u8; 4]) -> VerifyResult {
    let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot(size))?;
    image.save(output.join(format!("{evidence}.png")))?;
    assert_eq!([image.width(), image.height()], size, "{evidence} dimensions");
    assert_eq!(image.get_pixel(x, y).0, expected, "{evidence} pixel {x},{y}");
    Ok(())
}

pub(super) fn game_click(editor: &mut Verification, size: [u32; 2], point: [f32; 2], name: Option<&str>) {
    assert!(editor.state.is_playing && !editor.state.is_paused);
    editor.state.focus_panel = FocusPanel::Game;
    let expected = name.map(|name| editor.entity(name));
    let slot = slot(size);
    let press = editor.state.route_game_pointer(&mut editor.app, slot, Some(point), PointerAction::Press(MouseButton::Left));
    let release = editor.state.route_game_pointer(&mut editor.app, slot, Some(point), PointerAction::Release(MouseButton::Left));
    assert!(press.click.is_none(), "button fired on press at {point:?}");
    assert_eq!(press.hit.map(|hit| hit.entity), expected, "Game press {size:?} at {point:?}, expected {name:?}");
    assert_eq!(release.click.map(|hit| hit.button), expected, "Game click {size:?} at {point:?}, expected {name:?}");
}

pub(super) fn activate(editor: &mut Verification, output: &Path) -> VerifyResult {
    click(editor, "PlayButton");
    assert!(editor.state.is_playing);
    game_capture(editor, output, "L7-before", WIDE, [196, 50], GREEN)?;
    expect_rects(editor, &[("RootColumn", [20., 20., 600., 320.]), ("HeaderRow", [30., 30., 580., 40.]), ("BadgeIgnore", [592., 24., 24., 24.]),
        ("BtnA", [38., 34., 100., 32.]), ("SpacerFlex", [146., 34., 368., 32.]), ("BtnB", [522., 34., 80., 32.]), ("CardGrid", [30., 80., 580., 250.]),
        ("Card_0", [40., 90., 100., 60.]), ("Card_1", [150., 90., 100., 60.]), ("Card_2", [260., 90., 100., 60.]), ("Card_3", [370., 90., 100., 60.]), ("Card_4", [480., 90., 100., 60.])]);
    let hidden = editor.entity("BtnHidden");
    assert!(!EditorState::is_entity_active(&editor.app, hidden));
    assert!(frame(editor).node(hidden).is_none());
    game_click(editor, WIDE, [88., 50.], Some("BtnA"));
    assert!(EditorState::is_entity_active(&editor.app, hidden));
    expect_rects(editor, &[("BtnHidden", [146., 34., 100., 32.]), ("SpacerFlex", [254., 34., 260., 32.]), ("BtnB", [522., 34., 80., 32.])]);
    game_capture(editor, output, "L7-after", WIDE, [196, 50], PURPLE)?;
    click(editor, "PlayButton");
    assert!(!editor.state.is_playing);
    Ok(())
}

pub(super) fn clip(editor: &mut Verification, output: &Path) -> VerifyResult {
    sync(editor, CLIP);
    let grid = select(editor, "CardGrid");
    let info = frame(editor).layout_group_info(grid).unwrap();
    assert!(info.clipped && info.overflow);
    assert!(label(&editor.tree(), "LayoutOverflowHint").contains("clipped by UI Image"));
    expect_rects(editor, &[("CardGrid", [30., 80., 340., 100.]), ("Card_4", [150., 160., 100., 60.])]);
    click(editor, "PlayButton");
    game_click(editor, CLIP, [200., 170.], Some("Card_4"));
    game_capture(editor, output, "L8-inside", CLIP, [200, 170], CYAN)?;
    game_click(editor, CLIP, [200., 195.], None);
    game_capture(editor, output, "L8-outside", CLIP, [200, 195], BACK)?;
    click(editor, "PlayButton");
    Ok(())
}

pub(super) fn overlap(editor: &mut Verification, output: &Path) -> VerifyResult {
    // At this workspace width the real Scene toolbar docks above the overlay origin.
    editor.dimensions = [1200, 800];
    let target = me_gpu::OffscreenCaptureTarget::new(&editor.gpu, editor.dimensions[0], editor.dimensions[1]);
    if !editor.state.scene_is_2d { click(editor, "Scene2DBtn"); }
    let project = output.join("project");
    for (case, center_x, winner, winner_color) in [
        ("forward", [30., 90.], "Item_1", RED), ("reverse", [90., 30.], "Item_1", RED), ("reordered", [30., 90.], "Item_0", BLUE),
    ] {
        sync(editor, WIDE);
        match case {
            "reverse" => { select(editor, "OverlapRow"); click(editor, "LayoutReverseToggle"); }
            "reordered" => { select(editor, "Item_0"); click(editor, "LayoutMoveNextBtn"); }
            _ => {}
        }
        let row = editor.entity("OverlapRow");
        assert!(matches!(group(editor, row).kind, me_scene::LayoutGroupKind::Horizontal(linear) if linear.reverse_arrangement == (case != "forward")));
        for (index, name) in ["Item_0", "Item_1"].into_iter().enumerate() {
            let entity = editor.entity(name);
            let area = frame(editor).layout_slot(entity).unwrap().top_down();
            assert_eq!([area.x, area.y, area.width, area.height], [center_x[index] - 30., 0., 60., 60.], "{case} {name} slot");
            let expected_slot = if case == "reordered" { 1 - index } else { index };
            assert_eq!(frame(editor).layout_driver(entity).unwrap().slot_index, expected_slot, "{case} {name} sibling slot");
        }
        let viewport = node(&editor.tree(), "scene_view").computed_rect;
        let scene_size = crate::viewport_dimensions(&editor.app.world, [viewport.width, viewport.height]);
        let scene = crate::build_viewport_scene(&editor.app, &editor.state, true, viewport.width / viewport.height);
        let view = crate::rect_tool_projection::scene_view(&editor.app.world, &editor.state, viewport, scene_size, &scene).viewport;
        let area = view.window_slot;
        let point = [area.x + 60. * area.width / view.target_size[0] as f32, area.y + 30. * area.height / view.target_size[1] as f32];
        editor.state.select_entity(None, &editor.app);
        assert_eq!(hover_name(&editor.tree(), point[0], point[1]), "scene_view", "{case} Scene sample outside viewport");
        editor.click_position(point);
        let winner_entity = editor.entity(winner);
        assert_eq!(editor.state.selected, Some(winner_entity), "{case} Scene pick at (60,30) should select {winner}");
        let tree = editor.tree();
        editor.capture_tree(&tree, Some((&target, editor.dimensions)), &output.join(format!("L9-{case}-scene.png")))?;
        if case != "forward" {
            let variant = output.join(format!("overlap-{case}/project"));
            copy_scene(&project, &variant, OVERLAP)?;
            let path = variant.join(OVERLAP);
            let snapshot = me_scene::capture_scene_snapshot(&mut editor.app.world, "Canvas Auto Layout Overlap");
            crate::scene_document::save_scene_document(&path, OVERLAP, &snapshot)?;
            let meta = me_asset::AssetMeta::sidecar_path;
            assert_eq!(fs::read(meta(&path))?, fs::read(meta(&project.join(OVERLAP)))?);
        }
        click(editor, "PlayButton");
        game_click(editor, WIDE, [60., 30.], Some(winner));
        game_capture(editor, output, &format!("L9-{case}"), WIDE, [60, 30], winner_color)?;
        click(editor, "PlayButton");
    }
    Ok(())
}

fn fixture_components(scene: &me_scene::SceneAsset) -> BTreeMap<&str, (Option<UiLayoutGroup>, Option<UiLayoutElement>)> {
    scene.entities.iter().map(|record| (record.name.as_str(), (record.layout_group, record.layout_element))).collect()
}

pub(super) fn reopen(editor: &mut Verification, output: &Path) -> VerifyResult {
    let main = output.join("project").join(MAIN);
    let meta = me_asset::AssetMeta::sidecar_path(&main);
    let original_meta = fs::read(&meta)?;
    let original_scene = load_scene_ron(&main)?;
    let original_rects = authored(editor);
    sync(editor, WIDE);
    select(editor, "HeaderRow");
    input(editor, "LayoutSpacing", "16");
    undo(editor);
    click(editor, "Menu_File");
    click(editor, "SaveSceneBtn");
    assert!(!editor.state.scene_dirty);
    assert_eq!(fs::read(&meta)?, original_meta, "scene sidecar bytes/GUID changed");
    let saved = load_scene_ron(&main)?;
    assert_eq!(saved.schema_version, me_scene::SCENE_SCHEMA_VERSION);
    assert_eq!(fixture_components(&saved), fixture_components(&original_scene));
    editor.state.open_scene_document(&main, &mut editor.app)?;
    assert_eq!(authored(editor), original_rects);
    sync(editor, WIDE);
    expect_rect(editor, "SpacerFlex", [146., 34., 368., 32.]);
    select(editor, "HeaderRow");
    for value in ["16", "8", "16"] { input(editor, "LayoutSpacing", value); }
    undo(editor);
    let dirty = editor.state.scene_dirty;
    let (undos, redos) = (history(editor).undo_labels(), history(editor).redo_labels());
    assert!(!undos.is_empty() && !redos.is_empty(), "Play/Stop needs populated Undo and Redo histories");
    let saved_bytes = fs::read(&main)?;
    click(editor, "PlayButton");
    let click_point = center(editor.canvas_rect("game_view", "BtnA"));
    assert_eq!(hover_name(&editor.tree(), click_point[0], click_point[1]), "game_view");
    editor.click_position(click_point);
    assert!(editor.state.game_input.captured);
    let hidden = editor.entity("BtnHidden");
    assert_eq!(editor.app.world.get::<SceneActive>(hidden), Some(&SceneActive(true)));
    click(editor, "PlayButton");
    assert!(!editor.state.is_playing);
    let header = editor.entity("HeaderRow");
    assert_eq!(editor.state.selected, Some(header));
    let hidden = editor.entity("BtnHidden");
    assert_eq!(editor.app.world.get::<SceneActive>(hidden), Some(&SceneActive(false)));
    assert_eq!((history(editor).undo_labels(), history(editor).redo_labels()), (undos, redos));
    assert_eq!(editor.state.scene_dirty, dirty);
    assert_eq!(fs::read(&main)?, saved_bytes);
    assert_eq!(authored(editor), original_rects);
    sync(editor, WIDE);
    expect_rect(editor, "SpacerFlex", [146., 34., 368., 32.]);

    let legacy = load_scene_ron(Path::new(super::super::CANVAS_SAMPLE))?;
    assert!(legacy.entities.iter().all(|record| record.layout_group.is_none() && record.layout_element.is_none()));
    Ok(())
}
