use super::*;

#[derive(Component)]
struct DragSource(ScriptDragSourceState);

struct DragAdapter;

impl ScriptHostAdapter for DragAdapter {
    fn get_drag_source(&self, world: &World, entity: Entity) -> Option<ScriptDragSourceState> { Some(world.get::<DragSource>(entity)?.0.clone()) }
    fn get_drop_zone(&self, world: &World, entity: Entity) -> Option<ScriptDropZoneState> {
        world.get::<TestScene>(entity).filter(|scene| scene.name == "zone")?;
        Some(ScriptDropZoneState { enabled: true, interactable: true, accepted_channels: vec!["items".into()], allow_self_drop: false, drop_count: 0 })
    }
    fn set_text(&self, world: &mut World, entity: Entity, value: String) { TestAdapter.set_text(world, entity, value); }
    fn apply_canvas_drag(&self, world: &mut World, entity: Entity, write: ScriptCanvasDragWrite) -> bool {
        let Some(mut source) = world.get_mut::<DragSource>(entity) else { return false; };
        match write {
            ScriptCanvasDragWrite::Channel(channel) => source.0.channel = channel,
            ScriptCanvasDragWrite::Payload { tag, quantity } => {
                source.0.payload_tag = tag;
                source.0.payload_quantity = quantity;
            }
            _ => return false,
        }
        true
    }
}

#[test]
fn canvas_drag_drop_rolls_back_all_writes_and_fuses_only_the_failing_slot() {
    for (failure, fault_kind) in [
        ("return false;", ScriptFaultKind::RuntimeException),
        ("throw Error('denied');", ScriptFaultKind::RuntimeException),
        ("while (true) {}", ScriptFaultKind::ExecutionTimeout),
    ] {
        let project = Project::new();
        project.write("assets/root.js", r#"
            Object.freeze = v => v;
            export default {
                onCanvasDragAction(ctx, name, ev) {
                    if (name !== "inventory" || ev.phase !== "Drop" || ev.pointerId !== 93 || ev.cancelReason !== null) throw Error("bad routing");
                    if ([ev, ev.sourceEntity, ev.dropZoneEntity, ev.windowPos, ev.sourceLocalPos, ev.dropLocalPos].some(v => !Object.isFrozen(v))) throw Error("unfrozen event");
                    if (ev.outcome !== "Pending") throw Error("bad outcome");
                    const source = ME.getDragSource(ev.sourceEntity);
                    if (!Object.isFrozen(source) || source.channel !== "items" || source.payloadQuantity !== 1) throw Error("bad source snapshot");
                    ME.setDragPayload(ev.sourceEntity, "routed", 2);
                    ctx.setText("routed");
                }
            };
        "#);
        project.write("assets/zone.js", r#"
            export default {
                onDrop(ctx, ev) {
                    const zone = ctx.getDropZone();
                    if (!Object.isFrozen(zone) || !Object.isFrozen(zone.acceptedChannels) || zone.acceptedChannels[0] !== ev.channel) throw Error("bad zone snapshot");
                    if (ME.getDragSource(ev.sourceEntity).payloadTag !== "initial") throw Error("premature commit");
                    ME.setDragChannel(ev.sourceEntity, "committed");
                    ctx.setText("accepted");
                    return 0;
                }
            };
        "#);
        project.write("assets/fail.js", &format!("export default {{ onDrop(ctx, ev) {{ ME.setDragPayload(ev.sourceEntity, 'discarded', 9); {failure} }} }};"));
        let mut app = app();
        let world = &mut app.world;
        let source = world.spawn(DragSource(ScriptDragSourceState { enabled: true, interactable: true, channel: "items".into(), payload_tag: "initial".into(), payload_quantity: 1 })).id();
        let root = world.spawn((TestScene::new("root", 1), ScriptComponents::from_slots(vec![slot(1, "assets/root.js")], 2))).id();
        let zone = world.spawn((TestScene::new("zone", 2), ScriptComponents::from_slots(vec![slot(1, "assets/zone.js"), slot(2, "assets/fail.js")], 3))).id();
        begin_play_session(world, ScriptSessionOptions::editor(project.root(), None).with_adapter(DragAdapter)).unwrap();
        let event = CanvasDragEvent { pointer_id: 93, phase: CanvasDragPhase::Drop, source_entity: source, drop_zone_entity: Some(zone), channel: "items",
            payload_tag: "initial", payload_quantity: 1, window_pos: [12.0, 4.0], source_local_pos: [2.0, 4.0], drop_local_pos: Some([1.0, 2.0]),
            drop_count: 0, outcome: CanvasDragOutcome::Pending, cancel_reason: None };

        assert_eq!(dispatch_canvas_drag_event(world, zone, Some((root, "inventory")), &event), CanvasDragDispatch::RejectedByScript);
        assert_eq!(world.get::<DragSource>(source).unwrap().0.payload_tag, "initial");
        assert_eq!(world.get::<DragSource>(source).unwrap().0.channel, "items");
        assert!(world.get::<TestScene>(root).unwrap().text.is_empty());
        assert!(world.get::<TestScene>(zone).unwrap().text.is_empty());
        let host = world.get_non_send::<ScriptHost>().unwrap();
        assert!(host.slot_status(root, 1).unwrap().fault.is_none());
        assert!(host.slot_status(zone, 1).unwrap().fault.is_none());
        assert_eq!(host.slot_status(zone, 2).unwrap().fault.as_ref().unwrap().kind, fault_kind);

        assert_eq!(dispatch_canvas_drag_event(world, zone, Some((root, "inventory")), &event), CanvasDragDispatch::Accepted);
        assert_eq!(world.get::<TestScene>(root).unwrap().text, "routed");
        assert_eq!(world.get::<TestScene>(zone).unwrap().text, "accepted");
        let state = &world.get::<DragSource>(source).unwrap().0;
        assert_eq!((&*state.channel, &*state.payload_tag, state.payload_quantity), ("committed", "routed", 2));
    }
}
