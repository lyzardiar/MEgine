use super::{binary::{decode_scene_bin, encode_scene_bin}, decode_scene_ron};
use crate::prefab_diff::diff_prefab_instance;
use crate::transaction::{CanvasEntityTarget, NOOP_TRANSACTION_ID, SceneOp, TransactionBatch, TransactionLog, TxError};
use crate::*;
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity};
use std::collections::HashMap;

fn child(world: &mut World, parent: Entity, name: &str) -> Entity {
    world.spawn((LocalTransform::default(), RectTransform::default(), SceneName(name.into()), ParentEntity(parent))).id()
}

fn fixture(world: &mut World) -> [Entity; 6] {
    let canvas = world.spawn((LocalTransform::default(), SceneName("Canvas".into()), UiCanvas::default())).id();
    let owner = child(world, canvas, "List");
    let viewport = child(world, owner, "Viewport");
    let content = child(world, viewport, "Content");
    let template = child(world, owner, "Template");
    let label = child(world, template, "Label");
    world.entity_mut(owner).insert((ScrollRect { viewport: RuntimeCanvasEntityBinding::bind(viewport), content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() },
        UiVirtualList { row_template: RuntimeCanvasEntityBinding::bind(template), item_count: 20, row_spacing: 4.0, ..Default::default() }));
    world.entity_mut(template).insert((SceneActive(false), UiNavigation { select_on_up: RuntimeCanvasEntityBinding::bind(label),
        select_on_down: RuntimeCanvasEntityBinding::bind(content), ..Default::default() }));
    [canvas, owner, viewport, content, template, label]
}

#[test]
fn virtual_list_ron_and_bin_roundtrip_preserves_missing_ids_and_scroll_settings() {
    let old = decode_scene_ron(r#"(schema_version:57, name:"Old", entities:[(
        stable_id:7, name:"Scroll", tag:"", parent_id:None, translation:(0.0,0.0,0.0),
        rotation:(0.0,0.0,0.0,1.0), scale:(1.0,1.0,1.0),
        ui_scroll_rect:Some((horizontal:true, vertical:false, scroll_sensitivity:12.0, normalized_position:(0.2,0.8)))
    )])"#).unwrap();
    let scroll = old.entities[0].ui_scroll_rect.unwrap();
    assert!(scroll.horizontal && !scroll.vertical);
    assert_eq!((scroll.scroll_sensitivity, scroll.normalized_position), (12.0, [0.2, 0.8]));
    assert!(!ron::to_string(&old).unwrap().contains("ui_virtual_list"));

    let mut world = World::new();
    let [_, owner, _, _, _, _] = fixture(&mut world);
    let mut scene = capture_scene_document(&mut world, "List");
    let id = scene_record_id(&world, owner).unwrap();
    let list = scene.entities.iter_mut().find(|row| row.stable_id == id).unwrap().ui_virtual_list.as_mut().unwrap();
    list.row_template = CanvasEntityBinding::Entity(999);
    list.row_height = f32::INFINITY;
    let from_ron = decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap();
    let from_bin = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
    assert_eq!(from_bin, from_ron);
    let map = restore_scene_snapshot(&mut world, &from_bin);
    let list = world.get::<UiVirtualList>(map[&id]).unwrap();
    assert_eq!(list.row_template, RuntimeCanvasEntityBinding::Missing(999));
    assert_eq!(list.row_height, 48.0);
}

