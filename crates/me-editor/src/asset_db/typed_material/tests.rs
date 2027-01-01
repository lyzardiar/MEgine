use super::*;
use crate::state::AssetTypeFilter;
use me_base::AssetGuid;
use me_ecs::LocalTransform;
use std::{fs, path::PathBuf};

fn project() -> (me_project::StagingDir, EditorState) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/typedmat-checks");
    fs::create_dir_all(&dir).unwrap();
    let stage = me_project::StagingDir::new(&dir).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(stage.path().to_owned(), assets);
    (stage, state)
}

fn fixture(state: &EditorState, name: &str, material: &MaterialAsset) -> PathBuf {
    let path = state.assets_root.join(name);
    fs::write(&path, material.to_ron_pretty().unwrap()).unwrap();
    path
}

#[test]
fn material_filter_and_inspector_match_the_typed_preview_classifier() {
    let (_stage, mut state) = project();
    let path = fixture(&state, "Copper.MMAt.RON", &MaterialAsset::default());
    fs::write(state.assets_root.join("Scalar.MAT.RON"), "()").unwrap();
    fs::write(state.assets_root.join("Legacy.MMAt"), "{}").unwrap();
    fs::write(state.assets_root.join("Physics.physmat.ron"), "()").unwrap();
    state.refresh_assets();
    state.project_type_filter = AssetTypeFilter::Materials;
    let names: Vec<_> = state
        .project_items()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["Copper.MMAt.RON", "Legacy.MMAt", "Scalar.MAT.RON"]);
    assert!(crate::project_panel::material_previews::supports(&path));

    let mut app = crate::build_editor_app(true);
    let e = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            SceneName("Mesh".into()),
            MeshRenderer::default(),
        ))
        .id();
    state.select_entity(Some(e), &app);
    state.open_asset(&path, &mut app, None);
    assert_eq!(state.selected_asset.as_ref(), Some(&path));
    assert_eq!(
        app.world.get::<MeshRenderer>(e),
        Some(&MeshRenderer::default())
    );
    let mut tree = UiTree::new();
    let panel = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 375.0, 240.0);
    tree.set_root(panel);
    tree.compute_layout(375.0, 240.0);
    let id = apply_id(&path, e);
    assert!(crate::workspace::find_rect(&tree, &id).is_some());
    assert!(tree.iter().any(|(_, node)| matches!(&node.kind,
        me_ui::WidgetKind::ViewportSlot { view_id, title }
        if *view_id == crate::project_panel::thumbnails::INSPECTOR_PREVIEW && Path::new(title) == path)));

}

