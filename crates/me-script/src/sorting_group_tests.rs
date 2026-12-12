use super::*;

#[derive(Component)]
struct Group(SortingGroupState);

impl Default for Group {
    fn default() -> Self {
        Self(SortingGroupState { enabled: true, sorting_layer: "Default".into(), order_in_layer: 0, sort_at_root: false })
    }
}

struct SortingGroupAdapter;

impl ScriptHostAdapter for SortingGroupAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }

    fn get_sorting_group(&self, world: &World, entity: Entity) -> Option<SortingGroupState> { Some(world.get::<Group>(entity)?.0.clone()) }

    fn apply_sorting_group(&self, world: &mut World, entity: Entity, write: SortingGroupWrite) -> Option<bool> {
        let mut group = world.get_mut::<Group>(entity)?;
        let previous = group.0.clone();
        match write {
            SortingGroupWrite::Enabled(value) => group.0.enabled = value,
            SortingGroupWrite::Layer(value) => group.0.sorting_layer = value,
            SortingGroupWrite::Order(value) => group.0.order_in_layer = value,
            SortingGroupWrite::SortAtRoot(value) => group.0.sort_at_root = value,
        }
        Some(previous != group.0)
    }
}

fn start(world: &mut World, project: &Project) {
    begin_play_session(world, ScriptSessionOptions::editor(project.root(), None).with_adapter(SortingGroupAdapter)).unwrap();
}

