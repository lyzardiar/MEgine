use super::*;

#[test]
fn static_model_batch_preserves_relocated_guids_and_ordered_issues() {
    use me_asset::gltf_skin::StaticModelCache;

    let fixture = Fixture::new();
    let stage = |name: &str, moved: &str, first_x: f32| {
        let source = fixture.static_model(name);
        let authored = std::fs::read_to_string(&source.path).unwrap();
        let mut json = authored.replace(&format!(r#""uri":"{name}.bin","#), "").into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut bin = std::fs::read(source.path.with_extension("bin")).unwrap();
        bin[..4].copy_from_slice(&first_x.to_le_bytes());
        bin.resize(bin.len().next_multiple_of(4), 0);
        let moved = fixture.0.join("assets").join(moved);
        let mut glb = b"glTF".to_vec();
        glb.extend(2u32.to_le_bytes());
        glb.extend(((28 + json.len() + bin.len()) as u32).to_le_bytes());
        glb.extend((json.len() as u32).to_le_bytes());
        glb.extend(b"JSON");
        glb.extend(json);
        glb.extend((bin.len() as u32).to_le_bytes());
        glb.extend(b"BIN\0");
        glb.extend(bin);
        std::fs::write(&moved, glb).unwrap();
        std::fs::rename(AssetMeta::sidecar_path(&source.path), AssetMeta::sidecar_path(&moved)).unwrap();
        std::fs::remove_file(&source.path).unwrap();
        let moved = ModelSource::from_file(&fixture.0, &moved).unwrap();
        cook(&moved, &fixture.0, 0, false).unwrap();
        (source, moved)
    };
    let (a, moved_a) = stage("First", "MovedFirst.glb", 0.0);
    let (b, moved_b) = stage("Second", "MovedSecond.glb", 0.25);
    let duplicate_a = fixture.static_model("DuplicateFirst");
    let duplicate_b = fixture.static_model("DuplicateSecond");
    std::fs::copy(AssetMeta::sidecar_path(&duplicate_a.path), AssetMeta::sidecar_path(&duplicate_b.path)).unwrap();
    let cache = StaticModelCache::open(fixture.0.join("Library/Cache")).unwrap();
    for model in [&moved_a, &moved_b] { assert!(cache.prepare(&model.path).is_some()); }

    let mut world = World::new();
    let missing = world.spawn((MeshRenderer::default(), StaticMesh3D { model_guid: None, model_path: "assets/Missing.glb".into() })).id();
    let duplicate = world.spawn((MeshRenderer::default(), StaticMesh3D::from(&duplicate_a))).id();
    let mut entities = vec![missing, duplicate];
    let instances: Vec<_> = (0..32).map(|i| {
        let (source, moved) = if i % 2 == 0 { (&a, &moved_a) } else { (&b, &moved_b) };
        let entity = world.spawn((MeshRenderer::default(), StaticMesh3D::from(source))).id();
        entities.push(entity);
        (entity, moved)
    }).collect();
    crate::record_keys::assign_document_ids(&mut world);
    replace_skinning_document(&mut world, &fixture.0);
    world.resource_scope(|world, mut assets: Mut<Assets>| {
        let mut issues = HashSet::new();
        assets.advance_static_pass();
        assert!(assets.sync_cold(world, &entities, &mut issues, &cache));
        assets.reported = issues;
    });

    let issues = take_skinning_issues(&mut world);
    assert_eq!(issues.iter().map(|issue| issue.stable_id).collect::<Vec<_>>(), [missing, duplicate].map(|entity| crate::record_keys::record_id(&world, entity)));
    assert!(issues.iter().all(|issue| issue.code == "StaticMeshMissing"));
    assert!(issues[1].detail.contains("duplicate model"));
    for (entity, moved) in instances {
        assert_eq!(world.get::<StaticMesh3D>(entity), Some(&StaticMesh3D::from(moved)));
        assert_eq!(world.get::<Assembly>(entity).unwrap().key.as_ref(), Some(&mesh_key(moved, 0)));
    }
    assert_eq!(world.resource::<Assets>().models.len(), 2);
    assert!(!sync_skinning_3d(&mut world, &fixture.0, None));
}
