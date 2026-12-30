use super::*;

fn hierarchy(project: &Path) -> [PrefabSourceRef; 3] {
    let mut root = record(1, None);
    root.rect_transform = Some(RectTransform::default());
    let mut image = record(2, Some(1));
    image.rect_transform = Some(RectTransform::default());
    image.ui_image = Some(UiImage { color: RED, ..Default::default() });
    let leaf = prefab("Leaf", vec![root, image]);
    let c = source(project, "C", &leaf);
    let mut middle = container("Middle", &[(&c, &leaf), (&c, &leaf)]);
    let mut graphics = middle.entities.iter_mut().filter(|record| record.ui_image.is_some());
    let capped = graphics.next().unwrap();
    capped.ui_image.as_mut().unwrap().color = GREEN;
    capped.prefab_link.as_mut().unwrap().overridden_fields.insert(COLOR.into());
    graphics.next().unwrap().ui_image.as_mut().unwrap().color = BLUE;
    let b = source(project, "B", &middle);
    let top = container("Top", &[(&b, &middle), (&b, &middle)]);
    let a = source(project, "A", &top);
    [a, b, c]
}

fn world(project: &Path) -> World {
    let mut world = World::new();
    world.insert_resource(PrefabSourceRegistry::scan(project).unwrap());
    world.insert_resource(TransactionLog::default());
    world
}

fn images(world: &mut World, source: &PrefabSourceRef, offset: Vec3) -> Vec<Entity> {
    let template = world.resource_mut::<PrefabSourceRegistry>().register(source).template.clone().unwrap();
    instantiate_linked_prefab(world, &template, source.clone(), offset).unwrap().into_iter()
        .filter(|&entity| world.get::<UiImage>(entity).is_some()).collect()
}

fn set_color(world: &mut World, entity: Entity, color: [f32; 4]) {
    world.resource_scope(|world, mut log: Mut<TransactionLog>| edit(&mut log, world, color_op(entity, color)));
}

fn revision(path: &Path) -> [Vec<u8>; 2] {
    [fs::read(path).unwrap(), fs::read(AssetMeta::sidecar_path(path)).unwrap()]
}

#[test]
fn deep_leaf_apply_refreshes_each_projection_and_replays_only_the_leaf_write() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let [a, b, c] = hierarchy(project);
    let paths = [&a, &b, &c].map(|source| project.join(&source.path));
    let original = paths.each_ref().map(|path| revision(path));
    let mut world = world(project);
    let a_images: [Entity; 4] = images(&mut world, &a, Vec3::ZERO).try_into().unwrap();
    let b_images = images(&mut world, &b, Vec3::Y);
    let edited = images(&mut world, &c, Vec3::X)[0];
    let sibling = images(&mut world, &c, Vec3::X * 2.0)[0];
    assert_eq!(read_colors(&world, a_images), [GREEN, RED, GREEN, RED]);
    set_color(&mut world, a_images[1], BLUE);
    set_color(&mut world, edited, BLUE);
    let before = capture_scene_document(&mut world, "Nested");
    let preview = preview_prefab_apply(&mut world, project, edited, PrefabApplyScope::Field(COLOR.parse().unwrap())).unwrap();
    assert!(preview.involves_nested_sources());
    assert_eq!(preview.source(), &c);
    assert_eq!(preview.affected_sources(), &[c.clone(), a.clone(), b.clone()]);
    assert_eq!(preview.affected_instances().len(), 4);
    assert_eq!(preview.impact().updated_siblings, 3);
    assert_eq!(preview.impact().siblings_with_retained_overrides, 1);
    assert_eq!(commit_prefab_apply(&mut world, project, &preview).unwrap(), 1);
    assert_eq!(read_colors(&world, a_images), [GREEN, BLUE, GREEN, BLUE]);
    assert_eq!(read_colors(&world, [b_images[0], b_images[1], edited, sibling]), [GREEN, BLUE, BLUE, BLUE]);
    assert!(world.get::<PrefabInstanceNode>(a_images[1]).unwrap().overridden_fields.contains(COLOR));
    assert!(world.get::<PrefabInstanceNode>(edited).unwrap().overridden_fields.is_empty());
    let applied = capture_scene_document(&mut world, "Nested");
    let published = paths.each_ref().map(|path| revision(path));
    assert_eq!(published[..2], original[..2]);
    assert_eq!(published[2][1], original[2][1]);
    assert_ne!(published[2][0], original[2][0]);

    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.undo(world)).unwrap();
    assert_eq!(capture_scene_document(&mut world, "Nested"), before);
    assert_eq!(paths.each_ref().map(|path| revision(path)), original);
    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.redo(world)).unwrap();
    assert_eq!(capture_scene_document(&mut world, "Nested"), applied);
    assert_eq!(paths.each_ref().map(|path| revision(path)), published);
}

