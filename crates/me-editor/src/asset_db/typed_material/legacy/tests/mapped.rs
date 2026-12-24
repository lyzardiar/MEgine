use super::*;
use crate::{
    asset_db::typed_material::FACTORS_ONLY,
    controls_ctx::hover_name,
    kit,
    workspace::find_rect,
};
use me_scene::{MeshTextureRef, MeshTextureRefs};
use me_ui::WidgetKind;

const BASALT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/abyssal-garden/Materials/basalt_arch_rock_pbr.mmat"
));

fn inspect_button(state: &EditorState, app: &App, width: f32) -> Option<String> {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, width, 420.0);
    tree.set_root(root);
    tree.compute_layout(width, 420.0);
    let id = tree.iter().find(|(_, n)| n.name.starts_with(FACTORS_ONLY)
        && matches!(&n.kind, WidgetKind::Button { .. }))?.1.name.clone();
    let rect = find_rect(&tree, &id).unwrap();
    assert!(rect.x >= 0.0 && rect.x + rect.width <= width && rect.height >= 25.0);
    assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
    for (name, fragment) in [
        ("LegacyMaterialScope", "source maps"),
        ("LegacyMaterialTargetMaps", "UVs"),
        (format!("{id}::lbl").as_str(), "Factors Only"),
    ] {
        let (_, node) = tree.iter().find(|(_, n)| n.name == name).unwrap();
        let WidgetKind::Label { text, font_size } = &node.kind else { panic!("{name}") };
        assert!(text.contains(fragment));
        assert!(kit::measure(text, *font_size, node.style.font) <= node.computed_rect.width + 0.5);
        if name.starts_with("Legacy") {
            assert!(node.computed_rect.y + node.computed_rect.height <= rect.y);
        }
    }
    Some(id)
}

fn target_maps() -> MeshTextureRefs {
    MeshTextureRefs {
        base: Some(MeshTextureRef {
            path: "assets/own.png".into(),
            guid: Some(me_base::AssetGuid::from_hash(b"own")),
        }),
        normal: Some(MeshTextureRef { path: "assets/own_n.png".into(), guid: None }),
        ..Default::default()
    }
}

