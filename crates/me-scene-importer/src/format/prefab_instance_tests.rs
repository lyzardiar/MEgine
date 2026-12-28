use super::*;
use crate::{CanvasBindingSlot, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, RuntimeCanvasEntityBinding, SceneOp,
    TransactionBatch, TransactionLog, capture_prefab_subtree, capture_scene_subtree, instantiate_linked_prefab,
    save_prefab_subtree, scene_record_id};
use crate::animation_2d::{AnimationPlayer2D, RuntimeAnimationTarget2D};
use me_script::model::{ScriptComponents, ScriptEntityRef, ScriptFieldValue};
use std::{fs, path::PathBuf};

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-35910b64")
            .join(format!("{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn record(id: u64, name: &str, parent: &str, fields: &str) -> EntityRecord {
    ron::from_str(&format!(r#"(
        stable_id: {id}, name: "{name}", tag: "", parent_id: {parent},
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {fields}
    )"#)).unwrap()
}

fn template() -> PrefabAsset {
    let root = record(100, "Root", "None", r#"
        camera_follow_2d: Some((target: Entity(200))),
        ui_canvas: Some((camera_binding: Entity(200), first_selected: Entity(200))),
        ui_navigation: Some((select_on_up: Entity(200), select_on_down: Entity(200), select_on_left: Entity(200), select_on_right: Entity(200))),
        ui_scroll_rect: Some((viewport: Entity(200), content: Entity(200))),
        ui_virtual_list: Some((scroll_rect: Entity(300), row_template: Entity(200))),
        ui_input_field: Some((text_entity: Entity(200), placeholder_entity: Entity(200))),
        ui_slider: Some((fill_rect: Entity(200), handle_rect: Entity(200), target_graphic: Entity(200))),
        ui_scrollbar: Some((handle_rect: Entity(200), scroll_rect: Entity(300))),
        ui_toggle: Some((group: Entity(200), graphic: Entity(200), target_graphic: Entity(200))),
        ui_dropdown: Some((caption_text: Entity(200), caption_image: Entity(200), target_graphic: Entity(200))),
        ui_drag_source: Some((preview_entity: Entity(200), on_drag_event: SetText(target: Entity(200)))),
        ui_drop_zone: Some((target_graphic: Entity(200), on_drop_event: ReparentSourceToZone(target_parent: Entity(200)))),
        animation_player_2d: Some((bindings: [(slot: 3, target: Entity(200)), (slot: 5, target: Missing(1))])),
        scripts: [(slot_id: 3, script_path: "assets/test.js", fields: [(name: "target", value: EntityRef(Entity(200)))])],
    "#);
    let child = record(200, "Child", "Some(100)", "rect_transform: Some(()), ui_image: Some(())");
    let scroll = record(300, "Scroll Target", "Some(100)", "rect_transform: Some(()), ui_scroll_rect: Some((content: Entity(400)))");
    let content = record(400, "Content", "Some(300)", "rect_transform: Some(())");
    PrefabAsset { schema_version: 2, name: "Template".into(), entities: vec![root, child, scroll, content] }
}

fn source() -> PrefabSourceRef { PrefabSourceRef { guid: None, path: "assets/Template.prefab.ron".into() } }

fn assert_bindings(world: &World, entities: &[Entity]) {
    let &[root, child, scroll, content] = entities else { panic!("unexpected template entities: {entities:?}") };
    let child_id = scene_record_id(world, child).unwrap();
    assert_eq!(world.get::<me_ecs::ParentEntity>(child).unwrap().0, root);
    assert_eq!(world.get::<crate::UiCanvas>(root).unwrap().camera_binding.target(), Some(child));
    for slot in CanvasBindingSlot::ALL {
        let target = match slot {
            CanvasBindingSlot::ScrollbarScrollRect | CanvasBindingSlot::VirtualListScrollRect => scroll,
            _ => child,
        };
        let stable_id = scene_record_id(world, target).unwrap();
        let binding = slot.binding(world, root).unwrap();
        assert_eq!(binding, RuntimeCanvasEntityBinding::Entity { entity: target, stable_id }, "{slot:?}");
        assert_eq!(binding.status(world), crate::CanvasEntityBinding::Entity(stable_id), "{slot:?}");
    }
    assert_eq!(CanvasBindingSlot::ScrollbarHandle.resolve(world, root), Ok(child));
    assert_eq!(CanvasBindingSlot::ScrollbarScrollRect.resolve(world, root), Ok(scroll));
    let follow = world.get::<me_render::CameraFollow2D>(root).unwrap();
    assert_eq!(follow.target, me_render::RuntimeEntityBinding::Entity { entity: child, stable_id: child_id });
    let animation = world.get::<AnimationPlayer2D>(root).unwrap();
    assert_eq!(animation.bindings()[&3], RuntimeAnimationTarget2D::Entity { entity: child, stable_id: child_id });
    assert_eq!(animation.bindings()[&5], RuntimeAnimationTarget2D::Missing(1));
    assert_eq!(world.get::<ScriptComponents>(root).unwrap().slots[0].fields[0].value,
        ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(child, child_id)));
    let root_id = scene_record_id(world, root).unwrap();
    for (entity, source_id) in [(root, 100), (child, 200), (scroll, 300), (content, 400)] {
        let link = world.get::<PrefabInstanceNode>(entity).unwrap();
        assert_eq!((link.instance_root, link.instance_root_id, link.source_entity_id), (root, root_id, source_id));
    }
}

#[test]
fn prefab_links_roundtrip_copy_and_restore_without_sources() {
    let dir = TestDir::new("roundtrip");
    let mut world = World::new();
    let unrelated = world.spawn((SceneName("Ordinary".into()), LocalTransform::default())).id();
    let a = instantiate_linked_prefab(&mut world, &template(), source(), Vec3::NEG_X).unwrap();
    let b = instantiate_linked_prefab(&mut world, &template(), source(), Vec3::X).unwrap();
    let copy = capture_scene_subtree(&mut world, a[0]).unwrap();
    let mut log = TransactionLog::default();
    let (_, c) = log.apply(&mut world, TransactionBatch { label: "Paste".into(), ops: vec![SceneOp::PasteSubtree {
        subtree: Box::new(copy), parent: None, root_offset: [0.0; 3],
    }] }).unwrap();
    let saved_ids: Vec<_> = a.iter().chain(&b).chain(&c).map(|&entity| scene_record_id(&world, entity).unwrap()).collect();
    let unique: std::collections::HashSet<_> = saved_ids.iter().copied().collect();
    assert_eq!(unique.len(), saved_ids.len());
    assert!(!unique.contains(&1));
    for entities in [&a, &b, &c] { assert_bindings(&world, entities); }
    log.undo(&mut world).unwrap();
    log.redo(&mut world).unwrap();

    world.get_mut::<PrefabInstanceNode>(a[0]).unwrap().overridden_fields.extend(["name".into(), "active".into(), "name".into()]);
    let snapshot = capture_scene_snapshot(&mut world, "Linked");
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    let restored_instance: Vec<_> = a.iter().map(|entity| restored[&entity.to_bits()]).collect();
    assert_bindings(&world, &restored_instance);
    let document = capture_scene_document(&mut world, "Linked");
    assert!(document.entities.iter().find(|r| r.name == "Ordinary").unwrap().prefab_link.is_none());
    assert!(world.get_entity(unrelated).is_err());
    let ron = dir.0.join("Linked.mscene.ron");
    let bin = dir.0.join("Linked.mscene.bin");
    save_scene_ron(&ron, &document).unwrap();
    save_scene_bin(&bin, &document).unwrap();
    let before = fs::read(&ron).unwrap();
    let authored = load_scene_ron(&ron).unwrap();
    let materialized = load_scene_bin(&bin).unwrap();
    assert_eq!(authored, materialized);
    assert_eq!(authored, document);
    assert_eq!(String::from_utf8_lossy(&before).matches("prefab_link:").count(), saved_ids.len());
    assert_eq!(String::from_utf8_lossy(&before).matches("overridden_fields:").count(), 1);
    save_scene_ron(&ron, &authored).unwrap();
    assert_eq!(fs::read(&ron).unwrap(), before);

    let mut player_world = World::new();
    let ids = try_restore_scene_snapshot(&mut player_world, &materialized).unwrap();
    for instance in saved_ids.chunks_exact(a.len()) {
        let entities: Vec<_> = instance.iter().map(|id| ids[id]).collect();
        assert_bindings(&player_world, &entities);
    }
    let root = player_world.get::<PrefabInstanceNode>(ids[&saved_ids[0]]).unwrap();
    assert_eq!(root.source_state, PrefabSourceState::MissingAsset);
    assert_eq!(root.overridden_fields.iter().map(String::as_str).collect::<Vec<_>>(), ["active", "name"]);
    assert_eq!(player_world.get::<LocalTransform>(ids[&saved_ids[0]]).unwrap().translation, [-1.0, 0.0, 0.0]);
    assert_eq!(player_world.get::<LocalTransform>(ids[&saved_ids[a.len()]]).unwrap().translation, [1.0, 0.0, 0.0]);
}

#[test]
fn prefab_registry_tracks_four_states_and_rename_read_only() {
    let dir = TestDir::new("registry");
    let text = ron::to_string(&template()).unwrap();
    let asset = me_asset::create_prefab_asset(&dir.0, &source().path, text.as_bytes()).unwrap();
    let requested = PrefabSourceRef::from(&asset);
    let moved = dir.0.join("assets/Moved.prefab.ron");
    let old_meta = me_asset::AssetMeta::sidecar_path(&asset.path);
    let moved_meta = me_asset::AssetMeta::sidecar_path(&moved);
    let initial_meta = fs::read(&old_meta).unwrap();
    fs::rename(&asset.path, &moved).unwrap();
    fs::rename(old_meta, &moved_meta).unwrap();
    let mut registry = PrefabSourceRegistry::scan(&dir.0).unwrap();
    let resolved = registry.register(&requested);
    assert!(matches!(&resolved.state, PrefabSourceState::Resolved { resolved_path, source_schema_version: 2, .. } if resolved_path == "assets/Moved.prefab.ron"));
    assert_eq!(resolved.template.as_ref().unwrap().schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(fs::read(&moved).unwrap(), text.as_bytes());
    assert_eq!(fs::read(&moved_meta).unwrap(), initial_meta);

    let mut world = World::new();
    let entities = instantiate_linked_prefab(&mut world, &template(), requested.clone(), Vec3::Y).unwrap();
    let mut snapshot = capture_scene_document(&mut world, "Rename");
    registry.refresh_document_links(&mut snapshot);
    assert_eq!(snapshot.entities[0].prefab_link.as_ref().unwrap().source.path, "assets/Moved.prefab.ron");
    let mut assert_state = |registry: &mut PrefabSourceRegistry, expected: PrefabSourceState| {
        registry.reload(&dir.0).unwrap();
        registry.refresh_live_nodes(&mut world);
        assert_eq!(registry.get(&requested).unwrap().state, expected);
        assert_eq!(world.get::<PrefabInstanceNode>(entities[0]).unwrap().source_state, expected);
        assert_eq!(world.get::<PrefabInstanceNode>(entities[0]).unwrap().source, requested);
        assert_bindings(&world, &entities);
    };

    fs::remove_file(&moved).unwrap();
    assert_state(&mut registry, PrefabSourceState::MissingAsset);
    fs::write(&moved, "(schema_version:").unwrap();
    registry.reload(&dir.0).unwrap();
    let state = registry.get(&requested).unwrap().state.clone();
    assert!(matches!(state, PrefabSourceState::InvalidAsset { .. }));
    assert_state(&mut registry, state);
    fs::write(&moved, format!("(schema_version: {}, other_fields: [1, 2])", SCENE_SCHEMA_VERSION + 1)).unwrap();
    assert_state(&mut registry, PrefabSourceState::UnsupportedVersion { found_version: SCENE_SCHEMA_VERSION + 1, max_supported: SCENE_SCHEMA_VERSION });
    fs::write(&moved, text).unwrap();
    assert_state(&mut registry, PrefabSourceState::Resolved {
        resolved_guid: requested.guid, resolved_path: "assets/Moved.prefab.ron".into(), source_schema_version: 2,
    });
}

#[test]
fn prefab_exports_subtree_and_transacts_external_binding_in_place() {
    let dir = TestDir::new("export");
    let outside = record(300, "Outside", "None", "");
    let mut root = record(100, "Root", "Some(300)", r#"
        sibling_index: 2, rect_transform: Some((anchored_position: (4.0, 7.0))),
        ui_canvas: Some((camera_binding: Entity(300), first_selected: Entity(200))),
        animation_player_2d: Some((bindings: [(slot: 2, target: Entity(300)), (slot: 3, target: Entity(200))])),
        scripts: [(slot_id: 3, script_path: "assets/test.js", fields: [(name: "target", value: EntityRef(Entity(300)))])],
    "#);
    root.translation = [1.0, 2.0, 3.0];
    let later = record(200, "Later", "Some(100)", "sibling_index: 5, rect_transform: Some(())");
    let earlier = record(201, "Earlier", "Some(100)", "sibling_index: 1");
    let scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Export".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: vec![outside, root, later, earlier] };
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene);
    let root = ids[&100];
    let saved = save_prefab_subtree(&mut world, root, &dir.0, &source().path).unwrap();
    let prefab: PrefabAsset = ron::from_str(&fs::read_to_string(&saved.asset.path).unwrap()).unwrap();
    assert_eq!(prefab, capture_prefab_subtree(&mut world, root).unwrap().prefab);
    assert_eq!(prefab.entities.iter().map(|record| record.stable_id).collect::<Vec<_>>(), [100, 201, 200]);
    let record = &prefab.entities[0];
    assert_eq!((record.parent_id, record.sibling_index, record.translation), (None, 0, [0.0; 3]));
    assert_eq!(record.rect_transform.unwrap().anchored_position, [0.0; 2]);
    assert_eq!(record.ui_canvas.unwrap().camera_binding, crate::CanvasEntityBinding::Unassigned);
    assert_eq!(record.ui_canvas.unwrap().first_selected, crate::CanvasEntityBinding::Entity(200));
    assert_eq!(record.animation_player_2d.as_ref().unwrap().bindings.len(), 1);
    assert_eq!(record.scripts[0].fields[0].value, ScriptFieldValue::EntityRef(ScriptEntityRef::Unassigned));
    assert!(prefab.entities.iter().all(|record| record.prefab_link.is_none()));

    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch { label: "Save As Prefab".into(), ops: vec![SceneOp::SetPrefabLinks(saved.links)] }).unwrap();
    let node = world.get::<PrefabInstanceNode>(root).unwrap();
    assert_eq!(node.overridden_fields.iter().map(String::as_str).collect::<Vec<_>>(),
        ["animation_player_2d.bindings.2", "scripts.3.target", "ui_canvas.camera_binding"]);
    assert_eq!(world.get::<crate::UiCanvas>(root).unwrap().camera_binding.target(), Some(ids[&300]));
    assert_eq!(world.get::<LocalTransform>(root).unwrap().translation, [1.0, 2.0, 3.0]);
    assert_eq!(world.get::<me_ecs::ParentEntity>(root).unwrap().0, ids[&300]);
    log.undo(&mut world).unwrap();
    assert!(world.get::<PrefabInstanceNode>(root).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<PrefabInstanceNode>(ids[&200]).unwrap().instance_root, root);
}

#[test]
fn prefab_reads_released_mscene22_and_legacy_ron_without_links() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures");
    let ron = load_scene_ron(&fixtures.join("particle_flipbook_v22.ron")).unwrap();
    let bin = load_scene_bin(&fixtures.join("particle_flipbook_v22.bin")).unwrap();
    assert_eq!(bin, ron);
    assert_eq!(bin.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(bin.entities.len(), 4);
    assert!(bin.entities.iter().all(|record| record.prefab_link.is_none()));
    assert_eq!(bin.entities.iter().find(|record| record.stable_id == 23).unwrap().ui_image.as_ref().unwrap().fill.amount, 0.375);
}

#[test]
fn prefab_reads_frozen_v24_camera_and_particles_and_resaves() {
    use me_render::{CameraProjection, SceneEntityBinding};

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/prefab_link_v24");
    let bin = fixture.with_extension("bin");
    // Written by the baseline MSCENE24 writer at f48984e.
    assert!(fs::read(&bin).unwrap().starts_with(b"MSCENE24"));
    let scene = load_scene_bin(&bin).unwrap();
    assert_eq!(scene, load_scene_ron(&fixture.with_extension("ron")).unwrap());
    assert!(scene.entities.iter().all(|record| record.prefab_link.is_none()));
    assert_eq!(scene.entities[0].camera.unwrap().projection, CameraProjection::Orthographic);
    let follow = scene.entities[0].camera_follow_2d.as_ref().unwrap();
    assert_eq!((follow.target, follow.offset), (SceneEntityBinding::Entity(50), [2.5, -1.25]));
    assert_eq!(scene.entities[1].camera_follow_2d.as_ref().unwrap().target, SceneEntityBinding::Missing(50));
    let particles = scene.entities[4].particle_system_2d.as_ref().unwrap();
    assert_eq!(particles.flipbook.mode, me_vfx::ParticleFlipbookMode2D::FixedFps { fps: 24.0 });
    assert_eq!(particles.flipbook.frames.len(), 2);

    let dir = TestDir::new("v24-migration");
    let output = dir.0.join("upgrade.mscene.bin");
    save_scene_bin(&output, &scene).unwrap();
    assert!(fs::read(&output).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&output).unwrap(), scene);
}

#[test]
fn prefab_reads_frozen_v26_and_saves_joint_v27_document() {
    // These bytes were emitted by the a580d1a scene writer.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/prefab-legacy-v26");
    let bin = fixture.with_extension("bin");
    assert!(fs::read(&bin).unwrap().starts_with(b"MSCENE26"));
    let mut scene = load_scene_bin(&bin).unwrap();
    assert_eq!(scene, load_scene_ron(&fixture.with_extension("ron")).unwrap());
    assert_eq!(scene.physics_3d.gravity, [1.5, -1.62, 0.75]);
    assert!(scene.entities.iter().all(|record| record.prefab_link.is_none()));
    let record = scene.entities.iter_mut().find(|record| record.stable_id == 23).unwrap();
    assert_eq!(record.sprite.as_ref().unwrap().normal_scale, 1.75);
    assert_eq!(record.light_2d.as_ref().unwrap().height, 2.5);
    assert_eq!(record.rigid_body_3d.unwrap().kind, me_physics::BodyKind::KinematicPosition);
    assert_eq!(record.collider_3d.unwrap().collision_mask, (1 << 31) | 1);
    record.prefab_link = Some(crate::SerializedPrefabLink {
        source: crate::PrefabSourceRef { guid: None, path: "assets/Test.prefab.ron".into() },
        instance_root_id: 23, source_entity_id: 101, overridden_fields: ["name".into()].into(),
    });
    let dir = TestDir::new("v26-migration");
    let output = dir.0.join("upgrade.mscene.bin");
    save_scene_bin(&output, &scene).unwrap();
    assert!(fs::read(&output).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&output).unwrap(), scene);
}

#[test]
fn prefab_legacy_instantiate_keeps_name_overrides_and_unlinked_entities() {
    let mut world = World::new();
    let entities = instantiate_prefab(&mut world, &template(), Vec3::X, &[PrefabOverride {
        target_name: "Child".into(), translation: Some([7.0, 8.0, 9.0]), base_color: None,
    }]);
    let find = |name| *entities.iter().find(|&&entity| world.get::<SceneName>(entity).unwrap().0 == name).unwrap();
    let root = find("Root");
    let child = find("Child");
    assert_eq!(world.get::<LocalTransform>(root).unwrap().translation, [1.0, 0.0, 0.0]);
    assert_eq!(world.get::<LocalTransform>(child).unwrap().translation, [7.0, 8.0, 9.0]);
    assert!(entities.iter().all(|&entity| world.get::<PrefabInstanceNode>(entity).is_none()));
}
