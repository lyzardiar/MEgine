use super::*;
use me_scene::prefab_instance::{nested::MAX_NESTED_DEPTH, remap_prefab_record_references};
use std::collections::HashMap;

pub(super) fn container(name: &str, children: &[(&PrefabSourceRef, &PrefabAsset)]) -> PrefabAsset {
    let mut host = record(1, None);
    host.name = name.into();
    host.rect_transform = Some(RectTransform::default());
    let mut result = prefab(name, vec![host]);
    for (sibling, (source, child)) in children.iter().copied().enumerate() {
        let root = result.entities.len() as u64 + 1;
        let ids: HashMap<_, _> = child.entities.iter().enumerate().map(|(i, item)| (item.stable_id, root + i as u64)).collect();
        for mut member in child.entities.iter().cloned() {
            let from = member.stable_id;
            remap_prefab_record_references(&mut member, &ids);
            member.stable_id = ids[&from];
            if member.stable_id == root {
                member.parent_id = Some(1);
                member.sibling_index = sibling as u32;
            }
            member.prefab_audio_tracked = true;
            member.prefab_link = Some(SerializedPrefabLink { source: source.clone(), instance_root_id: root, source_entity_id: from, overridden_fields: Default::default() });
            result.entities.push(member);
        }
    }
    result
}

fn linked_leaf() -> PrefabAsset {
    let mut root = record(11, None);
    root.rect_transform = Some(RectTransform::default());
    root.ui_navigation = Some(SerializedUiNavigation { mode: NavigationMode::Explicit, select_on_right: CanvasEntityBinding::Entity(42), ..Default::default() });
    let mut target = record(42, Some(11));
    target.rect_transform = Some(RectTransform::default());
    target.ui_image = Some(UiImage { color: RED, ..Default::default() });
    prefab("Leaf", vec![root, target])
}

fn override_color(member: &mut EntityRecord, color: [f32; 4]) {
    member.ui_image.as_mut().unwrap().color = color;
    member.prefab_link.as_mut().unwrap().overridden_fields.insert(COLOR.into());
}

#[test]
fn recursive_positions_preserve_immediate_links_map_references_and_reload_all_copies() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let mut leaf = linked_leaf();
    let c = source(project, "Leaf", &leaf);
    let mut inner = container("Inner", &[(&c, &leaf), (&c, &leaf)]);
    inner.entities[1].translation = [3.0, 0.0, 0.0];
    override_color(&mut inner.entities[2], GREEN);
    let b = source(project, "Inner", &inner);
    let mut outer = container("Outer", &[(&b, &inner), (&b, &inner)]);
    outer.entities[1].translation = [8.0, 0.0, 0.0];
    override_color(&mut outer.entities[3], BLUE);
    let a = source(project, "Outer", &outer);
    let originals = [&a, &b].map(|item| fs::read(project.join(&item.path)).unwrap());
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    let entry = registry.register(&a);
    let info = entry.nested.as_ref().unwrap();
    assert!(info.ancestry(1).is_empty());
    assert_eq!(info.ancestry(2).len(), 1);
    assert_eq!(info.inherited_member(4).unwrap().ui_image.as_ref().unwrap().color, GREEN);
    assert!(info.inherited_member(4).unwrap().prefab_link.is_none());
    let effective = entry.template.clone().unwrap();
    assert_eq!(effective.entities[1].translation, [8.0, 0.0, 0.0]);
    assert_eq!(effective.entities[2].translation, [3.0, 0.0, 0.0]);
    assert!(effective.entities[1..].iter().all(|record| record.prefab_link.as_ref().unwrap().source == b));
    let mut world = World::new();
    world.insert_resource(registry);
    let mut copies = Vec::new();
    for offset in [Vec3::ZERO, Vec3::X] {
        let spawned = instantiate_linked_prefab(&mut world, &effective, a.clone(), offset).unwrap();
        let images = [3, 5, 8, 10].map(|index| {
            let image = spawned[index];
            let position = scene_position(&world, image).unwrap();
            let hops = position.ancestry;
            let (outer, inner) = (if index < 6 { 2 } else { 7 }, if index == 3 || index == 8 { 2 } else { 4 });
            assert_eq!(hops.len(), 2);
            assert_eq!((hops[0].position_id, &hops[0].child, hops[0].child_member), (outer, &b, inner + 1));
            assert_eq!((hops[1].position_id, &hops[1].child, hops[1].child_member), (inner, &c, 42));
            assert_eq!(world.get::<UiNavigation>(spawned[index - 1]).unwrap().select_on_right.target(), Some(image));
            image
        });
        assert_eq!(read_colors(&world, images), [BLUE, RED, GREEN, RED]);
        copies.push(images);
    }
    let snapshot = capture_scene_document(&mut world, "Nested");
    let path = project.join("Double.mscene.ron");
    save_scene_ron(&path, &snapshot).unwrap();
    assert_eq!(load_scene_ron(&path).unwrap(), snapshot);
    let original = fs::read(&path).unwrap();
    let root = project.canonicalize().unwrap();
    let play = |name: &str| scene_switch::read_target(&root, Path::new(name));
    save_scene_bin(&project.join("Double.mscene.bin"), &snapshot).unwrap();
    leaf.entities[1].ui_image.as_mut().unwrap().color = YELLOW;
    fs::write(project.join(&c.path), ron::to_string(&leaf).unwrap()).unwrap();
    let played = play("Double.mscene.ron").unwrap();
    let colors: Vec<_> = played.entities.iter().filter_map(|e| e.ui_image.as_ref().map(|image| image.color)).collect();
    assert_eq!([BLUE, GREEN, YELLOW, RED].map(|color| colors.iter().filter(|c| **c == color).count()), [2, 2, 4, 0]);
    assert_eq!(play("Double.mscene.bin").unwrap(), snapshot);
    refresh(&mut world, project);
    for images in &copies { assert_eq!(read_colors(&world, *images), [BLUE, YELLOW, GREEN, YELLOW]); }
    assert_eq!(originals, [&a, &b].map(|item| fs::read(project.join(&item.path)).unwrap()));
    fs::remove_file(AssetMeta::sidecar_path(&project.join(&c.path))).unwrap();
    assert!(play("Double.mscene.ron").is_err());
    assert_eq!(play("Double.mscene.bin").unwrap(), snapshot);
    assert_eq!(fs::read(&path).unwrap(), original);
    world.resource_mut::<PrefabSourceRegistry>().reload(project).unwrap();
    let position = scene_position(&world, copies[1][3]).unwrap();
    assert!(position.ancestry.is_empty());
    assert_eq!(position.issue.unwrap().parent, b);
}