#[test]
fn mapped_mmat_explicit_button_keeps_all_maps_uvs_and_refs_across_history() {
    let (_stage, mut state, mut app, owner, path) = fixture();
    fs::write(&path, BASALT).unwrap();
    let refs = target_maps();
    app.world.entity_mut(owner).insert(refs.clone());
    app.world.get_mut::<MeshRenderer>(owner).unwrap().uv_tiling = [2.0, 3.0];
    let before = mesh(&app, owner);
    let n = history(&app);
    click_asset(&mut state, path.clone(), false, true, &mut app, None);
    assert!(handle_unity_command(&apply_id(&path, owner), &mut state, &mut app, None));
    assert!(drop_asset(&mut state, &mut app, &drop_name(owner), &path));
    assert!(drop_asset(&mut state, &mut app, &format!("EntityRow_{}", owner.to_bits()), &path));
    assert_eq!(history(&app), n);
    assert!(!state.scene_dirty);
    assert_eq!(mesh(&app, owner), before);
    let id = inspect_button(&state, &app, 360.0).unwrap();
    assert_eq!(inspect_button(&state, &app, 140.0).as_ref(), Some(&id));
    assert!(handle_unity_command(&id, &mut state, &mut app, None));
    let after = MeshRenderer {
        base_color: [0.24, 0.33, 0.35, 1.0],
        metallic: 0.0, roughness: 0.84, normal_scale: 0.86,
        emissive: [0.0; 3], shading_model: 0,
        transparent: false, double_sided: false, alpha_cutoff: 0.0,
        ..before
    };
    assert_eq!(mesh(&app, owner), after);
    assert_eq!(app.world.get::<MeshTextureRefs>(owner), Some(&refs));
    assert_eq!(history(&app), n + 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Apply Factors Only"));
    assert_eq!(mesh(&app, owner), before);
    assert_eq!(app.world.get::<MeshTextureRefs>(owner), Some(&refs));
    assert_eq!(state.redo(&mut app).as_deref(), Some("Apply Factors Only"));
    assert_eq!(mesh(&app, owner), after);
    assert_eq!(app.world.get::<MeshTextureRefs>(owner), Some(&refs));
    assert_eq!(fs::read_to_string(path).unwrap(), BASALT);
}

#[test]
fn mapped_mmat_rechecks_file_target_locks_and_rejects_invalid_factors() {
    let (_stage, mut state, mut app, owner, path) = fixture();
    fs::write(&path, BASALT).unwrap();
    state.open_asset(&path, &mut app, None);
    let original = mesh(&app, owner);
    let n = history(&app);
    let id = inspect_button(&state, &app, 220.0).unwrap();
    fs::write(&path, BASALT.replace("0.84", "0.34")).unwrap();
    assert!(handle_unity_command(&id, &mut state, &mut app, None));
    let updated = inspect_button(&state, &app, 220.0).unwrap();
    assert_ne!(updated, id);
    assert!(handle_unity_command(&id, &mut state, &mut app, None));
    state.locked_entities.insert(owner.to_bits());
    assert!(inspect_button(&state, &app, 220.0).is_none());
    assert!(handle_unity_command(&updated, &mut state, &mut app, None));
    state.locked_entities.remove(&owner.to_bits());
    let id = inspect_button(&state, &app, 220.0).unwrap();
    state.is_playing = true;
    assert!(handle_unity_command(&id, &mut state, &mut app, None));
    state.is_playing = false;
    let other = app.world.spawn((LocalTransform::IDENTITY, original)).id();
    let id = inspect_button(&state, &app, 220.0).unwrap();
    state.select_entity(Some(other), &app);
    state.open_asset(&path, &mut app, None);
    assert!(inspect_button(&state, &app, 220.0).is_some());
    assert!(handle_unity_command(&id, &mut state, &mut app, None));
    for invalid in [
        BASALT.replace("0.84", "7.84"),
        BASALT.replace("basalt_orm.png", "../../escape.png"),
        BASALT.replace("normal_scale", "custom_scale"),
        " ".repeat(65537),
    ] {
        fs::write(&path, invalid).unwrap();
        state.open_asset(&path, &mut app, None);
        assert!(inspect_button(&state, &app, 220.0).is_none());
    }
    assert_eq!(history(&app), n);
    assert_eq!(mesh(&app, owner), original);
    assert_eq!(mesh(&app, other), original);
    assert!(!state.scene_dirty);
}

#[test]
fn mapped_mmat_prefab_changes_only_factors_and_undo_clears_overrides() {
    let (_stage, mut state, mut app, owner, path) = fixture();
    let refs = target_maps();
    app.world.entity_mut(owner).insert(refs.clone());
    let record = me_scene::capture_scene_document(&mut app.world, "Material").entities
        .into_iter().find(|entry| entry.stable_id == 1570).unwrap();
    let prefab = PrefabAsset {
        schema_version: me_scene::SCENE_SCHEMA_VERSION,
        name: "Mapped".into(), entities: vec![record],
    };
    let source = PrefabSourceRef { guid: None, path: "assets/Mapped.prefab.ron".into() };
    let linked = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source, me_base::Vec3::ZERO)
        .unwrap()[0];
    let original = mesh(&app, linked);
    let fields = |app: &App| app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.clone();
    fs::write(&path, BASALT).unwrap();
    state.select_entity(Some(linked), &app);
    state.open_asset(&path, &mut app, None);
    let id = inspect_button(&state, &app, 220.0).unwrap();
    assert!(handle_unity_command(&id, &mut state, &mut app, None));
    let applied = fields(&app);
    assert!(applied.contains("mesh.base_color"));
    assert!(!applied.iter().any(|field| field.contains("_tex") || field.contains("uv_")));
    assert_eq!(app.world.get::<MeshTextureRefs>(linked), Some(&refs));
    state.undo(&mut app).unwrap();
    assert!(fields(&app).is_empty());
    assert_eq!(mesh(&app, linked), original);
    assert_eq!(app.world.get::<MeshTextureRefs>(linked), Some(&refs));
    state.redo(&mut app).unwrap();
    assert_eq!(fields(&app), applied);
    assert_eq!(app.world.get::<MeshTextureRefs>(linked), Some(&refs));
}
