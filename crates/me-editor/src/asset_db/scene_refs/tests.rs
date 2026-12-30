use super::*;
use crate::control_actions::handle_unity_command;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::LocalTransform;
use me_render::{MeshMetadata, MeshRenderer, SkinnedMesh3D, SpriteRenderer};
use me_scene::{RawImageTexture, SceneName, TransientSceneEntity, UiImage, UiRawImage};
use me_script::{ScriptComponents, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

fn project() -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/editor-audit/refs/{}-{nonce}", std::process::id()));
    fs::create_dir_all(root.join("assets")).unwrap();
    root.canonicalize().unwrap()
}

fn fixture(root: &Path, relative: &str) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(relative);
    fs::copy(&source, &path).unwrap();
    fs::copy(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&path)).unwrap();
    path
}

fn asset(root: &Path, relative: &str) -> (PathBuf, AssetGuid) {
    asset_as(root, relative, ImporterKind::Raw)
}

fn asset_as(root: &Path, relative: &str, importer: ImporterKind) -> (PathBuf, AssetGuid) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"test").unwrap();
    let meta = AssetMeta::for_path(relative, importer);
    meta.write(&path).unwrap();
    (path, meta.guid)
}

#[test]
fn collider_references_follow_moved_material_guid_and_path_only_tilemap_binding() {
    let root = project();
    let (moved, guid) = asset(&root, "assets/current.pmat2d.ron");
    let (old, _) = asset(&root, "assets/old.pmat2d.ron");
    let state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    let owner = app.world.spawn((
        LocalTransform::IDENTITY,
        me_physics::Collider2D { material: Some(guid), ..Default::default() },
        me_physics::TilemapCollider2D::default(),
        me_scene::PhysicsMaterial2DPaths { collider: state.rel_path(&old), tilemap: state.rel_path(&old) },
    )).id();
    assert_eq!(search(&state, &app, &moved), [Hit { entity: owner, fields: vec!["Collider 2D material".into()] }]);
    assert_eq!(search(&state, &app, &old), [Hit { entity: owner, fields: vec!["Tilemap Collider 2D material".into()] }]);
    assert!(unresolved::find(&state, &app).is_empty());
    fs::remove_file(moved).unwrap();
    let missing = unresolved::find(&state, &app);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].entity, owner);
    assert_eq!(missing[0].fields.len(), 1);
    assert!(missing[0].fields[0].starts_with("Collider 2D material"));
}

#[test]
fn mesh_texture_references_prefer_authored_slots_and_survive_project_trash() {
    use me_scene::{MeshTextureRef, MeshTextureRefs, TransactionLog};

    let root = project();
    let (base, guid) = asset_as(&root, "assets/body/skin.png", ImporterKind::TextureColor);
    let (other, _) = asset_as(&root, "assets/other/skin.png", ImporterKind::TextureColor);
    let (normal, _) = asset_as(&root, "assets/body/normal.png", ImporterKind::TextureNormal);
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    let authored = MeshTextureRefs {
        base: Some(MeshTextureRef { guid: Some(guid), path: state.rel_path(&other) }),
        normal: Some(MeshTextureRef { guid: None, path: state.rel_path(&normal) }),
        ..Default::default()
    };
    let owner = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), authored.clone())).id();
    assert_eq!(search(&state, &app, &base), [Hit { entity: owner, fields: vec!["Albedo".into()] }]);
    assert_eq!(search(&state, &app, &normal), [Hit { entity: owner, fields: vec!["Normal map".into()] }]);

    // A cached GPU layer may already belong to a different asset. Only the old renderer uses it.
    state.custom_textures.push((state.rel_path(&other), 9, false));
    let old = MeshRenderer { albedo_tex: 9, ..Default::default() };
    app.world.entity_mut(owner).insert(old);
    let legacy = app.world.spawn((LocalTransform::IDENTITY, old)).id();
    assert_eq!(search(&state, &app, &other), [Hit { entity: legacy, fields: vec!["Albedo".into()] }]);

    let history = |app: &App| {
        let log = app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    };
    let before = history(&app);
    let original_meta = fs::read(AssetMeta::sidecar_path(&base)).unwrap();
    state.selected_asset = Some(base.clone());
    state.delete_selected_asset(&app);
    assert!(base.is_file());
    assert!(crate::asset_db::trash::command("AssetDeleteConfirm", &mut state, &mut app));
    assert!(!base.exists());
    let unresolved = unresolved::find(&state, &app);
    let owner_hit = unresolved.iter().find(|hit| hit.entity == owner).unwrap();
    assert_eq!(owner_hit.fields, [format!("Albedo · assets/other/skin.png · {guid}")]);
    assert_eq!(app.world.get::<MeshTextureRefs>(owner), Some(&authored));
    crate::asset_db::trash::restore(&mut state, &mut app);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&base)).unwrap(), original_meta);
    assert!(!unresolved::find(&state, &app).iter().any(|hit| hit.entity == owner));
    assert_eq!(search(&state, &app, &base), [Hit { entity: owner, fields: vec!["Albedo".into()] }]);
    assert_eq!(history(&app), before);
}