#[test]
fn virtual_list_prefab_peers_remap_per_instance_without_override() {
    let mut world = World::new();
    let [canvas, owner, _, _, template, _] = fixture(&mut world);
    let prefab = capture_prefab_subtree(&mut world, canvas).unwrap().prefab;
    let owner_id = scene_record_id(&world, owner).unwrap();
    let template_id = scene_record_id(&world, template).unwrap();
    let source = PrefabSourceRef { guid: None, path: "assets/List.prefab.ron".into() };
    let source_owner = prefab.entities.iter().find(|row| row.stable_id == owner_id).unwrap();
    let mut instance_targets = Vec::new();
    for _ in 0..2 {
        let entities = instantiate_linked_prefab(&mut world, &prefab, source.clone(), me_base::Vec3::ZERO).unwrap();
        let peers: HashMap<_, _> = entities.iter().map(|&entity| (world.get::<PrefabInstanceNode>(entity).unwrap().source_entity_id, entity)).collect();
        let topology = resolve_virtual_list(&world, peers[&owner_id]).unwrap();
        assert_eq!(topology.row_template, peers[&template_id]);
        instance_targets.push(topology.row_template);
        let mapping: HashMap<_, _> = peers.iter().map(|(&source, &entity)| (source, scene_record_id(&world, entity).unwrap())).collect();
        let scene = capture_scene_document(&mut world, "Instances");
        let live = scene.entities.iter().find(|row| row.stable_id == mapping[&owner_id]).unwrap();
        let diff = diff_prefab_instance(live, Some(source_owner), &mapping).unwrap();
        assert!(!diff.iter().any(|diff| diff.field.as_str().starts_with("ui_virtual_list")));
    }
    assert_ne!(instance_targets[0], instance_targets[1]);
}

#[test]
fn virtual_list_runtime_clone_remaps_local_targets_and_stays_out_of_authoring() {
    let mut world = World::new();
    let [canvas, owner, _, content, template, _] = fixture(&mut world);
    world.entity_mut(owner).insert(VirtualListRuntimeData::default());
    let baseline = capture_scene_document(&mut world, "List");
    let occupied = crate::record_keys::occupied_document_ids(&mut world);
    let snapshot = VirtualListTemplateSnapshot::capture(&mut world, template).unwrap();
    let nodes = snapshot.spawn_row(&mut world, content, VirtualListRowInstance { list_owner: owner, bound_key: Some(VirtualRowKey::for_index(0)),
        bound_index: Some(0), generation: 1, slot_serial: 0 }).unwrap();
    let [row, label] = nodes[..] else { panic!("unexpected row shape") };
    let navigation = world.get::<UiNavigation>(row).unwrap();
    assert_eq!(navigation.select_on_up.target(), Some(label));
    assert_eq!(navigation.select_on_down.target(), Some(content));
    assert_eq!(world.get::<ParentEntity>(label).unwrap().0, row);
    for node in [row, label] {
        assert!(world.get::<TransientSceneEntity>(node).is_some());
        assert!(world.get::<PrefabInstanceNode>(node).is_none());
        assert!(scene_record_id(&world, node).is_none());
        assert!(capture_scene_subtree(&mut world, node).is_none());
        assert!(capture_prefab_subtree(&mut world, node).is_err());
    }
    assert_eq!(capture_prefab_subtree(&mut world, canvas).unwrap().prefab.entities.len(), 6);
    assert_eq!(capture_scene_document(&mut world, "List"), baseline);
    assert_eq!(crate::record_keys::occupied_document_ids(&mut world), occupied);
    let mut log = TransactionLog::new(8);
    let batch = TransactionBatch { label: "Edit row".into(), ops: vec![SceneOp::SetName { entity_bits: row.to_bits(), name: "Invalid".into() }] };
    assert!(!log.dry_run(&world, &batch).valid);
    assert!(matches!(log.apply(&mut world, batch), Err(TxError::TransientEntityUnsupported(bits)) if bits == row.to_bits()));
    assert!(matches!(log.undo(&mut world), Err(TxError::NothingToUndo)));
}

