use super::*;
use crate::menu_engine::MenuEntry;
use crate::state::OpenMenu;
use me_asset::{TileAnimationLoopMode, TileCollision};

#[path = "tile_source_menu_anchor_review.rs"]
mod tile_source_menu_anchor_review;

fn options(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    crate::inspector_2d_actions::picker_entries(state, app)
}

fn choice(state: &EditorState, app: &App, expected: &str) -> String {
    options(state, app).into_iter().find_map(|entry| match entry {
        MenuEntry::Item { id, label, enabled: true, .. } if label == expected => Some(id),
        _ => None,
    }).unwrap_or_else(|| panic!("missing tile picker choice {expected:?}"))
}

fn labels(state: &EditorState, app: &App, prefix: &str) -> Vec<String> {
    options(state, app).into_iter().filter_map(|entry| match entry {
        MenuEntry::Item { id, label, enabled: true, .. } if id.starts_with(prefix) => Some(label),
        _ => None,
    }).collect()
}

fn choose(label: &str, state: &mut EditorState, app: &mut App) {
    let id = choice(state, app, label);
    command(&id, state, app);
}

fn extra_sheet(root: &Path, relative: &str, count: u32) -> (PathBuf, AssetMeta) {
    let path = root.join(relative);
    image::RgbaImage::from_pixel(64, 8, image::Rgba([30, 95, 175, 255])).save(&path).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 4;
    for i in 0..count {
        meta.sprite.add_slice(format!("Extra {i:02}"), [i * 4, 0, 4, 4]).unwrap();
    }
    meta.write(&path).unwrap();
    (path, meta)
}

#[test]
fn unity_wave2_tile_picker_applies_collision_loop_phase_and_frame_choices() {
    let (_project, mut state, mut app, _, guid) = editor();
    let other_path = "assets/Other.png";
    let (_, other) = extra_sheet(&state.project_root, other_path, 2);
    let path = tile(&mut state, guid, "Animated");
    let original = fs::read(&path).unwrap();
    command("TileAnimAttachBtn", &mut state, &mut app);
    for (picker, label) in [
        ("TileCollisionPickBtn", "Solid Cell"),
        ("TileAnimLoopModePickBtn", "Ping-Pong"),
        ("TileAnimPhaseModePickBtn", "Spatial Linear"),
    ] {
        command(picker, &mut state, &mut app);
        choose(label, &mut state, &mut app);
    }
    command("TileFrameSlicePick_0", &mut state, &mut app);
    choose("Choose Source Sprite…", &mut state, &mut app);
    assert_eq!(state.canvas_picker.as_deref(), Some("TileFrameNewSourcePick_0"));
    choose("Other.png / Whole Sprite #0", &mut state, &mut app);
    {
        let asset = &draft(&state).unwrap().asset;
        let frame = &asset.animation.as_ref().unwrap().frames[0];
        assert_eq!(frame.sprite_guid, Some(other.guid));
        assert_eq!(frame.sprite_path, other_path);
        assert_eq!(frame.sprite_slice_id, other.sprite.slices[0].id);
    }
    command("TileFrameSlicePick_0", &mut state, &mut app);
    choose("Inherit Base Sprite", &mut state, &mut app);
    let asset = &draft(&state).unwrap().asset;
    let anim = asset.animation.as_ref().unwrap();
    assert_eq!(asset.collision, TileCollision::SolidCell);
    assert_eq!(anim.loop_mode, TileAnimationLoopMode::PingPong);
    assert_eq!(anim.phase_mode, TilePhaseMode::SpatialLinear { step_ticks_x: 0, step_ticks_y: 0 });
    assert_eq!(anim.frames[0].sprite_guid, None);
    assert!(anim.frames[0].sprite_path.is_empty());
    assert_eq!(anim.frames[0].sprite_slice_id, asset.sprite_slice_id);
    assert_eq!(fs::read(&path).unwrap(), original);
    let expected = asset.clone();
    command("TileAssetApplyBtn", &mut state, &mut app);
    assert_eq!(TileAsset::load(&path).unwrap(), expected);
    assert!(!draft(&state).unwrap().dirty());
}

