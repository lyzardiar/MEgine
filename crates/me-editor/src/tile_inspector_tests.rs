//! Local interaction replay and geometry checks without a GPU or desktop session.

use super::*;
use crate::{control_actions::{handle_unity_command, inspect_asset}, controls::EditorInputController, keyboard::{EditorKeyInput, push_text}};
use me_asset::{SpriteKey, SpriteMode, SpriteSlice, TileAnimationSampler, TilePhaseMode};
use me_ui::{UiRect, UiTree, WidgetKind};
use std::fs;
use winit::keyboard::{KeyCode, ModifiersState};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn editor() -> (Project, EditorState, App, PathBuf, AssetGuid) {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/tile-inspector-tests/{}-{nonce}", std::process::id()));
    fs::create_dir_all(root.join("assets")).unwrap();
    let root = root.canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let relative = "assets/Sheet.png";
    let sheet = root.join(relative);
    image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 40, 160, 255])).save(&sheet).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 5;
    meta.sprite.slices = (1..=4).map(|id| SpriteSlice { id, name: format!("Swatch {id}"), rect_px: [(id - 1) * 2, 0, 2, 2], pivot: None, border: None }).collect();
    meta.write(&sheet).unwrap();
    state.refresh_assets();
    (Project(root), state, crate::build_editor_app(true), sheet, meta.guid)
}

fn tile(state: &mut EditorState, guid: AssetGuid, name: &str) -> PathBuf {
    let source = TileAsset::new(SpriteKey { guid, slice_id: 1 }, "assets/Sheet.png").create(&state.project_root, &format!("assets/{name}.tile.ron")).unwrap();
    state.refresh_assets();
    inspect_asset(state, source.path.clone());
    state.focus_panel = FocusPanel::Inspector;
    source.path
}

fn command(id: &str, state: &mut EditorState, app: &mut App) { assert!(handle_unity_command(id, state, app, None), "unhandled {id}"); }

fn tree(state: &EditorState, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::tile_inspector_ui::build(&mut tree, state, state.selected_asset.as_deref().unwrap(), width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn rect(tree: &UiTree, id: &str) -> UiRect { crate::controls_ctx::find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }

fn field(id: &str, text: &str, state: &mut EditorState, app: &mut App) {
    command(id, state, app);
    push_text(state, text);
    assert!(input::commit_text(state));
}

fn key(code: KeyCode, modifiers: ModifiersState, state: &mut EditorState, app: &mut App) {
    let mut controls = EditorInputController::default();
    controls.modifiers = modifiers;
    controls.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, state, app, None);
}

fn click(tree: &UiTree, id: &str, state: &mut EditorState, app: &mut App) {
    let r = rect(tree, id);
    let hit = crate::controls_ctx::hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5);
    assert_eq!(hit, id);
    command(&hit, state, app);
}

fn frames(state: &EditorState) -> Vec<(u32, u32)> {
    draft(state).unwrap().asset.animation.as_ref().unwrap().frames.iter().map(|f| (f.sprite_slice_id, f.duration_ticks)).collect()
}

#[test]
fn static_round_trip_keeps_original_bytes_and_history_is_asset_local() {
    let (_project, mut state, mut app, _, guid) = editor();
    let old = tile(&mut state, guid, "LegacyStone");
    let other = tile(&mut state, guid, "Other");
    let mut original = b"// legacy authoring\r\n".to_vec();
    original.extend(fs::read(&old).unwrap());
    fs::write(&old, &original).unwrap();
    let meta = fs::read(AssetMeta::sidecar_path(&old)).unwrap();
    inspect_asset(&mut state, old.clone());
    state.focus_panel = FocusPanel::Inspector;
    let undo = app.world.resource::<me_scene::TransactionLog>().undo_len();
    command("TileAnimAttachBtn", &mut state, &mut app);
    command("TileAnimRemoveBtn", &mut state, &mut app);
    command("TileAssetApplyBtn", &mut state, &mut app);
    assert_eq!(fs::read(&old).unwrap(), original);
    command("TileAnimAttachBtn", &mut state, &mut app);
    command("TileAssetApplyBtn", &mut state, &mut app);
    command("TileAnimRemoveBtn", &mut state, &mut app);
    command("TileAssetApplyBtn", &mut state, &mut app);
    assert_eq!(fs::read(&old).unwrap(), original);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&old)).unwrap(), meta);
    key(KeyCode::KeyZ, ModifiersState::CONTROL, &mut state, &mut app);
    assert!(TileAsset::load(&old).unwrap().animation.is_some());
    key(KeyCode::KeyY, ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(fs::read(&old).unwrap(), original);
    command("TileAnimAttachBtn", &mut state, &mut app);
    inspect_asset(&mut state, other);
    assert!(!draft(&state).unwrap().dirty());
    inspect_asset(&mut state, old);
    assert!(draft(&state).unwrap().dirty());
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), undo);
    assert!(!state.scene_dirty);
    for step in 0..70 { modify(&mut state, |asset| asset.tint[0] = step as f32 / 70.0); }
    assert_eq!(draft(&state).unwrap().undo.len(), 64);
}

