use super::*;
use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use crate::sprite_importer::normal_map;
use winit::keyboard::{KeyCode, ModifiersState};

fn key(
    f: &mut Fixture,
    input: &mut EditorInputController,
    code: KeyCode,
    modifiers: ModifiersState,
) {
    input.modifiers = modifiers;
    for pressed in [true, false] {
        input.route_key(
            EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
            &mut f.state, &mut f.app, None,
        );
    }
    input.modifiers = ModifiersState::empty();
}

#[test]
fn unity_wave2_normal_picker_search_and_pages_select_the_rendered_texture() {
    let mut f = Fixture::new();
    let (albedo, meta) = f.image("assets/Albedo.png", 0);
    f.image("assets/Distractor.png", 0);
    let (alias, _) = f.image("assets/Alias.png", 0);
    meta.write(&alias).unwrap();
    let candidate = "assets/normals/Texture12.png";
    let mut selected_guid = None;
    for i in 0..13 {
        let (_, meta) = f.image(&format!("assets/normals/Texture{i:02}.png"), 0);
        if i == 12 { selected_guid = Some(meta.guid); }
    }
    f.inspect(&albedo);
    f.cmd(normal_map::PICK);
    let first = f.labels("SpriteNormalChoice_");
    assert_eq!(first.len(), 13);
    assert_eq!(&first[0], "None (Unpaired)");
    assert_eq!(&first[1], "assets/Distractor.png");
    assert!(!first.iter().any(|name| name.contains("Albedo") || name.contains("Alias")));
    let search = f.id("Search textures…");
    f.choose("Next");
    assert_eq!(f.labels("SpriteNormalChoice_"), [
        "None (Unpaired)", "assets/normals/Texture11.png", candidate,
    ]);
    assert!(f.labels("CanvasPickerNext").is_empty());
    f.cmd(&search);
    assert!(normal_map::picker_open(&f.state));
    assert_eq!(f.state.canvas_picker_page, 1);

    let mut input = EditorInputController::default();
    input.route_key(
        EditorKeyInput { code: None, pressed: true, repeat: false, text: Some("NORMALS") },
        &mut f.state, &mut f.app, None,
    );
    assert_eq!(f.state.sprite_normal_search, "NORMALS");
    assert_eq!(f.state.canvas_picker_page, 0);
    assert_eq!(f.id("NORMALS"), search);
    let filtered = f.labels("SpriteNormalChoice_");
    assert_eq!(filtered.len(), 13);
    assert_eq!(&filtered[1], "assets/normals/Texture00.png");
    f.choose("Next");
    assert_eq!(f.labels("SpriteNormalChoice_"), ["None (Unpaired)", candidate]);
    f.choose("Previous");
    assert_eq!(f.labels("SpriteNormalChoice_"), filtered);
    assert!(f.labels("CanvasPickerPrevious").is_empty());
    assert_eq!(f.state.sprite_normal_search, "NORMALS");
    assert!(f.slice().settings.is_normal_unpaired());
    f.choose("Next");
    key(&mut f, &mut input, KeyCode::KeyA, ModifiersState::CONTROL);
    assert_eq!(f.labels("SpriteNormalChoice_"), first);
    assert_eq!(f.state.canvas_picker_page, 0);
    assert_eq!(f.id("Search textures…"), search);
    f.choose("Next");
    let choice = f.id(candidate);
    f.state.close_menus();
    f.cmd(&choice);
    assert_eq!(f.slice().settings.normal_map_guid, selected_guid);
    assert_eq!(f.slice().settings.normal_map_path, candidate);
    assert_eq!(AssetMeta::read(&albedo, "", ImporterKind::Sprite).unwrap().sprite, meta.sprite);
    f.cmd("SpriteImportApplyBtn");
    let applied = AssetMeta::read(&albedo, "", ImporterKind::Sprite).unwrap();
    assert_eq!(applied.sprite.normal_map_guid, selected_guid);
    assert_eq!(applied.sprite.normal_map_path, candidate);
}

