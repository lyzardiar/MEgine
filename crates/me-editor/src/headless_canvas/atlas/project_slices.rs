//! UA-03 acceptance through the normal Project nodes and editor pointer router.

use super::{ATLAS, PACK, PANEL, SLICING, open_scene, select_asset, select_entity};
use crate::controls::hover_name;
use crate::controls_ctx::{find_named_rect, region_at};
use crate::headless_canvas::{Verification, VerifyResult, copy_fixture};
use crate::keyboard::EditorKeyInput;
use crate::state::EditorLayout;
use me_asset::{AssetMeta, ImporterKind, SpriteAtlas, SpriteAtlasEntry, SpriteKey, SpriteMode};
use me_ecs::{Entity, ParentEntity};
use me_render::SpriteRenderer;
use me_scene::{TransactionLog, UiImage};
use me_ui::{UiRect, UiTree, WidgetKind};
use std::path::Path;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

pub(in crate::headless_canvas) fn verify(output: &Path) -> VerifyResult {
    std::fs::create_dir_all(output)?;
    let run = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let project = output.canonicalize()?.join(format!("project-{}-{run}", std::process::id()));
    copy_fixture(&std::env::current_dir()?.join(PACK), &project.join(PACK))?;
    let path = project.join(PANEL);
    let mut single = crate::canvas_preview::asset_meta(&path).unwrap();
    single.sprite.mode = SpriteMode::Single;
    single.write(&path)?;

    let mut editor = Verification::new(&project)?;
    editor.state.apply_layout(EditorLayout::Default);
    open_scene(&mut editor, &project.join(SLICING));
    editor.state.open_folder(path.parent().unwrap().to_owned());
    editor.state.scene_is_2d = true;
    editor.state.project_search = "Panel".into();
    let key = verify_apply_and_selection(&mut editor, &path, &single)?;
    let require = (Some(key.guid), PANEL, key.slice_id);

    select_entity(&mut editor, "World Panel");
    let world = editor.entity("World Panel");
    let ui = editor.entity("Canvas Panel");
    let scene = point(&editor.tree(), "scene_view");
    let initial_transactions = undo_count(&mut editor);
    drag(&mut editor, &path, key, scene);
    let placed = editor.state.selected.unwrap();
    assert_eq!(sprite_ref(&editor, placed), require);
    assert!(editor.app.world.get::<ParentEntity>(placed).is_none());
    assert_eq!(undo_count(&mut editor), initial_transactions + 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Sprite"));
    assert!(editor.app.world.get::<SpriteRenderer>(placed).is_none());

    let canvas = editor.entity("Overlay");
    let hierarchy = point(&editor.tree(), &format!("EntityRow_{}", canvas.to_bits()));
    drag(&mut editor, &path, key, hierarchy);
    let placed = editor.state.selected.unwrap();
    assert_eq!(image_ref(&editor, placed), require);
    assert_eq!(editor.app.world.get::<ParentEntity>(placed).unwrap().0, canvas);
    assert_eq!(undo_count(&mut editor), initial_transactions + 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Image"));
    assert!(editor.app.world.get::<UiImage>(placed).is_none());

    select_entity(&mut editor, "World Panel");
    let picker = point(&editor.tree(), "SpriteAssetPickBtn");
    drag(&mut editor, &path, key, picker);
    assert_eq!(editor.state.selected, Some(world));
    assert_eq!(sprite_ref(&editor, world), require);
    assert_eq!(undo_count(&mut editor), initial_transactions + 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Edit 2D Component"));
    assert_eq!(sprite_ref(&editor, world), (Some(key.guid), PANEL, 3));
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Edit 2D Component"));
    assert_eq!(sprite_ref(&editor, world), require);

    select_entity(&mut editor, "Canvas Panel");
    let picker = point(&editor.tree(), "UiImgSpritePickBtn");
    drag(&mut editor, &path, key, picker);
    assert_eq!(editor.state.selected, Some(ui));
    assert_eq!(image_ref(&editor, ui), require);
    assert_eq!(undo_count(&mut editor), initial_transactions + 2);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Edit 2D Component"));
    assert_eq!(image_ref(&editor, ui), (Some(key.guid), PANEL, 3));
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Edit 2D Component"));
    assert_eq!(image_ref(&editor, ui), require);

    editor.state.project_search.clear();
    let atlas = project.join(ATLAS);
    select_asset(&mut editor, &atlas);
    let original_atlas = SpriteAtlas::load(&atlas)?;
    editor.state.open_folder(path.parent().unwrap().to_owned());
    editor.state.project_search = "Panel".into();
    let tree = editor.tree();
    let members = center(find_named_rect(&tree, "SpriteAtlasMembers").unwrap());
    assert!(region_at(&tree, members[0], members[1], &["SpriteAtlasMembers"]).is_some());
    for _ in 0..2 {
        drag(&mut editor, &path, key, members);
        assert_eq!(editor.state.selected_asset.as_deref(), Some(atlas.as_path()));
    }
    assert_eq!(SpriteAtlas::load(&atlas)?.entries, original_atlas.entries);
    assert_eq!(undo_count(&mut editor), initial_transactions + 2);
    editor.click("SpriteAtlasApplyBtn");
    let mut expected = original_atlas.entries;
    expected.push(SpriteAtlasEntry::Sprite { guid: key.guid, path: PANEL.into(), slice_id: key.slice_id });
    assert_eq!(SpriteAtlas::load(&atlas)?.entries, expected);
    println!("UA-03: 5/5 drop targets accepted {PANEL} #{} ({}); scene create, Hierarchy parent, Inspector undo/redo and Atlas Apply/dedup passed", key.slice_id, key.guid);

    verify_cancel_and_refresh(&mut editor, &path, key, &single)?;
    Ok(())
}

fn verify_apply_and_selection(editor: &mut Verification, path: &Path, single: &AssetMeta) -> Result<SpriteKey, Box<dyn std::error::Error>> {
    let fold = fold_id(editor, path);
    let old = SpriteKey { guid: single.guid, slice_id: 3 };
    let old_id = slice_id(editor, path, old);
    let tree = editor.tree();
    assert!(find_named_rect(&tree, &fold).is_none() && find_named_rect(&tree, &old_id).is_none());
    select_asset(editor, path);
    editor.click("SpriteModePickBtn");
    editor.click("SpriteImportPick_SpriteModePickBtn_1");
    editor.click("SpriteEditorOpenBtn");
    editor.click("SpriteSliceCreateBtn");
    let view = find_named_rect(&editor.tree(), "SpriteSliceCanvas").unwrap();
    let draft = editor.state.sprite_import.as_ref().unwrap();
    let [x, y, w, h] = crate::sprite_importer::preview_image_rect(&editor.state, path, draft.source_size, [view.width, view.height], true);
    let from = [view.x + x + w * 0.58, view.y + y + h * 0.65];
    let to = [view.x + x + w * 0.83, view.y + y + h * 0.86];
    assert_eq!(hover_name(&editor.tree(), from[0], from[1]), "SpriteSliceCanvas");
    editor.pointer(from, ElementState::Pressed);
    editor.pointer(to, ElementState::Released);
    let draft = editor.state.sprite_import.as_ref().unwrap();
    let key = SpriteKey { guid: single.guid, slice_id: draft.selected_slice };
    assert_eq!(key.slice_id, single.sprite.next_slice_id);
    assert_eq!(draft.settings.slices.len(), 2);
    let child_id = slice_id(editor, path, key);
    let tree = editor.tree();
    assert!(find_named_rect(&tree, &fold).is_none() && find_named_rect(&tree, &child_id).is_none());
    assert_eq!(crate::canvas_preview::asset_meta(path).unwrap().sprite, single.sprite);
    editor.click("SpriteEditorApplyBtn");
    let applied = crate::canvas_preview::asset_meta(path).unwrap();
    assert_eq!(applied.guid, key.guid);
    assert_eq!(applied.sprite.mode, SpriteMode::Multiple);
    assert_eq!(applied.sprite.slices[0], single.sprite.slices[0]);
    let slice = applied.sprite.slices.iter().find(|s| s.id == key.slice_id).unwrap();
    editor.click("SpriteEditorCancelBtn");

    select_entity(editor, "World Panel");
    let inspected = editor.state.inspected_entity();
    let selected = editor.state.selected_asset.clone();
    let focus = editor.state.focus_panel;
    let grid = editor.tree();
    assert!(grid.iter().any(|(_, node)| node.name.starts_with("ProjectGrid::row_")), "expected the Project grid at 1600 px");
    editor.click_position(point(&grid, &fold));
    assert_eq!(editor.state.inspected_entity(), inspected);
    assert_eq!(editor.state.selected_asset, selected);
    assert_eq!(editor.state.focus_panel, focus);
    let tree = editor.tree();
    assert_label(&tree, &format!("{child_id}::lbl"), &format!("Panel.png / {}", slice.name));
    assert_label(&tree, &format!("{child_id}::badge"), &format!("#{}", key.slice_id));
    let source = point(&tree, &child_id);
    editor.pointer(source, ElementState::Pressed);
    assert_eq!(editor.state.inspected_entity(), inspected);
    assert_eq!(editor.state.selected_asset, selected);
    assert_eq!(editor.state.focus_panel, focus);
    assert!(find_named_rect(&editor.tree(), "SpriteAssetPickBtn").is_some());
    editor.pointer(source, ElementState::Released);
    assert_eq!(editor.state.selected_asset.as_deref(), Some(path));
    assert_eq!(editor.state.project_sprite_slice, key.slice_id);
    assert!(find_named_rect(&editor.tree(), "SpriteEditorOpenBtn").is_some());
    println!("UA-03: saved Single hides retained #3, draft addition stays hidden, Apply adds two rows and ordinary release selects #{}", key.slice_id);
    Ok(key)
}

fn verify_cancel_and_refresh(editor: &mut Verification, path: &Path, key: SpriteKey, single: &AssetMeta) -> VerifyResult {
    select_entity(editor, "World Panel");
    let inspected = editor.state.inspected_entity();
    let selected = editor.state.selected_asset.clone();
    let focus = editor.state.focus_panel;
    let transactions = undo_count(editor);
    let id = slice_id(editor, path, key);
    let tree = editor.tree();
    let source = point(&tree, &id);
    let scene = point(&tree, "scene_view");
    editor.pointer(source, ElementState::Pressed);
    editor.move_cursor(scene);
    assert!(editor.state.sprite_drop_hint);
    editor.controls.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
    assert!(!editor.state.sprite_drop_hint);
    editor.pointer(scene, ElementState::Released);
    assert_eq!(undo_count(editor), transactions);
    editor.pointer(source, ElementState::Pressed);
    editor.move_cursor(scene);
    let tree = editor.tree();
    for action in [ElementState::Pressed, ElementState::Released] {
        editor.controls.handle_mouse_button(MouseButton::Right, action, &tree, &mut editor.state, &mut editor.app, None);
    }
    assert!(editor.state.sprite_drop_hint);
    editor.pointer(scene, ElementState::Released);
    assert!(!editor.state.sprite_drop_hint);
    assert_eq!(undo_count(editor), transactions + 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Create Sprite"));
    select_entity(editor, "World Panel");
    println!("UA-03: secondary button events leave the left drag and its single drop transaction intact");
    editor.pointer(source, ElementState::Pressed);
    editor.move_cursor(scene);
    editor.pointer(source, ElementState::Released);
    assert_eq!(editor.state.inspected_entity(), inspected);
    assert_eq!(editor.state.selected_asset, selected);
    assert_eq!(editor.state.focus_panel, focus);

    let applied = crate::canvas_preview::asset_meta(path).unwrap();
    let mut deleted = applied.clone();
    deleted.sprite.slices.retain(|slice| slice.id != key.slice_id);
    editor.pointer(source, ElementState::Pressed);
    deleted.write(path)?;
    assert!(find_named_rect(&editor.tree(), &id).is_some(), "Project visibility is tied to asset refresh");
    editor.pointer(scene, ElementState::Released);
    assert_eq!(undo_count(editor), transactions);
    editor.click("AssetRefreshBtn");
    assert!(find_named_rect(&editor.tree(), &id).is_none());

    applied.write(path)?;
    editor.click("AssetRefreshBtn");
    let old_tree = editor.tree();
    let old_point = point(&old_tree, &id);
    let replacement_path = path.with_file_name("Panek-index-shift.png");
    std::fs::copy(path, &replacement_path)?;
    let mut replacement = applied.clone();
    replacement.guid = AssetMeta::for_path("Panek-index-shift.png", ImporterKind::Sprite).guid;
    replacement.write(&replacement_path)?;
    editor.click("AssetRefreshBtn");
    assert_ne!(editor.state.project_slice_at(&id).unwrap().1.guid, key.guid);
    editor.move_cursor(old_point);
    editor.controls.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &old_tree, &mut editor.state, &mut editor.app, None);
    assert!(editor.controls.active_drag.is_none(), "an old tree must not start a drag for the new asset at the same index");
    let new_id = slice_id(editor, path, key);
    assert_ne!(id, new_id);
    point(&editor.tree(), &new_id);

    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.dimensions = [880, 640];
    let narrow = editor.tree();
    assert!(find_named_rect(&narrow, "ProjectMain").unwrap().width < 420.0);
    let fold = fold_id(editor, path);
    editor.click_position(point(&narrow, &fold));
    assert!(find_named_rect(&editor.tree(), &new_id).is_none());
    let fold_point = point(&editor.tree(), &fold);
    editor.click_position(fold_point);
    point(&editor.tree(), &new_id);
    assert_eq!(editor.state.inspected_entity(), inspected);
    let narrow_child = point(&editor.tree(), &new_id);
    editor.click_position(narrow_child);
    assert_eq!(editor.state.project_sprite_slice, key.slice_id);
    let mut single_again = applied;
    single_again.sprite.mode = SpriteMode::Single;
    single_again.write(path)?;
    editor.click("AssetRefreshBtn");
    let tree = editor.tree();
    assert!(find_named_rect(&tree, &fold).is_none() && find_named_rect(&tree, &new_id).is_none());
    assert_eq!(editor.state.project_sprite_slice, 0);
    assert_eq!(single_again.sprite.slices[0], single.sprite.slices[0]);
    let world = editor.entity("World Panel");
    assert_eq!(sprite_ref(editor, world), (Some(key.guid), PANEL, key.slice_id));
    assert_eq!(undo_count(editor), transactions);
    println!("UA-03: Escape, drag back to source and stale-key rejection passed; refresh updated the rows after an index shift; 880×640 list collapse/expand/click and Single refresh passed");
    Ok(())
}

fn drag(editor: &mut Verification, path: &Path, key: SpriteKey, target: [f32; 2]) {
    let id = slice_id(editor, path, key);
    let source = point(&editor.tree(), &id);
    let selected = editor.state.selected_asset.clone();
    let inspected = editor.state.inspected_entity();
    let focus = editor.state.focus_panel;
    editor.pointer(source, ElementState::Pressed);
    assert_eq!(editor.state.selected_asset, selected);
    assert_eq!(editor.state.inspected_entity(), inspected);
    assert_eq!(editor.state.focus_panel, focus);
    editor.pointer(target, ElementState::Released);
    assert!(!editor.state.sprite_drop_hint);
}

fn asset_index(editor: &Verification, path: &Path) -> usize {
    editor.state.asset_index.iter().position(|entry| entry.path == path).unwrap()
}

fn fold_id(editor: &Verification, path: &Path) -> String {
    format!("ProjSliceFold_{}", asset_index(editor, path))
}

fn slice_id(editor: &Verification, path: &Path, key: SpriteKey) -> String {
    format!("ProjSlice_{}-{}", asset_index(editor, path), key.slice_id)
}

fn center(rect: UiRect) -> [f32; 2] {
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

fn point(tree: &UiTree, id: &str) -> [f32; 2] {
    let [x, y] = center(find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")));
    assert_eq!(hover_name(tree, x, y), id, "hit test at ({x}, {y})");
    [x, y]
}

fn assert_label(tree: &UiTree, id: &str, value: &str) {
    assert!(tree.iter().any(|(_, node)| node.name == id && matches!(&node.kind, WidgetKind::Label { text, .. } if text == value)), "expected {id} with {value}");
}

fn undo_count(editor: &mut Verification) -> usize {
    editor.app.world.get_resource::<TransactionLog>().map_or(0, TransactionLog::undo_len)
}

fn sprite_ref(editor: &Verification, entity: Entity) -> (Option<me_base::AssetGuid>, &str, u32) {
    let sprite = editor.app.world.get::<SpriteRenderer>(entity).unwrap();
    (sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id)
}

fn image_ref(editor: &Verification, entity: Entity) -> (Option<me_base::AssetGuid>, &str, u32) {
    let image = editor.app.world.get::<UiImage>(entity).unwrap();
    (image.sprite_guid, &image.sprite_path, image.sprite_slice_id)
}
