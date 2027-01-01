use super::*;
use me_asset::ImporterKind;
use me_ecs::LocalTransform;
use std::fs;

fn project() -> EditorState {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/E33").join(me_project::unique_id().unwrap());
    fs::create_dir_all(root.join("assets")).unwrap();
    let root = root.canonicalize().unwrap();
    EditorState::for_project(root.clone(), root.join("assets"))
}

#[test]
fn export_keeps_existing_pairs_and_orphan_metadata_and_blocks_unsafe_names() {
    let mut state = project();
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn((LocalTransform::IDENTITY, SceneName("Actor".into()), MeshRenderer::default())).id();
    state.select_entity(Some(entity), &app);
    let dir = state.assets_root.join("Materials");
    for name in ["", ".", "..", "../escape", r"..\escape", r"C:\escape", "CON", "AUX.txt", "x:stream", "foo."] {
        app.world.get_mut::<SceneName>(entity).unwrap().0 = name.into();
        assert!(state.export_material(&app).is_err(), "{name}");
    }
    assert!(!dir.exists());
    app.world.get_mut::<SceneName>(entity).unwrap().0 = "Actor".into();
    state.is_playing = true;
    state.save_material_from_entity(&app);
    assert!(state.status_message.contains("Stop Play") && !dir.exists());
    state.is_playing = false;
    let first = state.export_material(&app).unwrap();
    let old = fs::read(&first).unwrap();
    let meta = AssetMeta::sidecar_path(&first);
    let old_meta = fs::read(&meta).unwrap();
    let identity = AssetMeta::read(&first, "", ImporterKind::Raw).unwrap();
    assert_eq!(identity.importer, ImporterKind::Material);
    assert!(!identity.guid.is_zero());
    let orphan = dir.join("Actor_2.mat.ron.meta");
    fs::write(&orphan, b"orphan").unwrap();
    app.world.get_mut::<MeshRenderer>(entity).unwrap().metallic = 0.76;
    state.save_material_from_entity(&app);
    let next = state.selected_asset.unwrap();
    assert_eq!(next, dir.join("Actor_3.mat.ron"));
    assert_ne!(AssetMeta::read(&next, "", ImporterKind::Raw).unwrap().guid, identity.guid);
    assert_eq!(fs::read(first).unwrap(), old);
    assert_eq!(fs::read(meta).unwrap(), old_meta);
    assert_eq!(fs::read(orphan).unwrap(), b"orphan");
    assert!(!dir.join("Actor_2.mat.ron").exists());
}

#[test]
fn material_roundtrip_uses_texture_identity_and_restores_renderer_on_undo() {
    let mut state = project();
    let mut app = crate::build_editor_app(true);
    let src = MeshRenderer {
        base_color: [0.12345678, 0.2, 0.3, 0.4], metallic: 0.123456, roughness: 0.654321,
        emissive: [0.12, 0.06, 2.01], shading_model: 3, albedo_tex: 1, normal_tex: 2, normal_scale: 1.875,
        alpha_cutoff: 0.39999, double_sided: true, transparent: true, uv_tiling: [0.33333334, -2.0],
        uv_offset: [-0.5, 0.12345678], ..Default::default()
    };
    let source = app.world.spawn((LocalTransform::IDENTITY, SceneName("Ice".into()), src)).id();
    state.select_entity(Some(source), &app);
    let base = state.assets_root.join("Base.png");
    let normal = state.assets_root.join("Normal.png");
    for (path, layer, is_normal) in [(&base, 1, false), (&normal, 2, true)] {
        image::RgbaImage::new(1, 1).save(path).unwrap();
        let relative = state.rel_path(path);
        let importer = if is_normal { ImporterKind::TextureNormal } else { ImporterKind::TextureColor };
        AssetMeta::for_path(&relative, importer).write(path).unwrap();
        state.custom_textures.push((relative, layer, is_normal));
    }
    let normal_meta = fs::read(AssetMeta::sidecar_path(&normal)).unwrap();
    let saved = state.export_material(&app).unwrap();
    assert_eq!(fs::read(AssetMeta::sidecar_path(&normal)).unwrap(), normal_meta);
    let moved = state.assets_root.join("Renamed.png");
    fs::rename(&base, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&base), AssetMeta::sidecar_path(&moved)).unwrap();
    state.refresh_assets();
    state.custom_textures = vec![(state.rel_path(&moved), 8, false), (state.rel_path(&normal), 9, true)];
    let old = MeshRenderer { enabled: false, mesh_id: 4, receive_shadows: false, dynamic_occlusion: false,
        albedo_tex: 5, normal_tex: 6, orm_tex: 7, emissive_tex: 3, ..Default::default() };
    let target = app.world.spawn((LocalTransform::IDENTITY, old)).id();
    state.select_entity(Some(target), &app);
    state.open_asset(&saved, &mut app, None);
    let expected = MeshRenderer { enabled: false, mesh_id: 4, receive_shadows: false, dynamic_occlusion: false,
        albedo_tex: 8, normal_tex: 9, ..src };
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&expected));
    let maps = app.world.get::<MeshTextureRefs>(target).unwrap().clone();
    assert_eq!(maps.base.as_ref().unwrap().path, state.rel_path(&moved));
    assert_eq!(maps.normal.as_ref().unwrap().path, state.rel_path(&normal));
    assert!(maps.base.as_ref().unwrap().guid.is_some());
    assert_eq!(state.undo(&mut app).as_deref(), Some("Apply Material"));
    assert!(app.world.get::<MeshTextureRefs>(target).is_none());
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&old));
    assert_eq!(state.redo(&mut app).as_deref(), Some("Apply Material"));
    assert_eq!(app.world.get::<MeshTextureRefs>(target), Some(&maps));
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&expected));
    state.undo(&mut app);
    fs::remove_file(&normal).unwrap();
    let count = app.world.resource::<me_scene::TransactionLog>().undo_len();
    state.open_asset(&saved, &mut app, None);
    assert!(state.status_message.contains("Cannot resolve texture"));
    assert!(state.status_message.contains("Normal.png"), "{}", state.status_message);
    assert_eq!(app.world.get::<MeshTextureRefs>(target), None);
    assert_eq!(app.world.get::<MeshRenderer>(target), Some(&old));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), count);
}

