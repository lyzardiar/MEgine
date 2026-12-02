use crate::{
    CanvasBindingError as Error, CanvasBindingSlot as Slot, CanvasComponentEdit, RectTransform, RuntimeCanvasEntityBinding as Binding,
    SceneActive, SceneName, SceneOp, ScrollMovementType, ScrollRect, ScrollbarAxis, ScrollbarScrollTarget, TransactionBatch, TransactionLog,
    UiCanvas, UiImage, UiScrollbar, record_keys::{assign_document_ids, record_id}, resolve_scrollbar_scroll_rect,
    transaction::{CanvasEntityTarget, CanvasSpawn, CanvasSpawnParent},
};
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity};

struct Fixture {
    world: World,
    ancestor: Entity,
    canvas: Entity,
    bar: Entity,
    handle: Entity,
    scroll: Entity,
    content: Entity,
}

fn fixture() -> Fixture {
    let mut world = World::new();
    let ancestor = world.spawn(LocalTransform::IDENTITY).id();
    let canvas = world.spawn((ParentEntity(ancestor), UiCanvas::default())).id();
    let bar = world.spawn((ParentEntity(canvas), UiScrollbar::default())).id();
    let handle = world.spawn((SceneName("Handle".into()), ParentEntity(bar), UiImage::default())).id();
    let scroll = world.spawn((SceneName("ScrollRect".into()), ParentEntity(canvas), ScrollRect::default())).id();
    let content = world.spawn((ParentEntity(scroll), RectTransform::default())).id();
    world.get_mut::<ScrollRect>(scroll).unwrap().content = Binding::bind(content);
    Fixture { world, ancestor, canvas, bar, handle, scroll, content }
}

fn apply(world: &mut World, log: &mut TransactionLog, ops: Vec<SceneOp>) {
    log.apply(world, TransactionBatch { label: "Scrollbar author edit".into(), ops }).unwrap();
}

fn bind(bar: Entity, slot: Slot, target: Option<Entity>) -> SceneOp {
    SceneOp::BindCanvasControl { owner: CanvasEntityTarget::Existing(bar), slot, target: target.map(CanvasEntityTarget::Existing) }
}

#[test]
fn scrollbar_targets_validate_live_topology_and_keep_authored_references() {
    let Fixture { mut world, ancestor, canvas, bar, handle, scroll, content } = fixture();
    assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), Ok(None));
    assert_eq!(Slot::ScrollbarHandle.resolve(&world, bar), Err(Error::Unassigned));
    assert_eq!(Slot::ScrollbarHandle.validate_target(&world, bar, bar), Err(Error::ScrollbarHandleNotDescendant));
    assert_eq!(Slot::ScrollbarHandle.validate_target(&world, bar, content), Err(Error::ScrollbarHandleNotDescendant));
    let nested_canvas = world.spawn((ParentEntity(bar), UiCanvas::default())).id();
    let nested_image = world.spawn((ParentEntity(nested_canvas), UiImage::default())).id();
    assert_eq!(Slot::ScrollbarHandle.validate_target(&world, bar, nested_image), Err(Error::DifferentCanvas));
    assert_eq!(Slot::ScrollbarScrollRect.validate_target(&world, bar, content), Err(Error::ComponentMissing));
    assert_eq!(Slot::FirstSelected.validate_target(&world, canvas, bar), Ok(()));

    let mut log = TransactionLog::default();
    apply(&mut world, &mut log, vec![bind(bar, Slot::ScrollbarHandle, Some(handle)), bind(bar, Slot::ScrollbarScrollRect, Some(scroll))]);
    let authored = *world.get::<UiScrollbar>(bar).unwrap();
    let resolved = Ok(Some(ScrollbarScrollTarget { scroll_rect: scroll, viewport: scroll, content }));
    assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), resolved);
    assert_eq!(Slot::ScrollbarHandle.resolve(&world, bar), Ok(handle));

    world.entity_mut(handle).remove::<UiImage>();
    assert_eq!(Slot::ScrollbarHandle.resolve(&world, bar), Err(Error::ImageMissing));
    world.entity_mut(handle).insert(UiImage::default()).remove::<RectTransform>();
    assert_eq!(Slot::ScrollbarHandle.resolve(&world, bar), Err(Error::RectTransformMissing));
    world.entity_mut(ancestor).insert(SceneActive(false));
    assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), Err(Error::InactiveHierarchy(ancestor)));
    world.entity_mut(ancestor).remove::<SceneActive>();
    world.entity_mut(content).insert(SceneActive(false));
    assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), Err(Error::InactiveHierarchy(content)));
    world.entity_mut(content).remove::<SceneActive>();

    let valid_scroll = *world.get::<ScrollRect>(scroll).unwrap();
    for (invalid, reason) in [
        (ScrollRect { horizontal: true, vertical: false, ..valid_scroll }, Error::ScrollRectAxisDisabled(ScrollbarAxis::Vertical)),
        (ScrollRect { enabled: false, ..valid_scroll }, Error::ScrollRectDisabled),
        (ScrollRect { movement_type: ScrollMovementType::Unrestricted, ..valid_scroll }, Error::ScrollRectUnrestricted),
        (ScrollRect { viewport: Binding::bind(canvas), ..valid_scroll }, Error::ScrollRectViewportInvalid),
        (ScrollRect { content: Binding::Unassigned, ..valid_scroll }, Error::ScrollRectContentInvalid),
    ] {
        world.entity_mut(scroll).insert(invalid);
        assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), Err(reason));
    }
    world.entity_mut(scroll).insert(valid_scroll);
    world.entity_mut(bar).insert(ParentEntity(content));
    assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), Err(Error::ScrollbarInsideContent));
    assert_eq!(world.get::<UiScrollbar>(bar), Some(&authored));
    world.entity_mut(bar).insert(ParentEntity(canvas));
    world.get_mut::<UiScrollbar>(bar).unwrap().interactable = false;
    assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), resolved);
}

