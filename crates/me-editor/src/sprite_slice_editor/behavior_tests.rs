use super::*;
use crate::controls::EditorInputController;
use crate::state::{EditorState, FocusPanel};
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
use me_ui::UiTree;
use std::{fs, path::{Path, PathBuf}};
use winit::event::{ElementState, MouseButton};

fn fixture(slices: Vec<SpriteSlice>) -> (me_project::StagingDir, EditorState, me_app::App, PathBuf, AssetMeta) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("Sheet.png");
    image::RgbaImage::new(64, 64).save(&path).unwrap();
    let mut meta = AssetMeta::for_path("assets/Sheet.png", ImporterKind::Sprite);
    if !slices.is_empty() {
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.next_slice_id = slices.iter().map(|s| s.id).max().unwrap() + 1;
        meta.sprite.slices = slices;
    }
    meta.write(&path).unwrap();
    let mut state = EditorState::for_project(stage.path().into(), assets);
    state.focus_panel = FocusPanel::SpriteEditor;
    state.selected_asset = Some(path.clone());
    crate::sprite_importer::inspect(&mut state, &path);
    crate::sprite_importer::open_editor(&mut state, &path, 0);
    (stage, state, crate::build_editor_app(true), path, meta)
}

fn sprite_editor_tree(state: &EditorState, app: &me_app::App) -> (UiTree, me_ui::UiRect) {
    let mut tree = UiTree::new();
    let root = build(&mut tree, app, state, 960.0, 680.0);
    tree.set_root(root);
    tree.compute_layout(960.0, 680.0);
    let canvas = crate::workspace::find_rect(&tree, "SpriteSliceCanvas").expect("Sprite Editor canvas");
    (tree, canvas)
}

fn panel_slice() -> SpriteSlice {
    SpriteSlice { id: 7, name: "Panel".into(), rect_px: [8, 8, 32, 28], pivot: None, border: None }
}

fn capture(
    input: &mut EditorInputController, state: &mut EditorState, app: &mut me_app::App,
    button: MouseButton, from: [f32; 2], to: [f32; 2],
) -> UiTree {
    let (tree, canvas) = sprite_editor_tree(state, app);
    let transform = state.sprite_import.as_ref().unwrap().preview_transform(canvas);
    let [x, y] = transform.to_canvas(from);
    input.handle_cursor_moved(x, y, Some(&tree), state, app);
    input.handle_mouse_button(button, ElementState::Pressed, &tree, state, app, None);
    assert!(input.active_drag.is_some(), "no capture at {from:?}");
    let [x, y] = transform.to_canvas(to);
    input.handle_cursor_moved(x, y, Some(&tree), state, app);
    tree
}

fn drag_slice(
    input: &mut EditorInputController, state: &mut EditorState, app: &mut me_app::App,
    from: [f32; 2], to: [f32; 2],
) {
    let tree = capture(input, state, app, MouseButton::Left, from, to);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, state, app, None);
    assert!(input.active_drag.is_none());
}

#[test]
fn slice_move_corner_edge_clamp_undo_apply_and_reopen() {
    let (_stage, mut state, mut app, path, meta) = fixture(vec![panel_slice()]);
    let before = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    let mut input = EditorInputController::default();
    assert!(handle_command("SpriteSliceOneToOneBtn", &mut state, &mut app));
    for (step, (from, to, expected)) in [
        ([16., 16.], [22., 20.], [14, 12, 32, 28]),
        ([46., 40.], [80., 46.], [14, 12, 50, 34]),
        ([14., 29.], [10., 0.], [10, 12, 54, 34]),
        ([20., 20.], [-10., 80.], [0, 30, 54, 34]),
        // Grab the corner two pixels outside the source and move by (+5, +2).
        ([-2., 28.], [3., 30.], [5, 32, 49, 32]),
    ].into_iter().enumerate() {
        drag_slice(&mut input, &mut state, &mut app, from, to);
        let draft = state.sprite_import.as_ref().unwrap();
        assert_eq!(draft.settings.slices[0].rect_px, expected);
        assert_eq!(draft.undo.len(), step + 1);
        assert!(draft.can_apply());
    }
    assert!(handle_command("SpriteSliceUndoBtn", &mut state, &mut app));
    assert_eq!(state.sprite_import.as_ref().unwrap().settings.slices[0].rect_px, [0, 30, 54, 34]);
    assert!(handle_command("SpriteSliceRedoBtn", &mut state, &mut app));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
    assert!(handle_command("SpriteEditorApplyBtn", &mut state, &mut app));
    assert!(!state.sprite_import.as_ref().unwrap().dirty());
    assert!(handle_command("SpriteEditorCancelBtn", &mut state, &mut app));
    assert!(state.sprite_import.is_none());
    crate::sprite_importer::open_editor(&mut state, &path, 7);
    let draft = state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.original_meta().unwrap().guid, meta.guid);
    assert_eq!(draft.selected_slice, 7);
    assert_eq!(draft.settings.slices, [SpriteSlice { rect_px: [5, 32, 49, 32], ..panel_slice() }]);
    assert!(draft.undo.is_empty() && !draft.dirty());
}

