use super::*;
use me_scene::MeshTextureRef;

fn maps(prefix: &str) -> MeshTextureRefs {
    MeshTextureRefs {
        base: Some(MeshTextureRef {
            guid: Some(me_base::AssetGuid::from_hash(prefix.as_bytes())),
            path: format!("assets/{prefix}.png"),
        }),
        normal: Some(MeshTextureRef {
            guid: None,
            path: format!("assets/{prefix}-normal.png"),
        }),
        ..Default::default()
    }
}

#[test]
fn clipboard_batch_filter_preserves_static_binding_and_each_material() {
    use crate::selection::Selection;
    use me_scene::skinning_3d::{StaticMesh3D, UNRESOLVED_MESH};
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let binding = StaticMesh3D { model_guid: None, model_path: "assets/Shared.glb".into() };
    let source = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id: 93, ..Default::default() }, binding.clone())).id();
    let mesh = MeshRenderer { mesh_id: 2, metallic: 0.57, ..Default::default() };
    let group = ["a", "b"].map(|name| app.world.spawn((LocalTransform::IDENTITY, mesh, maps(name))).id());
    state.select_entity(Some(source), &app);
    command(&mut state, &mut app, CompKind::MeshFilter, "CompCtx_Copy");
    state.select_entities(Selection::group(group.to_vec()), &app);
    let before = history(&app);
    for _ in 0..2 { command(&mut state, &mut app, CompKind::MeshFilter, "CompCtx_Paste"); }
    assert_eq!(history(&app), before + 1);
    for (e, name) in group.into_iter().zip(["a", "b"]) {
        assert_eq!(app.world.get::<StaticMesh3D>(e), Some(&binding));
        assert_eq!(app.world.get::<MeshRenderer>(e), Some(&MeshRenderer { mesh_id: UNRESOLVED_MESH, ..mesh }));
        assert_eq!(app.world.get::<MeshTextureRefs>(e), Some(&maps(name)));
    }
    state.undo(&mut app).unwrap();
    for e in group {
        assert!(app.world.get::<StaticMesh3D>(e).is_none());
        assert_eq!(app.world.get::<MeshRenderer>(e), Some(&mesh));
    }
}

#[test]
fn clipboard_batch_material_resolves_project_maps_without_copying_gpu_layers() {
    use crate::selection::Selection;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let material = MeshRenderer { metallic: 0.74, albedo_tex: 31, normal_tex: 7, orm_tex: 9, emissive_tex: 14, ..Default::default() };
    let refs = MeshTextureRefs { orm: maps("orm").base, emission: maps("glow").base, ..maps("source") };
    let source = app.world.spawn((LocalTransform::IDENTITY, material, refs.clone())).id();
    let group = [1, 3].map(|mesh_id| app.world.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id, ..Default::default() }, maps("old"))).id());
    state.select_entity(Some(source), &app);
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Copy");
    state.project_root.push("destination");
    state.select_entities(Selection::group(group.to_vec()), &app);
    let before = history(&app);
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Paste");
    assert_eq!(history(&app), before + 1);
    for (e, mesh_id) in group.into_iter().zip([1, 3]) {
        assert_eq!(app.world.get::<MeshRenderer>(e), Some(&MeshRenderer { mesh_id, albedo_tex: 0, normal_tex: 0, orm_tex: 0, emissive_tex: 0, ..material }));
        assert_eq!(app.world.get::<MeshTextureRefs>(e), Some(&refs));
    }
    state.undo(&mut app).unwrap();
    for e in group { assert_eq!(app.world.get::<MeshTextureRefs>(e), Some(&maps("old"))); }
    for map in me_scene::MaterialMap::ALL {
        let mut missing = refs.clone();
        missing.set_map(map, None);
        app.world.entity_mut(source).insert(missing);
        state.select_entity(Some(source), &app);
        command(&mut state, &mut app, CompKind::Material, "CompCtx_Copy");
        state.assets_root.push("other-assets");
        state.select_entities(Selection::group(group.to_vec()), &app);
        assert!(!can_paste(&state, CompKind::Material));
        command(&mut state, &mut app, CompKind::Material, "CompCtx_Paste");
        assert_eq!(history(&app), before);
        for e in group { assert_eq!(app.world.get::<MeshTextureRefs>(e), Some(&maps("old"))); }
    }
}