#[test]
fn scrollbar_edit_normalizes_values_and_undoes_required_rect() {
    let mut world = World::new();
    let bar = world.spawn(LocalTransform::IDENTITY).id();
    let mut log = TransactionLog::default();
    let scrollbar = UiScrollbar { value: f32::INFINITY, size: -1.0, ..Default::default() };
    assert_eq!(UiScrollbar::default().effective_values(), (0.0, 0.25));
    assert_eq!(UiScrollbar { value: 2.0, size: f32::NAN, ..scrollbar }.effective_values(), (1.0, 0.25));
    let component = Box::new(CanvasComponentEdit::Scrollbar(Some(scrollbar)));
    apply(&mut world, &mut log, vec![SceneOp::SetCanvasComponent { entity_bits: bar.to_bits(), component: component.clone() }]);
    let canonical = UiScrollbar { value: 0.0, size: 0.0, ..scrollbar };
    assert_eq!(world.get::<UiScrollbar>(bar), Some(&canonical));
    assert!(world.get::<RectTransform>(bar).is_some());
    apply(&mut world, &mut log, vec![SceneOp::SetCanvasComponent { entity_bits: bar.to_bits(), component }]);
    assert_eq!(log.undo_len(), 1);
    log.undo(&mut world).unwrap();
    assert!(world.get::<UiScrollbar>(bar).is_none());
    assert!(world.get::<RectTransform>(bar).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiScrollbar>(bar), Some(&canonical));
}