#[test]
fn unity_wave2_tile_frame_slice_pages_keep_source_guid_and_fixed_actions() {
    let (_project, mut state, mut app, _, guid) = editor();
    let other_path = "assets/Many.png";
    let (_, other) = extra_sheet(&state.project_root, other_path, 13);
    let path = tile(&mut state, guid, "Animated");
    command("TileAnimAttachBtn", &mut state, &mut app);
    command("TileFrameSlicePick_0", &mut state, &mut app);
    choose("Choose Source Sprite…", &mut state, &mut app);
    choose("Many.png / Whole Sprite #0", &mut state, &mut app);
    let original = fs::read(&path).unwrap();
    let initial_id = draft(&state).unwrap().asset.animation.as_ref().unwrap().frames[0].sprite_slice_id;

    command("TileFrameSlicePick_0", &mut state, &mut app);
    let first = labels(&state, &app, "CanvasPick_TileFrameSlicePick_0_");
    assert_eq!(first.len(), 14);
    assert_eq!(&first[..2], ["Inherit Base Sprite", "Choose Source Sprite…"]);
    assert_eq!(&first[2], "Many.png / Whole Sprite #0");
    assert!(first[2..].iter().all(|label| label.starts_with("Many.png / ")));
    assert!(labels(&state, &app, "CanvasPickerPrevious").is_empty());
    choose("Next", &mut state, &mut app);
    let last = other.sprite.slices.last().unwrap();
    let second = labels(&state, &app, "CanvasPick_TileFrameSlicePick_0_");
    let last_label = format!("Many.png / {} #{}", last.name, last.id);
    assert_eq!(second.len(), 4);
    assert_eq!(&second[..2], &first[..2]);
    assert!(second[2..].iter().all(|label| label.starts_with("Many.png / ")));
    assert_eq!(&second[3], &last_label);
    assert!(labels(&state, &app, "CanvasPickerNext").is_empty());
    choose("Previous", &mut state, &mut app);
    assert_eq!(labels(&state, &app, "CanvasPick_TileFrameSlicePick_0_"), first);
    assert_eq!(draft(&state).unwrap().asset.animation.as_ref().unwrap().frames[0].sprite_slice_id, initial_id);
    choose("Next", &mut state, &mut app);
    choose(&last_label, &mut state, &mut app);
    let asset = &draft(&state).unwrap().asset;
    assert_eq!(asset.sprite_guid, guid);
    assert_eq!(asset.sprite_reference(Some(0)).unwrap().sprite, SpriteKey { guid: other.guid, slice_id: last.id });
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn unity_wave2_tile_sprite_picker_empty_is_disabled_but_frame_actions_remain() {
    let (_project, mut state, mut app, sheet, guid) = editor();
    let path = tile(&mut state, guid, "Animated");
    command("TileAnimAttachBtn", &mut state, &mut app);
    let before = draft(&state).unwrap().asset.clone();
    let original = fs::read(&path).unwrap();
    fs::rename(&sheet, sheet.with_extension("hidden")).unwrap();
    state.refresh_assets();
    command("TileBaseSpritePickBtn", &mut state, &mut app);
    let empty = options(&state, &app);
    assert!(matches!(empty.as_slice(), [MenuEntry::Item { id, label, enabled: false, .. }]
        if id == "TilePickerEmpty" && label == "No eligible Sprites"));
    assert!(!handle_unity_command("TilePickerEmpty", &mut state, &mut app, None));
    assert_eq!(draft(&state).unwrap().asset, before);
    command("TileFrameSlicePick_0", &mut state, &mut app);
    assert_eq!(labels(&state, &app, "CanvasPick_"), ["Inherit Base Sprite", "Choose Source Sprite…"]);
    assert_eq!(options(&state, &app).len(), 2);
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn unity_wave2_tile_sprite_menu_rejects_stale_asset_row_after_refresh() {
    let (_project, mut state, mut app, _, guid) = editor();
    let (target, target_meta) = extra_sheet(&state.project_root, "assets/B.png", 2);
    let path = tile(&mut state, guid, "Animated");
    let original = fs::read(&path).unwrap();
    command("TileBaseSpritePickBtn", &mut state, &mut app);
    let first = &target_meta.sprite.slices[0];
    let label = format!("B.png / {} #{}", first.name, first.id);
    let old = choice(&state, &app, &label);
    let row = state.asset_index.iter().position(|entry| entry.path == target).unwrap();
    let (replacement, _) = extra_sheet(&state.project_root, "assets/Az.png", 2);
    state.refresh_assets();
    assert_eq!(state.asset_index[row].path, replacement);
    command(&old, &mut state, &mut app);
    assert_eq!(draft(&state).unwrap().asset.sprite_guid, guid);
    assert!(!draft(&state).unwrap().dirty());
    command("TileBaseSpritePickBtn", &mut state, &mut app);
    choose(&label, &mut state, &mut app);
    assert_eq!(draft(&state).unwrap().asset.sprite_guid, target_meta.guid);
    assert_eq!(draft(&state).unwrap().asset.sprite_slice_id, first.id);
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn unity_wave2_tile_frame_slice_menu_rejects_other_sprite_source() {
    let (_project, mut state, mut app, _, guid) = editor();
    let (_, replacement) = extra_sheet(&state.project_root, "assets/Other.png", 2);
    tile(&mut state, guid, "Animated");
    command("TileAnimAttachBtn", &mut state, &mut app);
    command("TileFrameSlicePick_0", &mut state, &mut app);
    let old = choice(&state, &app, "Sheet.png / Swatch 2 #2");
    choose("Choose Source Sprite…", &mut state, &mut app);
    choose("Other.png / Whole Sprite #0", &mut state, &mut app);
    command("TileFrameSlicePick_0", &mut state, &mut app);
    assert!(!labels(&state, &app, "CanvasPick_TileFrameSlicePick_0_").iter().any(|label| label.starts_with("Sheet.png")));
    command(&old, &mut state, &mut app);
    assert_eq!(draft(&state).unwrap().asset.sprite_reference(Some(0)).unwrap().sprite,
        SpriteKey { guid: replacement.guid, slice_id: replacement.sprite.slices[0].id });
}