#[test]
fn unity_wave2_normal_picker_unpair_changes_draft_and_undo_restores_binding() {
    let mut f = Fixture::new();
    let relative = "assets/Normal.png";
    let (_, normal) = f.image(relative, 0);
    let (albedo, mut meta) = f.image("assets/Albedo.png", 0);
    meta.sprite.normal_map_guid = Some(normal.guid);
    meta.sprite.normal_map_path = relative.into();
    meta.write(&albedo).unwrap();
    f.inspect(&albedo);
    f.cmd(normal_map::PICK);
    let none = f.id("None (Unpaired)");
    f.state.close_menus();
    f.cmd(&none);
    assert!(f.slice().settings.is_normal_unpaired());
    assert_eq!(AssetMeta::read(&albedo, "", ImporterKind::Sprite).unwrap().sprite, meta.sprite);
    let mut input = EditorInputController::default();
    key(&mut f, &mut input, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(f.slice().settings.normal_map_guid, Some(normal.guid));
    assert_eq!(f.slice().settings.normal_map_path, relative);
    f.cmd(normal_map::PICK);
    f.choose("None (Unpaired)");
    f.state.close_menus();
    f.cmd("SpriteImportApplyBtn");
    let applied = AssetMeta::read(&albedo, "", ImporterKind::Sprite).unwrap();
    assert_eq!(applied.guid, meta.guid);
    assert!(applied.sprite.is_normal_unpaired());
}

#[test]
fn unity_wave2_rule_variant_empty_base_picker_does_not_choose_or_publish() {
    let mut f = Fixture::new();
    let (sprite, _) = f.image("assets/Sprite.png", 0);
    f.inspect(&sprite);
    let mut before: Vec<_> = fs::read_dir(&f.state.assets_root).unwrap()
        .map(|entry| entry.unwrap().path()).collect();
    before.sort();
    f.cmd("AssetCreate_RuleTileVariant");
    f.press(crate::rule_tile_variant::CREATE_BASE);
    assert!(crate::rule_tile_variant::picker_open(&f.state));
    let choices = crate::rule_tile_variant::visible_entries(&f.state, [640.0, 360.0]);
    assert!(matches!(choices.as_slice(), [MenuEntry::Item { id, label, enabled: false, .. }]
        if id == "RuleTileVariantPickerEmpty" && label == "No matching assets"));
    f.press("RuleTileVariantPickerEmpty");
    let mut input = EditorInputController::default();
    key(&mut f, &mut input, KeyCode::ArrowDown, ModifiersState::empty());
    key(&mut f, &mut input, KeyCode::Enter, ModifiersState::empty());
    let dialog = f.state.rule_tile.create.as_ref().unwrap();
    assert!(dialog.variant && dialog.base.is_none() && dialog.error.is_none());
    assert!(crate::rule_tile_variant::picker_open(&f.state));
    f.press("RuleTileCreateConfirm");
    assert!(f.state.rule_tile.create.as_ref().unwrap().error.as_ref().unwrap().contains("Choose a Base Rule Tile"));
    let mut after: Vec<_> = fs::read_dir(&f.state.assets_root).unwrap()
        .map(|entry| entry.unwrap().path()).collect();
    after.sort();
    assert_eq!(after, before);
}

#[test]
fn unity_wave2_normal_picker_rejects_stale_project_rows_after_refresh() {
    let mut f = Fixture::new();
    let (albedo, _) = f.image("assets/Albedo.png", 0);
    let target_relative = "assets/b.png";
    let (target, normal) = f.image(target_relative, 0);
    f.inspect(&albedo);
    f.cmd(normal_map::PICK);
    let stale = f.id(target_relative);
    let row = f.state.asset_index.iter().position(|entry| entry.path == target).unwrap();
    // Sort after Albedo.png and immediately before b.png.
    let (replacement, _) = f.image("assets/az.png", 0);
    f.state.refresh_assets();
    assert_eq!(f.state.asset_index[row].path, replacement);
    f.state.close_menus();
    f.cmd(&stale);
    assert!(f.slice().settings.is_normal_unpaired());
    f.cmd(normal_map::PICK);
    let fresh = f.id(target_relative);
    f.state.close_menus();
    f.cmd(&fresh);
    assert_eq!(f.slice().settings.normal_map_guid, Some(normal.guid));
    assert_eq!(f.slice().settings.normal_map_path, target_relative);
}
