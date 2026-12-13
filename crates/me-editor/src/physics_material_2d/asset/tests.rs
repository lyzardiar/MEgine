use super::*;
use crate::{keyboard::EditorKeyInput, state::FocusPanel};
use me_project::StagingDir;
use me_ui::UiTree;
use std::fs;
use winit::{event::{MouseButton, ElementState}, keyboard::{ModifiersState, KeyCode}};

fn fixture() -> (StagingDir, EditorState, App, PathBuf, PathBuf) {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/pmdraft/tests");
    fs::create_dir_all(&scratch).unwrap();
    let stage = StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let a = assets.join("A.pmat2d.ron");
    let b = assets.join("B.pmat2d.ron");
    for path in [&a, &b] {
        let meta = AssetMeta::for_path(path.file_name().unwrap().to_str().unwrap(), me_asset::ImporterKind::PhysicsMaterial2D);
        meta.write(path).unwrap();
        fs::write(path, pm::encode(&Asset::default()).unwrap()).unwrap();
    }
    let mut state = EditorState::for_project(stage.path().into(), assets);
    let mut app = App::new();
    app.world.insert_resource(me_scene::TransactionLog::new(64));
    state.focus_panel = FocusPanel::Project;
    crate::control_actions::inspect_asset(&mut state, a.clone());
    (stage, state, app, a, b)
}

fn form(state: &EditorState, app: &App, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, width, 1500.0);
    tree.set_root(root);
    tree.compute_layout(width, 1500.0);
    tree
}

fn edit(state: &mut EditorState, app: &mut App, field: usize, value: &str) {
    assert!(command(FIELDS[field], state, app));
    assert!(text(state, value));
}

#[test]
fn draft_clamp_undo_per_guid_and_scene_isolation() {
    let (_stage, mut state, mut app, a, b) = fixture();
    let sidecar = AssetMeta::sidecar_path(&a);
    let metadata = fs::read(&sidecar).unwrap();
    let guid = current(&state).unwrap().guid;
    app.world.spawn(Collider2D { material: Some(guid), ..Default::default() });
    app.world.spawn(TilemapCollider2D { material: Some(guid), ..Default::default() });
    assert_eq!(usage(&app, guid).len(), 2);
    for invalid in ["NaN", "abc", "inf"] {
        edit(&mut state, &mut app, 1, invalid);
        command("PMat2DApplyBtn", &mut state, &mut app);
        assert!(state.pmat_drafts.edit.is_some());
        command("PMat2DRevertBtn", &mut state, &mut app);
        assert_eq!(pm::load(&a).unwrap(), Asset::default());
    }
    edit(&mut state, &mut app, 1, "150");
    command("PMat2DApplyBtn", &mut state, &mut app);
    assert_eq!(pm::load(&a).unwrap().friction, 100.0);
    assert_eq!(app.world.resource::<PhysicsMaterial2DRegistry>().get(guid).unwrap().friction, 100.0);
    edit(&mut state, &mut app, 1, "-0.0");
    command("PMat2DApplyBtn", &mut state, &mut app);
    assert_eq!(pm::load(&a).unwrap().friction.to_bits(), 0);
    crate::control_actions::inspect_asset(&mut state, b.clone());
    command("PMat2DUndoBtn", &mut state, &mut app);
    assert_eq!(pm::load(&b).unwrap(), Asset::default());
    crate::control_actions::inspect_asset(&mut state, a.clone());
    command("PMat2DUndoBtn", &mut state, &mut app);
    assert_eq!(pm::load(&a).unwrap().friction, 100.0);
    command("PMat2DRedoBtn", &mut state, &mut app);
    assert_eq!(pm::load(&a).unwrap().friction, 0.0);
    assert_eq!(fs::read(sidecar).unwrap(), metadata);
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
}