#[test]
fn slice_zero_borders_grab_offsets_and_invalid_resize_preserve_geometry() {
    let (_stage, mut state, mut app, path, _) = fixture(vec![panel_slice()]);
    let mut input = EditorInputController::default();
    assert!(handle_command("SpriteSliceOneToOneBtn", &mut state, &mut app));
    // Tangential motion must keep the inherited border and leave history alone.
    drag_slice(&mut input, &mut state, &mut app, [10., 16.], [10., 20.]);
    let draft = state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.settings.slices[0].border, None);
    assert!(draft.undo.is_empty() && !draft.dirty());
    for (from, to, expected) in [
        ([40., 16.], [34., 16.], [0., 0., 6., 0.]),
        ([16., 36.], [16., 32.], [0., 4., 6., 0.]),
        ([10., 16.], [13., 16.], [3., 4., 6., 0.]),
        ([16., 9.], [16., 14.], [3., 4., 6., 5.]),
        ([11., 16.], [80., 16.], [26., 4., 6., 5.]),
    ] {
        drag_slice(&mut input, &mut state, &mut app, from, to);
        assert_eq!(state.sprite_import.as_ref().unwrap().settings.slices[0].border, Some(expected));
    }
    drag_slice(&mut input, &mut state, &mut app, [40., 36.], [9., 9.]);
    let draft = state.sprite_import.as_ref().unwrap();
    assert!(draft.error.as_deref().unwrap().contains("Border"));
    assert_eq!(draft.undo.len(), 5);
    assert_eq!(draft.settings.slices[0].rect_px, panel_slice().rect_px);
    assert!(handle_command("SpriteSliceUndoBtn", &mut state, &mut app));
    assert!(apply_checked(&mut state, &mut app, &path));
    let saved = AssetMeta::read(&path, "assets/Sheet.png", ImporterKind::Sprite).unwrap();
    assert_eq!(saved.sprite.slices[0].border, Some([3., 4., 6., 5.]));
}

#[test]
fn slice_reload_and_history_invalidate_capture_and_apply_guards_external_edits() {
    let (_stage, mut state, mut app, path, mut meta) = fixture(vec![panel_slice()]);
    let mut input = EditorInputController::default();
    let tree = capture(&mut input, &mut state, &mut app, MouseButton::Left, [16., 16.], [20., 18.]);
    meta.sprite.slices[0].rect_px = [10, 8, 32, 28];
    meta.write(&path).unwrap();
    crate::sprite_importer::revert(&mut state);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    let draft = state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.settings, meta.sprite);
    assert!(draft.undo.is_empty() && !draft.dirty());

    drag_slice(&mut input, &mut state, &mut app, [16., 16.], [20., 18.]);
    let tree = capture(&mut input, &mut state, &mut app, MouseButton::Left, [20., 18.], [30., 24.]);
    assert!(handle_command("SpriteSliceUndoBtn", &mut state, &mut app));
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(state.sprite_import.as_ref().unwrap().settings, meta.sprite);
    assert!(handle_command("SpriteSliceRedoBtn", &mut state, &mut app));
    meta.sprite.slices[0].name = "External".into();
    meta.write(&path).unwrap();
    let external = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    assert!(!apply_checked(&mut state, &mut app, &path));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), external);
    let draft = state.sprite_import.as_ref().unwrap();
    assert!(draft.dirty() && draft.diagnostics().any(|err| err.contains("changed on disk")));
    assert_eq!(draft.settings.slices[0].rect_px, [14, 10, 32, 28]);
}