#[test]
fn typed_inspector_and_drop_bind_to_the_correct_mesh_and_roundtrip_history() {
    let (_stage, mut state) = project();
    let asset = MaterialAsset {
        base_color: [0.25, 0.55, 0.8, 0.75],
        roughness: 0.72,
        metallic: 0.42,
        emissive: [0.1, 0.3, 0.9],
        emissive_strength: 2.0,
        shading_model: ShadingModel::Toon,
        alpha_mode: AlphaMode::Mask,
        alpha_cutoff: 0.45,
        double_sided: true,
        ..Default::default()
    };
    let path = fixture(&state, "Color.mmat.ron", &asset);
    let mut app = crate::build_editor_app(true);
    let old = MeshRenderer {
        mesh_id: 5,
        enabled: false,
        albedo_tex: 2,
        normal_tex: 3,
        orm_tex: 4,
        emissive_tex: 5,
        receive_shadows: false,
        ..Default::default()
    };
    let owner = app.world.spawn((LocalTransform::IDENTITY, old)).id();
    let other = app
        .world
        .spawn((LocalTransform::IDENTITY, MeshRenderer::default()))
        .id();
    state.select_entity(Some(owner), &app);
    open(&mut state, &path);
    let id = apply_id(&path, owner);
    assert!(crate::inspector_actions::handle_inspector_command(
        &id, &mut state, &mut app, None
    ));
    let bound = material(&asset, old);
    assert_eq!(app.world.get::<MeshRenderer>(owner), Some(&bound));
    assert_eq!(bound.base_color, asset.base_color);
    assert_eq!(bound.shading_model, 1);
    assert_eq!(bound.alpha_cutoff, 0.45);
    assert_eq!(bound.emissive, [0.2, 0.6, 1.8]);
    assert_eq!(
        (
            bound.albedo_tex,
            bound.normal_tex,
            bound.orm_tex,
            bound.emissive_tex
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(
        state.undo(&mut app).as_deref(),
        Some("Apply Typed Material")
    );
    assert_eq!(app.world.get::<MeshRenderer>(owner), Some(&old));
    assert_eq!(
        state.redo(&mut app).as_deref(),
        Some("Apply Typed Material")
    );
    assert_eq!(app.world.get::<MeshRenderer>(owner), Some(&bound));

    state.select_entity(Some(other), &app);
    assert!(drop_asset(&mut state, &mut app, &drop_name(owner), &path));
    assert_eq!(
        app.world.get::<MeshRenderer>(other),
        Some(&MeshRenderer::default())
    );
    assert!(drop_asset(
        &mut state,
        &mut app,
        &format!("EntityRow_{}", other.to_bits()),
        &path
    ));
    assert_eq!(
        app.world.get::<MeshRenderer>(other),
        Some(&material(&asset, MeshRenderer::default()))
    );
}

#[test]
fn typed_surface_shader_applies_atomically_and_can_be_cleared() {
    let (_stage, mut state) = project();
    let shader = "assets/Tint.wgsl";
    fs::write(state.assets_root.join("Tint.wgsl"), "@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }").unwrap();
    fs::write(state.assets_root.join("Invalid.wgsl"), "invalid shader").unwrap();
    let mut app = crate::build_editor_app(true);
    let original = MeshRenderer::default();
    let e = app.world.spawn((LocalTransform::IDENTITY, original.clone())).id();
    state.select_entity(Some(e), &app);
    let material = MaterialAsset { surface_shader: Some(shader.into()), roughness: 0.2, ..Default::default() };
    let bound = fixture(&state, "Tint.mmat.ron", &material);
    let rejected = fixture(&state, "Invalid.mmat.ron", &MaterialAsset { surface_shader: Some("assets/Invalid.wgsl".into()), roughness: 0.8, ..Default::default() });
    let clear = fixture(&state, "Clear.mmat.ron", &MaterialAsset::default());

    assert!(drop_asset(&mut state, &mut app, &drop_name(e), &bound));
    assert_eq!(app.world.get::<MeshRenderer>(e).unwrap().roughness, 0.2);
    assert_eq!(app.world.get::<me_scene::MeshSurfaceShaderRef>(e).unwrap().path, shader);
    let undo_len = app.world.resource::<me_scene::TransactionLog>().undo_len();
    assert!(drop_asset(&mut state, &mut app, &drop_name(e), &rejected));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), undo_len);
    assert_eq!(app.world.get::<MeshRenderer>(e).unwrap().roughness, 0.2);
    assert_eq!(app.world.get::<me_scene::MeshSurfaceShaderRef>(e).unwrap().path, shader);

    assert_eq!(state.undo(&mut app).as_deref(), Some("Apply Typed Material"));
    assert_eq!(app.world.get::<MeshRenderer>(e), Some(&original));
    assert!(app.world.get::<me_scene::MeshSurfaceShaderRef>(e).is_none());
    assert_eq!(state.redo(&mut app).as_deref(), Some("Apply Typed Material"));
    assert_eq!(app.world.get::<me_scene::MeshSurfaceShaderRef>(e).unwrap().path, shader);

    assert!(drop_asset(&mut state, &mut app, &drop_name(e), &clear));
    assert!(app.world.get::<me_scene::MeshSurfaceShaderRef>(e).is_none());
    assert_eq!(state.undo(&mut app).as_deref(), Some("Apply Typed Material"));
    assert_eq!(app.world.get::<me_scene::MeshSurfaceShaderRef>(e).unwrap().path, shader);
}