#[test]
fn external_changes_duplicate_identity_and_repair_guard() {
    let (_stage, mut state, mut app, a, b) = fixture();
    state.scene_dirty = true;
    edit(&mut state, &mut app, 0, "Edited");
    let damaged = b"(schema_version:1, friction:0.7, restitution:2.5)";
    fs::write(&a, damaged).unwrap();
    command("PMat2DApplyBtn", &mut state, &mut app);
    assert_eq!(fs::read(&a).unwrap(), damaged);
    command("PMat2DRevertBtn", &mut state, &mut app);
    command("PMat2DRepairAssetBtn", &mut state, &mut app);
    let repaired = pm::load(&a).unwrap();
    assert_eq!((repaired.friction, repaired.restitution), (0.7, 1.0));
    let future = b"(schema_version:9, friction:0.7)";
    fs::write(&a, future).unwrap();
    command("PMat2DRevertBtn", &mut state, &mut app);
    assert!(!form(&state, &app, 200.0).iter().any(|(_, n)| n.name == "PMat2DRepairAssetBtn"));
    command("PMat2DRepairAssetBtn", &mut state, &mut app);
    assert_eq!(fs::read(&a).unwrap(), future);
    fs::write(&a, pm::encode(&repaired).unwrap()).unwrap();
    command("PMat2DRevertBtn", &mut state, &mut app);
    edit(&mut state, &mut app, 0, "Unsafe");
    fs::copy(AssetMeta::sidecar_path(&b), AssetMeta::sidecar_path(&a)).unwrap();
    command("PMat2DApplyBtn", &mut state, &mut app);
    assert_eq!(pm::load(&a).unwrap(), repaired);
    assert!(state.scene_dirty);
}

#[test]
fn slider_release_escape_readonly_and_narrow_hit_targets() {
    let (_stage, mut state, mut app, a, _) = fixture();
    for w in [200.0, 225.0, 352.0] {
        let tree = form(&state, &app, w);
        for id in FIELDS.into_iter().chain(SLIDERS).chain(["PMat2DResetDefaultsBtn", "PMat2DCopyGuidBtn"]) {
            let r = crate::controls_ctx::find_named_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
            assert!(r.x >= 6.0 && r.x + r.width <= w - 6.0, "{id}");
            assert_eq!(crate::controls_ctx::hover_name(&tree, r.x + r.width * 0.5, r.y + r.height * 0.5), id);
        }
    }
    let tree = form(&state, &app, 200.0);
    let r = crate::controls_ctx::find_named_rect(&tree, SLIDERS[0]).unwrap();
    let at = |fraction: f32| [r.x + r.width * fraction, r.y + r.height * 0.5];
    let guid = current(&state).unwrap().guid;
    for escape in [true, false] {
        assert!(pointer(&tree, at(0.1), MouseButton::Left, ElementState::Pressed, &mut state, &mut app));
        for t in [0.2, 0.5, 0.75] { assert!(motion(&mut state, &mut app, at(t)[0])); }
        assert_eq!(pm::load(&a).unwrap(), Asset::default());
        if escape {
            let input = EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None };
            assert!(key(input, ModifiersState::empty(), &mut state, &mut app));
            assert!(state.pmat_drafts.history.is_empty());
            assert!(app.world.resource::<PhysicsMaterial2DRegistry>().get(guid).is_none());
        } else {
            assert!(pointer(&tree, at(0.75), MouseButton::Left, ElementState::Released, &mut state, &mut app));
        }
    }
    assert_eq!(state.pmat_drafts.history[&guid].undo.len(), 1);
    assert_eq!(pm::load(&a).unwrap().friction, 1.5);
    state.inspector_locked = true;
    command("PMat2DResetDefaultsBtn", &mut state, &mut app);
    state.inspector_locked = false;
    state.is_playing = true;
    command("PMat2DUndoBtn", &mut state, &mut app);
    assert_eq!(pm::load(&a).unwrap().friction, 1.5);
    assert!(form(&state, &app, 200.0).iter().any(|(_, n)| n.name == "PMat2DPlayReadonly"));
}

#[test]
fn preview_priority_matrix() {
    for (i, left) in RULES.iter().enumerate() {
        for (j, right) in RULES.iter().enumerate() {
            let winner = i.max(j);
            assert_eq!(view::combine(0.25, 0.5, *left, *right),
                (RULES[winner], [0.375, 0.25, 0.125, 0.5][winner]));
        }
    }
}
