use super::*;
use crate::virtual_list_api::*;
use std::collections::{BTreeMap, HashSet};

struct ListAdapter;

#[derive(Component, Default)]
struct Rows(Vec<ScriptVirtualRowRecord>);

impl ScriptHostAdapter for ListAdapter {
    fn virtual_list_count(&self, world: &World, list: Entity) -> Option<usize> { Some(world.get::<Rows>(list)?.0.len()) }
    fn virtual_list_keys(&self, world: &World, list: Entity) -> Option<HashSet<String>> {
        Some(world.get::<Rows>(list)?.0.iter().map(|row| row.key.clone()).collect())
    }
    fn apply_virtual_list(&self, world: &mut World, list: Entity, command: VirtualListCommand) -> bool {
        let mut rows = world.get_mut::<Rows>(list).unwrap();
        match command {
            VirtualListCommand::Set(items) => rows.0 = items,
            VirtualListCommand::Insert(index, item) => { let index = index.min(rows.0.len()); rows.0.insert(index, item); }
            _ => unreachable!(),
        }
        true
    }
    fn virtual_row_identity(&self, world: &World, target: Entity) -> Option<ScriptVirtualRowIdentity> {
        world.get::<Rows>(target)?;
        Some(identity(target))
    }
    fn virtual_row_password_mask(&self, _: &World, _: Entity, text: &str) -> Option<String> { Some("•".repeat(text.chars().count())) }
}

fn identity(list: Entity) -> ScriptVirtualRowIdentity {
    ScriptVirtualRowIdentity { list_entity: list, row_entity: list, key: "a".into(), index: 0, generation: 7 }
}

