//! PN-01 through PN-04 in author records and live transactions.

use bevy_ecs::prelude::*;
use me_asset::{AssetMeta, create_prefab_asset};
use me_base::Vec3;
use me_scene::*;
use me_scene::prefab_diff::{PrefabFieldValue, is_override_metadata};
use me_scene::prefab_instance::nested::{NestedPrefabFailure, NestedPrefabWorkspace, NestedRevertScope, revert_scene_position, scene_position};
use me_scene::transaction::{PrefabApplyError, PrefabApplyScope, commit_prefab_apply, preview_prefab_apply};
use std::{fs, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const YELLOW: [f32; 4] = [1.0, 1.0, 0.0, 1.0];
const COLOR: &str = "ui_image.color";

#[path = "prefab_nested/apply.rs"]
mod apply_cases;
#[path = "prefab_nested/graph.rs"]
mod graph_cases;
#[path = "prefab_nested/workspace.rs"]
mod workspace_cases;
use graph_cases::container;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_39a6ed2c")
            .join(format!("scene-{}-{}", std::process::id(), SERIAL.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); }
}

fn record(id: u64, parent: Option<u64>) -> EntityRecord {
    let mut result: EntityRecord = ron::from_str(r#"(stable_id:1,name:"Record",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#).unwrap();
    result.stable_id = id;
    result.parent_id = parent;
    result
}

fn prefab(name: &str, entities: Vec<EntityRecord>) -> PrefabAsset {
    PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: name.into(), entities }
}

#[test]
fn nested_reference_repair_preserves_required_targets_and_clears_optional_physics_bindings() {
    let scratch = Scratch::new();
    let mut owner = record(1, None);
    owner.relative_joint_2d = Some(SerializedRelativeJoint2D {
        connected_body: SerializedRelativeBodyBinding2D::Entity(2), ..Default::default()
    });
    owner.composite_member_2d = Some(SerializedCompositeMember2D { group: me_physics::SerializedBodyBinding::Entity(2) });
    owner.lod_group = Some(SerializedLodGroup {
        local_center: [0.0; 3], local_diameter: 1.0, fade_mode: me_scene::format::SerializedLodFadeMode::None,
        levels: vec![SerializedLodLevel { min_screen_height: 0.1, members: vec![SerializedLodMemberRef::Entity(2)], fade_transition_width: 0.0 }],
    });
    let parent = source(&scratch.0, "Parent", &prefab("Parent", vec![owner, record(2, Some(1))]));
    let mut workspace = NestedPrefabWorkspace::open(&scratch.0, &parent).unwrap();
    let initial = workspace.authored().clone();
    for (member, key, message) in [(2, "parent_id", "Choose another parent"), (1, "lod_group.levels", "requires a replacement")] {
        let error = workspace.repair_reference(member, &key.parse().unwrap(), None).unwrap_err();
        assert!(error.contains(message), "{error}");
        assert_eq!(workspace.authored(), &initial);
        assert!(!workspace.undo());
    }
    workspace.repair_reference(1, &"relative_joint_2d.connected_body".parse().unwrap(), None).unwrap();
    workspace.repair_reference(1, &"composite_member_2d.group".parse().unwrap(), None).unwrap();
    let owner = &workspace.authored().entities[0];
    assert_eq!(owner.relative_joint_2d.unwrap().connected_body, SerializedRelativeBodyBinding2D::World);
    assert_eq!(owner.composite_member_2d.unwrap().group, me_physics::SerializedBodyBinding::Unassigned);
    assert_eq!(owner.lod_group, initial.entities[0].lod_group);
    assert!(workspace.undo());
    assert!(workspace.undo());
    assert_eq!(workspace.authored(), &initial);
}

fn source(project: &Path, name: &str, prefab: &PrefabAsset) -> PrefabSourceRef {
    let location = create_prefab_asset(project, &format!("assets/{name}.prefab.ron"), ron::to_string(prefab).unwrap().as_bytes()).unwrap();
    (&location).into()
}

fn color_op(entity: Entity, color: [f32; 4]) -> SceneOp {
    SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: COLOR.into(), value: Some(PrefabFieldValue::new(&color).unwrap()) }
}

fn edit(log: &mut TransactionLog, world: &mut World, op: SceneOp) {
    log.apply(world, TransactionBatch { label: "author".into(), ops: vec![op] }).unwrap();
}

fn read_colors(world: &World, image: [Entity; 4]) -> [[f32; 4]; 4] {
    image.map(|entity| world.get::<UiImage>(entity).unwrap().color)
}

fn refresh(world: &mut World, project: &Path) {
    world.resource_mut::<PrefabSourceRegistry>().reload(project).unwrap();
    transaction::reconcile_live_prefabs(world).unwrap();
}