#[test]
fn audio_sprite_and_model_targets_resolve_their_importer_guid_without_name_matches() {
    let root = project();
    let (audio, audio_guid) = asset_as(&root, "assets/audio/impact.wav", ImporterKind::Audio);
    let (sprite, sprite_guid) = asset_as(&root, "assets/textures/icon.png", ImporterKind::Sprite);
    let (model, model_guid) = asset_as(&root, "assets/models/hero.glb", ImporterKind::GltfMesh);
    let state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);

    let audio_owner = app.world.spawn((LocalTransform::IDENTITY, me_audio::AudioSource {
        clip: me_audio::AudioClipRef::Asset { guid: audio_guid, path: "assets/moved/impact.wav".into() },
        ..Default::default()
    })).id();
    let audio_decoy = app.world.spawn((LocalTransform::IDENTITY, me_audio::AudioSource {
        clip: me_audio::AudioClipRef::Asset { guid: AssetGuid::from_hash(b"different audio"), path: "assets/audio/impact.wav".into() },
        ..Default::default()
    })).id();
    assert_eq!(search(&state, &app, &audio), [Hit { entity: audio_owner, fields: vec!["Audio clip".into()] }]);
    assert_ne!(audio_owner, audio_decoy);

    let raw_owner = app.world.spawn((LocalTransform::IDENTITY, UiRawImage {
        texture: RawImageTexture { guid: Some(sprite_guid), path: "assets/moved/icon.png".into() },
        ..Default::default()
    })).id();
    let raw_decoy = app.world.spawn((LocalTransform::IDENTITY, UiRawImage {
        texture: RawImageTexture { guid: Some(AssetGuid::from_hash(b"different sprite")), path: "assets/textures/icon.png".into() },
        ..Default::default()
    })).id();
    assert_eq!(search(&state, &app, &sprite), [Hit { entity: raw_owner, fields: vec!["Raw image".into()] }]);
    assert_ne!(raw_owner, raw_decoy);

    let skinned_owner = app.world.spawn((LocalTransform::IDENTITY, SkinnedMesh3D {
        model_guid: Some(model_guid), model_path: "assets/moved/hero.glb".into(), ..Default::default()
    })).id();
    let skinned_decoy = app.world.spawn((LocalTransform::IDENTITY, SkinnedMesh3D {
        model_guid: Some(AssetGuid::from_hash(b"different model")), model_path: "assets/models/hero.glb".into(), ..Default::default()
    })).id();
    assert_eq!(search(&state, &app, &model), [Hit { entity: skinned_owner, fields: vec!["Skinned mesh".into()] }]);
    assert_ne!(skinned_owner, skinned_decoy);

    app.world.despawn(skinned_owner);
    let particle_owner = app.world.spawn((LocalTransform::IDENTITY, me_vfx::ParticleSystem3D::default(), me_vfx::SerializedParticleModules3D {
        mesh_guid: Some(model_guid), mesh_path: "assets/moved/hero.glb".into(), ..Default::default()
    })).id();
    app.world.spawn((LocalTransform::IDENTITY, me_vfx::ParticleSystem3D::default(), me_vfx::SerializedParticleModules3D {
        mesh_guid: Some(AssetGuid::from_hash(b"different particle mesh")), mesh_path: "assets/models/hero.glb".into(), ..Default::default()
    }));
    assert_eq!(search(&state, &app, &model), [Hit { entity: particle_owner, fields: vec!["3D particle mesh".into()] }]);
}