#[test]
fn slice_wheel_anchor_pan_and_focus_loss_do_not_leak_edits() {
    use winit::event::MouseScrollDelta;
    let (_stage, mut state, mut app, _path, meta) = fixture(vec![panel_slice()]);
    let mut input = EditorInputController::default();
    assert!(handle_command("SpriteSliceOneToOneBtn", &mut state, &mut app));
    let tree = capture(&mut input, &mut state, &mut app, MouseButton::Middle, [16., 16.], [20., 23.]);
    assert_eq!(state.sprite_import.as_ref().unwrap().preview.pan_px, [4., 7.]);
    input.handle_mouse_button(MouseButton::Middle, ElementState::Released, &tree, &mut state, &mut app, None);
    assert!(input.active_drag.is_none());
    let tree = capture(&mut input, &mut state, &mut app, MouseButton::Middle, [17., 24.], [10., 30.]);
    assert_eq!(state.sprite_import.as_ref().unwrap().preview.pan_px, [-3., 13.]);
    input.handle_window_focus_lost(&mut state, &mut app);
    assert!(input.active_drag.is_none());
    input.handle_mouse_button(MouseButton::Middle, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(state.sprite_import.as_ref().unwrap().preview.pan_px, [4., 7.]);

    let (tree, canvas) = sprite_editor_tree(&state, &app);
    let anchor = [16., 16.];
    let [x, y] = state.sprite_import.as_ref().unwrap().preview_transform(canvas).to_canvas(anchor);
    input.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
    input.handle_wheel(MouseScrollDelta::LineDelta(0., 4.), Some(&tree), &mut state, &mut app);
    let zoom = state.sprite_import.as_ref().unwrap().preview_transform(canvas);
    let [ax, ay] = zoom.to_canvas(anchor);
    assert!((ax - x).hypot(ay - y) < 0.002);
    assert!(zoom.to_canvas([17., 16.])[0] - ax > 1.);
    let tree = capture(&mut input, &mut state, &mut app, MouseButton::Left, anchor, [20., 23.]);
    input.handle_wheel(MouseScrollDelta::LineDelta(0., 2.), Some(&tree), &mut state, &mut app);
    input.handle_window_focus_lost(&mut state, &mut app);
    assert!(input.active_drag.is_none());
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    let draft = state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.preview_transform(canvas).to_canvas(anchor), [ax, ay]);
    assert_eq!(draft.settings, meta.sprite);
    assert!(draft.undo.is_empty() && !draft.dirty());
    drag_slice(&mut input, &mut state, &mut app, anchor, [20., 23.]);
    assert_eq!(state.sprite_import.as_ref().unwrap().settings.slices[0].rect_px, [12, 15, 32, 28]);
}

#[test]
fn slice_grid_preview_cannot_drag_hidden_slices() {
    let (_stage, mut state, mut app, _path, meta) = fixture(vec![panel_slice()]);
    let mut input = EditorInputController::default();
    let (_, old_canvas) = sprite_editor_tree(&state, &app);
    let old_transform = state.sprite_import.as_ref().unwrap().preview_transform(old_canvas);
    let old_drag = begin_drag(&mut state, old_canvas, old_transform.to_canvas([16., 16.]), 1.0).unwrap();
    assert!(handle_command("SpriteSliceGridBtn", &mut state, &mut app));
    let (tree, canvas) = sprite_editor_tree(&state, &app);
    let transform = state.sprite_import.as_ref().unwrap().preview_transform(canvas);
    for (action, source) in [(ElementState::Pressed, [16., 16.]), (ElementState::Released, [20., 23.])] {
        let [x, y] = transform.to_canvas(source);
        input.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, action, &tree, &mut state, &mut app, None);
        assert!(input.active_drag.is_none());
    }
    assert!(handle_command("SpriteSliceCancelGridBtn", &mut state, &mut app));
    finish_drag(&mut state, old_drag, old_transform.to_canvas([20., 23.]));
    let draft = state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.settings, meta.sprite);
    assert!(draft.undo.is_empty() && !draft.dirty());
}