#[test]
fn nested_canvas_and_scaler_revert_separately_and_survive_reopen() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let mut root = record(1, None);
    root.rect_transform = Some(RectTransform::default());
    root.ui_canvas = Some(SerializedUiCanvas::default());
    let child = source(project, "Canvas", &prefab("Canvas", vec![root]));
    let bytes = fs::read(project.join(&child.path)).unwrap();
    let parent = source(project, "Host", &prefab("Host", vec![record(1, None)]));
    let mut workspace = NestedPrefabWorkspace::open(project, &parent).unwrap();
    let member = workspace.insert_position(&child, 1, 0, [0.0; 3]).unwrap();
    let values = |workspace: &NestedPrefabWorkspace| {
        let canvas = workspace.authored().entities.iter().find(|r| r.stable_id == member).unwrap().ui_canvas.unwrap();
        (canvas.sorting_order, canvas.scale_factor)
    };
    workspace.set_field(member, &"ui_canvas.sorting_order".parse().unwrap(), Some(&PrefabFieldValue::new(&7_i32).unwrap())).unwrap();
    workspace.set_field(member, &"ui_canvas.scale_factor".parse().unwrap(), Some(&PrefabFieldValue::new(&2.5_f32).unwrap())).unwrap();
    workspace.revert(NestedRevertScope::Component { member, component: "ui_canvas".parse().unwrap() }).unwrap();
    assert_eq!(values(&workspace), (0, 2.5));
    assert!(workspace.undo());
    assert_eq!(values(&workspace), (7, 2.5));
    workspace.revert(NestedRevertScope::Component { member, component: "canvas_scaler".parse().unwrap() }).unwrap();
    assert_eq!(values(&workspace), (7, 1.0));
    workspace.save().unwrap();
    assert_eq!(values(&NestedPrefabWorkspace::open(project, &parent).unwrap()), (7, 1.0));
    assert_eq!(fs::read(project.join(&child.path)).unwrap(), bytes);
}

#[test]
fn legacy_nested_sprite_skin_maps_the_child_root_before_recovering_overrides() {
    use me_render::sprite_skin::{SharedSpriteSkeleton2D, SpritePartMember2D};
    let scratch = Scratch::new();
    let project = &scratch.0;
    let mut root = record(10, None);
    root.shared_sprite_skeleton_2d = Some(SharedSpriteSkeleton2D {
        library_guid: me_base::AssetGuid([8; 16]), library_path: "assets/parts.spriteparts.ron".into(),
    });
    let mut arm = record(11, Some(10));
    arm.sprite_skin_2d = Some(SerializedSpriteSkin2D {
        shared_member: Some(SpritePartMember2D { group_root_id: 10, category_id: 1, part_id: 4 }), ..Default::default()
    });
    let child = source(project, "Child", &prefab("Child", vec![root.clone(), arm.clone()]));
    for (row, id, parent) in [(&mut root, 2, 1), (&mut arm, 3, 2)] {
        row.prefab_link = Some(SerializedPrefabLink { source: child.clone(), instance_root_id: 2, source_entity_id: row.stable_id, overridden_fields: Default::default() });
        row.stable_id = id;
        row.parent_id = Some(parent);
    }
    arm.sprite_skin_2d.as_mut().unwrap().enabled = false;
    let mut legacy = PrefabAsset { schema_version: 94, ..prefab("Parent", vec![record(1, None), root, arm]) };
    let parent = source(project, "Parent", &legacy);
    assert!(upgrade_prefab(PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, ..legacy.clone() }).is_err());
    legacy.entities[2].prefab_link.as_mut().unwrap().instance_root_id = 7;
    assert!(upgrade_prefab(legacy.clone()).is_err());
    let link = legacy.entities[2].prefab_link.as_mut().unwrap();
    link.instance_root_id = 2;
    link.overridden_fields.insert("sprite_skin_2d.binding".into());
    assert!(upgrade_prefab(legacy).is_err());
    let check = |asset: &PrefabAsset| {
        let arm = asset.entities.iter().find(|row| row.stable_id == 3).unwrap();
        let skin = arm.sprite_skin_2d.as_ref().unwrap();
        assert_eq!(skin.shared_member.unwrap().group_root_id, 2);
        assert!(!skin.enabled);
        assert_eq!(arm.prefab_link.as_ref().unwrap().overridden_fields, ["sprite_skin_2d.enabled".into()].into());
    };
    let mut workspace = NestedPrefabWorkspace::open(project, &parent).unwrap();
    check(&workspace.resolve().unwrap().1);
    workspace.save().unwrap();
    check(workspace.authored());
    check(&NestedPrefabWorkspace::open(project, &parent).unwrap().resolve().unwrap().1);
}

