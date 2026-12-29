use super::*;

fn row(asset: &PrefabAsset, id: u64) -> &EntityRecord {
    asset.entities.iter().find(|record| record.stable_id == id).unwrap()
}

fn pair(project: &Path, source: &PrefabSourceRef) -> [Vec<u8>; 2] {
    let path = project.join(&source.path);
    [fs::read(&path).unwrap(), fs::read(AssetMeta::sidecar_path(&path)).unwrap()]
}

#[test]
fn workspace_projects_nested_positions_and_keeps_overrides_local() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let mut leaf_doc = container("Leaf", &[]);
    leaf_doc.entities[0].ui_navigation = Some(SerializedUiNavigation {
        mode: NavigationMode::Explicit, select_on_right: CanvasEntityBinding::Entity(2), ..Default::default()
    });
    let mut image = record(2, Some(1));
    image.rect_transform = Some(RectTransform::default());
    image.ui_image = Some(UiImage { color: RED, ..Default::default() });
    leaf_doc.entities.push(image);
    let leaf = source(project, "Leaf", &leaf_doc);
    let branch = source(project, "Branch", &container("Branch", &[]));
    let mut inner = NestedPrefabWorkspace::open(project, &branch).unwrap();
    let first_leaf = inner.insert_position(&leaf, 1, 0, [3.0, 0.0, 0.0]).unwrap();
    let second_leaf = inner.insert_position(&leaf, 1, 1, [4.0, 0.0, 0.0]).unwrap();
    let (inner_info, _) = inner.resolve().unwrap();
    let first_image = inner_info.positions[&first_leaf].members[&2];
    let second_image = inner_info.positions[&second_leaf].members[&2];
    let color = COLOR.parse().unwrap();
    inner.set_field(first_image, &color, Some(&PrefabFieldValue::new(&GREEN).unwrap())).unwrap();
    inner.save().unwrap();
    let source_pairs = [pair(project, &leaf), pair(project, &branch)];

    let parent = source(project, "Parent", &container("Parent", &[]));
    let mut outer = NestedPrefabWorkspace::open(project, &parent).unwrap();
    let left = outer.insert_position(&branch, 1, 0, [1.0, 0.0, 0.0]).unwrap();
    let right = outer.insert_position(&branch, 1, 1, [2.0, 0.0, 0.0]).unwrap();
    let (info, effective) = outer.resolve().unwrap();
    let left_members = &info.positions[&left].members;
    let right_members = &info.positions[&right].members;
    let selected = left_members[&first_image];
    let projected = [selected, left_members[&second_image], right_members[&first_image], right_members[&second_image]];
    assert_eq!(projected.into_iter().collect::<std::collections::HashSet<_>>().len(), 4);
    let colors = |asset: &PrefabAsset| projected.map(|id| row(asset, id).ui_image.as_ref().unwrap().color);
    assert_eq!(colors(&effective), [GREEN, RED, GREEN, RED]);
    for members in [left_members, right_members] {
        for (leaf_root, leaf_image) in [(first_leaf, first_image), (second_leaf, second_image)] {
            let member = row(&effective, members[&leaf_root]);
            assert_eq!(member.ui_navigation.as_ref().unwrap().select_on_right, CanvasEntityBinding::Entity(members[&leaf_image]));
            assert_eq!(row(&effective, members[&leaf_image]).parent_id, Some(member.stable_id));
        }
    }
    let outer_link = row(outer.authored(), selected).prefab_link.as_ref().unwrap();
    assert_eq!((&outer_link.source, outer_link.source_entity_id), (&branch, first_image));
    assert!(outer_link.overridden_fields.is_empty());

    outer.set_field(selected, &color, Some(&PrefabFieldValue::new(&BLUE).unwrap())).unwrap();
    assert_eq!(row(outer.authored(), selected).prefab_link.as_ref().unwrap().overridden_fields, [COLOR.into()].into());
    outer.move_position(left, 1, 1, [9.0, 0.0, 0.0], [8.0, 7.0]).unwrap();
    assert_eq!((row(outer.authored(), left).sibling_index, row(outer.authored(), right).sibling_index), (1, 0));
    assert!(outer.undo());
    assert_eq!((row(outer.authored(), left).sibling_index, row(outer.authored(), right).sibling_index), (0, 1));
    assert!(outer.redo());
    assert_eq!(row(outer.authored(), left).translation, [9.0, 0.0, 0.0]);
    assert_eq!(row(outer.authored(), left).rect_transform.unwrap().anchored_position, [8.0, 7.0]);
    assert_eq!(row(&outer.resolve().unwrap().1, left_members[&first_leaf]).translation, [3.0, 0.0, 0.0]);

    outer.revert(NestedRevertScope::Field { member: selected, field: color }).unwrap();
    assert_eq!(colors(&outer.resolve().unwrap().1), [GREEN, RED, GREEN, RED]);
    assert!(outer.undo());
    assert_eq!(colors(&outer.resolve().unwrap().1), [BLUE, RED, GREEN, RED]);
    assert!(outer.redo());
    outer.save().unwrap();
    let reopened = NestedPrefabWorkspace::open(project, &parent).unwrap().resolve().unwrap().1;
    assert_eq!(colors(&reopened), [GREEN, RED, GREEN, RED]);
    assert_eq!(row(&reopened, left).translation, [9.0, 0.0, 0.0]);
    assert_eq!([pair(project, &leaf), pair(project, &branch)], source_pairs);
}