#[test]
fn virtual_list_stages_ordered_writes_and_discards_a_faulting_callback() {
    let project = Project::new();
    project.write("assets/list.js", r#"
        export default { onCanvasClick(ctx, mode) {
            const list = ctx.entity;
            if (mode === 0) {
                ctx.setVirtualListItems(list, [{ key: "a", fields: { i: 3, f: 1.25, b: false, s: "汉", c: [1, 0, 0, 1], icon: { path: "icon", sliceId: 2 } } }]);
                ctx.insertVirtualListItem(list, -2, " b ");
                ctx.scrollVirtualListToIndex(list, 1, "end");
                ctx.scrollVirtualListToKey(list, "a");
                ctx.scrollVirtualListToOffset(list, 2);
                if (ctx.getVirtualListCount() !== 0 || ctx.getVirtualListCount(null) !== null) throw Error("snapshot count");
                return;
            }
            ctx.setVirtualListItems(list, ["rollback"]);
            ctx.scrollVirtualListToOffset(list, 20);
            if (mode === 1) throw Error("explicit fault");
            try {
                if (mode === 2) ctx.insertVirtualListItem(list, 0, "rollback");
                if (mode === 3) ctx.setVirtualListItems(list, ["\0"]);
                if (mode === 4) ctx.setVirtualListItems(list, new Array(100001));
                if (mode === 5) ctx.setVirtualListItems(list, ["a", "a"]);
                if (mode === 6) ctx.setVirtualListItems(list, ["北".repeat(86)]);
                if (mode === 7) ctx.setVirtualListItems(list, [{ key: "" }]);
            } catch (error) {
                ctx.log.info(error.name);
                return;
            }
            throw Error("missing validation");
        } };
    "#);
    let mut app = app();
    let list = app.world.spawn((Rows::default(), ScriptComponents::from_slots(vec![slot(1, "assets/list.js")], 2))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(ListAdapter)).unwrap();
    call_canvas_entity_click(&mut app.world, list, 0);
    assert!(logs(&mut app.world).is_empty());
    let rows = &app.world.get::<Rows>(list).unwrap().0;
    assert_eq!(rows.iter().map(|row| row.key.as_str()).collect::<Vec<_>>(), [" b ", "a"]);
    assert_eq!(rows[1].fields, BTreeMap::from([
        ("i".into(), ScriptVirtualRowValue::I32(3)), ("f".into(), ScriptVirtualRowValue::F32(1.25)),
        ("b".into(), ScriptVirtualRowValue::Bool(false)), ("s".into(), ScriptVirtualRowValue::Text("汉".into())),
        ("c".into(), ScriptVirtualRowValue::Color([1., 0., 0., 1.])), ("icon".into(), ScriptVirtualRowValue::Sprite { guid: None, path: "icon".into(), slice_id: 2 }),
    ]));
    let initial_rows = rows.clone();
    let mut queue = app.world.resource_mut::<VirtualListScriptQueue>();
    assert_eq!(queue.drain_scrolls().into_iter().map(|request| request.target).collect::<Vec<_>>(), [
        VirtualListScrollTarget::Index(1, VirtualListScrollAlign::End), VirtualListScrollTarget::Key("a".into(), VirtualListScrollAlign::Nearest), VirtualListScrollTarget::Offset(2.),
    ]);
    assert!(queue.take_data_cause(list).is_some());
    for mode in 1..=7 {
        // A fault retires this slot, so each rollback probe needs its own behavior instance.
        let subject = app.world.spawn((Rows(initial_rows.clone()), ScriptComponents::from_slots(vec![slot(1, "assets/list.js")], 2))).id();
        call_canvas_entity_click(&mut app.world, subject, mode);
        let entries = logs(&mut app.world);
        if mode > 1 { assert!(entries.iter().any(|entry| entry.message == "RangeError"), "mode {mode}: {entries:?}"); }
        assert!(entries.iter().any(|entry| entry.fault_kind == Some(ScriptFaultKind::RuntimeException)), "mode {mode}: {entries:?}");
        assert_eq!(app.world.get::<Rows>(subject).unwrap().0, initial_rows);
        assert!(app.world.resource_mut::<VirtualListScriptQueue>().drain_scrolls().is_empty());
    }
}

#[test]
fn virtual_list_dispatches_frozen_hooks_masks_password_and_bounds_cascades() {
    let project = Project::new();
    project.write("assets/list.js", r#"
        export default {
            onVirtualListRowBind(ctx, row) {
                const identity = ctx.getVirtualRowIdentity();
                if (!Object.isFrozen(row.fields.tint) || !Object.isFrozen(row.fields) || !Object.isFrozen(row)
                    || !Object.isFrozen(identity) || !Object.isFrozen(identity.rowEntity) || !Object.isFrozen(identity.listEntity)) throw Error("mutable event");
                ctx.log.info(`bind:${row.key}:${identity.generation}`);
                ctx.scrollVirtualListToOffset(ctx.entity, 2);
            },
            onVirtualListRowRecycle(ctx, row, key, generation) { ctx.log.info(`recycle:${Object.isFrozen(row)}:${key}:${generation}`); },
            onVirtualListRowClick(ctx, event) { ctx.log.info(`click:${event.controlName}:${event.index}:${event.clickCount}`); },
            onVirtualListRowValueChanged(ctx, event) { ctx.log.info(`value:${event.value}`); }
        };
    "#);
    let mut app = app();
    let list = app.world.spawn((Rows::default(), ScriptComponents::from_slots(vec![slot(1, "assets/list.js")], 2))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(ListAdapter)).unwrap();
    let identity = identity(list);
    let fields = BTreeMap::from([("tint".into(), ScriptVirtualRowValue::Color([1.; 4]))]);
    let bind = VirtualListRowEvent::Bind { interactable: true, fields: &fields };
    let mut cause = None;
    for _ in 0..MAX_UI_CALLBACK_DEPTH {
        assert!(dispatch_virtual_list_row(&mut app.world, &identity, bind, cause.as_ref()));
        cause = Some(app.world.resource_mut::<VirtualListScriptQueue>().drain_scrolls().pop().unwrap().cause);
    }
    assert!(!dispatch_virtual_list_row(&mut app.world, &identity, bind, cause.as_ref()));
    assert!(!dispatch_virtual_list_row(&mut app.world, &identity, bind, cause.as_ref()));
    let entries = trace(&mut app.world);
    assert_eq!(entries.iter().filter(|entry| *entry == "bind:a:7").count(), MAX_UI_CALLBACK_DEPTH as usize, "{entries:?}");
    assert_eq!(entries.iter().filter(|entry| entry.contains("depth limit")).count(), 1);

    assert!(dispatch_virtual_list_row(&mut app.world, &identity, VirtualListRowEvent::Recycle, None));
    assert!(dispatch_virtual_list_row(&mut app.world, &identity, VirtualListRowEvent::Click { control: list, control_name: "Button", click_count: 3 }, None));
    assert!(dispatch_virtual_list_row(&mut app.world, &identity, VirtualListRowEvent::ValueChanged {
        control: list, control_name: "Password", value: VirtualListControlValue::InputText("私密"),
    }, None));
    assert_eq!(trace(&mut app.world), ["recycle:true:a:7", "click:Button:0:3", "value:••"]);
}

#[test]
fn virtual_list_debugger_can_read_and_cannot_stage_writes() {
    let adapter = ListAdapter;
    let mut world = World::new();
    let list = world.spawn(Rows::default()).id();
    let mut vm = crate::QuickJsVm::new().unwrap();
    vm.script.host.begin(&mut world, &adapter, Some(list));
    vm.script.host.read_only_flag().set(true);
    vm.script.host.with_raycast(&world, &adapter, || vm.context().with(|ctx| {
        assert!(ctx.eval::<bool, _>("ME.getVirtualListCount() === 0 && ME.getVirtualRowIdentity().key === 'a'").unwrap());
        assert!(ctx.eval::<bool, _>("try { ME.clearVirtualListItems(); false } catch (e) { e instanceof TypeError }").unwrap());
    }));
    assert_eq!(vm.script.host.finish().operation_count(), 0);
}