fn legacy_nested_nav_agent_prefabs(project: &Path) -> (PrefabAsset, PrefabSourceRef, PrefabSourceRef) {
    let mut child_root = record(1, None);
    child_root.nav_agent_3d = Some(NavAgent3D { speed: 4.0, acceleration: 8.0, ..Default::default() });
    let child_template = prefab("Child", vec![child_root.clone()]);
    let child = source(project, "Child", &child_template);
    let mut position = child_root;
    position.stable_id = 2;
    position.parent_id = Some(1);
    position.nav_agent_3d.as_mut().unwrap().speed = 7.0;
    position.prefab_link = Some(SerializedPrefabLink { source: child.clone(), instance_root_id: 2, source_entity_id: 1, overridden_fields: Default::default() });
    let parent = source(project, "Parent", &PrefabAsset { schema_version: 94, ..prefab("Parent", vec![record(1, None), position]) });
    (child_template, child, parent)
}

#[test]
fn legacy_nested_nav_agent_migrates_after_child_recovers() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let (mut child_template, child, parent) = legacy_nested_nav_agent_prefabs(project);
    let child_path = project.join(&child.path);
    let parked = project.join("Parked.prefab.ron.bak");
    fs::rename(&child_path, &parked).unwrap();

    let mut workspace = NestedPrefabWorkspace::open(project, &parent).unwrap();
    let pending = workspace.authored().clone();
    let member = pending.entities.iter().find(|record| record.stable_id == 2).unwrap();
    let keys = &member.prefab_link.as_ref().unwrap().overridden_fields;
    assert_eq!(keys.len(), 1);
    assert!(keys.iter().all(|key| is_override_metadata(key)));
    assert_eq!(member.nav_agent_3d.unwrap().speed, 7.0);
    assert!(workspace.resolve().is_err());
    assert_eq!(workspace.authored(), &pending);

    let assert_agent = |asset: &PrefabAsset, acceleration| {
        let member = asset.entities.iter().find(|record| record.stable_id == 2).unwrap();
        let agent = member.nav_agent_3d.unwrap();
        assert_eq!((agent.speed, agent.acceleration), (7.0, acceleration));
        assert_eq!(member.prefab_link.as_ref().unwrap().overridden_fields, ["nav_agent_3d.speed".into()].into());
    };
    fs::rename(&parked, &child_path).unwrap();
    assert_agent(&workspace.resolve().unwrap().1, 8.0);
    workspace.save().unwrap();
    assert_agent(workspace.authored(), 8.0);
    let agent = child_template.entities[0].nav_agent_3d.as_mut().unwrap();
    (agent.speed, agent.acceleration) = (11.0, 13.0);
    fs::write(&child_path, ron::to_string(&child_template).unwrap()).unwrap();
    assert_agent(&NestedPrefabWorkspace::open(project, &parent).unwrap().resolve().unwrap().1, 13.0);
}

#[test]
fn legacy_nested_apply_publishes_migrated_keys_and_rejects_stale_preview() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let (_, child, parent) = legacy_nested_nav_agent_prefabs(project);
    let child_path = project.join(&child.path);
    let child_bytes = fs::read(&child_path).unwrap();
    let parent_path = project.join(&parent.path);
    let parent_bytes = fs::read(&parent_path).unwrap();
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    let template = registry.register(&parent).template.clone().unwrap();
    let mut world = World::new();
    world.insert_resource(registry);
    let instance = instantiate_linked_prefab(&mut world, &template, parent.clone(), Vec3::ZERO).unwrap();
    let member = instance[template.entities.iter().position(|record| record.stable_id == 2).unwrap()];
    let key = "nav_agent_3d.speed";
    edit(&mut TransactionLog::default(), &mut world, SceneOp::SetPrefabField {
        entity_bits: member.to_bits(), field_key: key.into(), value: Some(PrefabFieldValue::new(&9.0_f32).unwrap()),
    });
    let scope = PrefabApplyScope::Field(key.parse().unwrap());
    let preview = preview_prefab_apply(&mut world, project, member, scope.clone()).unwrap();
    assert_eq!(preview.source(), &parent);
    assert_eq!(preview.base_source(), &child);
    assert_eq!(preview.nested_position(), Some(2));
    let mut external: PrefabAsset = ron::de::from_bytes(&parent_bytes).unwrap();
    external.name = "External edit".into();
    let external_bytes = ron::to_string(&external).unwrap().into_bytes();
    fs::write(&parent_path, &external_bytes).unwrap();
    assert!(matches!(commit_prefab_apply(&mut world, project, &preview), Err(PrefabApplyError::Changed)));
    assert_eq!(fs::read(&parent_path).unwrap(), external_bytes);
    assert!(world.get::<PrefabInstanceNode>(member).unwrap().overridden_fields.contains(key));

    let preview = preview_prefab_apply(&mut world, project, member, scope).unwrap();
    assert_eq!(commit_prefab_apply(&mut world, project, &preview).unwrap(), 1);
    let saved: PrefabAsset = ron::de::from_bytes(&fs::read(&parent_path).unwrap()).unwrap();
    assert_eq!(saved.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(saved.name, external.name);
    let nested = saved.entities.iter().find(|record| record.stable_id == 2).unwrap();
    assert_eq!(nested.nav_agent_3d.unwrap().speed, 9.0);
    assert_eq!(nested.prefab_link.as_ref().unwrap().overridden_fields, [key.into()].into());
    assert!(world.get::<PrefabInstanceNode>(member).unwrap().overridden_fields.is_empty());
    assert_eq!(fs::read(&child_path).unwrap(), child_bytes);
}

