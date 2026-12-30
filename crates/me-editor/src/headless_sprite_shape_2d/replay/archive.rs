use super::*;
use crate::headless_sprite_shape_2d::{PACK, scene_path};
use me_render::sprite_assets::SpriteReference;
use me_scene::{PrefabInstanceNode, TransactionLog, format::{load_scene_bin, load_scene_ron, save_scene_bin}, sprite_shape_references::sprite_shape_reference_edges};
use me_ui::{DockNode, DockTab, SplitAxis};
use std::fs;

pub(super) fn references(editor: &mut Editor) -> Result<Value> {
    edit(editor, 0, ISLAND)?;
    let before = shape(editor, ISLAND)?;
    let baseline = capture::game(editor)?;
    editor.click("ShapeEdgeClearBtn")?;
    let cleared = shape(editor, ISLAND)?;
    require(cleared.edge_sprite_guid.is_none() && cleared.edge_sprite_path.is_empty() && cleared.edge_sprite_slice_id == 0
        && editor.history() == (1, 0), "Edge clear did not remove just the binding in one transaction")?;
    let no_edge = capture::game(editor)?;
    require(no_edge != baseline && no_edge.get_pixel(110, 170) == baseline.get_pixel(110, 170), "empty Edge affected Fill or still painted the edge")?;
    drop_sprite(editor, &before.edge_sprite_path, "ShapeEdgeSpritePickBtn")?;
    require(shape(editor, ISLAND)? == before && capture::game(editor)? == baseline && editor.history() == (2, 0), "Project drop did not restore the Edge binding and pixels")?;

    editor.click("ShapeFillClearBtn")?;
    let no_fill_texture = capture::game(editor)?;
    require(no_fill_texture.get_pixel(110, 170).0 == [255; 4]
        && no_fill_texture.get_pixel(159, 305) == baseline.get_pixel(159, 305), "empty Fill did not switch to pure color while preserving Edge")?;
    drop_sprite(editor, &before.fill_sprite_path, "ShapeFillSpritePickBtn")?;
    require(shape(editor, ISLAND)? == before && capture::game(editor)? == baseline, "Project drop did not restore Fill")?;

    let original_path = scene_path(&editor.state.project_root, 0);
    let path = editor.state.project_root.join(PACK).join("scenes/InvalidSlice.mscene.ron");
    fs::copy(original_path, &path)?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    editor.select(ISLAND)?;
    update(editor, ISLAND, |shape| shape.edge_sprite_slice_id = 99)?;
    let broken = shape(editor, ISLAND)?;
    let missing = broken.sprite_references().find(|(channel, _)| *channel == "edge").ok_or("missing authored Edge reference")?.1;
    let frame = capture::game(editor)?;
    let renderer = &editor.compositor.scene_renderer;
    require(renderer.sprite_shape_asset_error(&missing).is_some() && frame.get_pixel(110, 170) == baseline.get_pixel(110, 170)
        && frame.get_pixel(480, 76) == baseline.get_pixel(480, 76)
        && frame.enumerate_pixels().any(|(x, _, pixel)| x < 280 && pixel[0] > 220 && pixel[1] < 35 && pixel[2] > 220),
        "invalid Edge slice did not produce isolated checkerboard fallback")?;
    shortcut(editor, KeyCode::KeyS);
    require(!editor.state.scene_dirty, "Ctrl+S left the edited scene dirty")?;
    let saved = load_scene_ron(&path)?;
    let record = saved.entities.iter().find(|record| record.name == ISLAND).ok_or("saved scene lost the shape")?;
    let edges: Vec<_> = sprite_shape_reference_edges(record).collect();
    require(edges.len() == 2 && edges.iter().any(|edge| edge.authored_guid == missing.guid && edge.authored_path == missing.path && edge.authored_slice_id == missing.slice_id),
        "saved scene reference graph did not preserve the invalid Edge triple")?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    editor.select(ISLAND)?;
    require(shape(editor, ISLAND)? == broken, "reopen rewrote the invalid Edge binding")?;
    drop_sprite(editor, &before.edge_sprite_path, "ShapeEdgeSpritePickBtn")?;
    require(shape(editor, ISLAND)? == before && capture::game(editor)? == baseline, "valid rebind did not recover the original Game frame")?;
    let restored = SpriteReference { slice_id: 0, ..missing };
    require(editor.compositor.scene_renderer.sprite_shape_asset_binding(&restored).is_some(), "renderer did not resolve the restored Edge")?;
    Ok(json!({"fill_and_edge_drop": true, "broken_slice_preserved": 99, "reference_edges": edges.len(), "game_restored": true}))
}

