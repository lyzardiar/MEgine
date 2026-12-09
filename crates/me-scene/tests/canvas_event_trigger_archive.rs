use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, SceneRecordId};
use me_platform::vfs::{MemoryMount, Vfs};
use me_scene::{CanvasComponentEdit, CanvasEntityBinding, CanvasTriggerKind, RuntimeCanvasEntityBinding as Binding, SceneName, SceneOp,
    TransactionBatch, TransactionLog, UiEventTrigger, UiEventTriggerBinding, capture_scene_document, capture_scene_snapshot,
    format::{encode_scene_bin, prepare_scene_ron_save}, load_scene_from_vfs, restore_scene_from_vfs, restore_scene_snapshot};
use me_script::model::{ScriptComponents, ScriptSlot};
use std::{path::Path, sync::Arc};

fn row(target: Binding, slot_id: u32, method: &str) -> UiEventTriggerBinding {
    UiEventTriggerBinding { target, slot_id: Some(slot_id), method: method.into() }
}

#[test]
fn canvas_event_trigger_round_trips_through_ron_and_cooked_binary() {
    let mut world = World::new();
    let owner = world.spawn((SceneRecordId(101), LocalTransform::IDENTITY)).id();
    let target = world.spawn((SceneRecordId(202), LocalTransform::IDENTITY)).id();
    let live = Binding::bind_in_world(&world, target);
    let self_target = Binding::bind_in_world(&world, owner);
    let trigger = UiEventTrigger {
        click_to_focus: true,
        pointer_enter: vec![row(live, 3, "enter")],
        pointer_exit: vec![row(self_target, 2, "exit")],
        pointer_click: vec![row(live, 3, "third"), UiEventTriggerBinding::default(), row(self_target, 1, "first")],
        focus_gained: vec![row(Binding::Missing(202), 7, "missing")],
        focus_lost: vec![UiEventTriggerBinding { target: live, ..Default::default() }],
    };
    world.entity_mut(owner).insert(trigger);
    let document = capture_scene_document(&mut world, "EventTrigger");
    let ron_path = "scenes/trigger.mscene.ron";
    let bin_path = "scenes/trigger.mscene.bin";
    let ron = prepare_scene_ron_save(Path::new(ron_path), &document).unwrap().unwrap();
    let mount = Arc::new(MemoryMount::new());
    mount.insert(ron_path, ron.into_bytes()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let reopened = load_scene_from_vfs(&vfs, ron_path).unwrap();
    assert_eq!(reopened, document);
    let cooked = encode_scene_bin(&reopened).unwrap();
    assert!(cooked.starts_with(format!("MSCENE{:02}", me_scene::SCENE_SCHEMA_VERSION).as_bytes()));
    mount.insert(bin_path, cooked).unwrap();
    assert_eq!(load_scene_from_vfs(&vfs, bin_path).unwrap(), document);

    for path in [ron_path, bin_path] {
        let ids = restore_scene_from_vfs(&mut world, &vfs, path).unwrap();
        let trigger = world.get::<UiEventTrigger>(ids[&101]).unwrap();
        assert!(trigger.click_to_focus);
        assert_eq!(trigger.pointer_exit[0].target.resolve(&world), Some(ids[&101]));
        assert_eq!(trigger.pointer_click[0].target.resolve(&world), Some(ids[&202]));
        assert_eq!(trigger.pointer_click[1], UiEventTriggerBinding::default());
        assert_eq!(trigger.focus_gained[0].target, Binding::Missing(202));
        assert_eq!(capture_scene_document(&mut world, "EventTrigger"), document);
    }
}

fn apply(log: &mut TransactionLog, world: &mut World, op: SceneOp) {
    log.apply(world, TransactionBatch { label: "EventTrigger".into(), ops: vec![op] }).unwrap();
}

fn edit(log: &mut TransactionLog, world: &mut World, owner: Entity, trigger: UiEventTrigger) {
    apply(log, world, SceneOp::SetCanvasComponent { entity_bits: owner.to_bits(), component: Box::new(CanvasComponentEdit::EventTrigger(Some(trigger))) });
}

fn clicks(world: &World, owner: Entity) -> &[UiEventTriggerBinding] {
    world.get::<UiEventTrigger>(owner).unwrap().bindings(CanvasTriggerKind::PointerClick)
}

#[test]
fn canvas_event_trigger_edit_slot_and_entity_undo_preserve_original_identity() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let scripts = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 3, script_path: "scripts/receiver.js".into(), ..Default::default() }], 4);
    let owner = world.spawn((SceneRecordId(101), LocalTransform::IDENTITY)).id();
    let target = world.spawn((SceneRecordId(202), SceneName("Receiver".into()), LocalTransform::IDENTITY, scripts.clone())).id();
    let live = Binding::bind_in_world(&world, target);
    let mut trigger = UiEventTrigger {
        pointer_click: vec![row(Binding::Missing(202), 1, "alreadyMissing"), row(live, 3, "listener")], ..Default::default()
    };
    edit(&mut log, &mut world, owner, trigger.clone());
    trigger.pointer_click.swap(0, 1);
    edit(&mut log, &mut world, owner, trigger.clone());
    edit(&mut log, &mut world, owner, trigger);
    assert_eq!(log.undo_len(), 2);
    log.undo(&mut world).unwrap();
    assert_eq!(clicks(&world, owner)[1].method, "listener");
    log.redo(&mut world).unwrap();
    assert_eq!(clicks(&world, owner)[0].method, "listener");

    let mut without_slot = scripts.clone();
    without_slot.slots.clear();
    apply(&mut log, &mut world, SceneOp::SetScripts { entity_bits: target.to_bits(), before: scripts, after: without_slot });
    assert!(world.get::<ScriptComponents>(target).unwrap().slots.is_empty());
    assert_eq!(clicks(&world, owner)[0].slot_id, Some(3));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<ScriptComponents>(target).unwrap().slots[0].slot_id, 3);

    apply(&mut log, &mut world, SceneOp::Despawn { entity_bits: target.to_bits() });
    let replacement = world.spawn((SceneName("Receiver".into()), LocalTransform::IDENTITY)).id();
    assert!(clicks(&world, owner).iter().all(|row| row.target == Binding::Missing(202)));
    let document = capture_scene_document(&mut world, "Target deleted");
    let stored = &document.entities.iter().find(|record| record.stable_id == 101).unwrap().ui_event_trigger.as_ref().unwrap().pointer_click;
    assert_eq!((stored[0].target, stored[0].slot_id), (CanvasEntityBinding::Missing(202), Some(3)));

    let snapshot = capture_scene_snapshot(&mut world, "Target deleted");
    let ids = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&ids);
    let owner = ids[&owner.to_bits()];
    let replacement = ids[&replacement.to_bits()];
    for _ in 0..2 {
        log.undo(&mut world).unwrap();
        let restored = clicks(&world, owner)[0].target.resolve(&world).unwrap();
        assert_ne!(restored, replacement);
        assert_eq!(world.get::<SceneRecordId>(restored).unwrap().0, 202);
        assert_eq!(clicks(&world, owner)[1].target, Binding::Missing(202));
        log.redo(&mut world).unwrap();
        assert_eq!(clicks(&world, owner)[0].target, Binding::Missing(202));
    }
}

#[test]
fn canvas_event_trigger_is_absent_in_frozen_scene_files() {
    let mount = Arc::new(MemoryMount::new());
    const RON: &str = "legacy.mscene.ron";
    const BIN: &str = "legacy.mscene.bin";
    mount.insert(RON, include_bytes!("fixtures/edge-collider-round3/legacy61.mscene.ron").to_vec()).unwrap();
    mount.insert(BIN, include_bytes!("fixtures/edge-collider-round3/legacy61.mscene.bin").to_vec()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    for path in [RON, BIN] {
        let scene = load_scene_from_vfs(&vfs, path).unwrap();
        assert!(!scene.entities.is_empty());
        assert!(scene.entities.iter().all(|record| record.ui_event_trigger.is_none()));
    }
}