#[test]
fn sprite_slice_canvas_pointer_drag_creates_and_history_restores_geometry() {
    let (_stage, mut state, mut app, _path, _) = fixture(Vec::new());
    assert!(handle_command("SpriteSliceCreateBtn", &mut state, &mut app));
    assert!(handle_command("SpriteSliceOneToOneBtn", &mut state, &mut app));
    let (tree, canvas) = sprite_editor_tree(&state, &app);
    let transform = state.sprite_import.as_ref().unwrap().preview_transform(canvas);
    let start = transform.to_canvas([10.0, 12.0]);
    let end = transform.to_canvas([23.0, 21.0]);
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    assert!(input.active_drag.is_some(), "the SpriteSliceCanvas press must capture a drag");
    input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    let draft = state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.settings.slices.len(), 1);
    assert_eq!(draft.settings.slices[0].rect_px, [10, 12, 13, 9]);
    assert!(draft.dirty());
    assert!(handle_command("SpriteSliceUndoBtn", &mut state, &mut app));
    assert!(state.sprite_import.as_ref().unwrap().settings.slices.is_empty());
    assert!(handle_command("SpriteSliceRedoBtn", &mut state, &mut app));
    assert_eq!(state.sprite_import.as_ref().unwrap().settings.slices[0].rect_px, [10, 12, 13, 9]);
}

#[test]
fn deleting_scene_used_slice_requires_confirmation_before_publishing_sidecar() {
    let slices = vec![
        SpriteSlice { id: 7, name: "Used".into(), rect_px: [0, 0, 16, 16], pivot: None, border: None },
        SpriteSlice { id: 8, name: "Keep".into(), rect_px: [16, 0, 16, 16], pivot: None, border: None },
    ];
    let (_stage, mut state, mut app, path, meta) = fixture(slices);
    let entity = app.world.spawn((
        me_scene::SceneName("Player portrait".into()),
        me_render::SpriteRenderer { sprite_guid: Some(meta.guid), sprite_path: "assets/Sheet.png".into(), sprite_slice_id: 7, ..Default::default() },
    )).id();
    crate::sprite_importer::open_editor(&mut state, &path, 7);
    let before = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    assert!(handle_command("SpriteSliceDeleteBtn", &mut state, &mut app));
    assert!(state.sprite_import.as_ref().unwrap().can_apply());
    assert!(!apply_checked(&mut state, &mut app, &path));
    removal::wait(&mut state, &mut app);
    let warning = state.sprite_import.as_ref().unwrap().error.as_deref().unwrap();
    assert!(warning.contains("Player portrait (#7)"), "unexpected warning: {warning}");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
    assert_eq!(app.world.get::<me_render::SpriteRenderer>(entity).unwrap().sprite_slice_id, 7);
    // New dependencies need a fresh confirmation, even for unnamed legacy
    // controls. A different GUID at the same path must not claim this sheet.
    app.world.spawn(me_scene::UiImage {
        sprite_path: "assets\\Sheet.png".into(), sprite_slice_id: 7, ..Default::default()
    });
    app.world.spawn((me_scene::SceneName("Different sheet".into()), me_scene::UiImage {
        sprite_guid: Some(me_base::AssetGuid::from_hash(b"different")), sprite_path: "assets/Sheet.png".into(),
        sprite_slice_id: 7, ..Default::default()
    }));
    assert!(!apply_checked(&mut state, &mut app, &path));
    removal::wait(&mut state, &mut app);
    let warning = state.sprite_import.as_ref().unwrap().error.as_deref().unwrap();
    assert!(warning.contains("UI Image (#7)") && !warning.contains("Different sheet"), "{warning}");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
    assert!(!apply_checked(&mut state, &mut app, &path));
    removal::wait(&mut state, &mut app);
    let saved = AssetMeta::read(&path, "assets/Sheet.png", ImporterKind::Sprite).unwrap();
    assert_eq!(saved.sprite.slices.iter().map(|slice| slice.id).collect::<Vec<_>>(), [8]);
    assert_eq!(app.world.get::<me_render::SpriteRenderer>(entity).unwrap().sprite_slice_id, 7);
}

fn protected_sheet() -> (me_project::StagingDir, EditorState, me_app::App, PathBuf, AssetMeta) {
    fixture(vec![
        panel_slice(),
        SpriteSlice { id: 8, name: "Other".into(), rect_px: [40, 0, 16, 16], pivot: None, border: None },
    ])
}