fn drop_sprite(editor: &mut Editor, path: &str, slot: &str) -> Result {
    let abs = editor.state.project_root.join(path);
    let original = editor.state.dock.main.clone();
    if let DockNode::Split { first, .. } = &mut editor.state.dock.main {
        let hierarchy = first.clone();
        *first = Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.28, first: hierarchy,
            second: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("project", "Project", true)], active: 0 }) });
    }
    let result = (|| {
        editor.state.open_folder(abs.parent().ok_or("Sprite path has no parent")?.to_owned());
        let index = editor.state.project_items().iter().position(|asset| asset.path == abs).ok_or("Sprite not in Project")?;
        let to = hit(editor, slot)?;
        let from = hit(editor, &format!("ProjItem_{index}"))?;
        press(editor, from);
        move_to(editor, [(from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5]);
        move_to(editor, to);
        release(editor);
        Ok(())
    })();
    editor.state.dock.main = original;
    result
}

pub(super) fn prefab(editor: &mut Editor) -> Result<Value> {
    edit(editor, 0, ISLAND)?;
    let original = shape(editor, ISLAND)?;
    let entity = editor.entity(ISLAND)?;
    let row = hit(editor, &format!("EntityRow_{}", entity.to_bits()))?;
    right_click(editor, row);
    editor.click("SavePrefabBtn")?;
    require(editor.app.world.get::<PrefabInstanceNode>(entity).is_some(), "Editor Save As Prefab did not link the original instance")?;
    editor.select(ISLAND)?;
    let point = original.control_points[3].position;
    let at = project(editor, ISLAND, point)?;
    editor.click_at(at);
    number(editor, "Input_ShapePtPosX", "-4.5")?;
    number(editor, "Input_ShapeEdgeWidth", "0.9")?;
    let changed = shape(editor, ISLAND)?;
    require(changed.control_points != original.control_points && changed.edge_width != original.edge_width && editor.history() == (3, 0),
        "Prefab instance did not author two separate shape overrides")?;
    let overrides = &editor.app.world.get::<PrefabInstanceNode>(entity).ok_or("lost Prefab instance after editing")?.overridden_fields;
    require(overrides.contains("sprite_shape_2d.control_points") && overrides.contains("sprite_shape_2d.edge_width"),
        "Prefab instance did not record separate control point and Edge Width overrides")?;
    editor.click("RevertField_sprite_shape_2d.control_points")?;
    let mut expected = changed.clone();
    expected.control_points = original.control_points;
    require(shape(editor, ISLAND)? == expected && editor.history() == (4, 0), "Prefab single-key revert changed another field or used multiple transactions")?;
    shortcut(editor, KeyCode::KeyZ);
    require(shape(editor, ISLAND)? == changed, "Undo single-key revert did not restore the override")?;
    Ok(json!({"reverted": "sprite_shape_2d.control_points", "preserved": "sprite_shape_2d.edge_width", "undo_verified": true}))
}