#[test]
fn material_clipboard_tracks_cold_identity_only_changes_and_renderer_lifetime() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mesh = MeshRenderer {
        mesh_id: 2,
        enabled: false,
        ..Default::default()
    };
    let source = app
        .world
        .spawn((LocalTransform::IDENTITY, mesh, maps("source")))
        .id();
    let target = app
        .world
        .spawn((LocalTransform::IDENTITY, mesh, maps("target")))
        .id();
    state.select_entity(Some(source), &app);
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Copy");
    app.world
        .entity_mut(source)
        .insert(maps("changed-after-copy"));
    state.select_entity(Some(target), &app);
    let count = history(&app);
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Paste");
    assert_eq!(history(&app), count + 1);
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&mesh));
    assert_eq!(
        app.world.get::<MeshTextureRefs>(target),
        Some(&maps("source"))
    );
    state.undo(&mut app).unwrap();
    assert_eq!(
        app.world.get::<MeshTextureRefs>(target),
        Some(&maps("target"))
    );
    state.redo(&mut app).unwrap();
    assert_eq!(
        app.world.get::<MeshTextureRefs>(target),
        Some(&maps("source"))
    );

    command(&mut state, &mut app, CompKind::Material, "CompCtx_Reset");
    assert!(app.world.get::<MeshTextureRefs>(target).is_none());
    state.undo(&mut app).unwrap();
    command(
        &mut state,
        &mut app,
        CompKind::MeshRenderer,
        "CompCtx_Reset",
    );
    assert!(app.world.get::<MeshRenderer>(target).unwrap().enabled);
    assert_eq!(
        app.world.get::<MeshTextureRefs>(target),
        Some(&maps("source"))
    );
    state.select_entity(Some(source), &app);
    command(&mut state, &mut app, CompKind::MeshRenderer, "CompCtx_Copy");
    state.select_entity(Some(target), &app);
    command(
        &mut state,
        &mut app,
        CompKind::MeshRenderer,
        "CompCtx_Paste",
    );
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&mesh));
    assert_eq!(
        app.world.get::<MeshTextureRefs>(target),
        Some(&maps("source"))
    );
    command(
        &mut state,
        &mut app,
        CompKind::MeshRenderer,
        "CompCtx_Remove",
    );
    assert!(app.world.get::<MeshTextureRefs>(target).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&mesh));
    assert_eq!(
        app.world.get::<MeshTextureRefs>(target),
        Some(&maps("source"))
    );
}

#[test]
fn material_across_projects_rebinds_both_maps_and_rejects_unidentified_layers() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mesh = MeshRenderer {
        albedo_tex: 31,
        normal_tex: 12,
        metallic: 0.75,
        ..Default::default()
    };
    let source = app
        .world
        .spawn((LocalTransform::IDENTITY, mesh, maps("portable")))
        .id();
    let target = app
        .world
        .spawn((LocalTransform::IDENTITY, MeshRenderer::default()))
        .id();
    state.select_entity(Some(source), &app);
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Copy");
    state.project_root.push("other-project");
    state.select_entity(Some(target), &app);
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Paste");
    assert_eq!(
        app.world.get::<MeshRenderer>(target),
        Some(&MeshRenderer {
            albedo_tex: 0,
            normal_tex: 0,
            ..mesh
        })
    );
    assert_eq!(
        app.world.get::<MeshTextureRefs>(target),
        Some(&maps("portable"))
    );
    state.undo(&mut app).unwrap();
    app.world.get_mut::<MeshTextureRefs>(source).unwrap().normal = None;
    state.select_entity(Some(source), &app);
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Copy");
    state.assets_root.push("other-assets");
    state.select_entity(Some(target), &app);
    let before = history(&app);
    assert!(!can_paste(&state, CompKind::Material));
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Paste");
    assert_eq!(history(&app), before);
    assert_eq!(
        app.world.get::<MeshRenderer>(target),
        Some(&MeshRenderer::default())
    );
    assert!(app.world.get::<MeshTextureRefs>(target).is_none());
}

#[test]
fn material_reset_keeps_model_base_map_and_cannot_copy_it() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let sentinel = me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO;
    let mesh = MeshRenderer {
        albedo_tex: sentinel,
        normal_tex: 7,
        ..Default::default()
    };
    let refs = MeshTextureRefs {
        base: None,
        ..maps("model")
    };
    let owner = app
        .world
        .spawn((LocalTransform::IDENTITY, mesh, refs.clone()))
        .id();
    state.select_entity(Some(owner), &app);
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Copy");
    assert!(!can_paste(&state, CompKind::Material));
    command(&mut state, &mut app, CompKind::Material, "CompCtx_Reset");
    let reset = app.world.get::<MeshRenderer>(owner).unwrap();
    assert_eq!((reset.albedo_tex, reset.normal_tex), (sentinel, 0));
    assert!(app.world.get::<MeshTextureRefs>(owner).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<MeshTextureRefs>(owner), Some(&refs));
}