#[test]
fn invalid_or_unsupported_typed_materials_do_not_change_the_scene() {
    let (_stage, mut state) = project();
    let mut app = crate::build_editor_app(true);
    let e = app
        .world
        .spawn((LocalTransform::IDENTITY, MeshRenderer::default()))
        .id();
    state.select_entity(Some(e), &app);
    let n = app.world.resource::<me_scene::TransactionLog>().undo_len();
    for asset in [
        MaterialAsset {
            base_color_texture: Some(AssetGuid::from_hash(b"albedo")),
            ..Default::default()
        },
        MaterialAsset {
            occlusion_strength: 0.4,
            ..Default::default()
        },
    ] {
        assert!(parse(&asset.to_ron_pretty().unwrap()).is_ok());
    }
    for asset in [
        MaterialAsset {
            schema_version: 3,
            ..Default::default()
        },
        MaterialAsset {
            surface_shader: Some("../custom.wgsl".into()),
            ..Default::default()
        },
        MaterialAsset {
            occlusion_strength: 1.5,
            ..Default::default()
        },
        MaterialAsset {
            roughness: f32::NAN,
            ..Default::default()
        },
        MaterialAsset {
            alpha_mode: AlphaMode::Blend,
            double_sided: false,
            ..Default::default()
        },
    ] {
        let path = fixture(&state, "Reject.mmat.ron", &asset);
        assert!(parse(&asset.to_ron_pretty().unwrap()).is_err());
        assert!(drop_asset(&mut state, &mut app, &drop_name(e), &path));
        assert_eq!(
            app.world.get::<MeshRenderer>(e),
            Some(&MeshRenderer::default())
        );
        assert_eq!(
            app.world.resource::<me_scene::TransactionLog>().undo_len(),
            n
        );
    }
    let valid = fixture(&state, "Reject.mmat.ron", &MaterialAsset::default());
    state.is_playing = true;
    assert!(drop_asset(&mut state, &mut app, &drop_name(e), &valid));
    assert_eq!(
        app.world.resource::<me_scene::TransactionLog>().undo_len(),
        n
    );
}

#[test]
fn typed_variant_revert_restores_parent_and_clears_residual_advanced_pbr() {
    let (_stage, mut state) = project();
    let parent_asset = MaterialAsset {
        roughness: 0.35,
        clearcoat: 0.8,
        ..Default::default()
    };
    let parent_path = fixture(&state, "Parent.mmat.ron", &parent_asset);
    let mut variant_asset = parent_asset.clone();
    variant_asset.parent_path = Some(state.rel_path(&parent_path));
    variant_asset.roughness = 0.9;
    variant_asset.mark_overridden("roughness");
    let variant_path = fixture(&state, "Variant.mmat.ron", &variant_asset);

    let mut app = crate::build_editor_app(true);
    state.selected_asset = Some(variant_path.clone());
    assert!(editor::command("TypedMat_RevertField_roughness", &mut state, &mut app));
    let reverted = editor::get_or_load(&state, &variant_path).unwrap();
    assert_eq!(reverted.roughness, 0.35);
    assert!(!reverted.overridden_fields.contains("roughness"));

    // Residual AdvancedPbr3D must be removed when applying a material without advanced PBR fields.
    let plain_path = fixture(&state, "Plain.mmat.ron", &MaterialAsset::default());
    let residual = me_render::AdvancedPbr3D { clearcoat: 0.9, ..Default::default() };
    let e = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), residual)).id();
    state.select_entity(Some(e), &app);
    assert!(drop_asset(&mut state, &mut app, &drop_name(e), &plain_path));
    assert!(app.world.get::<me_render::AdvancedPbr3D>(e).is_none());
    assert_eq!(state.undo(&mut app).as_deref(), Some("Apply Typed Material"));
    assert_eq!(app.world.get::<me_render::AdvancedPbr3D>(e), Some(&residual));
}