#[test]
fn workspace_conflicts_cover_shared_transitive_body_sidecar_and_history() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let leaf_doc = container("Leaf", &[]);
    let leaf = source(project, "Leaf", &leaf_doc);
    let branch_doc = container("Branch", &[(&leaf, &leaf_doc)]);
    let branch = source(project, "Branch", &branch_doc);
    let parent = source(project, "Parent", &container("Parent", &[(&branch, &branch_doc), (&branch, &branch_doc)]));
    let mut workspace = NestedPrefabWorkspace::open(project, &parent).unwrap();
    let (info, _) = workspace.resolve().unwrap();
    let mut roots = info.positions.keys().copied();
    let (left, right) = (roots.next().unwrap(), roots.next().unwrap());
    let descendant = info.positions[&left].members[&2];
    let name = "name".parse().unwrap();
    workspace.set_field(descendant, &name, Some(&PrefabFieldValue::new(&"Local leaf").unwrap())).unwrap();
    let draft = workspace.authored().clone();
    let old_parent = pair(project, &parent);
    let old_branch = pair(project, &branch);
    let old_leaf = pair(project, &leaf);
    let leaf_path = project.join(&leaf.path);
    let leaf_meta = AssetMeta::sidecar_path(&leaf_path);
    let mut changed = leaf_doc;
    changed.entities[0].name = "External edit".into();
    fs::write(&leaf_path, ron::to_string(&changed).unwrap()).unwrap();
    let changed_leaf = pair(project, &leaf);
    for _ in 0..2 {
        assert!(workspace.resolve().unwrap_err().contains(leaf.path.as_str()));
        assert!(workspace.save().unwrap_err().contains(leaf.path.as_str()));
    }
    assert!(workspace.revert(NestedRevertScope::Field { member: descendant, field: name }).is_err());
    assert_eq!(workspace.authored(), &draft);
    assert_eq!(pair(project, &parent), old_parent);
    assert_eq!(pair(project, &branch), old_branch);
    assert_eq!(pair(project, &leaf), changed_leaf);
    fs::write(&leaf_path, &old_leaf[0]).unwrap();
    workspace.resolve().unwrap();

    let mut meta = AssetMeta::parse_bytes(&old_leaf[1]).unwrap();
    meta.prefab_canvas = Some([800, 600]);
    fs::write(&leaf_meta, ron::to_string(&meta).unwrap()).unwrap();
    let changed_leaf = pair(project, &leaf);
    assert!(workspace.save().unwrap_err().contains(leaf.path.as_str()));
    let impact = workspace.removal_impact(left).unwrap();
    workspace.remove_position(left, &impact).unwrap();
    assert!(workspace.save().unwrap_err().contains(leaf.path.as_str()));
    assert_eq!(pair(project, &parent), old_parent);
    let impact = workspace.removal_impact(right).unwrap();
    workspace.remove_position(right, &impact).unwrap();
    workspace.save().unwrap();
    assert!(workspace.undo());
    let saved = pair(project, &parent);
    assert!(workspace.save().unwrap_err().contains(leaf.path.as_str()));
    assert_eq!(pair(project, &parent), saved);
    assert!(workspace.redo());
    workspace.insert_position(&branch, 1, 0, [0.0; 3]).unwrap();
    workspace.save().unwrap();
    assert_eq!(pair(project, &branch), old_branch);
    assert_eq!(pair(project, &leaf), changed_leaf);
}

#[test]
fn workspace_accepts_missing_descendant_repair_and_tracks_its_first_resolved_revision() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let leaf_doc = container("Leaf", &[]);
    let leaf = source(project, "Leaf", &leaf_doc);
    let branch_doc = container("Branch", &[(&leaf, &leaf_doc)]);
    let branch = source(project, "Branch", &branch_doc);
    let parent = source(project, "Parent", &container("Parent", &[(&branch, &branch_doc)]));
    let leaf_path = project.join(&leaf.path);
    let body = fs::read(&leaf_path).unwrap();
    fs::remove_file(&leaf_path).unwrap();
    let mut workspace = NestedPrefabWorkspace::open(project, &parent).unwrap();
    assert!(workspace.resolve().is_err());
    fs::write(&leaf_path, &body).unwrap();
    let branch_path = project.join(&branch.path);
    let branch_body = fs::read(&branch_path).unwrap();
    fs::write(&branch_path, [&branch_body[..], b" "].concat()).unwrap();
    assert!(workspace.resolve().unwrap_err().contains(branch.path.as_str()));
    fs::write(&branch_path, &branch_body).unwrap();
    workspace.resolve().unwrap();
    fs::write(&leaf_path, [&body[..], b" "].concat()).unwrap();
    let before = pair(project, &parent);
    assert!(workspace.save().unwrap_err().contains(leaf.path.as_str()));
    assert_eq!(pair(project, &parent), before);
    fs::write(&leaf_path, &body).unwrap();
    workspace.save().unwrap();
}