#[test]
fn scrollbar_binding_ids_stay_occupied_and_restore_only_recorded_links() {
    let Fixture { mut world, canvas, bar, handle, scroll, .. } = fixture();
    let mut log = TransactionLog::default();
    let missing_bar = world.spawn((ParentEntity(canvas), UiScrollbar {
        handle_rect: Binding::Missing(handle.to_bits()), scroll_rect: Binding::Missing(scroll.to_bits()), ..Default::default()
    })).id();
    apply(&mut world, &mut log, vec![bind(bar, Slot::ScrollbarHandle, Some(handle)), bind(bar, Slot::ScrollbarScrollRect, Some(scroll))]);
    assign_document_ids(&mut world);
    let mut targets = [(Slot::ScrollbarHandle, handle, "Handle"), (Slot::ScrollbarScrollRect, scroll, "ScrollRect")].map(|(slot, target, name)| {
        let id = record_id(&world, target);
        assert_ne!(id, target.to_bits());
        assert_eq!(slot.binding(&world, bar), Some(Binding::Entity { entity: target, stable_id: id }));
        (slot, target, id, name)
    });
    apply(&mut world, &mut log, targets.iter().map(|(_, target, _, _)| SceneOp::Despawn { entity_bits: target.to_bits() }).collect());
    for (slot, _, id, name) in targets {
        world.spawn((SceneName(name.into()), ParentEntity(bar), UiImage::default(), ScrollRect::default()));
        assert_eq!(slot.resolve(&world, bar), Err(Error::Missing(id)));
    }
    for _ in 0..2 {
        log.undo(&mut world).unwrap();
        for (slot, old, id, _) in &mut targets {
            let restored = slot.resolve(&world, bar).unwrap();
            assert_ne!(restored, *old);
            assert_eq!(slot.binding(&world, bar), Some(Binding::Entity { entity: restored, stable_id: *id }));
            assert_eq!(record_id(&world, restored), *id);
            *old = restored;
        }
        assert_eq!(Slot::ScrollbarHandle.resolve(&world, missing_bar), Err(Error::Missing(handle.to_bits())));
        assert_eq!(Slot::ScrollbarScrollRect.resolve(&world, missing_bar), Err(Error::Missing(scroll.to_bits())));
        log.redo(&mut world).unwrap();
        for (slot, target, id, _) in targets {
            assert_eq!(slot.resolve(&world, bar), Err(Error::Missing(id)));
            assert!(world.get_entity(target).is_err());
        }
    }
}

#[test]
fn scrollbar_owner_undo_remaps_both_outbound_targets() {
    let Fixture { mut world, bar, handle, scroll, .. } = fixture();
    let mut log = TransactionLog::default();
    apply(&mut world, &mut log, vec![bind(bar, Slot::ScrollbarHandle, Some(handle)), bind(bar, Slot::ScrollbarScrollRect, Some(scroll))]);
    let removals = [bar, handle, scroll].map(|entity| SceneOp::Despawn { entity_bits: entity.to_bits() });
    apply(&mut world, &mut log, removals.into());
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let bar = restored.into_iter().find(|&entity| world.get::<UiScrollbar>(entity).is_some()).unwrap();
    for (slot, old) in [(Slot::ScrollbarHandle, handle), (Slot::ScrollbarScrollRect, scroll)] {
        let target = slot.resolve(&world, bar).unwrap();
        assert_ne!(target, old);
        assert_eq!(crate::scene_record_id(&world, target), Some(old.to_bits()));
        assert_eq!(slot.binding(&world, bar), Some(Binding::Entity { entity: target, stable_id: old.to_bits() }));
    }
    let binding = Slot::ScrollbarScrollRect.binding(&world, bar);
    apply(&mut world, &mut log, vec![bind(bar, Slot::ScrollbarScrollRect, None)]);
    assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), Ok(None));
    log.undo(&mut world).unwrap();
    assert_eq!(Slot::ScrollbarScrollRect.binding(&world, bar), binding);
    log.redo(&mut world).unwrap();
    assert_eq!(resolve_scrollbar_scroll_rect(&world, bar), Ok(None));
}

#[test]
fn scrollbar_redo_updates_binding_after_spawned_target_id_is_restored() {
    let Fixture { mut world, bar, .. } = fixture();
    let mut log = TransactionLog::default();
    let original = log.apply(&mut world, TransactionBatch {
        label: "Create scrollbar handle".into(),
        ops: vec![
            SceneOp::SpawnCanvas(vec![CanvasSpawn {
                name: "New Handle".into(), parent: Some(CanvasSpawnParent::Existing(bar)),
                components: vec![CanvasComponentEdit::Image(Some(UiImage::default()))], ..Default::default()
            }]),
            SceneOp::BindCanvasControl { owner: CanvasEntityTarget::Existing(bar), slot: Slot::ScrollbarHandle, target: Some(CanvasEntityTarget::Spawned(0)) },
        ],
    }).unwrap().1[0];
    assign_document_ids(&mut world);
    let id = record_id(&world, original);
    log.undo(&mut world).unwrap();
    assert_eq!(Slot::ScrollbarHandle.resolve(&world, bar), Err(Error::Unassigned));
    log.redo(&mut world).unwrap();
    let new = Slot::ScrollbarHandle.resolve(&world, bar).unwrap();
    assert_ne!(new, original);
    assert_eq!(record_id(&world, new), id);
    assert_eq!(Slot::ScrollbarHandle.binding(&world, bar), Some(Binding::Entity { entity: new, stable_id: id }));
}
