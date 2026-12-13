use super::super::{apply_id, drop_asset, drop_name};
use super::*;
use crate::{
    control_actions::{click_asset, handle_unity_command},
    state::EditorState,
};
use me_app::App;
use me_ecs::{Entity, LocalTransform, SceneRecordId, WorldTransform};
use me_scene::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, TransactionLog};
use me_ui::UiTree;
use std::{fs, path::PathBuf};

mod mapped;

const FACTORS: &str = r#"{"version":10,"name":"Zero alpha","surface":"transparent","shader":"standard",
    "base_color":[0.0,0.0,0.0,0.0],"metallic":0.3,"roughness":0.6,
    "emissive":[0.2,0.3,0.4],"emissive_strength":0,"normal_texture":""}"#;

fn fixture() -> (me_project::StagingDir, EditorState, App, Entity, PathBuf) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/componentguard/checks");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("Glass.MMAt");
    fs::write(&path, FACTORS).unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), assets);
    let mut app = crate::build_editor_app(true);
    let mesh = MeshRenderer {
        base_color: [0.5, 0.6, 0.7, 1.0],
        emissive: [0.6, 0.5, 0.4],
        mesh_id: 5,
        albedo_tex: 8,
        normal_tex: 9,
        orm_tex: 10,
        emissive_tex: 11,
        uv_offset: [0.4, 0.8],
        enabled: false,
        receive_shadows: false,
        ..Default::default()
    };
    let owner = app
        .world
        .spawn((
            SceneRecordId(1570),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            mesh,
        ))
        .id();
    state.select_entity(Some(owner), &app);
    state.scene_dirty = false;
    (stage, state, app, owner, path)
}

fn mesh(app: &App, entity: Entity) -> MeshRenderer {
    *app.world.get::<MeshRenderer>(entity).unwrap()
}

fn history(app: &App) -> usize {
    app.world.resource::<TransactionLog>().undo_len()
}

#[test]
fn legacy_mmat_open_is_read_only_and_explicit_apply_keeps_maps_and_alpha() {
    let (_stage, mut state, mut app, owner, path) = fixture();
    let before = mesh(&app, owner);
    let n = history(&app);
    click_asset(&mut state, path.clone(), false, true, &mut app, None);
    assert_eq!(state.selected_asset.as_ref(), Some(&path));
    assert_eq!(mesh(&app, owner), before);
    assert_eq!(history(&app), n);
    assert!(!state.scene_dirty);
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 360.0, 500.0);
    tree.set_root(root);
    tree.compute_layout(360.0, 500.0);
    let action = apply_id(&path, owner);
    assert!(crate::workspace::find_rect(&tree, &action).is_some());
    assert!(crate::workspace::find_rect(&tree, "LegacyMaterialScope").is_some());

    assert!(handle_unity_command(&action, &mut state, &mut app, None));
    let after = MeshRenderer {
        base_color: [0.0; 4],
        emissive: [0.0; 3],
        metallic: 0.3,
        roughness: 0.6,
        shading_model: 3,
        double_sided: true,
        transparent: true,
        alpha_cutoff: 0.0,
        ..before
    };
    assert_eq!(mesh(&app, owner), after);
    assert_eq!(history(&app), n + 1);
    assert_eq!(
        state.undo(&mut app).as_deref(),
        Some("Apply Legacy Material Factors")
    );
    assert_eq!(mesh(&app, owner), before);
    assert_eq!(
        state.redo(&mut app).as_deref(),
        Some("Apply Legacy Material Factors")
    );
    assert_eq!(mesh(&app, owner), after);
    assert_eq!(fs::read_to_string(path).unwrap(), FACTORS);
}

#[test]
fn legacy_mmat_rejects_unknown_fields_textures_versions_and_invalid_numbers() {
    let (_stage, mut state, mut app, owner, path) = fixture();
    let original = mesh(&app, owner);
    let n = history(&app);
    let extended = FACTORS.replace(r#""normal_texture":"""#, r#""clearcoat":0.4"#);
    let textured = FACTORS.replace(
        r#""normal_texture":"""#,
        r#""normal_texture":"assets/normal.png""#,
    );
    for (text, error) in [
        (extended, "clearcoat"),
        (textured, "normal_texture"),
        (
            FACTORS.replace("roughness\":0.6", "roughness\":4.6"),
            "roughness",
        ),
        (
            FACTORS.replace("emissive_strength\":0", "emissive_strength\":-1"),
            "Emissive strength",
        ),
        (
            FACTORS.replace("version\":10", "version\":11"),
            "version 11",
        ),
    ] {
        fs::write(&path, &text).unwrap();
        state.open_asset(&path, &mut app, None);
        assert!(
            state.status_message.contains(error),
            "{}",
            state.status_message
        );
        assert!(drop_asset(&mut state, &mut app, &drop_name(owner), &path));
        assert!(
            state.status_message.contains(error),
            "{}",
            state.status_message
        );
        assert_eq!(mesh(&app, owner), original);
        assert_eq!(history(&app), n);
        assert!(!state.scene_dirty);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn legacy_mmat_prefab_override_is_undoable_and_stale_locked_targets_are_rejected() {
    let (_stage, mut state, mut app, owner, path) = fixture();
    let record = me_scene::capture_scene_document(&mut app.world, "Material")
        .entities
        .into_iter()
        .find(|record| record.stable_id == 1570)
        .unwrap();
    let prefab = PrefabAsset {
        schema_version: me_scene::SCENE_SCHEMA_VERSION,
        name: "Material".into(),
        entities: vec![record],
    };
    let source = PrefabSourceRef {
        guid: None,
        path: "assets/Material.prefab.ron".into(),
    };
    let linked =
        me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source, me_base::Vec3::ZERO)
            .unwrap()[0];
    let original = mesh(&app, linked);
    let other = mesh(&app, owner);
    let n = history(&app);

    state.select_entity(Some(linked), &app);
    state.open_asset(&path, &mut app, None);
    let action = apply_id(&path, linked);
    state.locked_entities.insert(linked.to_bits());
    assert!(handle_unity_command(&action, &mut state, &mut app, None));
    state.locked_entities.remove(&linked.to_bits());
    state.is_playing = true;
    assert!(drop_asset(&mut state, &mut app, &drop_name(linked), &path));
    state.is_playing = false;
    state.select_entity(Some(owner), &app);
    assert!(handle_unity_command(&action, &mut state, &mut app, None));
    assert_eq!(history(&app), n);
    assert_eq!(mesh(&app, owner), other);
    assert_eq!(mesh(&app, linked), original);

    state.select_entity(Some(linked), &app);
    state.open_asset(&path, &mut app, None);
    assert!(handle_unity_command(&action, &mut state, &mut app, None));
    let fields = |app: &App| {
        app.world
            .get::<PrefabInstanceNode>(linked)
            .unwrap()
            .overridden_fields
            .clone()
    };
    assert!(fields(&app).contains("mesh.base_color"));
    assert!(!fields(&app).contains("mesh.albedo_tex"));
    let applied = mesh(&app, linked);
    assert_eq!(applied.base_color, [0.0; 4]);
    assert_eq!(mesh(&app, owner), other);
    assert_eq!(history(&app), n + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(mesh(&app, linked), original);
    assert!(fields(&app).is_empty());
    state.redo(&mut app).unwrap();
    assert_eq!(mesh(&app, linked), applied);
    assert!(fields(&app).contains("mesh.base_color"));
}