#[test]
fn diamond_checks_the_remaining_depth_even_when_the_tail_was_cached_first() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let leaf = prefab("Leaf", vec![record(7, None)]);
    let c = source(project, "Leaf", &leaf);
    let shared = container("Shared", &[(&c, &leaf)]);
    let b = source(project, "Shared", &shared);
    let mut previous = (b.clone(), shared.clone());
    for depth in 2..=MAX_NESTED_DEPTH {
        let name = format!("Level{depth}");
        let wrapper = container(&name, &[(&previous.0, &previous.1)]);
        previous = (source(project, &name, &wrapper), wrapper);
        if depth + 1 < MAX_NESTED_DEPTH { continue; }
        let diamond = container("Diamond", &[(&b, &shared), (&previous.0, &previous.1)]);
        let root = source(project, &format!("Diamond{depth}"), &diamond);
        let mut registry = PrefabSourceRegistry::scan(project).unwrap();
        let entry = registry.register(&root);
        if depth + 1 == MAX_NESTED_DEPTH {
            let last = diamond.entities.last().unwrap().stable_id;
            let path = entry.nested.as_ref().unwrap().ancestry(last);
            assert_eq!(path.len(), MAX_NESTED_DEPTH);
            assert_eq!(path.last().unwrap().child, c);
        } else {
            assert!(entry.template.is_none());
            let issue = entry.nested_issue.as_ref().unwrap();
            assert_eq!((&issue.child, &issue.failure), (&b, &NestedPrefabFailure::Depth));
        }
    }
}

#[test]
fn deep_source_errors_keep_the_owning_position_and_follow_guid_through_stale_hints() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let leaf = linked_leaf();
    let c = source(project, "C", &leaf);
    let mut middle = container("B", &[(&c, &leaf)]);
    let b = source(project, "B", &middle);
    let a = source(project, "A", &container("A", &[(&b, &middle)]));
    let failure = || {
        let mut registry = PrefabSourceRegistry::scan(project).unwrap();
        let entry = registry.register(&a);
        assert!(entry.template.is_none() && entry.nested.is_none());
        entry.nested_issue.clone().unwrap()
    };
    let path = project.join(&c.path);
    fs::write(&path, "(broken").unwrap();
    let issue = failure();
    assert_eq!((&issue.parent, issue.position, &issue.child), (&b, 2, &c));
    assert!(matches!(issue.failure, NestedPrefabFailure::Corrupt(_)));
    let mut future = leaf.clone();
    future.schema_version += 1;
    fs::write(&path, ron::to_string(&future).unwrap()).unwrap();
    assert_eq!(failure().failure, NestedPrefabFailure::UnsupportedVersion(future.schema_version));
    fs::write(&path, ron::to_string(&leaf).unwrap()).unwrap();
    let link = middle.entities[1].prefab_link.as_mut().unwrap();
    link.source.guid = Some(me_base::AssetGuid::from_hash(b"not registered"));
    let path = project.join(&b.path);
    fs::write(&path, ron::to_string(&middle).unwrap()).unwrap();
    assert!(matches!(failure().failure, NestedPrefabFailure::GuidConflict(_)));
    middle.entities[1].prefab_link.as_mut().unwrap().source = c.clone();
    middle.entities[2].prefab_link.as_mut().unwrap().source_entity_id = 11;
    fs::write(&path, ron::to_string(&middle).unwrap()).unwrap();
    assert!(matches!(failure().failure, NestedPrefabFailure::Mapping(_)));
    for record in &mut middle.entities[1..] {
        record.prefab_link.as_mut().unwrap().source.guid = a.guid;
    }
    fs::write(&path, ron::to_string(&middle).unwrap()).unwrap();
    assert_eq!(failure().failure, NestedPrefabFailure::Cycle(vec![a.clone(), b, a]));
}