#[test]
fn nested_component_apply_preserves_both_nav_agent_overrides_through_history() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let (_, child, parent) = legacy_nested_nav_agent_prefabs(project);
    let child_path = project.join(&child.path);
    let child_bytes = fs::read(&child_path).unwrap();
    let parent_path = project.join(&parent.path);
    let parent_bytes = fs::read(&parent_path).unwrap();
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    let template = registry.register(&parent).template.clone().unwrap();
    let member_index = template.entities.iter().position(|record| record.stable_id == 2).unwrap();
    let mut world = World::new();
    world.insert_resource(registry);
    world.insert_resource(TransactionLog::default());
    let edited = instantiate_linked_prefab(&mut world, &template, parent.clone(), Vec3::ZERO).unwrap()[member_index];
    let sibling = instantiate_linked_prefab(&mut world, &template, parent.clone(), Vec3::Y).unwrap()[member_index];
    let keys = ["nav_agent_3d.speed", "nav_agent_3d.acceleration"];
    let ops = keys.into_iter().zip([9.0_f32, 12.0]).map(|(key, value)| SceneOp::SetPrefabField {
        entity_bits: edited.to_bits(), field_key: key.into(), value: Some(PrefabFieldValue::new(&value).unwrap()),
    }).collect();
    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.apply(world, TransactionBatch { label: "Edit nested NavAgent".into(), ops })).unwrap();
    let before = capture_scene_document(&mut world, "Nested");
    let scope = PrefabApplyScope::Component("nav_agent_3d".parse().unwrap());
    let preview = preview_prefab_apply(&mut world, project, edited, scope).unwrap();
    assert_eq!(preview.source(), &parent);
    assert_eq!(preview.base_source(), &child);
    assert_eq!(preview.nested_position(), Some(2));
    assert_eq!(preview.items().len(), 2);
    assert!(keys.into_iter().all(|key| preview.items().iter().any(|item| item.source_entity_id == 2 && item.field.as_str() == key)));
    assert_eq!(commit_prefab_apply(&mut world, project, &preview).unwrap(), 2);
    let written = fs::read(&parent_path).unwrap();
    let saved: PrefabAsset = ron::de::from_bytes(&written).unwrap();
    let nested = saved.entities.iter().find(|record| record.stable_id == 2).unwrap();
    let agent = nested.nav_agent_3d.unwrap();
    assert_eq!((agent.speed, agent.acceleration), (9.0, 12.0));
    assert_eq!(nested.prefab_link.as_ref().unwrap().overridden_fields, keys.map(str::to_owned).into());
    assert_eq!(fs::read(&child_path).unwrap(), child_bytes);
    for entity in [edited, sibling] {
        let agent = world.get::<NavAgent3D>(entity).unwrap();
        assert_eq!((agent.speed, agent.acceleration), (9.0, 12.0));
        assert!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.is_empty());
    }
    let applied = capture_scene_document(&mut world, "Nested");
    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.undo(world)).unwrap();
    assert_eq!(fs::read(&parent_path).unwrap(), parent_bytes);
    assert_eq!(fs::read(&child_path).unwrap(), child_bytes);
    assert_eq!(capture_scene_document(&mut world, "Nested"), before);
    world.resource_scope(|world, mut log: Mut<TransactionLog>| log.redo(world)).unwrap();
    assert_eq!(fs::read(&parent_path).unwrap(), written);
    assert_eq!(fs::read(&child_path).unwrap(), child_bytes);
    assert_eq!(capture_scene_document(&mut world, "Nested"), applied);
}