#[test]
fn font_json_sidecar_guid_is_available_for_reference_matching() {
    let root = project();
    let font = root.join("assets/fonts/ui.ttf");
    fs::create_dir_all(font.parent().unwrap()).unwrap();
    fs::write(&font, b"font fixture").unwrap();
    let guid = AssetGuid::from_hash(b"font JSON identity");
    fs::write(AssetMeta::sidecar_path(&font), format!(r#"{{"schemaVersion":1,"importer":"font","guid":"{guid}"}}"#)).unwrap();
    let state = EditorState::for_project(root.clone(), root.join("assets"));
    assert_eq!(Target::read(&state, &font, 0).guid, Some(guid));
}

#[test]
fn exact_guid_or_path_only_never_names_or_script_text() {
    let root = project();
    let (left, guid) = asset(&root, "assets/left/hero.png");
    let (right, other) = asset(&root, "assets/right/hero.png");
    let state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    let local = LocalTransform::IDENTITY;
    let image = |guid, hint: &str| UiImage { sprite_guid: guid, sprite_path: hint.into(), ..Default::default() };
    let a = app.world.spawn((local, SceneName("Card".into()), image(Some(guid), "assets/old.png"))).id();
    let b = app.world.spawn((local, image(None, r"assets\left\hero.png"))).id();
    let replaced = app.world.spawn((local, image(Some(other), "assets/left/hero.png"))).id();
    let same_name = app.world.spawn((local, SceneName("hero".into()), image(None, "assets/right/hero.png"))).id();
    app.world.spawn((local, SceneName("hero_particle".into()), image(None, "assets/left/hero.png.bak")));
    app.world.spawn((local, TransientSceneEntity, image(Some(guid), "")));
    let slot = ScriptSlot {
        slot_id: 7,
        fields: vec![
            ScriptFieldEntry { name: "icon".into(), value: ScriptFieldValue::AssetRef { guid: Some(guid), path: String::new() } },
            ScriptFieldEntry { name: "text".into(), value: ScriptFieldValue::Str("assets/left/hero.png".into()) },
            ScriptFieldEntry { name: "icons".into(), value: ScriptFieldValue::AssetList(vec![
                me_script::ScriptAssetItem { guid: Some(guid), path: "assets/old.png".into() },
                me_script::ScriptAssetItem { guid: None, path: String::new() },
                me_script::ScriptAssetItem { guid: Some(guid), path: String::new() },
            ]) },
        ],
        ..Default::default()
    };
    app.world.entity_mut(a).insert(ScriptComponents::from_slots(vec![slot], 8));
    let hits = search(&state, &app, &left);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits.iter().find(|h| h.entity == a).unwrap().fields, ["Image", "Script #7.icon", "Script #7.icons[0]", "Script #7.icons[2]"]);
    assert!(hits.iter().any(|h| h.entity == b));
    let hits = search(&state, &app, &right);
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().any(|h| h.entity == replaced));
    assert!(hits.iter().any(|h| h.entity == same_name));
    fs::remove_file(AssetMeta::sidecar_path(&left)).unwrap();
    assert_eq!(search(&state, &app, &left), [Hit { entity: b, fields: vec!["Image".into()] }]);
    assert!(!AssetMeta::sidecar_path(&left).exists());
}

#[test]
fn mesh_registry_uses_source_and_slot_not_mesh_label() {
    let root = project();
    let (left, _) = asset(&root, "assets/left/hero.glb");
    let (right, _) = asset(&root, "assets/right/hero.glb");
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    let mut owners = Vec::new();
    for (mesh_id, source) in [(9, Some("assets/left/hero.glb")), (10, Some("assets/right/hero.glb")), (11, None)] {
        state.mesh_registry_snapshot.push(MeshMetadata {
            mesh_id,
            name: "hero".into(),
            source_path: source.map(str::to_owned),
            is_builtin: false,
            vertex_count: 0,
            triangle_count: 0,
            submesh_count: 0,
            vertex_stride: 0,
            skin_vertex_stride: 0,
            skin_bounds: None,
            vram_bytes: 0,
            aabb_min: [0.; 3],
            aabb_max: [0.; 3],
            sphere_center: [0.; 3],
            sphere_radius: 0.,
        });
        owners.push(app.world.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id, ..Default::default() })).id());
    }
    assert_eq!(search(&state, &app, &left), [Hit { entity: owners[0], fields: vec!["Mesh".into()] }]);
    assert_eq!(search(&state, &app, &right), [Hit { entity: owners[1], fields: vec!["Mesh".into()] }]);
}

