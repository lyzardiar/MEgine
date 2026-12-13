use super::*;
use me_ecs::LocalTransform;
use me_scene::TransactionLog;
use std::path::{Path, PathBuf};

fn run(state: &mut EditorState, app: &mut App, name: &str) {
    assert!(crate::control_actions::handle_unity_command(name, state, app, None), "{name}");
}

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

#[test]
fn mask_source_pages_restore_first_rows_and_bind_only_visible_slice() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let root = repo.join("tmp/docs-artifacts/editor-wave2/mask-source-tests")
        .join(format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let _project = Project(root.clone());
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let original = repo.join("assets/tilemap-rule-tile/Textures/RuleSwatches.png");
    let image = assets.join("Rows.png");
    std::fs::copy(&original, &image).unwrap();
    let mut meta = crate::canvas_preview::asset_meta(&original).unwrap();
    let prototype = meta.sprite.slices[0].clone();
    meta.sprite.slices = (1..=18).map(|id| me_asset::SpriteSlice { id, name: format!("Slice {id:02}"), ..prototype.clone() }).collect();
    meta.sprite.next_slice_id = 19;
    meta.write(&image).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root, assets);
    state.refresh_assets();
    let owner = app.world.spawn((LocalTransform::IDENTITY, SpriteMask2D::default())).id();
    state.select_entity(Some(owner), &app);
    let index = state.asset_index.iter().position(|entry| entry.path == image).unwrap();
    let last = format!("CanvasPick_{SOURCE}_{index}-18");
    let visible = |state: &EditorState| -> Vec<String> {
        picker_entries(state, SOURCE).unwrap().into_iter().filter_map(|row| match row {
            MenuEntry::Item { id, enabled: true, .. } => Some(id), _ => None,
        }).collect()
    };
    let depth = app.world.resource::<TransactionLog>().undo_len();
    run(&mut state, &mut app, SOURCE);
    let first = visible(&state);
    assert!(first.contains(&"CanvasPickerNext".into()) && !first.contains(&last));
    run(&mut state, &mut app, "CanvasPickerNext");
    let second = visible(&state);
    assert!(second.contains(&last) && second.contains(&format!("CanvasPick_{SOURCE}_none")));
    assert!(!second.contains(&"CanvasPickerNext".into()));
    run(&mut state, &mut app, "CanvasPickerPrevious");
    assert_eq!(visible(&state), first);
    run(&mut state, &mut app, &last);
    assert_eq!(app.world.get::<SpriteMask2D>(owner), Some(&SpriteMask2D::default()));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
    assert_eq!(state.canvas_picker.as_deref(), Some(SOURCE));
    run(&mut state, &mut app, "CanvasPickerNext");
    run(&mut state, &mut app, &last);
    let mask = app.world.get::<SpriteMask2D>(owner).unwrap();
    assert_eq!(mask.sprite_guid, Some(meta.guid));
    assert_eq!(mask.sprite_path, "assets/Rows.png");
    assert_eq!(mask.sprite_slice_id, 18);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Bind Sprite Mask Source"));
    assert_eq!(app.world.get::<SpriteMask2D>(owner), Some(&SpriteMask2D::default()));
}

#[test]
fn mask_remove_keeps_stale_and_locked_targets_then_restores_source_and_range_on_undo() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let mut original = SpriteMask2D { range_enabled: true, sprite_slice_id: 7,
        sprite_path: "assets/Mask.png".into(), sprite_guid: Some(me_base::AssetGuid::from_hash(b"mask-source")), ..Default::default() };
    original.lower.order_in_layer = -9;
    original.upper.order_in_layer = 12;
    let a = app.world.spawn((LocalTransform::IDENTITY, original.clone())).id();
    let b = app.world.spawn((LocalTransform::IDENTITY, SpriteMask2D::default())).id();
    let depth = app.world.resource::<TransactionLog>().undo_len();
    state.select_entity(Some(a), &app);
    run(&mut state, &mut app, MENU);
    state.select_entity(Some(b), &app);
    run(&mut state, &mut app, REMOVE);
    assert_eq!(app.world.get::<SpriteMask2D>(b), Some(&SpriteMask2D::default()));
    state.select_entity(Some(a), &app);
    run(&mut state, &mut app, MENU);
    state.locked_entities.insert(a.to_bits());
    run(&mut state, &mut app, REMOVE);
    assert_eq!(app.world.get::<SpriteMask2D>(a), Some(&original));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
    state.locked_entities.remove(&a.to_bits());
    run(&mut state, &mut app, MENU);
    run(&mut state, &mut app, REMOVE);
    assert!(app.world.get::<SpriteMask2D>(a).is_none());
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Remove Sprite Mask"));
    assert_eq!(app.world.get::<SpriteMask2D>(a), Some(&original));
}