#[test]
fn variants_around_positions_guard_all_sources_and_revert_to_the_effective_parent() {
    use me_scene::{prefab_variant::PrefabVariantDocument, transaction::preview_prefab_variant_revert};
    let scratch = Scratch::new();
    let project = &scratch.0;
    let [a, b, c] = hierarchy(project);
    let variant = |name: &str, base: &PrefabSourceRef| {
        let doc = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: name.into(), base: base.clone(), patches: Vec::new() };
        PrefabSourceRef::from(&create_prefab_asset(project, &format!("assets/{name}.prefab.ron"), doc.to_ron().unwrap().as_bytes()).unwrap())
    };
    let inner = variant("Inner", &c);
    let middle = project.join(&b.path);
    let mut parent: PrefabAsset = ron::de::from_bytes(&fs::read(&middle).unwrap()).unwrap();
    for link in parent.entities.iter_mut().filter_map(|row| row.prefab_link.as_mut()) { link.source = inner.clone(); }
    fs::write(middle, ron::to_string(&parent).unwrap()).unwrap();
    let outer = variant("Outer", &a);
    let paths = [&outer, &a, &b, &inner, &c].map(|source| project.join(&source.path));
    let original = paths.each_ref().map(|path| revision(path));
    let mut world = world(project);
    let projected: [Entity; 4] = images(&mut world, &outer, Vec3::ZERO).try_into().unwrap();
    let edited = images(&mut world, &c, Vec3::X)[0];
    assert_eq!(read_colors(&world, projected), [GREEN, RED, GREEN, RED]);
    set_color(&mut world, projected[1], BLUE);
    set_color(&mut world, edited, BLUE);
    let before = capture_scene_document(&mut world, "Mixed");
    let field = || PrefabApplyScope::Field(COLOR.parse().unwrap());
    let preview = preview_prefab_apply(&mut world, project, edited, field()).unwrap();
    assert_eq!(preview.guarded_sources().count(), 5);
    assert_eq!(preview.affected_sources(), &[c.clone(), outer.clone()]);
    assert_eq!(commit_prefab_apply(&mut world, project, &preview).unwrap(), 1);
    assert_eq!(read_colors(&world, projected), [GREEN, BLUE, GREEN, BLUE]);
    assert!(world.get::<PrefabInstanceNode>(projected[1]).unwrap().overridden_fields.contains(COLOR));
    let published = paths.each_ref().map(|path| revision(path));
    assert_eq!(published[..4], original[..4]);
    assert_ne!(published[4][0], original[4][0]);
    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.undo(world)).unwrap();
    assert_eq!(capture_scene_document(&mut world, "Mixed"), before);
    assert_eq!(paths.each_ref().map(|path| revision(path)), original);
    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.redo(world)).unwrap();
    assert_eq!(paths.each_ref().map(|path| revision(path)), published);

    let member = world.get::<PrefabInstanceNode>(projected[3]).unwrap().source_entity_id;
    set_color(&mut world, projected[3], YELLOW);
    let preview = preview_prefab_apply(&mut world, project, projected[3], field()).unwrap();
    assert_eq!(preview.base_source(), &a);
    assert_eq!(commit_prefab_apply(&mut world, project, &preview).unwrap(), 1);
    assert_eq!(read_colors(&world, projected), [GREEN, BLUE, GREEN, YELLOW]);
    let revert = preview_prefab_variant_revert(&mut world, project, &outer, Some(member), field()).unwrap();
    assert_eq!(commit_prefab_apply(&mut world, project, &revert).unwrap(), 1);
    assert_eq!(read_colors(&world, projected), [GREEN, BLUE, GREEN, BLUE]);
    assert_eq!(paths.each_ref().map(|path| revision(path))[1..], published[1..]);
}