#[test]
fn frames_reorder_batch_scrub_and_missing_slice_recovery() {
    let (_project, mut state, mut app, sheet, guid) = editor();
    tile(&mut state, guid, "Animated");
    command("TileAnimAttachBtn", &mut state, &mut app);
    command("TileFrameDel_0", &mut state, &mut app);
    assert_eq!(frames(&state), [(1, 15)]);
    let layout = tree(&state, 200.0, 1400.0);
    let zone = rect(&layout, "TileFrameDropZone");
    let point = [zone.x + 8.0, zone.y + 8.0];
    input::drag_hover(&mut state, Some(&layout), point, Some(&sheet));
    assert!(state.tile_asset_draft.drop_hot);
    assert!(input::drop_asset(&mut state, &layout, point, &sheet, None));
    assert_eq!(frames(&state).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 1, 2, 3, 4]);
    let layout = tree(&state, 200.0, 1400.0);
    let grip = rect(&layout, "TileFrameGrip_0");
    let target = rect(&layout, "TileFrameRow_3");
    assert!(input::press(&mut state, "TileFrameGrip_0", grip, grip.x));
    assert!(input::motion(&mut state, Some(&layout), [target.x + 4.0, target.y + target.height - 2.0]));
    let insert = tree(&state, 200.0, 1400.0);
    assert_eq!(rect(&insert, "TileFrameInsertLine").height, 2.0);
    assert!(input::release(&mut state));
    assert_eq!(frames(&state).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 2, 3, 1, 4]);
    field("TileFrameBatchDurationInput", "10", &mut state, &mut app);
    command("TileFrameBatchApplyBtn", &mut state, &mut app);
    field("TileFrameTicks_0", "0", &mut state, &mut app);
    assert!(frames(&state).iter().all(|f| f.1 == 10));
    let scrub = rect(&layout, "TileScrub_TileFrameTicks_0");
    assert!(input::press(&mut state, "TileScrub_TileFrameTicks_0", scrub, scrub.x));
    for delta in [7.0, 15.0, 20.0] { input::motion(&mut state, None, [scrub.x + delta, 0.0]); }
    assert!(input::release(&mut state));
    assert_eq!(frames(&state)[0].1, 30);
    key(KeyCode::KeyZ, ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(frames(&state)[0].1, 10);
    key(KeyCode::KeyY, ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(frames(&state)[0].1, 30);
    input::press(&mut state, "TileScrub_TileFrameTicks_0", scrub, scrub.x);
    input::motion(&mut state, None, [scrub.x + 20.0, 0.0]);
    key(KeyCode::Escape, ModifiersState::empty(), &mut state, &mut app);
    assert_eq!(frames(&state)[0].1, 30);
    let mut meta = AssetMeta::read(&sheet, "", ImporterKind::Sprite).unwrap();
    meta.sprite.slices.retain(|slice| slice.id != 3);
    meta.write(&sheet).unwrap();
    state.refresh_assets();
    let layout = tree(&state, 200.0, 1400.0);
    let recovery = rect(&layout, "TileFrameUseBase_2");
    assert!(recovery.width >= 176.0);
    click(&layout, "TileFrameUseBase_2", &mut state, &mut app);
    assert_eq!(frames(&state)[2].0, 1);
    let layout = tree(&state, 200.0, 1400.0);
    let zone = rect(&layout, "TileFrameDropZone");
    let drop = [zone.x + 8.0, zone.y + 8.0];
    for _ in 0..20 { assert!(input::drop_asset(&mut state, &layout, drop, &sheet, None)); }
    assert_eq!(frames(&state).len(), 64);
    assert_eq!(state.status_message, "Frame count capped at 64");
}

#[test]
fn preview_controls_are_centered_and_probe_uses_shared_phase() {
    let (_project, mut state, mut app, _, guid) = editor();
    tile(&mut state, guid, "Wave");
    modify(&mut state, |asset| {
        let mut a = TileAnimation::from_base_slice(1);
        a.phase_mode = TilePhaseMode::SpatialLinear { step_ticks_x: 5, step_ticks_y: 10 };
        a.frames = (1..=4).map(|sprite_slice_id| TileAnimationFrame { sprite_slice_id, duration_ticks: 10, ..Default::default() }).collect();
        asset.animation = Some(a);
    });
    field("TilePreviewProbeX", "-17", &mut state, &mut app);
    field("TilePreviewProbeY", "-1", &mut state, &mut app);
    let layout = tree(&state, 200.0, 1400.0);
    let ids = ["TilePreviewFirstBtn", "TilePreviewPrevFrameBtn", "TilePreviewPlayBtn", "TilePreviewNextFrameBtn", "TilePreviewLastBtn"];
    let first = rect(&layout, ids[0]);
    let last = rect(&layout, ids[4]);
    assert_eq!(last.x + last.width - first.x, 156.0);
    assert_eq!(first.x, 22.0);
    for id in ids {
        let r = rect(&layout, id);
        assert_eq!([r.width, r.height], [28.0, 24.0]);
        assert_eq!(crate::controls_ctx::hover_name(&layout, r.x + 14.0, r.y + 12.0), id);
    }
    let grip = rect(&layout, "TileFrameGrip_0");
    let ticks = rect(&layout, "TileFrameTicks_0");
    let del = rect(&layout, "TileFrameDel_0");
    assert!(ticks.y > grip.y && del.x + del.width <= 194.0);
    assert_eq!(ticks.width, 62.0);
    let wide = tree(&state, 260.0, 1400.0);
    let picture = rect(&wide, "TileAnimPreviewBox::sprite");
    let wide_transport = rect(&wide, "TilePreviewLastBtn");
    assert_eq!(picture.width, 112.0);
    assert!(wide_transport.x >= picture.x + picture.width && wide_transport.x + wide_transport.width <= 254.0);
    assert!(layout.iter().any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains("φ = 25") && text.contains("Frame #2"))));
    let (sprite, tint) = preview::sprite(&state).unwrap();
    assert_eq!(sprite.slice_id, 3);
    assert_eq!(tint, [1.0; 4]);
    let tick = |state: &EditorState| {
        let d = draft(state).unwrap();
        let a = d.asset.animation.as_ref().unwrap();
        d.preview.tick(a, &TileAnimationSampler::new(a).unwrap())
    };
    assert_eq!(tick(&state), 0);
    click(&layout, ids[2], &mut state, &mut app);
    let d = draft(&state).unwrap();
    let a = d.asset.animation.as_ref().unwrap();
    assert!(d.preview.playing(a, &TileAnimationSampler::new(a).unwrap()));
    click(&layout, ids[0], &mut state, &mut app);
    click(&layout, ids[3], &mut state, &mut app);
    assert_eq!(tick(&state), 5);
    state.canvas_pick_modifiers[0] = true;
    click(&layout, ids[1], &mut state, &mut app);
    assert_eq!(tick(&state), 4);
    state.canvas_pick_modifiers[0] = false;
    click(&layout, ids[4], &mut state, &mut app);
    assert_eq!(tick(&state), 39);
    click(&layout, ids[0], &mut state, &mut app);
    assert_eq!(tick(&state), 0);
    assert!(input::slider("Slider_TilePreviewTick", 0.5, &mut state));
    assert_eq!(tick(&state), 20);
    state.is_playing = true;
    command("TileAnimRemoveBtn", &mut state, &mut app);
    assert!(draft(&state).unwrap().asset.animation.is_some());
}