pub(super) fn legacy(editor: &mut Editor) -> Result<Value> {
    let legacy = Path::new("crates/me-scene/src/format/fixtures");
    let path = editor.state.project_root.join(PACK).join("scenes/LegacyShapeFree.mscene.ron");
    let original = b"(schema_version: 72, name: \"Legacy\", entities: [(stable_id: 1, name: \"Root\", tag: \"Untagged\", parent_id: None, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))])\n";
    fs::write(&path, original)?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    shortcut(editor, KeyCode::KeyS);
    require(fs::read(&path)? == original && !editor.state.scene_dirty, "opening and saving legacy RON changed bytes")?;
    let old_bin = legacy.join("sprite_shape_legacy_v72.mscene.bin");
    require(fs::read(&old_bin)?.starts_with(b"MSCENE72"), "missing archived MSCENE72 fixture")?;
    let migrated = load_scene_bin(&old_bin)?;
    let version = editor.state.project_root.join(PACK).join("scenes/LegacyMigrated.mscene.bin");
    save_scene_bin(&version, &migrated)?;
    let current = me_scene::SCENE_SCHEMA_VERSION;
    let magic = std::str::from_utf8(me_scene::format::SCENE_BIN_MAGIC).expect("ASCII scene archive magic");
    require(migrated.schema_version == current && migrated.entities.iter().all(|record| record.sprite_shape_2d.is_none())
        && fs::read(&version)?.starts_with(magic.as_bytes()) && load_scene_bin(&version)? == migrated, format!("MSCENE72 migration did not round-trip through {magic}"))?;
    Ok(json!({"legacy_ron_diff_bytes": 0, "binary_from": 72, "binary_to": current}))
}

pub(super) fn play_stop(editor: &mut Editor) -> Result<Value> {
    open(editor, 0)?;
    let game_without_handles = capture::game(editor)?;
    editor.select(ISLAND)?;
    editor.click(EDIT)?;
    let tree = editor.tree();
    require(find_named_rect(&tree, "scene_view::sprite_shape_seam_outer").is_some()
        && find_named_rect(&tree, "scene_view::sprite_shape_seam_inner").is_some(), "Scene is missing the spline seam rings")?;
    require(capture::game(editor)? == game_without_handles, "Scene spline handles leaked into Game")?;
    let point = shape(editor, ISLAND)?.control_points[6].position;
    let at = project(editor, ISLAND, point)?;
    editor.click_at(at);
    number(editor, "Input_ShapeEdgeWidth", "0.8")?;
    number(editor, "Input_ShapeEdgeWidth", "1.0")?;
    shortcut(editor, KeyCode::KeyZ);
    let before = editor.snapshot();
    let original = shape(editor, ISLAND)?;
    let history = journal(editor);
    let game = capture::game(editor)?;
    require(editor.history() == (1, 1) && editor.state.scene_dirty, "Play setup did not create a dirty scene with both history stacks")?;
    shortcut(editor, KeyCode::KeyP);
    require(editor.state.is_playing, "Ctrl+P did not start Play")?;
    let mut runtime = original.clone();
    runtime.control_points[3].position[0] -= 0.25;
    runtime.edge_width = 0.3;
    runtime.edge_sprite_guid = None;
    runtime.edge_sprite_path.clear();
    let entity = editor.entity(ISLAND)?;
    editor.app.world.entity_mut(entity).insert(runtime);
    let runtime_changed = capture::game(editor).map(|frame| frame != game);
    shortcut(editor, KeyCode::KeyP);
    require(runtime_changed?, "runtime component edits did not change Game")?;
    require(!editor.state.is_playing && editor.snapshot() == before && shape(editor, ISLAND)? == original
        && journal(editor) == history && editor.state.scene_dirty && capture::game(editor)? == game,
        "Stop did not restore the scene, shape, history, dirty flag and Game frame")?;
    require(super::inspector::has_label(&editor.tree(), "Pt #6/9"), "Stop lost the selected spline point label")?;
    number(editor, "Input_ShapePtPosX", "-1.6")?;
    let now = shape(editor, ISLAND)?;
    require(now.control_points.iter().zip(&original.control_points).enumerate().filter_map(|(i, (a, b))| (a != b).then_some(i)).eq([6]),
        "Stop lost the selected spline point")?;
    Ok(json!({"runtime_edits": ["control_points", "edge_width", "edge_sprite"], "undo": 1, "redo": 1, "point_restored": 6, "scene_handles_in_game": 0}))
}

fn journal(editor: &Editor) -> [Vec<(u64, String)>; 2] {
    let log = editor.app.world.resource::<TransactionLog>();
    [log.undo_labels(), log.redo_labels()]
}