#[test]
fn ctx_and_me_see_latest_pending_values_and_keep_targets_separate() {
    let project = Project::new();
    project.write("assets/group.js", r#"
        const same = (actual, expected) => { if (actual !== expected) throw Error("expected " + expected + ", got " + actual); };
        export default {
            onAwake(ctx) { this.stale = ctx.findEntityByName("stale"); },
            onUpdate(ctx) {
                const other = ctx.findEntityByName("other");
                const plain = ctx.findEntityByName("plain");
                same(ME.getSortingGroupEnabled(), true);
                same(ctx.getSortingGroupLayer(), "Default");
                same(ctx.getSortingGroupOrder(other), 0);
                same(ME.getSortingGroupSortAtRoot(other), false);
                for (const target of [null, plain, this.stale]) {
                    if (target === undefined) throw Error("missing test target");
                    ctx.setSortingGroupLayer(target, "Overlay2D");
                    ME.setSortingGroupEnabled(target, false);
                    ctx.setSortingGroupOrder(target, 31);
                    ME.setSortingGroupSortAtRoot(target, true);
                    for (const api of [ME, ctx]) {
                        same(api.getSortingGroupEnabled(target), null);
                        same(api.getSortingGroupLayer(target), null);
                        same(api.getSortingGroupOrder(target), null);
                        same(api.getSortingGroupSortAtRoot(target), null);
                    }
                }

                ctx.setSortingGroupEnabled(false);
                ctx.setSortingGroupLayer(ctx.entity, " custom layer ");
                ctx.setSortingGroupOrder(2.9);
                ctx.setSortingGroupSortAtRoot(ctx.entity, true);
                same(ME.getSortingGroupEnabled(ctx.entity), false);
                same(ME.getSortingGroupLayer(), " custom layer ");
                same(ME.getSortingGroupOrder(ctx.entity), 2);
                same(ME.getSortingGroupSortAtRoot(ctx.entity), true);
                ME.setSortingGroupOrder(ctx.entity, 5);
                same(ctx.getSortingGroupOrder(undefined), 5);

                ME.setSortingGroupEnabled(other, false);
                ME.setSortingGroupLayer(other, "Foreground");
                ME.setSortingGroupOrder(other, -9.9);
                ME.setSortingGroupSortAtRoot(other, true);
                same(ctx.getSortingGroupEnabled(other), false);
                same(ctx.getSortingGroupLayer(other), "Foreground");
                same(ctx.getSortingGroupOrder(other), -9);
                same(ctx.getSortingGroupSortAtRoot(other), true);
                same(ctx.getSortingGroupOrder(), 5);
                ctx.log.info("staged and missing targets verified");
            },
        };
    "#);
    let mut app = app();
    let source = app.world.spawn((Group::default(), ScriptComponents::from_slots(vec![slot(1, "assets/group.js")], 2))).id();
    let other = app.world.spawn((Group::default(), TestScene::new("other", 1))).id();
    let stale = app.world.spawn((Group::default(), TestScene::new("stale", 2))).id();
    let plain = app.world.spawn(TestScene::new("plain", 3)).id();
    start(&mut app.world, &project);
    assert!(app.world.despawn(stale));
    app.tick(0.01);
    assert_eq!(trace(&mut app.world), ["staged and missing targets verified"]);
    assert_eq!(app.world.get::<Group>(source).unwrap().0, SortingGroupState { enabled: false, sorting_layer: " custom layer ".into(), order_in_layer: 5, sort_at_root: true });
    assert_eq!(app.world.get::<Group>(other).unwrap().0, SortingGroupState { enabled: false, sorting_layer: "Foreground".into(), order_in_layer: -9, sort_at_root: true });
    assert!(app.world.get::<Group>(plain).is_none());
}

#[test]
fn validates_utf8_layer_bytes_and_saturates_finite_order() {
    let project = Project::new();
    project.write("assets/validate.js", r#"
        export default {
            onStart(ctx) {
                const target = ctx.entity;
                const longName = "界".repeat(21) + " ";
                ctx.setSortingGroupLayer(longName);
                if (ME.getSortingGroupLayer(target) !== longName) throw Error("layer value was altered");
                ctx.setSortingGroupOrder(-Number.MAX_VALUE);
                if (ctx.getSortingGroupOrder() !== -2147483648) throw Error("i32 minimum");
                ME.setSortingGroupOrder(target, Number.MAX_VALUE);
                if (ctx.getSortingGroupOrder() !== 2147483647) throw Error("i32 maximum");
            },
            onUpdate(ctx) {
                const target = ctx.entity;
                ctx.setSortingGroupOrder(0);
                const cases = [
                    [() => ctx.setSortingGroupEnabled(1), TypeError],
                    [() => ME.setSortingGroupSortAtRoot(target, new Boolean(false)), TypeError],
                    [() => ctx.setSortingGroupLayer(new String("Default")), TypeError],
                    [() => ME.setSortingGroupLayer(target, " \u3000\t"), RangeError],
                    [() => ctx.setSortingGroupLayer("界".repeat(21) + "ab"), RangeError],
                    [() => ctx.setSortingGroupLayer("\ud800"), RangeError],
                    [() => ctx.setSortingGroupOrder("1"), TypeError],
                    [() => ME.setSortingGroupOrder(target, NaN), RangeError],
                    [() => ctx.setSortingGroupOrder(Infinity), RangeError],
                    [() => ctx.setSortingGroupOrder(-Infinity), RangeError],
                    [() => ME.setSortingGroupOrder(1), TypeError],
                    [() => ME.setSortingGroupOrder(undefined, 1), TypeError],
                    [() => ME.setSortingGroupOrder(target), TypeError],
                    [() => ctx.setSortingGroupOrder({lo: "1", hi: 0}, 1), TypeError],
                ];
                for (const [call, type] of cases) {
                    let failure;
                    try { call(); } catch (error) { failure = error; }
                    if (!(failure instanceof type)) throw Error("expected " + type.name + ", got " + failure);
                }
                ctx.log.info("limits verified");
            },
        };
    "#);
    let mut app = app();
    let entity = app.world.spawn((Group::default(), ScriptComponents::from_slots(vec![slot(1, "assets/validate.js")], 2))).id();
    start(&mut app.world, &project);
    app.tick(0.01);
    assert_eq!(trace(&mut app.world), ["limits verified", "invalid host write in setSortingGroupEnabled"]);
    let state = &app.world.get::<Group>(entity).unwrap().0;
    assert_eq!(state.sorting_layer, format!("{} ", "界".repeat(21)));
    assert_eq!(state.order_in_layer, i32::MAX);
}

#[test]
fn first_frame_faulted_slots_rollback_while_healthy_slot_commits() {
    let project = Project::new();
    let faults = [("throw", "throw Error('WT-06D rollback')", ScriptFaultKind::RuntimeException),
        ("timeout", "while (true) {}", ScriptFaultKind::ExecutionTimeout),
        ("oom", "this.buffer = new ArrayBuffer(130 * 1024 * 1024)", ScriptFaultKind::OutOfMemory)];
    let mut slots = Vec::new();
    for (index, (name, failure, _)) in faults.iter().enumerate() {
        let path = format!("assets/{name}.js");
        project.write(&path, &format!("export default {{ onUpdate(ctx) {{ ctx.setSortingGroupEnabled(false); ctx.setSortingGroupLayer('dirty'); ctx.setSortingGroupOrder(999); ctx.setSortingGroupSortAtRoot(true); {failure}; }} }};"));
        slots.push(slot(index as u32 + 1, &path));
    }
    project.write("assets/healthy.js", r#"
        export default { onUpdate(ctx) {
            if (!ctx.getSortingGroupEnabled() || ctx.getSortingGroupLayer() !== "Default" ||
                ctx.getSortingGroupOrder() !== 0 || ctx.getSortingGroupSortAtRoot()) throw Error("faulted slot leaked a write");
            ctx.setSortingGroupOrder(5);
        } };
    "#);
    project.write("assets/observer.js", r#"
        export default { onUpdate(ctx) {
            if (ME.getSortingGroupOrder(ctx.entity) !== 5) throw Error("healthy slot was not committed");
        } };
    "#);
    slots.extend([slot(4, "assets/healthy.js"), slot(5, "assets/observer.js")]);
    let mut app = app();
    let entity = app.world.spawn((Group::default(), ScriptComponents::from_slots(slots, 6))).id();
    start(&mut app.world, &project);
    app.tick(0.01);

    let entries = logs(&mut app.world);
    assert_eq!(entries.len(), 3, "{entries:?}");
    let host = app.world.non_send::<ScriptHost>();
    for (index, (_, _, kind)) in faults.into_iter().enumerate() {
        let slot_id = index as u32 + 1;
        let status = host.slot_status(entity, slot_id).unwrap();
        assert!(!status.currently_enabled);
        assert_eq!(status.fault.as_ref().unwrap().kind, kind);
        assert_eq!(entries[index].origin.slot_id, Some(slot_id));
        assert_eq!(entries[index].origin.frame, 1);
    }
    assert!(host.slot_status(entity, 4).unwrap().currently_enabled);
    assert!(host.slot_status(entity, 5).unwrap().currently_enabled);
    assert_eq!(app.world.get::<Group>(entity).unwrap().0, SortingGroupState { order_in_layer: 5, ..Group::default().0 });
}

#[test]
fn generated_sdk_declares_optional_reads_and_matching_write_overloads() {
    let sdk = generate_sdk_dts(&me_base::TypeRegistry::default());
    let (_, api) = sdk.split_once("export interface ScriptHostApi {").unwrap();
    let (global, context) = api.split_once("export interface ScriptContext extends ScriptHostApi {").unwrap();
    assert!(sdk.contains("const ME: ScriptGlobalHostApi;"));
    for (field, ty) in [("Enabled", "boolean"), ("Layer", "string"), ("Order", "number"), ("SortAtRoot", "boolean")] {
        assert!(global.contains(&format!("getSortingGroup{field}(target?: EntityId | null): {ty} | null;")));
        let explicit = format!("setSortingGroup{field}(target: EntityId | null, value: {ty}): void;");
        assert!(global.contains(&explicit) && context.contains(&explicit));
        let implicit = format!("setSortingGroup{field}(value: {ty}): void;");
        assert!(context.contains(&implicit) && !global.contains(&implicit));
    }
}