#[test]
fn nested_prefab_capture_projection_revert_apply_and_recovery() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let mut child_root = record(1, None);
    child_root.rect_transform = Some(RectTransform::default());
    child_root.ui_navigation = Some(SerializedUiNavigation { mode: NavigationMode::Explicit, select_on_right: CanvasEntityBinding::Entity(2), ..Default::default() });
    let mut graphic = record(2, Some(1));
    graphic.rect_transform = Some(RectTransform::default());
    graphic.ui_image = Some(UiImage { color: RED, ..Default::default() });
    let mut child_template = prefab("Child", vec![child_root, graphic]);
    let child = source(project, "Child", &child_template);
    let child_path = project.join(&child.path);

    let mut world = World::new();
    let mut log = TransactionLog::default();
    let nav = world.spawn((SceneName("Parent".into()), me_ecs::LocalTransform::IDENTITY)).id();
    let left = instantiate_linked_prefab(&mut world, &child_template, child.clone(), Vec3::X).unwrap();
    let right = instantiate_linked_prefab(&mut world, &child_template, child.clone(), Vec3::X * 2.0).unwrap();
    for pos in [left[0], right[0]] { world.entity_mut(pos).insert(me_ecs::ParentEntity(nav)); }
    assert!(save_prefab_subtree(&mut world, left[0], project, "assets/Bad.prefab.ron").is_err());
    let attached = world.spawn((SceneName("Scene attachment".into()), me_ecs::LocalTransform::IDENTITY, me_ecs::ParentEntity(left[0]))).id();
    assert!(save_prefab_subtree(&mut world, nav, project, "assets/Bad.prefab.ron").is_err());
    world.despawn(attached);
    edit(&mut log, &mut world, color_op(left[1], GREEN));
    let result = save_prefab_subtree(&mut world, nav, project, "assets/Parent.prefab.ron").unwrap();
    let parent = PrefabSourceRef::from(&result.asset);
    let left_id = scene_record_id(&world, left[0]).unwrap();
    let right_id = scene_record_id(&world, right[0]).unwrap();
    let left_member = scene_record_id(&world, left[1]).unwrap();
    let parent_path = project.join(&parent.path);
    let sidecars = [&parent_path, &child_path].map(|path| fs::read(AssetMeta::sidecar_path(path)).unwrap());
    let saved = fs::read(&parent_path).unwrap();
    let mut workspace = NestedPrefabWorkspace::open(project, &parent).unwrap();
    workspace.save().unwrap();
    assert_eq!(saved, fs::read(&parent_path).unwrap());
    let (info, effective) = workspace.resolve().unwrap();
    assert_eq!(info.positions[&left_id].members[&2], left_member);
    assert_ne!(info.positions[&left_id].members[&2], info.positions[&right_id].members[&2]);

    let mut scene = World::new();
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    registry.register(&parent);
    scene.insert_resource(registry);
    let mut log = TransactionLog::default();
    let one = instantiate_linked_prefab(&mut scene, &effective, parent.clone(), Vec3::ZERO).unwrap();
    let two = instantiate_linked_prefab(&mut scene, &effective, parent.clone(), Vec3::Y).unwrap();
    let in_instance = |entities: &[Entity], position| {
        let member = info.positions[&position].members[&2];
        entities[effective.entities.iter().position(|record| record.stable_id == member).unwrap()]
    };
    let images = [in_instance(&one, left_id), in_instance(&one, right_id), in_instance(&two, left_id), in_instance(&two, right_id)];
    edit(&mut log, &mut scene, color_op(images[2], YELLOW));
    assert_eq!(read_colors(&scene, images), [GREEN, RED, YELLOW, RED]);
    let mut ids = std::collections::HashSet::new();
    for image in images {
        let position = scene_position(&scene, image).unwrap();
        assert_eq!(position.child_member, 2);
        assert_eq!(scene.get::<UiNavigation>(position.scene_root).unwrap().select_on_right.target(), Some(image));
        assert!(ids.insert(scene_record_id(&scene, image).unwrap()));
    }
    let snapshot = capture_scene_document(&mut scene, "Nested");
    let path = project.join("Roundtrip.mscene.ron");
    save_scene_ron(&path, &snapshot).unwrap();
    assert_eq!(load_scene_ron(&path).unwrap(), snapshot);

    let nested_root = scene_position(&scene, images[2]).unwrap().scene_root;
    assert!(log.apply(&mut scene, TransactionBatch { label: "locked placement".into(), ops: vec![
        SceneOp::SetPrefabField { entity_bits: nested_root.to_bits(), field_key: "transform.translation".into(),
            value: Some(PrefabFieldValue::new(&[5.0_f32, 0.0, 0.0]).unwrap()) },
    ] }).is_err());
    let external = scene.spawn((SceneName("External".into()), me_ecs::LocalTransform::IDENTITY)).id();
    capture_scene_document(&mut scene, "");
    let reference_field = "ui_navigation.select_on_right";
    let external_id = scene_record_id(&scene, external).unwrap();
    edit(&mut log, &mut scene, SceneOp::SetPrefabField { entity_bits: nested_root.to_bits(), field_key: reference_field.into(),
        value: Some(PrefabFieldValue::new(&CanvasEntityBinding::Entity(external_id)).unwrap()) });
    assert!(preview_prefab_apply(&mut scene, project, nested_root, PrefabApplyScope::Field(reference_field.parse().unwrap())).is_err());
    log.undo(&mut scene).unwrap();
    scene.despawn(external);

    child_template.entities[1].ui_image.as_mut().unwrap().color = GREEN;
    fs::write(&child_path, ron::to_string(&child_template).unwrap()).unwrap();
    refresh(&mut scene, project);
    let registry = scene.resource::<PrefabSourceRegistry>();
    let parent_member = registry.get(&parent).unwrap().template.as_ref().unwrap().entities.iter().find(|record| record.stable_id == left_member).unwrap();
    assert!(parent_member.prefab_link.as_ref().unwrap().overridden_fields.contains(COLOR));
    child_template.entities[1].ui_image.as_mut().unwrap().color = BLUE;
    fs::write(&child_path, ron::to_string(&child_template).unwrap()).unwrap();
    refresh(&mut scene, project);
    assert_eq!(read_colors(&scene, images), [GREEN, BLUE, YELLOW, BLUE]);
    let revert = revert_scene_position(&mut scene, images[2]).unwrap();
    log.apply(&mut scene, revert).unwrap();
    assert_eq!(read_colors(&scene, images), [GREEN, BLUE, GREEN, BLUE]);
    log.undo(&mut scene).unwrap();
    assert_eq!(read_colors(&scene, images), [GREEN, BLUE, YELLOW, BLUE]);
    log.redo(&mut scene).unwrap();
    assert_eq!(read_colors(&scene, images), [GREEN, BLUE, GREEN, BLUE]);
    log.undo(&mut scene).unwrap();
    assert!(workspace.resolve().is_err());
    workspace = NestedPrefabWorkspace::open(project, &parent).unwrap();
    let component = "ui_image".parse().unwrap();
    workspace.revert(NestedRevertScope::Component { member: left_member, component }).unwrap();
    assert!(!workspace.authored().entities.iter().find(|record| record.stable_id == left_member).unwrap().prefab_link.as_ref().unwrap().overridden_fields.contains(COLOR));
    assert!(workspace.undo());
    workspace.revert(NestedRevertScope::Position(left_id)).unwrap();
    let root = workspace.authored().entities.iter().find(|record| record.stable_id == left_id).unwrap();
    assert_eq!(root.translation, [1.0, 0.0, 0.0]);
    let child_blue = fs::read(&child_path).unwrap();
    workspace.save().unwrap();
    refresh(&mut scene, project);
    assert_eq!(read_colors(&scene, images), [BLUE, BLUE, YELLOW, BLUE]);
    assert_eq!(fs::read(&child_path).unwrap(), child_blue);
    assert!(workspace.undo());
    workspace.save().unwrap();
    let saved = fs::read(&parent_path).unwrap();
    refresh(&mut scene, project);
    assert_eq!(read_colors(&scene, images), [GREEN, BLUE, YELLOW, BLUE]);

    let scope = PrefabApplyScope::Field(COLOR.parse().unwrap());
    let instance = preview_prefab_apply(&mut scene, project, images[2], PrefabApplyScope::Instance).unwrap();
    assert_eq!(instance.source(), &parent);
    assert_eq!(instance.nested_positions(), &[(left_id, child.clone())]);
    assert_eq!(instance.items().len(), 1);
    assert_eq!(instance.items()[0].nested_position, Some(left_id));
    assert_eq!(instance.items()[0].field, COLOR.parse().unwrap());
    assert_eq!(fs::read(&parent_path).unwrap(), saved);
    assert_eq!(fs::read(&child_path).unwrap(), child_blue);
    let preview = preview_prefab_apply(&mut scene, project, images[2], scope.clone()).unwrap();
    assert_eq!(preview.nested_position(), Some(left_id));
    assert_eq!(preview.source(), &parent);
    assert_eq!(preview.base_source(), &child);
    let mut bytes = fs::read(&child_path).unwrap();
    bytes.push(b' ');
    fs::write(&child_path, &bytes).unwrap();
    assert!(matches!(commit_prefab_apply(&mut scene, project, &preview), Err(PrefabApplyError::Changed)));
    assert_eq!(fs::read(&parent_path).unwrap(), saved);
    let preview = preview_prefab_apply(&mut scene, project, images[2], scope.clone()).unwrap();
    fs::write(&parent_path, [&saved[..], b" "].concat()).unwrap();
    assert!(matches!(commit_prefab_apply(&mut scene, project, &preview), Err(PrefabApplyError::Changed)));
    assert_eq!(fs::read(&parent_path).unwrap(), [&saved[..], b" "].concat());
    assert_eq!(read_colors(&scene, images), [GREEN, BLUE, YELLOW, BLUE]);
    fs::write(&parent_path, &saved).unwrap();
    let preview = preview_prefab_apply(&mut scene, project, images[2], scope).unwrap();
    assert_eq!(commit_prefab_apply(&mut scene, project, &preview).unwrap(), 1);
    assert_eq!(read_colors(&scene, images), [YELLOW, BLUE, YELLOW, BLUE]);
    assert!(scene.get::<PrefabInstanceNode>(images[2]).unwrap().overridden_fields.is_empty());
    assert_eq!(fs::read(&child_path).unwrap(), bytes);
    assert_eq!([&parent_path, &child_path].map(|path| fs::read(AssetMeta::sidecar_path(path)).unwrap()), sidecars);

    let before_failure = capture_scene_document(&mut scene, "Nested");
    let renamed = project.join("assets/Renamed.prefab.ron");
    fs::remove_file(&child_path).unwrap();
    refresh(&mut scene, project);
    assert!(matches!(scene_position(&scene, images[2]).unwrap().issue.unwrap().failure, NestedPrefabFailure::Missing));
    assert_eq!(capture_scene_document(&mut scene, "Nested"), before_failure);
    fs::write(&renamed, &bytes).unwrap();
    fs::rename(AssetMeta::sidecar_path(&child_path), AssetMeta::sidecar_path(&renamed)).unwrap();
    refresh(&mut scene, project);
    assert_eq!(scene_position(&scene, images[2]).unwrap().child.path, "assets/Renamed.prefab.ron");
    assert_eq!(capture_scene_document(&mut scene, "Nested"), before_failure);

    let mut bad = child_template.clone();
    bad.entities.pop();
    bad.entities[0].ui_navigation = None;
    fs::write(&renamed, ron::to_string(&bad).unwrap()).unwrap();
    refresh(&mut scene, project);
    assert!(matches!(scene_position(&scene, images[2]).unwrap().issue.unwrap().failure, NestedPrefabFailure::Topology(_)));
    let mut cycle: PrefabAsset = ron::de::from_bytes(&bytes).unwrap();
    cycle.entities[1].prefab_link = Some(SerializedPrefabLink { source: parent.clone(), instance_root_id: 2, source_entity_id: 1, overridden_fields: Default::default() });
    fs::write(&renamed, ron::to_string(&cycle).unwrap()).unwrap();
    refresh(&mut scene, project);
    let Some(NestedPrefabFailure::Cycle(chain)) = scene_position(&scene, images[2]).unwrap().issue.map(|issue| issue.failure) else { panic!("expected cycle before depth") };
    assert_eq!(chain.iter().map(|item| item.guid).collect::<Vec<_>>(), [parent.guid, child.guid, parent.guid]);
    assert_eq!(capture_scene_document(&mut scene, "Nested"), before_failure);
}