#[test]
fn reject_unmapped_layers_and_invalid_values_preserve_legacy_semantics() {
    let mut state = project();
    for mesh in [
        MeshRenderer { albedo_tex: me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, ..Default::default() },
        MeshRenderer { normal_tex: 99, ..Default::default() },
        MeshRenderer { orm_tex: 1, ..Default::default() },
        MeshRenderer { emissive_tex: 1, ..Default::default() },
        MeshRenderer { metallic: f32::NAN, ..Default::default() },
        MeshRenderer { alpha_cutoff: 1.1, ..Default::default() },
    ] {
        assert!(MaterialRonAsset::capture(&state, &mesh, None).is_err());
    }
    let legacy: MaterialRonAsset = ron::from_str("(base_color:(1.0,0.0,0.0,1.0),metallic:0.2,roughness:0.4)").unwrap();
    let target = MeshRenderer { albedo_tex: 3, normal_tex: 4, transparent: true, ..Default::default() };
    let applied = legacy.resolve(&mut state, None, target, None).unwrap().0;
    assert_eq!((applied.albedo_tex, applied.normal_tex, applied.transparent), (3, 4, true));
    let untextured = MaterialRonAsset::capture(&state, &MeshRenderer::default(), None).unwrap();
    assert_eq!(untextured.resolve(&mut state, None, target, None).unwrap().0, MeshRenderer::default());
}

#[cfg(unix)]
#[test]
fn linked_material_directory_cannot_redirect_publication() {
    let state = project();
    let other = project();
    std::os::unix::fs::symlink(&other.assets_root, state.assets_root.join("Materials")).unwrap();
    assert!(publish(&state, "Material", "()").is_err());
    assert!(!other.assets_root.join("Material.mat.ron").exists());
}

#[test]
fn material_ron_preserves_advanced_pbr_roundtrip() {
    let mut state = project();
    let mut app = crate::build_editor_app(true);
    let adv = me_render::AdvancedPbr3D {
        clearcoat: 0.9,
        clearcoat_roughness: 0.08,
        clearcoat_normal_tex: 0,
        subsurface_color: [0.8, 0.25, 0.15],
        subsurface_strength: 0.55,
        subsurface_wrap: 0.65,
        subsurface_thickness: 1.4,
        anisotropy: 0.4,
        anisotropy_rotation: 0.75,
    };
    let src = app.world.spawn((LocalTransform::IDENTITY, SceneName("Coat".into()), MeshRenderer::default(), adv)).id();
    state.select_entity(Some(src), &app);
    let saved = state.export_material(&app).unwrap();
    let text = fs::read_to_string(&saved).unwrap();
    let decoded = roundtrip_for_test(&text).unwrap();
    assert_eq!(decoded, adv);

    let dst = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default())).id();
    state.select_entity(Some(dst), &app);
    state.open_asset(&saved, &mut app, None);
    assert_eq!(app.world.get::<me_render::AdvancedPbr3D>(dst), Some(&adv));
}