#[test]
fn virtual_list_delete_and_undo_reconnects_by_stable_id() {
    let mut world = World::new();
    let [_, owner, _, _, template, label] = fixture(&mut world);
    let before = resolve_virtual_list(&world, owner).unwrap();
    let mut log = TransactionLog::new(8);
    let reselect = TransactionBatch { label: "Bind Virtual List Slot".into(), ops: vec![SceneOp::BindCanvasControl {
        owner: CanvasEntityTarget::Existing(owner), slot: CanvasBindingSlot::VirtualListRowTemplate, target: Some(CanvasEntityTarget::Existing(template)),
    }] };
    assert_eq!(log.apply(&mut world, reselect).unwrap().0, NOOP_TRANSACTION_ID);
    log.apply(&mut world, TransactionBatch { label: "Delete".into(), ops: vec![SceneOp::Despawn { entity_bits: template.to_bits() }] }).unwrap();
    let RuntimeCanvasEntityBinding::Missing(id) = world.get::<UiVirtualList>(owner).unwrap().row_template else { panic!("expected retained missing ID") };
    assert_eq!(resolve_virtual_list(&world, owner), Err((CanvasBindingSlot::VirtualListRowTemplate, CanvasBindingError::Missing(id))));
    assert_eq!(log.undo(&mut world).unwrap(), "Delete");
    let after = resolve_virtual_list(&world, owner).unwrap();
    assert_eq!(scene_record_id(&world, after.row_template), Some(id));
    assert_eq!(after.content, before.content);
    assert_eq!(world.get::<ParentEntity>(label).unwrap().0, after.row_template);
    assert!(matches!(log.undo(&mut world), Err(TxError::NothingToUndo)));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiVirtualList>(owner).unwrap().row_template, RuntimeCanvasEntityBinding::Missing(id));
}

#[test]
fn virtual_list_topology_rejects_conflicts_and_uses_sibling_preorder() {
    use CanvasBindingError::*;
    use CanvasBindingSlot::*;
    let mut world = World::new();
    let [canvas, owner, viewport, content, template, _] = fixture(&mut world);
    let peer = child(&mut world, canvas, "Peer");
    world.entity_mut(owner).insert(SiblingIndex(20));
    world.entity_mut(peer).insert((SiblingIndex(10), UiVirtualList { scroll_rect: RuntimeCanvasEntityBinding::bind(owner),
        row_template: RuntimeCanvasEntityBinding::bind(template), ..Default::default() }));
    assert!(resolve_virtual_list(&world, peer).is_ok());
    assert_eq!(resolve_virtual_list(&world, owner), Err((VirtualListScrollRect, NestingConflict)));
    world.get_mut::<UiVirtualList>(peer).unwrap().enabled = false;
    assert!(resolve_virtual_list(&world, owner).is_ok());
    world.entity_mut(content).insert(UiLayoutGroup::default());
    assert_eq!(resolve_virtual_list(&world, owner), Err((VirtualListScrollRect, ContentLayoutConflict)));
    world.entity_mut(content).remove::<UiLayoutGroup>();
    assert_eq!(VirtualListRowTemplate.validate_target(&world, owner, viewport), Err(VirtualListSelfContainment));
    world.entity_mut(template).insert(ParentEntity(content));
    assert_eq!(resolve_virtual_list(&world, owner), Err((VirtualListRowTemplate, VirtualListSelfContainment)));
}

#[test]
fn virtual_list_diagnostics_publish_only_current_valid_topologies_in_view_order() {
    let mut world = World::new();
    let [_, first, _, content, _, _] = fixture(&mut world);
    let [_, second, _, _, _, _] = fixture(&mut world);
    let mut diagnostics = VirtualListDiagnostics::default();
    let mut pass = |world: &World| {
        let mut valid = Vec::new();
        diagnostics.refresh_with(world, [second, first], |owner, topology| valid.push((owner, topology)));
        valid
    };
    let expected = [second, first].map(|owner| (owner, resolve_virtual_list(&world, owner).unwrap()));
    assert_eq!(pass(&world), expected);
    world.entity_mut(content).insert(UiLayoutGroup::default());
    assert_eq!(pass(&world), [expected[0]]);
    world.get_mut::<UiVirtualList>(second).unwrap().enabled = false;
    assert!(pass(&world).is_empty());
    world.entity_mut(content).remove::<UiLayoutGroup>();
    assert_eq!(pass(&world), [expected[1]]);
}