#[test]
fn nested_prefab_diagnostic_order_and_explicit_repair() {
    let scratch = Scratch::new();
    let project = &scratch.0;
    let leaf = prefab("Leaf", vec![record(1, None)]);
    let child = source(project, "Child", &leaf);
    let other = source(project, "Other", &leaf);
    let child_path = project.join(&child.path);
    let child_meta = AssetMeta::sidecar_path(&child_path);
    let original_meta = fs::read(&child_meta).unwrap();

    let mut position = record(2, Some(1));
    position.prefab_link = Some(SerializedPrefabLink { source: child.clone(), instance_root_id: 2, source_entity_id: 1, overridden_fields: ["name".into()].into() });
    let mut host = record(1, None);
    host.rect_transform = Some(RectTransform::default());
    host.ui_navigation = Some(SerializedUiNavigation { mode: NavigationMode::Explicit, select_on_right: CanvasEntityBinding::Entity(2), ..Default::default() });
    let mut document = prefab("Parent", vec![host, position]);
    let parent = source(project, "Parent", &document);
    let parent_path = project.join(&parent.path);
    let inspect = || {
        let mut registry = PrefabSourceRegistry::scan(project).unwrap();
        let issue = registry.register(&parent).nested_issue.clone().expect("unavailable nested asset");
        assert_eq!((issue.parent.guid, issue.position), (parent.guid, 2));
        issue.failure
    };

    let mut future = leaf.clone();
    future.schema_version += 1;
    fs::write(&child_path, ron::to_string(&future).unwrap()).unwrap();
    assert_eq!(inspect(), NestedPrefabFailure::UnsupportedVersion(future.schema_version));
    fs::write(&child_path, "(broken").unwrap();
    assert!(matches!(inspect(), NestedPrefabFailure::Corrupt(_)));
    fs::write(&child_path, ron::to_string(&leaf).unwrap()).unwrap();
    let other_meta = AssetMeta::sidecar_path(&project.join(&other.path));
    fs::rename(&other_meta, project.join("Other.prefab.ron.meta")).unwrap();
    fs::copy(project.join("Other.prefab.ron.meta"), &child_meta).unwrap();
    assert!(matches!(inspect(), NestedPrefabFailure::GuidConflict(_)));
    fs::write(&child_meta, original_meta).unwrap();
    fs::rename(project.join("Other.prefab.ron.meta"), &other_meta).unwrap();

    document.entities[1].prefab_link.as_mut().unwrap().source.path = "../Unsafe.prefab.ron".into();
    fs::write(&parent_path, ron::to_string(&document).unwrap()).unwrap();
    assert!(matches!(inspect(), NestedPrefabFailure::InvalidPath(_)));
    document.entities[1].prefab_link.as_mut().unwrap().source = parent.clone();
    fs::write(&parent_path, ron::to_string(&document).unwrap()).unwrap();
    assert!(matches!(inspect(), NestedPrefabFailure::Cycle(chain) if chain.len() == 2));

    document.entities[1].prefab_link.as_mut().unwrap().source = child.clone();
    fs::write(&parent_path, ron::to_string(&document).unwrap()).unwrap();
    let deep = container("New membership", &[(&other, &leaf)]);
    fs::write(&child_path, ron::to_string(&deep).unwrap()).unwrap();
    assert!(matches!(inspect(), NestedPrefabFailure::Topology(_)));
    let variant = me_scene::prefab_variant::PrefabVariantDocument {
        schema_version: SCENE_SCHEMA_VERSION, name: "Child variant".into(), base: other.clone(), patches: Vec::new(),
    };
    fs::write(&child_path, variant.to_ron().unwrap()).unwrap();
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    let entry = registry.register(&parent);
    assert_eq!(entry.nested.as_ref().unwrap().positions[&2].child, child);
    assert_eq!(entry.dependencies().count(), 2);
    assert_eq!(entry.dependency_depth(), 2);
    let mut cyclic_variant = me_scene::prefab_variant::PrefabVariantDocument { base: parent.clone(), ..variant };
    fs::write(&child_path, cyclic_variant.to_ron().unwrap()).unwrap();
    assert!(matches!(inspect(), NestedPrefabFailure::Cycle(chain) if chain.len() == 3));
    fs::write(project.join(&other.path), cyclic_variant.to_ron().unwrap()).unwrap();
    cyclic_variant.base = other.clone();
    fs::write(&child_path, cyclic_variant.to_ron().unwrap()).unwrap();
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    let issue = registry.register(&child).nested_issue.clone().unwrap();
    assert_eq!(issue.parent, parent);
    assert!(matches!(issue.failure, NestedPrefabFailure::Cycle(chain) if chain.len() == 4));

    let mut workspace = NestedPrefabWorkspace::open(project, &parent).unwrap();
    let impact = workspace.removal_impact(2).unwrap();
    assert_eq!(impact.overrides, [(2, "name".to_owned())]);
    assert_eq!(impact.inbound_references[0].2, 2);
    assert!(workspace.remove_position(2, &impact).is_err());
    workspace.repair_reference(1, &"ui_navigation.select_on_right".parse().unwrap(),
        Some(&PrefabFieldValue::new(&CanvasEntityBinding::Unassigned).unwrap())).unwrap();
    workspace.remove_position(2, &workspace.removal_impact(2).unwrap()).unwrap();
    fs::write(&child_path, ron::to_string(&leaf).unwrap()).unwrap();
    let fresh_position = workspace.insert_position(&child, 1, 0, [3.0, 0.0, 0.0]).unwrap();
    assert_ne!(fresh_position, 2);
    assert!(workspace.removal_impact(fresh_position).unwrap().overrides.is_empty());
    workspace.save().unwrap();
    assert_eq!(workspace.resolve().unwrap().0.positions.len(), 1);
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    let entry = registry.register(&other);
    assert_eq!(entry.variant.as_ref().unwrap().base_chain.as_ref(), &[parent]);
    let nested = entry.nested.as_ref().unwrap();
    assert_eq!(nested.parent, other);
    assert_eq!(nested.positions[&fresh_position].child, child);
    assert_eq!(entry.dependencies().count(), 2);
}