#[test]
fn deep_nested_apply_refuses_stale_source_and_sidecar_revisions() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let [a, b, c] = hierarchy(project);
    let paths = [&a, &b, &c].map(|source| project.join(&source.path));
    let original = paths.each_ref().map(|path| revision(path));
    let mut world = world(project);
    let a_images: [Entity; 4] = images(&mut world, &a, Vec3::ZERO).try_into().unwrap();
    let edited = images(&mut world, &b, Vec3::Y)[0];
    set_color(&mut world, edited, YELLOW);
    let before = capture_scene_document(&mut world, "Nested");
    let preview = preview_prefab_apply(&mut world, project, edited, PrefabApplyScope::Field(COLOR.parse().unwrap())).unwrap();
    assert_eq!(preview.source(), &b);
    assert_eq!(preview.base_source(), &c);
    assert_eq!(preview.affected_sources(), &[b.clone(), a.clone()]);
    assert_eq!(preview.guarded_sources().collect::<Vec<_>>(), [b.clone(), a.clone(), c.clone()]);

    let leaf_meta = AssetMeta::sidecar_path(&paths[2]);
    for (path, bytes) in [(&paths[2], &original[2][0]), (&leaf_meta, &original[2][1])] {
        let mut external = bytes.clone();
        external.push(b'\n');
        fs::write(path, external).unwrap();
        let changed = paths.each_ref().map(|path| revision(path));
        assert!(matches!(commit_prefab_apply(&mut world, project, &preview), Err(PrefabApplyError::Changed)));
        assert_eq!(paths.each_ref().map(|path| revision(path)), changed);
        assert_eq!(capture_scene_document(&mut world, "Nested"), before);
        fs::write(path, bytes).unwrap();
    }
    assert_eq!(commit_prefab_apply(&mut world, project, &preview).unwrap(), 1);
    let published = paths.each_ref().map(|path| revision(path));
    assert_eq!(published[0], original[0]);
    assert_eq!(published[2], original[2]);
    assert_eq!(published[1][1], original[1][1]);
    let updated = NestedPrefabWorkspace::open(project, &b).unwrap();
    let local = updated.authored().entities.iter().filter_map(|record| record.ui_image.as_ref().map(|image| (record, image)))
        .find(|(_, image)| image.color == YELLOW).unwrap().0;
    assert_eq!(local.prefab_link.as_ref().unwrap().source, c);
    assert_eq!(local.prefab_link.as_ref().unwrap().overridden_fields, [COLOR.to_owned()].into());
    let untouched = updated.authored().entities.iter().filter(|record| record.ui_image.is_some()).nth(1).unwrap();
    assert_eq!(untouched.ui_image.as_ref().unwrap().color, BLUE);
    assert!(untouched.prefab_link.as_ref().unwrap().overridden_fields.is_empty());
    assert_eq!(read_colors(&world, a_images), [YELLOW, RED, YELLOW, RED]);
    let mut reopened = PrefabSourceRegistry::scan(project).unwrap();
    let reopened = reopened.register(&a).template.as_ref().unwrap();
    let reopened_colors: Vec<_> = reopened.entities.iter().filter_map(|record| record.ui_image.as_ref().map(|image| image.color)).collect();
    assert_eq!(reopened_colors, [YELLOW, RED, YELLOW, RED]);
    let applied = capture_scene_document(&mut world, "Nested");

    let mut external = original[2][1].clone();
    external.push(b'\n');
    fs::write(&leaf_meta, external).unwrap();
    let changed = paths.each_ref().map(|path| revision(path));
    assert!(matches!(world.resource_scope(|world, mut log: Mut<TransactionLog>| log.undo(world)), Err(TxError::PrefabSourceHistory(PrefabApplyError::Changed))));
    assert_eq!(paths.each_ref().map(|path| revision(path)), changed);
    assert_eq!(capture_scene_document(&mut world, "Nested"), applied);
    fs::write(&leaf_meta, &original[2][1]).unwrap();
    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.undo(world)).unwrap();
    assert_eq!(capture_scene_document(&mut world, "Nested"), before);

    let middle_meta = AssetMeta::sidecar_path(&paths[1]);
    let mut external = original[1][1].clone();
    external.push(b'\n');
    fs::write(&middle_meta, external).unwrap();
    let changed = paths.each_ref().map(|path| revision(path));
    assert!(matches!(world.resource_scope(|world, mut log: Mut<TransactionLog>| log.redo(world)), Err(TxError::PrefabSourceHistory(PrefabApplyError::Changed))));
    assert_eq!(paths.each_ref().map(|path| revision(path)), changed);
    assert_eq!(capture_scene_document(&mut world, "Nested"), before);
    fs::write(&middle_meta, &original[1][1]).unwrap();
    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.redo(world)).unwrap();
    assert_eq!(capture_scene_document(&mut world, "Nested"), applied);
    assert_eq!(paths.each_ref().map(|path| revision(path)), published);
}