#[test]
fn creation_commands_group_slices_and_refuse_overwrite() {
    let (_project, mut state, mut app, sheet, _) = editor();
    let make = |entry, name, state: &mut EditorState, app: &mut App| {
        command(entry, state, app);
        assert!(creation::active(state));
        push_text(state, name);
        command("TileCreateConfirm", state, app);
        state.selected_asset.clone().unwrap()
    };
    let menu = make("AssetCreate_AnimatedTile", "Menu", &mut state, &mut app);
    assert_eq!(TileAsset::load(&menu).unwrap().animation.unwrap().frames.len(), 1);
    inspect_asset(&mut state, sheet.clone());
    let project = make("AssetCreateAnimTileBtn", "Project", &mut state, &mut app);
    assert_eq!(TileAsset::load(&project).unwrap().animation.unwrap().frames.len(), 4);
    inspect_asset(&mut state, sheet.clone());
    let original = fs::read(&project).unwrap();
    let sidecar = fs::read(AssetMeta::sidecar_path(&project)).unwrap();
    command("AssetCreateAnimTileBtn", &mut state, &mut app);
    push_text(&mut state, "Project");
    command("TileCreateConfirm", &mut state, &mut app);
    assert!(creation::active(&state));
    assert_eq!(fs::read(&project).unwrap(), original);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&project)).unwrap(), sidecar);
    command("TileCreateCancel", &mut state, &mut app);
    command("SpriteEditorOpenBtn", &mut state, &mut app);
    state.canvas_pick_modifiers[0] = true;
    assert!(crate::sprite_slice_editor::handle_command("SpriteSliceSelect_3", &mut state, &mut app));
    let slice = make("SpriteSliceCreateAnimTileBtn", "Slices", &mut state, &mut app);
    let asset = TileAsset::load(&slice).unwrap();
    assert_eq!(asset.sprite_slice_id, 1);
    assert_eq!(asset.animation.unwrap().frames.iter().map(|f| f.sprite_slice_id).collect::<Vec<_>>(), [1, 3]);
}

#[path = "tile_inspector_menu_review_tests.rs"]
mod tile_inspector_menu_review_tests;