fn saved_owner(slice: u32) -> String {
    let schema = me_scene::SCENE_SCHEMA_VERSION;
    format!(r#"(schema_version:{schema}, name:"Room", entities:[(
        stable_id:1, name:"Door", tag:"", parent_id:None,
        translation:(0.,0.,0.), rotation:(0.,0.,0.,1.), scale:(1.,1.,1.),
        sprite:Some((sprite_path:"./assets\\Sheet.png", sprite_slice_id:{slice})),
    )])"#)
}

fn checked_apply(state: &mut EditorState, app: &mut App, path: &Path) {
    assert!(!apply_checked(state, app, path));
    assert!(state.sprite_import.as_ref().unwrap().diagnostics().any(|s| s.contains("Checking saved")));
    assert!(!apply_checked(state, app, path), "a second click cannot accept an unread result");
    removal::wait(state, app);
}

#[test]
fn slice_removal_rechecks_saved_scene_prefab_atlas_animation_and_tile_before_confirming() {
    let (_stage, mut state, mut app, path, meta) = protected_sheet();
    let root = state.assets_root.clone();
    let guid = ron::to_string(&meta.guid).unwrap();
    let before = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    fs::write(root.join("Other.mscene.ron"), saved_owner(7)).unwrap();
    fs::write(root.join("Door.prefab.ron"), saved_owner(7)).unwrap();
    fs::write(root.join("UI.spriteatlas.ron"), format!(r#"(entries:[
        Sprite(guid:{guid},path:"assets/Old.png",slice_id:8),
        Sprite(guid:{guid},path:"assets/Old.png",slice_id:7),
    ])"#)).unwrap();
    fs::write(root.join("Blink.anim2d.ron"), format!(r#"(version:1,name:"Blink",ticks_per_second:60,duration_ticks:8,
        wrap_mode:Loop,tracks:[(slot:1,kind:SpriteFrame(keys:[(tick:0,value:(
        sprite_guid:{guid},sprite_path:"assets/Old.png",sprite_slice_id:7))]))],events:[])"#)).unwrap();
    fs::write(root.join("Road.tile.ron"), format!(r#"(version:1,sprite_guid:{guid},sprite_slice_id:7,
        sprite_path:"assets/Old.png",tint:(1.,1.,1.,1.),collision:None)"#)).unwrap();
    handle_command("SpriteSliceDeleteBtn", &mut state, &mut app);
    checked_apply(&mut state, &mut app, &path);
    let warning = state.sprite_import.as_ref().unwrap().error.as_deref().unwrap();
    for owner in ["Other.mscene.ron", "Door.prefab.ron", "UI.spriteatlas.ron", "Blink.anim2d.ron", "Road.tile.ron"] {
        assert!(warning.contains(&format!("{owner} (#7)")), "{warning}");
    }
    assert!(!warning.contains("(#8)"));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);

    // External edits need not have triggered a Project refresh.
    fs::write(root.join("Later.prefab.ron"), saved_owner(7)).unwrap();
    checked_apply(&mut state, &mut app, &path);
    assert!(state.sprite_import.as_ref().unwrap().error.as_ref().unwrap().contains("Later.prefab.ron (#7)"));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
    checked_apply(&mut state, &mut app, &path);
    let saved = AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap();
    assert_eq!(saved.guid, meta.guid);
    assert_eq!(saved.sprite.slices, meta.sprite.slices[1..]);
}

#[test]
fn slice_removal_skips_retained_ids_whole_sheet_and_conflicting_guids() {
    let (_stage, mut state, mut app, path, meta) = protected_sheet();
    let other = ron::to_string(&me_base::AssetGuid::from_hash(b"different")).unwrap();
    let guid = ron::to_string(&meta.guid).unwrap();
    fs::write(state.assets_root.join("Keep.spriteatlas.ron"), format!(r#"(entries:[
        Sprite(guid:{guid},path:"assets/Sheet.png",slice_id:8),
        Sprite(guid:{guid},path:"assets/Sheet.png",slice_id:0),
        Sprite(guid:{other},path:"assets/Sheet.png",slice_id:7),
        Folder(path:"assets"),
    ])"#)).unwrap();
    handle_command("SpriteSliceDeleteBtn", &mut state, &mut app);
    checked_apply(&mut state, &mut app, &path);
    assert_eq!(AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap().sprite.slices, meta.sprite.slices[1..]);
}

#[test]
fn slice_removal_rejects_incomplete_stale_and_external_changes_but_allows_ordinary_edits() {
    let (_stage, mut state, mut app, path, mut meta) = protected_sheet();
    let broken = state.assets_root.join("Broken.prefab.ron");
    fs::write(&broken, "unreadable").unwrap();
    state.numeric_draft = "Renamed".into();
    commit_field(&mut state, "SliceName");
    assert!(apply_checked(&mut state, &mut app, &path));
    let sidecar = AssetMeta::sidecar_path(&path);
    let before = fs::read(&sidecar).unwrap();
    handle_command("SpriteSliceDeleteBtn", &mut state, &mut app);
    checked_apply(&mut state, &mut app, &path);
    assert!(state.sprite_import.as_ref().unwrap().error.as_ref().unwrap().contains("Broken.prefab.ron"));
    fs::remove_file(broken).unwrap();
    assert!(!apply_checked(&mut state, &mut app, &path));
    state.asset_index_revision = state.asset_index_revision.wrapping_add(1);
    removal::wait(&mut state, &mut app);
    assert_eq!(fs::read(&sidecar).unwrap(), before);
    assert!(state.sprite_import.as_ref().unwrap().error.as_ref().unwrap().contains("changed"));
    meta.sprite.pixels_per_unit = 123.0;
    meta.write(&path).unwrap();
    let external = fs::read(&sidecar).unwrap();
    checked_apply(&mut state, &mut app, &path);
    assert!(state.sprite_import.as_ref().unwrap().diagnostics().any(|s| s.contains("changed on disk")));
    assert_eq!(fs::read(&sidecar).unwrap(), external);
}

#[test]
fn slice_removal_importer_mode_change_resumes_modal_only_after_review() {
    use crate::{sprite_draft_leave, state::ActiveModal};
    let (_stage, mut state, mut app, path, _) = protected_sheet();
    let other = state.assets_root.join("Other.png");
    image::RgbaImage::new(8, 8).save(&other).unwrap();
    fs::write(state.assets_root.join("Door.prefab.ron"), saved_owner(8)).unwrap();
    let before = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    assert!(crate::sprite_importer::handle_command("SpriteImportPick_SpriteModePickBtn_0", &mut state, &mut app));
    sprite_draft_leave::reveal_asset(&mut state, other);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    assert!(sprite_draft_leave::command("SpriteDraftApply", &mut state, &mut app, None));
    removal::wait(&mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    assert!(state.sprite_import.as_ref().unwrap().error.as_ref().unwrap().contains("Door.prefab.ron (#8)"));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
    assert!(sprite_draft_leave::command("SpriteDraftApply", &mut state, &mut app, None));
    removal::wait(&mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::None);
    assert_eq!(AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap().sprite.mode, SpriteMode::Single);
}

#[test]
fn slice_removal_grid_history_and_leave_cancel_discard_previous_permission() {
    let (_stage, mut state, mut app, path, _) = protected_sheet();
    fs::write(state.assets_root.join("Door.prefab.ron"), saved_owner(7)).unwrap();
    let before = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    handle_command("SpriteSliceGridBtn", &mut state, &mut app);
    handle_command("SpriteSliceUseGridBtn", &mut state, &mut app);
    checked_apply(&mut state, &mut app, &path);
    assert!(!apply_checked(&mut state, &mut app, &path));
    handle_command("SpriteSliceUndoBtn", &mut state, &mut app);
    handle_command("SpriteSliceRedoBtn", &mut state, &mut app);
    removal::poll(&mut state, &mut app, None);
    checked_apply(&mut state, &mut app, &path);
    assert!(state.sprite_import.as_ref().unwrap().error.as_ref().unwrap().contains("Door.prefab.ron"));
    leave::request(&mut state, Leave::Close);
    handle_command("SpriteLeaveApply", &mut state, &mut app);
    assert!(state.sprite_import.as_ref().unwrap().confirm_removed.busy());
    handle_command("SpriteLeaveStay", &mut state, &mut app);
    removal::poll(&mut state, &mut app, None);
    assert!(!state.sprite_import.as_ref().unwrap().confirm_removed.busy());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
}
