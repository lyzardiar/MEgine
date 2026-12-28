use super::*;
use crate::{PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, SceneAsset, SerializedPrefabLink};
use me_base::AssetGuid;
use me_script::model::{ScriptComponents, ScriptSlot};
use std::{fs, path::PathBuf};

fn record(id: u64, name: &str, fields: &str) -> EntityRecord {
    ron::from_str(&format!(r#"(
        stable_id: {id}, name: "{name}", tag: "",
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {fields}
    )"#)).unwrap()
}

fn key(value: &str) -> PrefabFieldId { value.parse().unwrap() }

fn linked(record: &mut EntityRecord, source: &PrefabSourceRef, root: u64, entity: u64) {
    record.prefab_link = Some(SerializedPrefabLink {
        source: source.clone(), instance_root_id: root, source_entity_id: entity, overridden_fields: BTreeSet::new(),
    });
}

fn keys(record: &EntityRecord) -> &BTreeSet<String> { &record.prefab_link.as_ref().unwrap().overridden_fields }

#[test]
fn prefab_v27_link_cannot_have_removed_a_3d_joint() {
    let mut source = record(1, "Root", "");
    source.fixed_joint_3d = Some(me_physics::FixedJoint3D::default().into());
    source.hinge_joint_3d = Some(me_physics::HingeJoint3D::default().into());
    for schema in [27, 28] {
        let mut local = record(1, "Root", "");
        linked(&mut local, &PrefabSourceRef::default(), 1, 1);
        legacy::mark(local.prefab_link.as_mut().unwrap(), schema);
        merge::inherit(&mut local, &source).unwrap();
        assert_eq!(local.fixed_joint_3d.is_some(), schema == 27);
        assert_eq!(local.hinge_joint_3d.is_some(), schema == 27);
        let expected = if schema == 27 { BTreeSet::new() } else { ["fixed_joint_3d".into(), "hinge_joint_3d".into()].into() };
        assert_eq!(keys(&local), &expected);
    }
}

#[test]
fn prefab_legacy_recovers_only_stored_2d_fields_and_component_presence() {
    use me_physics::{RigidBody2D, RigidBodyInterpolation2D};
    use me_render::{Light2D, LineRenderer2D};
    use me_vfx::ParticleSystem2D;
    let mut base = record(1, "Root", "");
    base.light_2d = Some(Light2D::default());
    base.rigid_body_2d = Some(RigidBody2D::default());
    base.particle_system_2d = Some(ParticleSystem2D::default());
    let mut source = base.clone();
    source.light_2d.as_mut().unwrap().height = 5.0;
    source.rigid_body_2d.as_mut().unwrap().interpolation = RigidBodyInterpolation2D::Interpolate;
    source.particle_system_2d.as_mut().unwrap().collision.enabled = true;
    source.line_renderer_2d = Some(LineRenderer2D::default());
    source.one_way_platform_2d = Some(Default::default());
    for schema in [25, 26, 31, 32, 33, 44, 45, 61, 62, 79, 80, 94] {
        let mut local = base.clone();
        linked(&mut local, &PrefabSourceRef::default(), 1, 1);
        legacy::mark(local.prefab_link.as_mut().unwrap(), schema);
        merge::inherit(&mut local, &source).unwrap();
        let expected = [("light_2d.height", 26), ("particle_system_2d.collision", 33), ("rigid_body_2d.interpolation", 45),
            ("line_renderer_2d", 62), ("one_way_platform_2d", 80)].into_iter().filter_map(|(key, first)| (schema >= first).then(|| key.to_owned())).collect();
        assert_eq!(keys(&local), &expected, "schema {schema}");
        assert_eq!(local.line_renderer_2d.is_none(), schema >= 62);
        assert_eq!(local.one_way_platform_2d.is_none(), schema >= 80);
        assert_eq!(local.particle_system_2d.as_ref().unwrap().collision.enabled, schema < 33);
    }
    let mut local = base.clone();
    linked(&mut local, &PrefabSourceRef::default(), 1, 1);
    legacy::mark(local.prefab_link.as_mut().unwrap(), 31);
    local.light_2d = None;
    local.particle_system_2d.as_mut().unwrap().collision.radius_scale = 2.0;
    merge::inherit(&mut local, &source).unwrap();
    assert_eq!(keys(&local), &BTreeSet::from(["particle_system_2d.collision".into()]));
    assert_eq!(local.light_2d, source.light_2d);
}

#[test]
fn prefab_diff_registry_and_canonical_edit() {
    let mut registered = BTreeSet::new();
    for field in fields::HEADER.iter().chain(fields::components().flat_map(|c| std::iter::once(&c.whole).chain(c.fields))) {
        assert!(registered.insert(field.key), "duplicate field {}", field.key);
        assert_eq!(fields::field(field.key).unwrap().key, field.key);
    }
    assert_eq!(fields::components().find(|component| component.whole.key == "mesh").unwrap().fields.len(), 20);
    for valid in ["audio_source", "audio_listener", "audio_source.volume", "audio_listener.enabled",
        "ui_text.line_height_scale", "particle_system_2d.color_gradient", "tilemap.cells", "scripts.17.@enabled",
        "scripts.17.@script", "scripts.17.alpha", "animation_player_2d.bindings.42", "ui_image.fill.amount"] { key(valid); }
    for invalid in ["mesh.typo", "audio_source.clip_id", "audio_source.play_requested", "audio_listener.active",
        "tilemap.chunks.1", "scripts.00.@script", "scripts.1.@field", "ui_image.fill", "animation_player_2d.bindings.0"] {
        assert!(invalid.parse::<PrefabFieldId>().is_err(), "{invalid}");
    }
    assert!(canon_eq(&[0.0_f32, -0.0], &[-0.0, 0.0]).unwrap());
    assert!(!canon_eq(&1.0_f32, &f32::from_bits(1.0_f32.to_bits() + 1)).unwrap());
    assert!(matches!(PrefabFieldValue::new(&Some([0.0, f64::NAN])), Err(PrefabDiffError::NonFinite)));
    assert_ne!(PrefabFieldValue::new(&"NaN").unwrap(), PrefabFieldValue::new(&"inf").unwrap());

    let source = record(1, "Root", "rect_transform: Some((rotation_degrees: 360.0)), ui_slider: Some(())");
    let mut before = source.clone();
    linked(&mut before, &PrefabSourceRef::default(), 1, 1);
    let mut after = before.clone();
    write_prefab_field(&mut after, &key("rect_transform.rotation_degrees"), Some(&PrefabFieldValue::new(&-0.0_f32).unwrap())).unwrap();
    assert!(!track_prefab_edits(&before, &after, Some(&source), &HashMap::new()).unwrap().has_effective_change);
    after.rect_transform.as_mut().unwrap().rotation_degrees = 90.0;
    let edit = track_prefab_edits(&before, &after, Some(&source), &HashMap::new()).unwrap();
    assert!(edit.has_effective_change);
    assert_eq!(edit.overridden_fields, BTreeSet::from(["rect_transform.rotation_degrees".into()]));
    after.prefab_link.as_mut().unwrap().overridden_fields = edit.overridden_fields;
    let edit = track_prefab_edits(&after, &before, Some(&source), &HashMap::new()).unwrap();
    assert!(edit.has_effective_change && edit.overridden_fields.is_empty());

    let mut rejected = before.clone();
    rejected.ui_slider.as_mut().unwrap().value = f32::INFINITY;
    assert!(matches!(track_prefab_edits(&before, &rejected, None, &HashMap::new()), Err(PrefabDiffError::NonFinite)));
    let invalid_source = PrefabAsset { schema_version: crate::SCENE_SCHEMA_VERSION, name: "Invalid".into(), entities: vec![rejected] };
    assert!(upgrade_prefab(invalid_source).is_err());
    let old = before.clone();
    assert!(write_prefab_field(&mut before, &key("ui_slider.value"), Some(&PrefabFieldValue::new(&"invalid").unwrap())).is_err());
    assert_eq!(before, old);
}

#[test]
fn prefab_diff_asset_hints_and_sparse_tile_contents() {
    let mut source = record(1, "Tiles", "sprite: Some(()), tilemap: Some(())");
    let sprite = source.sprite.as_mut().unwrap();
    sprite.sprite_guid = Some(AssetGuid::from_hash(b"sprite"));
    sprite.sprite_path = "assets/before.png".into();
    let map = source.tilemap.as_mut().unwrap();
    let guids = [AssetGuid::from_hash(b"a"), AssetGuid::from_hash(b"b")];
    map.tiles = guids.into_iter().enumerate().map(|(i, tile_guid)| crate::format::SerializedTileRef { tile_guid, tile_path: format!("assets/{i}.tile.ron") }).collect();
    map.chunks = vec![crate::format::SerializedTileChunk { coord: [0, 0], cells: vec![crate::format::SerializedTileCell { index: 42, tile_index: 0 }] }];
    let mut instance = source.clone();
    instance.sprite.as_mut().unwrap().sprite_path = "assets/after.png".into();
    let map = instance.tilemap.as_mut().unwrap();
    map.tiles.swap(0, 1);
    map.tiles[1].tile_path = "assets/moved.tile.ron".into();
    map.chunks[0].cells[0].tile_index = 1;
    assert!(diff_prefab_instance(&instance, Some(&source), &HashMap::new()).unwrap().is_empty());
    instance.tilemap.as_mut().unwrap().chunks[0].cells[0].tile_index = 0;
    let diff = diff_prefab_instance(&instance, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(diff.iter().map(|item| item.field.as_str()).collect::<Vec<_>>(), ["tilemap.cells"]);
    copy_prefab_field(&mut instance, &source, &HashMap::new(), &key("tilemap.cells")).unwrap();
    assert!(diff_prefab_instance(&instance, Some(&source), &HashMap::new()).unwrap().is_empty());
}

struct TestDir(PathBuf);

#[test]
fn sprite_adaptive_archive_prefab_keeps_hidden_fields_as_overrides() {
    let source = record(1, "Sprite", "sprite: Some((draw_mode: Sliced))");
    let mut instance = source.clone();
    let sprite = instance.sprite.as_mut().unwrap();
    sprite.tile_mode = me_base::SpriteTileMode::Adaptive;
    sprite.adaptive_threshold = 0.75;
    let diff = diff_prefab_instance(&instance, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(diff.iter().map(|item| item.field.as_str()).collect::<Vec<_>>(), ["sprite.adaptive_threshold", "sprite.tile_mode"]);

    let mut saved = source.clone();
    for field in ["sprite.tile_mode", "sprite.adaptive_threshold"] {
        copy_prefab_field(&mut saved, &instance, &HashMap::new(), &key(field)).unwrap();
    }
    assert_eq!(saved, instance);
}

impl TestDir {
    fn new() -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-2cf75ca5")
            .join(format!("sources-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("assets/Test.prefab.ron"));
        let _ = fs::remove_file(self.0.join("assets/Test.prefab.ron.meta"));
        let _ = fs::remove_dir(self.0.join("assets"));
        let _ = fs::remove_dir(&self.0);
    }
}

fn node(scene: &SceneAsset, id: u64) -> &EntityRecord { scene.entities.iter().find(|record| record.stable_id == id).unwrap() }
fn node_mut(scene: &mut SceneAsset, id: u64) -> &mut EntityRecord { scene.entities.iter_mut().find(|record| record.stable_id == id).unwrap() }
fn member(scene: &SceneAsset, root: u64, source: u64) -> &EntityRecord {
    scene.entities.iter().find(|record| record.prefab_link.as_ref().is_some_and(|link| (link.instance_root_id, link.source_entity_id) == (root, source))).unwrap()
}

#[test]
fn prefab_reconcile_offline_recovery_topology_and_fill() {
    let dir = TestDir::new();
    let mut root = record(10, "Root", r#"
        rect_transform: Some(()), ui_image: Some((fill: (method: Radial360, origin: 1, amount: 0.25, clockwise: true))),
        ui_canvas: Some((first_selected: Entity(11))), ui_text: Some((text: "Upstream")),
    "#);
    let mut removed = record(11, "To remove", "parent_id: Some(10), rect_transform: Some((anchored_position: (12.0, 34.0)))");
    removed.translation = [2.0, 3.0, 0.0];
    let mut prefab = PrefabAsset { schema_version: crate::SCENE_SCHEMA_VERSION, name: "Upstream".into(), entities: vec![root.clone(), removed.clone()] };
    let original_source = ron::to_string(&prefab).unwrap();
    let asset = me_asset::create_prefab_asset(&dir.0, "assets/Test.prefab.ron", original_source.as_bytes()).unwrap();
    let author = PrefabSourceRef::from(&asset);
    let mut scene = SceneAsset { schema_version: crate::SCENE_SCHEMA_VERSION, name: "Prefabs".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: Vec::new() };
    for (id, child, pos) in [(100, 101, -5.0), (200, 201, 8.0)] {
        let mut local = root.clone();
        local.stable_id = id;
        local.translation = [pos, 1.0, 2.0];
        local.rect_transform.as_mut().unwrap().anchored_position = [pos, 50.0];
        local.ui_canvas.as_mut().unwrap().first_selected = CanvasEntityBinding::Entity(child);
        linked(&mut local, &author, id, 10);
        let mut child_record = removed.clone();
        child_record.stable_id = child;
        child_record.parent_id = Some(id);
        child_record.translation = [2.0, 3.0, 0.0];
        linked(&mut child_record, &author, id, 11);
        scene.entities.extend([local, child_record]);
    }
    let mut attachment = record(300, "Attachment", "parent_id: Some(101), rect_transform: Some(()), ui_canvas: Some((first_selected: Entity(101))), ui_navigation: Some((select_on_up: Missing(1)))");
    attachment.translation = [4.0, 5.0, 0.0];
    scene.entities.push(attachment);
    assert_eq!(NormalizedEntityRef::from_binding(CanvasEntityBinding::Entity(101), &HashMap::from([(101, 11)])), NormalizedEntityRef::InternalPeer(11));
    assert_eq!(NormalizedEntityRef::from_binding(CanvasEntityBinding::Entity(201), &HashMap::from([(101, 11)])), NormalizedEntityRef::ExternalSceneEntity(201));
    let mut registry = PrefabSourceRegistry::scan(&dir.0).unwrap();
    assert!(!reconcile_scene_prefabs(&mut scene, &mut registry).unwrap().has_effective_change);
    fs::remove_file(&asset.path).unwrap();
    registry.reload(&dir.0).unwrap();
    let before = node(&scene, 100).clone();
    let mut edited = before.clone();
    edited.ui_image.as_mut().unwrap().fill.amount = 0.625;
    edited.ui_text = None;
    edited.scripts.push(ScriptSlot { slot_id: 5, script_path: "assets/local.js".into(), ..Default::default() });
    let result = track_prefab_edits(&before, &edited, None, &HashMap::new()).unwrap();
    assert!(result.has_effective_change);
    edited.prefab_link.as_mut().unwrap().overridden_fields = result.overridden_fields;
    *node_mut(&mut scene, 100) = edited;
    let before_reload = scene.clone();
    let offline = reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
    assert_eq!(offline.unresolved_instances, 2);
    assert!(!offline.has_effective_change && !offline.has_link_change);
    assert_eq!(scene, before_reload);

    root.translation = [99.0; 3];
    root.rect_transform.as_mut().unwrap().anchored_position = [99.0; 2];
    root.ui_canvas.as_mut().unwrap().first_selected = CanvasEntityBinding::Entity(13);
    let fill = &mut root.ui_image.as_mut().unwrap().fill;
    fill.amount = 0.625;
    fill.origin = 3;
    fill.clockwise = false;
    root.scripts.push(ScriptSlot { slot_id: 5, script_path: "assets/source.js".into(), ..Default::default() });
    prefab.entities = vec![root, record(12, "New parent", "parent_id: Some(10), sibling_index: 3"), record(13, "New child", "parent_id: Some(12)")];
    let updated_source = ron::to_string(&prefab).unwrap();
    fs::write(&asset.path, &updated_source).unwrap();
    let sidecar = me_asset::AssetMeta::sidecar_path(&asset.path);
    let sidecar_before = fs::read(&sidecar).unwrap();
    registry.reload(&dir.0).unwrap();
    let report = reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
    assert!(report.has_effective_change && report.has_link_change);
    assert_eq!((report.resolved_instances, report.added_entities, report.removed_entities, report.rescued_entities), (2, 4, 2, 1));
    let (a, b) = (node(&scene, 100), node(&scene, 200));
    for (owner, offset) in [(a, -5.0), (b, 8.0)] {
        let id = owner.stable_id;
        let parent = member(&scene, id, 12);
        let child = member(&scene, id, 13);
        assert!(![parent.stable_id, child.stable_id].contains(&1));
        assert_eq!(child.parent_id, Some(parent.stable_id));
        assert_eq!(owner.ui_canvas.unwrap().first_selected, CanvasEntityBinding::Entity(child.stable_id));
        assert_eq!(owner.translation, [offset, 1.0, 2.0]);
        assert_eq!(owner.rect_transform.unwrap().anchored_position, [offset, 50.0]);
        let fill = owner.ui_image.as_ref().unwrap().fill;
        assert_eq!((fill.amount, fill.origin, fill.clockwise), (0.625, 3, false));
        assert_eq!(owner.scripts.iter().find(|slot| slot.slot_id == 5).unwrap().script_path, "assets/source.js");
    }
    assert_ne!(member(&scene, 100, 13).stable_id, member(&scene, 200, 13).stable_id);
    assert!(a.ui_text.is_none() && b.ui_text.is_some());
    assert_eq!(keys(a), &BTreeSet::from(["scripts.6".into(), "ui_text".into()]));
    assert!(keys(b).is_empty());
    assert!(a.scripts.iter().any(|slot| slot.slot_id == 6 && slot.script_path == "assets/local.js"));
    assert!(ScriptComponents::inferred_next_slot_id(&a.scripts) >= 7);
    let rescued = node(&scene, 300);
    assert_eq!((rescued.parent_id, rescued.sibling_index, rescued.translation), (Some(100), 4, [6.0, 8.0, 0.0]));
    assert_eq!(rescued.rect_transform.unwrap().anchored_position, [12.0, 34.0]);
    assert_eq!(rescued.ui_canvas.unwrap().first_selected, CanvasEntityBinding::Missing(101));
    assert_eq!(fs::read_to_string(&asset.path).unwrap(), updated_source);
    assert_eq!(fs::read(&sidecar).unwrap(), sidecar_before);
    let stable = scene.clone();
    let report = reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
    assert!(!report.has_effective_change && !report.has_link_change);
    assert_eq!(scene, stable);
}

#[test]
fn prefab_reconcile_same_value_metadata_is_clean() {
    let mut root = record(10, "Root", "ui_image: Some((fill: (amount: 0.5)))");
    let prefab = PrefabAsset { schema_version: crate::SCENE_SCHEMA_VERSION, name: "Match".into(), entities: vec![root.clone()] };
    let mut world = bevy_ecs::world::World::new();
    let source = PrefabSourceRef::default();
    crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), me_base::Vec3::ZERO).unwrap();
    let mut registry = world.remove_resource::<PrefabSourceRegistry>().unwrap();
    root.stable_id = 100;
    linked(&mut root, &source, 100, 10);
    root.prefab_link.as_mut().unwrap().overridden_fields.insert("ui_image.fill.amount".into());
    let mut scene = SceneAsset { schema_version: crate::SCENE_SCHEMA_VERSION, name: "Same".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: vec![root] };
    let report = reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
    assert!(!report.has_effective_change && report.has_link_change);
    assert!(keys(&scene.entities[0]).is_empty());
}

#[test]
fn prefab_propagates_each_canvas_fill_key_independently() {
    use me_base::ImageFillMethod;
    let source = record(10, "Image", "ui_image: Some((fill: (method: Radial360, origin: 1, amount: 0.5, clockwise: true)))");
    for (field, expected_change) in [
        (PrefabImageFillField::Method, "ui_image.fill.method"),
        (PrefabImageFillField::Origin, "ui_image.fill.origin"),
        (PrefabImageFillField::Amount, "ui_image.fill.amount"),
        (PrefabImageFillField::Clockwise, "ui_image.fill.clockwise"),
    ] {
        let mut edited_source = source.clone();
        let fill = &mut edited_source.ui_image.as_mut().unwrap().fill;
        match field {
            PrefabImageFillField::Method => fill.method = ImageFillMethod::Radial180,
            PrefabImageFillField::Origin => fill.origin = 2,
            PrefabImageFillField::Amount => fill.amount = 0.875,
            PrefabImageFillField::Clockwise => fill.clockwise = false,
        }
        let mut inherited = source.clone();
        linked(&mut inherited, &PrefabSourceRef::default(), 10, 10);
        let mut overridden = inherited.clone();
        overridden.prefab_link.as_mut().unwrap().overridden_fields.insert(field.key().into());
        merge::inherit(&mut inherited, &edited_source).unwrap();
        merge::inherit(&mut overridden, &edited_source).unwrap();
        let difference = diff_prefab_instance(&inherited, Some(&source), &HashMap::new()).unwrap();
        assert_eq!(difference.iter().map(|change| change.field.as_str()).collect::<Vec<_>>(), [expected_change]);
        assert_eq!(overridden.ui_image, source.ui_image);
        assert!(keys(&overridden).contains(field.key()));
        copy_prefab_field(&mut overridden, &edited_source, &HashMap::new(), &key(field.key())).unwrap();
        assert_eq!(overridden.ui_image, inherited.ui_image);
    }
}

#[test]
fn prefab_reconcile_normalizes_coupled_slider_and_component_masks() {
    let source = record(10, "Controls", "ui_slider: Some((value: 0.75, max_value: 0.75)), ui_text: Some(())");
    let mut instance = record(20, "Controls", "ui_slider: Some((value: 0.9)), ui_button: Some(())");
    linked(&mut instance, &PrefabSourceRef::default(), 20, 10);
    instance.prefab_link.as_mut().unwrap().overridden_fields.extend(["ui_slider.value".into(), "ui_button.normal_color".into()]);
    merge::inherit(&mut instance, &source).unwrap();
    assert_eq!(instance.ui_slider.as_ref().unwrap().value, 0.75);
    assert!(instance.ui_button.is_none() && instance.ui_text.is_some());
    assert!(keys(&instance).is_empty());
}

#[test]
fn static_mesh_source_and_primitive_are_one_reversible_prefab_field() {
    let mut source = record(1, "Filter", "");
    source.mesh = Some(crate::format::SerializedMeshRenderer::from(&me_render::MeshRenderer::default()));
    let mut instance = source.clone();
    let binding = crate::skinning_3d::StaticMesh3D { model_guid: Some(AssetGuid::from_hash(b"model")), model_path: "assets/A.glb".into() };
    let field = key("mesh.mesh_id");
    write_prefab_field(&mut instance, &field, Some(&PrefabFieldValue::new(&binding).unwrap())).unwrap();
    assert_eq!(instance.mesh.as_ref().unwrap().mesh_id, crate::skinning_3d::UNRESOLVED_MESH);
    let diff = diff_prefab_instance(&instance, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(diff.iter().map(|change| change.field.as_str()).collect::<Vec<_>>(), ["mesh.mesh_id"]);
    let mut clone = source.clone();
    write_prefab_field(&mut clone, &key("mesh"), read_prefab_field(&instance, &key("mesh")).unwrap().as_ref()).unwrap();
    assert_eq!(clone.static_mesh_3d.as_ref(), Some(&binding));
    write_prefab_field(&mut clone, &field, read_prefab_field(&source, &field).unwrap().as_ref()).unwrap();
    assert_eq!(clone, source);
    clone.skinned_mesh_3d = Some(Default::default());
    assert!(write_prefab_field(&mut clone, &field, Some(&PrefabFieldValue::new(&binding).unwrap())).is_err());
}

#[test]
fn mesh_texture_overrides_compare_authored_identity_and_revert_by_channel() {
    use crate::{MeshTextureRef, MeshTextureRefs};

    let mut source = record(1, "Material", "");
    source.mesh = Some(crate::format::SerializedMeshRenderer::from(&me_render::MeshRenderer::default()));
    source.mesh_textures = Some(MeshTextureRefs {
        base: Some(MeshTextureRef { guid: Some(AssetGuid::from_hash(b"base")), path: "assets/Base.png".into() }),
        normal: Some(MeshTextureRef { guid: None, path: "assets/Normal.png".into() }),
        ..Default::default()
    });
    let mut local = source.clone();
    linked(&mut local, &PrefabSourceRef::default(), 1, 1);
    local.mesh_textures.as_mut().unwrap().base.as_mut().unwrap().path = "assets/Moved.png".into();
    local.mesh.as_mut().unwrap().albedo_tex = 31;
    local.mesh.as_mut().unwrap().normal_tex = 13;
    assert!(diff_prefab_instance(&local, Some(&source), &HashMap::new()).unwrap().is_empty());
    assert_eq!(read_prefab_field(&local, &key("mesh")).unwrap(), read_prefab_field(&source, &key("mesh")).unwrap());

    let before = local.clone();
    let normal = key("mesh.normal_tex");
    let local_normal = MeshTextureRef { guid: None, path: "assets/LocalNormal.png".into() };
    write_prefab_field(&mut local, &normal, Some(&PrefabFieldValue::new(&local_normal).unwrap())).unwrap();
    let edits = track_prefab_edits(&before, &local, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(edits.overridden_fields, BTreeSet::from(["mesh.normal_tex".into()]));
    local.prefab_link.as_mut().unwrap().overridden_fields = edits.overridden_fields;
    assert_eq!(local.mesh.as_ref().unwrap().albedo_tex, 0);
    assert_eq!(local.mesh.as_ref().unwrap().normal_tex, 0);

    source.mesh_textures.as_mut().unwrap().base = Some(MeshTextureRef {
        guid: Some(AssetGuid::from_hash(b"replacement")), path: "assets/Base.png".into(),
    });
    merge::inherit(&mut local, &source).unwrap();
    assert_eq!(local.mesh_textures.as_ref().unwrap().base, source.mesh_textures.as_ref().unwrap().base);
    assert_eq!(local.mesh_textures.as_ref().unwrap().normal.as_ref(), Some(&local_normal));

    let mut applied = source.clone();
    write_raw(&mut applied, normal.as_str(), read_prefab_field(&local, &normal).unwrap().as_ref()).unwrap();
    assert_eq!(applied.mesh_textures.as_ref().unwrap().normal.as_ref(), Some(&local_normal));
    copy_prefab_field(&mut local, &source, &HashMap::new(), &normal).unwrap();
    assert_eq!(local.mesh_textures, source.mesh_textures);

    let marker = me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO;
    let albedo = key("mesh.albedo_tex");
    write_prefab_field(&mut local, &albedo, Some(&PrefabFieldValue::new(&marker).unwrap())).unwrap();
    assert!(local.mesh_textures.as_ref().unwrap().base.is_none());
    assert_eq!(local.mesh_textures.as_ref().unwrap().normal, source.mesh_textures.as_ref().unwrap().normal);
    assert_eq!(read_prefab_field(&local, &albedo).unwrap().unwrap().decode::<u32>().unwrap(), marker);
}

#[test]
fn mesh_texture_whole_override_accepts_legacy_payloads_and_keeps_model_fallback() {
    use crate::{MeshTextureRef, MeshTextureRefs, format::SerializedMeshRenderer, skinning_3d::{StaticMesh3D, UNRESOLVED_MESH}};
    use me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO;

    let mesh = SerializedMeshRenderer::from(&me_render::MeshRenderer { albedo_tex: MODEL_SOURCE_ALBEDO, ..Default::default() });
    let binding = StaticMesh3D { model_guid: None, model_path: "assets/Model.glb".into() };
    let textures = MeshTextureRefs {
        base: None, normal: Some(MeshTextureRef { guid: None, path: "assets/Normal.png".into() }), ..Default::default()
    };
    let mut source = record(1, "Material", "");
    source.mesh = Some(SerializedMeshRenderer { mesh_id: UNRESOLVED_MESH, normal_tex: 71, ..mesh.clone() });
    source.static_mesh_3d = Some(binding.clone());
    source.mesh_textures = Some(textures.clone());

    let whole = key("mesh");
    let mut instance = record(2, "Instance", "");
    copy_prefab_field(&mut instance, &source, &HashMap::new(), &whole).unwrap();
    assert_eq!(instance.static_mesh_3d, Some(binding.clone()));
    assert_eq!(instance.mesh_textures.as_ref(), Some(&textures));
    assert_eq!(instance.mesh.as_ref().unwrap().albedo_tex, MODEL_SOURCE_ALBEDO);
    assert_eq!(instance.mesh.as_ref().unwrap().normal_tex, 0);
    write_prefab_field(&mut instance, &key("mesh.normal_tex"), Some(&PrefabFieldValue::new(&17u32).unwrap())).unwrap();
    assert!(instance.mesh_textures.is_none());
    assert_eq!(instance.mesh.as_ref().unwrap().normal_tex, 17);

    for (payload, expected) in [
        (PrefabFieldValue::new(&mesh).unwrap(), None),
        (PrefabFieldValue::new(&(mesh.clone(), binding.clone())).unwrap(), Some(binding)),
    ] {
        copy_prefab_field(&mut instance, &source, &HashMap::new(), &whole).unwrap();
        write_prefab_field(&mut instance, &whole, Some(&payload)).unwrap();
        assert_eq!(instance.static_mesh_3d, expected);
        assert!(instance.mesh_textures.is_none());
        assert_eq!(instance.mesh.as_ref().unwrap().albedo_tex, MODEL_SOURCE_ALBEDO);
    }
    copy_prefab_field(&mut instance, &source, &HashMap::new(), &whole).unwrap();
    write_prefab_field(&mut instance, &whole, None).unwrap();
    assert!(instance.mesh.is_none() && instance.static_mesh_3d.is_none() && instance.mesh_textures.is_none());
}

#[test]
fn prefab_mesh_patch_retains_only_matching_live_texture_layers() {
    use bevy_ecs::world::World;
    use crate::{MeshTextureRef, MeshTextureRefs, format::{SerializedMeshRenderer, apply_record_patch}};
    use me_render::MeshRenderer;

    let base = MeshTextureRef { guid: Some(AssetGuid::from_hash(b"base")), path: "assets/Base.png".into() };
    let normal = MeshTextureRef { guid: None, path: "assets/Normal.png".into() };
    let refs = MeshTextureRefs { base: Some(base), normal: Some(normal), ..Default::default() };
    let mut before = record(1, "Material", "");
    before.mesh = Some(SerializedMeshRenderer::from(&MeshRenderer::default()));
    before.mesh_textures = Some(refs.clone());
    let mut world = World::new();
    let entity = world.spawn((MeshRenderer { albedo_tex: 37, normal_tex: 51, ..Default::default() }, refs)).id();
    let layers = |world: &World| {
        let mesh = world.get::<MeshRenderer>(entity).unwrap();
        (mesh.albedo_tex, mesh.normal_tex)
    };

    let mut edited = before.clone();
    edited.mesh.as_mut().unwrap().roughness = 0.25;
    edited.mesh_textures.as_mut().unwrap().base.as_mut().unwrap().path = "assets/Moved.png".into();
    apply_record_patch(&mut world, entity, &before, &edited, &HashMap::new(), None);
    assert_eq!(layers(&world), (37, 51));
    assert_eq!(world.get::<MeshTextureRefs>(entity), edited.mesh_textures.as_ref());

    let mut replaced = edited.clone();
    replaced.mesh_textures.as_mut().unwrap().base.as_mut().unwrap().guid = Some(AssetGuid::from_hash(b"replacement"));
    apply_record_patch(&mut world, entity, &edited, &replaced, &HashMap::new(), None);
    assert_eq!(layers(&world), (0, 51));
    world.get_mut::<MeshRenderer>(entity).unwrap().albedo_tex = 90;
    apply_record_patch(&mut world, entity, &replaced, &edited, &HashMap::new(), None);
    assert_eq!(layers(&world), (0, 51));

    world.get_mut::<MeshTextureRefs>(entity).unwrap().normal.as_mut().unwrap().path = "assets/Other.png".into();
    apply_record_patch(&mut world, entity, &edited, &before, &HashMap::new(), None);
    assert_eq!(layers(&world), (0, 0));
    assert_eq!(world.get::<MeshTextureRefs>(entity), before.mesh_textures.as_ref());
}

#[test]
fn caret_width_prefab_override_keeps_the_existing_edit_style_key() {
    let mut source = record(1, "Input", "");
    let legacy = ron::from_str::<crate::InputFieldEditStyle>("(caret_blink_interval_ms:275)").unwrap();
    assert_eq!(legacy.caret_width, 2);
    source.ui_input_field = Some(crate::SerializedUiInputField {
        edit_style: Some(legacy),
        ..Default::default()
    });
    let mut before = source.clone();
    linked(&mut before, &PrefabSourceRef::default(), 1, 1);
    let mut after = before.clone();
    let property = "ui_input_field.edit_style";
    let style = Some(crate::InputFieldEditStyle { caret_width: 4, ..legacy });
    write_prefab_field(&mut after, &key(property), Some(&PrefabFieldValue::new(&style).unwrap())).unwrap();
    assert_eq!(after.ui_input_field.as_ref().unwrap().edit_style, style);
    let edit = track_prefab_edits(&before, &after, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(edit.overridden_fields, BTreeSet::from([property.into()]));
}

#[test]
fn end_edit_prefab_override_keeps_submit_and_change_separate() {
    let mut source = record(1, "Input", "");
    source.ui_input_field = Some(crate::SerializedUiInputField::default());
    let mut before = source.clone();
    linked(&mut before, &PrefabSourceRef::default(), 1, 1);
    let mut after = before.clone();
    let property = "ui_input_field.on_end_edit";
    let callback = crate::InputTextBinding::ScriptCallback { fn_name: "finished".into() };
    write_prefab_field(&mut after, &key(property), Some(&PrefabFieldValue::new(&callback).unwrap())).unwrap();
    let edit = track_prefab_edits(&before, &after, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(edit.overridden_fields, BTreeSet::from([property.into()]));
}

#[test]
fn text_lines_prefab_properties_are_independent_of_text_and_each_other() {
    let mut source = record(1, "Label", "");
    source.ui_text = Some(crate::UiText::default());
    let mut before = source.clone();
    linked(&mut before, &PrefabSourceRef::default(), 1, 1);
    for property in ["ui_text.underline", "ui_text.strikethrough"] {
        let mut after = before.clone();
        write_prefab_field(&mut after, &key(property), Some(&PrefabFieldValue::new(&true).unwrap())).unwrap();
        let edit = track_prefab_edits(&before, &after, Some(&source), &HashMap::new()).unwrap();
        assert_eq!(edit.overridden_fields, BTreeSet::from([property.into()]));
    }
}

#[test]
fn ui_text_auto_size_is_one_independent_prefab_override() {
    let mut source = record(1, "Label", "");
    source.ui_text = Some(crate::UiText::default());
    let mut before = source.clone();
    linked(&mut before, &PrefabSourceRef::default(), 1, 1);
    let mut after = before.clone();
    let size = crate::UiTextAutoSize { enabled: true, min: 10.0, max: 31.5 };
    write_prefab_field(&mut after, &key("ui_text.auto_size"), Some(&PrefabFieldValue::new(&size).unwrap())).unwrap();
    assert_eq!(after.ui_text.as_ref().unwrap().auto_size, size);
    let edit = track_prefab_edits(&before, &after, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(edit.overridden_fields, BTreeSet::from(["ui_text.auto_size".into()]));
}

#[test]
fn raycast_padding_tracks_image_and_text_as_independent_prefab_fields() {
    let mut source = record(1, "Graphic", "");
    source.ui_image = Some(crate::UiImage::default());
    source.ui_text = Some(crate::UiText::default());
    let mut before = source.clone();
    linked(&mut before, &PrefabSourceRef::default(), 1, 1);
    let mut after = before.clone();
    let image = [-4.0_f32, 2.0, 3.0, 4.0];
    let label = [1.0_f32, -2.0, 8.0, 3.0];
    for (name, padding) in [("ui_image.raycast_padding", image), ("ui_text.raycast_padding", label)] {
        write_prefab_field(&mut after, &key(name), Some(&PrefabFieldValue::new(&padding).unwrap())).unwrap();
    }
    assert_eq!(after.ui_image.as_ref().unwrap().raycast_padding, image);
    assert_eq!(after.ui_text.as_ref().unwrap().raycast_padding, label);
    let edit = track_prefab_edits(&before, &after, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(edit.overridden_fields, BTreeSet::from(["ui_image.raycast_padding".into(), "ui_text.raycast_padding".into()]));
    after.prefab_link.as_mut().unwrap().overridden_fields = edit.overridden_fields;
    let mut reset = after.clone();
    reset.ui_image = source.ui_image.clone();
    let edit = track_prefab_edits(&after, &reset, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(edit.overridden_fields, BTreeSet::from(["ui_text.raycast_padding".into()]));
}

#[test]
fn prefab_audio_untracked_legacy_deltas_readd_and_source_removal_keep_local_values() {
    let source = record(10, "Audio", "audio_source: Some((volume: 0.5, pitch: 1.0)), audio_listener: Some(())");
    let mut legacy = record(20, "Audio", "audio_source: Some((volume: 0.25, pitch: 1.0))");
    linked(&mut legacy, &PrefabSourceRef::default(), 20, 10);
    let before = legacy.clone();
    merge::inherit(&mut legacy, &source).unwrap();
    assert_eq!(legacy, before); // No keys distinguish old edits or removals from inherited audio.
    legacy.audio_source.as_mut().unwrap().pitch = 1.5;
    let expected = BTreeSet::from(["audio_source.volume".to_owned(), "audio_source.pitch".to_owned()]);
    let edit = track_prefab_edits(&before, &legacy, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(edit.overridden_fields, expected);
    legacy.prefab_link.as_mut().unwrap().overridden_fields = edit.overridden_fields;
    let mut absent = before.clone();
    absent.audio_source = None;
    absent.prefab_link.as_mut().unwrap().overridden_fields.insert("audio_source".into());
    let readd = track_prefab_edits(&absent, &legacy, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(readd.overridden_fields, expected);
    let offline = track_prefab_edits(&before, &legacy, None, &HashMap::new()).unwrap();
    assert_eq!(offline.overridden_fields, BTreeSet::from(["audio_source".into()]));

    merge::inherit(&mut legacy, &absent).unwrap();
    assert_eq!(keys(&legacy), &BTreeSet::from(["audio_source".into()]));
    assert_eq!(legacy.audio_source.unwrap().volume, 0.25);
}

#[test]
fn prefab_audio_asset_hints_do_not_override_clip_or_routing() {
    use me_audio::{AudioClipRef, MixerGroupRef};
    use me_project::audio_mixer::MixerGroupId;
    let mut original = record(10, "Audio", "audio_source: Some(())");
    let author = original.audio_source.as_mut().unwrap();
    let guid = AssetGuid::from_hash(b"clip");
    author.clip = AudioClipRef::Asset { guid, path: "assets/bell.wav".into() };
    author.output_group = Some(MixerGroupRef { id: MixerGroupId::MUSIC, name_hint: "Old name".into() });
    let mut local = original.clone();
    linked(&mut local, &PrefabSourceRef::default(), 10, 10);
    let mut refreshed = local.clone();
    let updated = refreshed.audio_source.as_mut().unwrap();
    updated.clip = AudioClipRef::Asset { guid, path: "assets/renamed.wav".into() };
    updated.output_group.as_mut().unwrap().name_hint = "Music".into();
    let compare = |record: &EntityRecord| track_prefab_edits(&local, record, Some(&original), &HashMap::new()).unwrap();
    assert!(!compare(&refreshed).has_effective_change);
    let updated = refreshed.audio_source.as_mut().unwrap();
    updated.clip = AudioClipRef::Asset { guid: AssetGuid::from_hash(b"another"), path: "assets/renamed.wav".into() };
    updated.output_group.as_mut().unwrap().id = MixerGroupId::SFX;
    assert_eq!(compare(&refreshed).overridden_fields, BTreeSet::from(["audio_source.clip".into(), "audio_source.routing".into()]));
    let mut copied = original.clone();
    for field in ["audio_source.clip", "audio_source.routing"] {
        let field = key(field);
        write_prefab_field(&mut copied, &field, read_prefab_field(&refreshed, &field).unwrap().as_ref()).unwrap();
    }
    assert_eq!(copied.audio_source, refreshed.audio_source);

    // A local choice of a built-in bus must clear any inherited custom output.
    let route = refreshed.audio_source.as_mut().unwrap();
    route.bus = me_audio::AudioBus::Music;
    route.output_group = None;
    refreshed.prefab_audio_tracked = true;
    let edit = compare(&refreshed);
    refreshed.prefab_link.as_mut().unwrap().overridden_fields = edit.overridden_fields;
    merge::inherit(&mut refreshed, &original).unwrap();
    let local = refreshed.audio_source.unwrap();
    assert_eq!((local.bus, local.output_group), (me_audio::AudioBus::Music, None));
}

fn scaled_rescue_fixture() -> (SceneAsset, PrefabSourceRegistry) {
    let mut root = record(10, "Root", "rect_transform: Some(())");
    let source = PrefabSourceRef::default();
    let prefab = PrefabAsset { schema_version: crate::SCENE_SCHEMA_VERSION, name: "Panel".into(), entities: vec![root.clone()] };
    let mut world = bevy_ecs::world::World::new();
    crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), me_base::Vec3::ZERO).unwrap();
    let registry = world.remove_resource::<PrefabSourceRegistry>().unwrap();
    root.stable_id = 100;
    root.parent_id = Some(90);
    linked(&mut root, &source, 100, 10);
    let mut removed = record(101, "Former member", "parent_id: Some(100), rect_transform: Some((anchored_position: (12.0, 34.0), rotation_degrees: 90.0))");
    removed.scale = [2.0, 3.0, 1.0];
    linked(&mut removed, &source, 100, 11);
    let mut child = root.clone();
    child.stable_id = 200;
    child.parent_id = Some(101);
    child.rect_transform.as_mut().unwrap().anchored_position = [3.0, 5.0];
    linked(&mut child, &source, 200, 10);
    let canvas = record(90, "Canvas", "ui_canvas: Some(()), rect_transform: Some(())");
    let scene = SceneAsset { schema_version: crate::SCENE_SCHEMA_VERSION, name: "Rescue".into(), physics_2d: Default::default(),
        physics_3d: Default::default(), audio_startup_snapshot: None, entities: vec![canvas, root, removed, child] };
    (scene, registry)
}

#[test]
fn prefab_rescue_scaled_canvas_attachment_survives_second_reconcile() {
    let (mut scene, mut registry) = scaled_rescue_fixture();
    let report = reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
    assert_eq!((report.removed_entities, report.rescued_entities), (1, 1));
    let child = node(&scene, 200);
    assert_eq!(child.parent_id, Some(100));
    assert_eq!(child.scale, [2.0, 3.0, 1.0]);
    let rect = child.rect_transform.unwrap();
    assert_eq!(rect.rotation_degrees, 90.0);
    assert_eq!(rect.anchored_position, [-3.0, 40.0]);
    assert!(keys(child).contains("transform.scale"));
    assert!(keys(child).contains("rect_transform.rotation_degrees"));
    assert!(!keys(child).contains("rect_transform.anchored_position"));
    let stable = scene.clone();
    reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
    assert_eq!(stable, scene);
}

#[test]
fn prefab_rescue_rejects_canvas_shear_atomically() {
    let (mut scene, mut registry) = scaled_rescue_fixture();
    // Encounter an unrepresentable attachment after one successful staged rescue.
    let mut second = record(201, "Slanted", "parent_id: Some(101), rect_transform: Some((rotation_degrees: 45.0))");
    second.scale = [-0.5, 3.0, 1.0];
    scene.entities.push(second);
    let original = scene.clone();
    let error = reconcile_scene_prefabs(&mut scene, &mut registry).unwrap_err().to_string();
    assert!(error.contains("201") && error.contains("shear"), "{error}");
    assert_eq!(scene, original);
}

#[test]
fn prefab_rescue_scaled_pivot_retains_stretch_across_parent_sizes() {
    use me_base::Vec2;
    use me_base::rect_layout::CanvasRect;
    let mut parent = record(1, "Panel", "rect_transform: Some(())");
    let mut child = record(2, "Icon", "rect_transform: Some(())");
    let panel = crate::RectTransform { anchor_min: [0.0; 2], anchor_max: [1.0; 2], pivot: [0.25, 0.75],
        size_delta: [-40.0, -12.0], anchored_position: [4.0, 7.0], ..Default::default() };
    let icon = crate::RectTransform { anchor_min: [0.125, 0.25], anchor_max: [0.625, 1.0], pivot: [0.75, 0.25],
        size_delta: [10.0, -8.0], anchored_position: [-7.0, 11.0], ..Default::default() };
    parent.rect_transform = Some(panel);
    parent.scale = [-2.0, 0.5, 1.0];
    child.rect_transform = Some(icon);
    child.scale = [0.5, 3.0, 1.0];
    placement::preserve_attachment(&mut child, &[&parent], Vec2::new(800.0, 640.0)).unwrap();
    assert_eq!(child.scale, [-1.0, 1.5, 1.0]);
    for max in [[800.0, 640.0], [320.0, 200.0]] {
        let bounds = CanvasRect { min: [0.0; 2], max };
        let p = placement::rect_spec(panel).solve(bounds);
        let c = placement::rect_spec(icon).solve(p);
        let pivot = Vec2::from_array(p.min) + p.size() * Vec2::from_array(panel.pivot);
        let actual = placement::rect_spec(child.rect_transform.unwrap()).solve(bounds);
        assert_eq!(actual.size(), c.size());
        for corner in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
            let local = (corner - Vec2::from_array(icon.pivot)) * c.size();
            let before = Vec2::from_array(c.min) + c.size() * Vec2::from_array(icon.pivot) + local * Vec2::new(0.5, 3.0);
            let expected = pivot + (before - pivot) * Vec2::new(-2.0, 0.5);
            let after = Vec2::from_array(actual.min) + actual.size() * Vec2::from_array(icon.pivot) + local * Vec2::new(-1.0, 1.5);
            assert!(after.abs_diff_eq(expected, 0.001), "{after:?} != {expected:?}");
        }
    }
}

#[test]
fn mesh_project_texture_override_replaces_one_layer_and_reverts() {
    let mut source = record(1, "Mesh", "");
    let mesh = me_render::MeshRenderer { albedo_tex: 5, normal_tex: 6, orm_tex: 7, emissive_tex: 8, ..Default::default() };
    source.mesh = Some(crate::format::SerializedMeshRenderer::from(&mesh));
    let mut instance = source.clone();
    linked(&mut instance, &PrefabSourceRef::default(), 1, 1);
    let before = instance.clone();
    let normal = key("mesh.normal_tex");
    let orm = key("mesh.orm_tex");
    let emission = key("mesh.emissive_tex");
    let normal_ref = crate::TextureReference { path: "Assets/rock.png".into(), guid: Some(AssetGuid([2; 16])) };
    let orm_ref = crate::TextureReference { path: "Assets/orm.png".into(), guid: Some(AssetGuid([3; 16])) };
    let emission_ref = crate::TextureReference { path: "Assets/emission.png".into(), guid: Some(AssetGuid([4; 16])) };
    write_prefab_field(&mut instance, &normal, Some(&PrefabFieldValue::new(&normal_ref).unwrap())).unwrap();
    write_prefab_field(&mut instance, &orm, Some(&PrefabFieldValue::new(&orm_ref).unwrap())).unwrap();
    write_prefab_field(&mut instance, &emission, Some(&PrefabFieldValue::new(&emission_ref).unwrap())).unwrap();
    let m = instance.mesh.as_ref().unwrap();
    assert_eq!((m.albedo_tex, m.normal_tex, m.orm_tex, m.emissive_tex), (5, 0, 0, 0));
    let maps = instance.mesh_textures.as_ref().unwrap();
    assert_eq!(maps.normal.as_ref(), Some(&normal_ref));
    assert_eq!(maps.orm.as_ref(), Some(&orm_ref));
    assert_eq!(maps.emission.as_ref(), Some(&emission_ref));
    assert_eq!(read_prefab_field(&instance, &normal).unwrap().unwrap().decode::<crate::TextureReference>().unwrap(), normal_ref);
    assert_eq!(read_prefab_field(&instance, &orm).unwrap().unwrap().decode::<crate::TextureReference>().unwrap(), orm_ref);
    assert_eq!(read_prefab_field(&instance, &emission).unwrap().unwrap().decode::<crate::TextureReference>().unwrap(), emission_ref);
    let edit = track_prefab_edits(&before, &instance, Some(&source), &HashMap::new()).unwrap();
    assert_eq!(edit.overridden_fields, BTreeSet::from(["mesh.emissive_tex".into(), "mesh.normal_tex".into(), "mesh.orm_tex".into()]));
    for field in [&normal, &orm, &emission] {
        write_prefab_field(&mut instance, field, read_prefab_field(&source, field).unwrap().as_ref()).unwrap();
    }
    assert_eq!(instance.mesh, source.mesh);
    assert!(instance.mesh_textures.is_none());
}