#[test]
fn canvas_scene_command_lists_both_owners_and_supports_navigation() {
    let root = project();
    let scene = fixture(&root, "assets/canvas-2d-mvp/scenes/Main.mscene.ron");
    let path = fixture(&root, "assets/canvas-2d-mvp/Textures/fg_shield_badge.png");
    let meta = AssetMeta::sidecar_path(&path);
    let before = fs::read(&meta).unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_app(true);
    state.open_scene_document(&scene, &mut app).unwrap();
    state.selected_asset = Some(path.clone());
    state.hierarchy_search = "other".into();
    state.fold_hierarchy = true;
    state.show_sidebar_assets = false;
    assert!(handle_unity_command("AssetFindRefsBtn", &mut state, &mut app, None));
    let found = entities(&app, &state).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(state.selected, Some(found[0]));
    assert!(!state.fold_hierarchy);
    let mut tree = me_ui::UiTree::new();
    let root_node = crate::panels::build_hierarchy_pane(&mut tree, &mut app, &state, 340., 460.);
    tree.set_root(root_node);
    tree.compute_layout(340., 460.);
    for button in ["SceneRefsDetailsBtn", "SceneRefsLocateBtn", "SceneRefsRefreshBtn", "HierClearSearch"] {
        let rect = crate::controls_ctx::find_named_rect(&tree, button).unwrap();
        let hit = crate::controls_ctx::hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
        assert_eq!(hit, button);
    }
    assert_eq!(state.visible_hier_order.borrow().as_slice(), found.as_slice());
    for &e in &found {
        let field = match app.world.get::<SceneName>(e).unwrap().0.as_str() {
            "Sprite_FgBadge" => "Sprite",
            "TopRight_BadgeIcon" => "Image",
            other => panic!("unexpected owner {other}"),
        };
        assert_eq!(fields(&state, e), Some(field));
        assert!(tree.iter().any(|(_, node)| node.name == format!("EntityRow_{}", e.to_bits())));
    }
    crate::panels::hierarchy_search::navigate(&mut state, &mut app, winit::keyboard::KeyCode::ArrowDown);
    assert_eq!(state.selected, Some(found[1]));
    assert!(handle_unity_command("SceneRefsDetailsBtn", &mut state, &mut app, None));
    let detail = crate::console_panel::detail_entry(&state).unwrap();
    assert!(detail.message.contains(fields(&state, found[1]).unwrap()));
    state.selected_asset = None;
    assert!(handle_unity_command("SceneRefsLocateBtn", &mut state, &mut app, None));
    assert_eq!(state.selected_asset.as_deref(), Some(path.as_path()));
    assert_eq!(state.current_dir, path.parent().unwrap());
    assert!(!state.scene_dirty);
    assert_eq!(fs::read(meta).unwrap(), before);
    app.world.despawn(found[0]);
    assert_eq!(entities(&app, &state).unwrap(), [found[1]]);
    assert!(handle_unity_command("HierClearSearch", &mut state, &mut app, None));
    assert!(entities(&app, &state).is_none());
    assert!(state.scene_references.is_none());
    let (unused, _) = asset(&root, "assets/unused.png");
    state.selected_asset = Some(unused);
    assert!(handle_unity_command("AssetFindRefsBtn", &mut state, &mut app, None));
    assert!(entities(&app, &state).unwrap().is_empty());
    let mut tree = me_ui::UiTree::new();
    crate::panels::build_hierarchy_pane(&mut tree, &mut app, &state, 184., 240.);
    assert!(tree.iter().any(|(_, node)| node.name == "HierarchyNoResults"));
    assert_eq!(state.selected, Some(found[1]));
}

#[test]
fn real_prefab_instances_resolve_all_serialized_member_links() {
    let root = project();
    let scene = fixture(&root, "assets/prefab-instance-overrides/scenes/DualInstances.mscene.ron");
    let prefab = fixture(&root, "assets/prefab-instance-overrides/Prefabs/BannerUnit.prefab.ron");
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_app(true);
    state.open_scene_document(&scene, &mut app).unwrap();
    let hits = search(&state, &app, &prefab);
    assert_eq!(hits.len(), 10);
    assert!(hits.iter().all(|hit| hit.fields == ["Prefab"]));
    let roots = hits.iter().filter(|h| app.world.get::<me_scene::PrefabInstanceNode>(h.entity).unwrap().instance_root == h.entity);
    assert_eq!(roots.count(), 2);
}

#[test]
fn unresolved_skips_moved_guids_and_flags_missing_files_and_removed_slices() {
    let root = project();
    let (_, guid) = asset(&root, "assets/new/icon.png");
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    let sprite =
        |guid, path: &str, slice| SpriteRenderer { sprite_guid: guid, sprite_path: path.into(), sprite_slice_id: slice, ..Default::default() };
    app.world.spawn((LocalTransform::IDENTITY, sprite(Some(guid), "assets/old/icon.png", 0)));
    let missing = app.world.spawn((LocalTransform::IDENTITY, sprite(None, "assets/gone.png", 0))).id();
    let removed = app.world.spawn((LocalTransform::IDENTITY, sprite(Some(guid), "assets/new/icon.png", 9))).id();
    let bad = app.world.spawn((LocalTransform::IDENTITY, sprite(Some(AssetGuid::from_hash(b"gone")), "assets/new/icon.png", 0))).id();
    assert!(handle_unity_command("AssetFindUnresolvedBtn", &mut state, &mut app, None));
    let found = entities(&app, &state).unwrap();
    assert_eq!(found.len(), 3);
    assert!([missing, removed, bad].into_iter().all(|e| found.contains(&e)));
    let target = Target { guid: Some(guid), path: "assets/new/icon.png".into(), slice: 9 };
    let hit = matches(&state, &app, &target);
    assert_eq!(hit, [Hit { entity: removed, fields: vec!["Sprite #9".into()] }]);
    fs::write(root.join("assets/gone.png"), b"recovered").unwrap();
    assert!(handle_unity_command("SceneRefsRefreshBtn", &mut state, &mut app, None));
    assert_eq!(entities(&app, &state).unwrap().len(), 2);
}
