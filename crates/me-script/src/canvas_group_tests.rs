use super::*;

#[derive(Component)]
struct Group(CanvasGroupState);

const INITIAL: CanvasGroupState = CanvasGroupState { alpha: 1.0, interactable: true, blocks_raycasts: true, ignore_parent_groups: false };

struct GroupAdapter;

impl ScriptHostAdapter for GroupAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }
    fn get_canvas_group(&self, world: &World, entity: Entity) -> Option<CanvasGroupState> { Some(world.get::<Group>(entity)?.0) }
    fn set_text(&self, world: &mut World, entity: Entity, value: String) { TestAdapter.set_text(world, entity, value); }
    fn apply_canvas_group(&self, world: &mut World, entity: Entity, write: CanvasGroupWrite) -> Option<bool> {
        let mut group = world.get_mut::<Group>(entity)?;
        let previous = group.0;
        match write {
            CanvasGroupWrite::Alpha(value) => group.0.alpha = value,
            CanvasGroupWrite::Interactable(value) => group.0.interactable = value,
            CanvasGroupWrite::BlocksRaycasts(value) => group.0.blocks_raycasts = value,
            CanvasGroupWrite::IgnoreParentGroups(value) => group.0.ignore_parent_groups = value,
        }
        Some(previous != group.0)
    }
}

fn start(world: &mut World, project: &Project, entry: Option<&str>) {
    begin_play_session(world, ScriptSessionOptions::editor(project.root(), entry.map(str::to_owned)).with_adapter(GroupAdapter)).unwrap();
}

#[test]
fn getters_and_setters_share_the_committed_snapshot() {
    let project = Project::new();
    project.write("assets/group.js", r#"
        export default {
            onCanvasClick(ctx, count) {
                const same = (actual, expected) => { if (actual !== expected) throw Error("expected " + expected + ", got " + actual); };
                same(ctx.getCanvasGroupAlpha(), 1);
                same(ctx.getCanvasGroupInteractable(ctx.entity), true);
                same(ctx.getCanvasGroupBlocksRaycasts(), true);
                same(ctx.getCanvasGroupIgnoreParentGroups(), false);
                for (const target of [null, 7, {}, {lo: 1.3, hi: 0}, ctx.findEntityByName("plain")]) {
                    same(ctx.getCanvasGroupAlpha(target), null);
                    same(ME.getCanvasGroupInteractable(target), null);
                    same(ME.getCanvasGroupBlocksRaycasts(target), null);
                    same(ME.getCanvasGroupIgnoreParentGroups(target), null);
                }
                let failure;
                try { ME.getCanvasGroupAlpha(); } catch (error) { failure = error; }
                if (!(failure instanceof TypeError)) throw Error("ME accepted an omitted target");
                ctx.setCanvasGroupAlpha(0.75);
                ctx.setCanvasGroupInteractable(ctx.entity, false);
                ME.setCanvasGroupBlocksRaycasts(ctx.entity, false);
                ctx.setCanvasGroupIgnoreParentGroups(true);
                ctx.setCanvasGroupAlpha(null, 0.0);
                same(ctx.getCanvasGroupAlpha(), 1);
                same(ME.getCanvasGroupInteractable(ctx.entity), true);
                ctx.setText("click:" + count);
            },
            onUpdate(ctx) {
                if (!this.updated) {
                    if (ctx.getCanvasGroupAlpha() !== 0.75 || ctx.getCanvasGroupInteractable()) throw Error("state not committed");
                    if (ctx.getCanvasGroupBlocksRaycasts() || !ctx.getCanvasGroupIgnoreParentGroups()) throw Error("flags not committed");
                    this.updated = true;
                    ctx.log.info("committed");
                }
                ctx.setCanvasGroupIgnoreParentGroups(false);
            },
        };
    "#);
    let mut app = app();
    let entity = app.world.spawn((TestScene::new("group", 1), Group(INITIAL), ScriptComponents::from_slots(vec![slot(1, "assets/group.js")], 2))).id();
    app.world.spawn(TestScene::new("plain", 2));
    start(&mut app.world, &project, None);
    dispatch_canvas_click(&mut app.world, entity, 3, None).unwrap();
    assert_eq!(app.world.get::<TestScene>(entity).unwrap().text, "click:3");
    assert_eq!(app.world.get::<Group>(entity).unwrap().0, CanvasGroupState { alpha: 0.75, interactable: false, blocks_raycasts: false, ignore_parent_groups: true });
    assert!(take_canvas_group_layout_changed(&mut app.world));
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["committed"]);
    assert!(!app.world.get::<Group>(entity).unwrap().0.ignore_parent_groups);
    assert!(take_canvas_group_layout_changed(&mut app.world));
    app.tick(0.0);
    assert!(!take_canvas_group_layout_changed(&mut app.world));
}

#[test]
fn validation_and_exceptions_rollback_all_callback_writes() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        let stale;
        globalThis.remember = (lo, hi) => { stale = {lo, hi}; };
        globalThis.getStale = () => {
            if (ME.getCanvasGroupAlpha(stale) !== null) throw Error("stale target was readable");
            ME.setCanvasGroupAlpha(stale, 0.1);
        };
        globalThis.invalid = (lo, hi) => {
            const entity = {lo, hi};
            ME.setText(entity, "must roll back");
            ME.setCanvasGroupAlpha(entity, 0.2);
            ME.setCanvasGroupInteractable(entity, false);
            ME.setCanvasGroupAlpha(ME.findEntityByName("plain"), 0.5);
            const cases = [
                [() => ME.setCanvasGroupAlpha(entity, "0.5"), TypeError],
                [() => ME.setCanvasGroupAlpha(entity, NaN), RangeError],
                [() => ME.setCanvasGroupAlpha(entity, Infinity), RangeError],
                [() => ME.setCanvasGroupAlpha(entity, -Infinity), RangeError],
                [() => ME.setCanvasGroupInteractable(entity, new Boolean(false)), TypeError],
                [() => ME.setCanvasGroupBlocksRaycasts(entity, 0), TypeError],
                [() => ME.setCanvasGroupIgnoreParentGroups(entity, null), TypeError],
                [() => ME.setCanvasGroupIgnoreParentGroups(false), TypeError],
                [() => ME.setCanvasGroupAlpha(undefined, 0.2), TypeError],
                [() => ME.setCanvasGroupAlpha({lo: "1", hi: 0}, 0.2), TypeError],
                [() => ME.setCanvasGroupBlocksRaycasts(entity), TypeError],
            ];
            for (const [call, type] of cases) {
                let failure;
                try { call(); } catch (error) { failure = error; }
                if (!(failure instanceof type)) throw Error("wrong error type: " + failure);
            }
            ME.setCanvasGroupIgnoreParentGroups(entity, true);
            ME.log.info("validated");
        };
        globalThis.thrown = (lo, hi) => {
            const entity = {lo, hi};
            ME.setCanvasGroupBlocksRaycasts(entity, false);
            ME.setText(entity, "must also roll back");
            throw Error("rollback");
        };
    "#);
    let mut app = app();
    let target = app.world.spawn((Group(INITIAL), TestScene::new("group", 1))).id();
    let stale = app.world.spawn(Group(INITIAL)).id();
    app.world.spawn(TestScene::new("plain", 2));
    start(&mut app.world, &project, Some("scripts/main.js"));
    call_canvas_global_callback(&mut app.world, stale, "remember", 1).unwrap();
    assert!(app.world.despawn(stale));
    call_canvas_global_callback(&mut app.world, target, "getStale", 1).unwrap();
    assert!(call_canvas_global_callback(&mut app.world, target, "invalid", 1).unwrap_err().to_string().contains("invalid host write"));
    assert!(call_canvas_global_callback(&mut app.world, target, "thrown", 1).unwrap_err().to_string().contains("rollback"));
    assert_eq!(app.world.get::<Group>(target).unwrap().0, INITIAL);
    assert!(app.world.get::<TestScene>(target).unwrap().text.is_empty());
    assert!(!take_canvas_group_layout_changed(&mut app.world));
    let entries = logs(&mut app.world);
    assert_eq!(entries.iter().filter(|entry| entry.level == ScriptLogLevel::Warn).count(), 0);
    assert!(entries.iter().any(|entry| entry.message == "validated"));
}

#[test]
fn warnings_are_deduplicated_across_hooks_by_full_slot_key_and_target() {
    let project = Project::new();
    project.write("assets/group.js", r#"
        export default {
            onCanvasClick(ctx) { this.write(ctx); },
            onUpdate(ctx) { this.write(ctx); },
            write(ctx) {
                for (const name of ["plainA", "plainB"]) {
                    const target = ctx.findEntityByName(name);
                    ctx.setCanvasGroupAlpha(target, 0.5);
                    ctx.setCanvasGroupInteractable(target, false);
                }
            },
        };
    "#);
    project.write("scripts/main.js", r#"
        globalThis.onBatchUpdate = function() {
            ME.setCanvasGroupIgnoreParentGroups(ME.findEntityByName("plainA"), true);
            return 0;
        };
    "#);
    let mut app = app();
    let one = app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(1, "assets/group.js"), slot(2, "assets/group.js")], 3))).id();
    let two = app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/group.js")], 2)).id();
    let plain_a = app.world.spawn(TestScene::new("plainA", 1)).id();
    let plain_b = app.world.spawn(TestScene::new("plainB", 2)).id();
    start(&mut app.world, &project, Some("scripts/main.js"));
    for _ in 0..2 {
        dispatch_canvas_click(&mut app.world, one, 1, None).unwrap();
        dispatch_canvas_click(&mut app.world, two, 1, None).unwrap();
        app.tick(0.016);
    }
    let entries = logs(&mut app.world);
    assert!(entries.iter().all(|entry| entry.level == ScriptLogLevel::Warn));
    assert_eq!(entries.len(), 7);
    for (source, slot) in [(one, 1), (one, 2), (two, 1)] {
        for target in [plain_a, plain_b] {
            assert_eq!(entries.iter().filter(|entry| entry.origin.entity_bits == Some(source.to_bits()) && entry.origin.slot_id == Some(slot) &&
                entry.message.contains(&format!("target_bits={}", target.to_bits()))).count(), 1);
        }
    }
    assert_eq!(entries.iter().filter(|entry| entry.origin.hook == "onBatchUpdate").count(), 1);
    assert!(app.world.get::<Group>(plain_a).is_none() && app.world.get::<Group>(plain_b).is_none());
    assert!(!take_canvas_group_layout_changed(&mut app.world));
}

#[test]
fn sdk_declares_global_targets_and_context_overloads() {
    let sdk = generate_sdk_dts(&me_base::TypeRegistry::default());
    let (_, api) = sdk.split_once("export interface ScriptHostApi {").unwrap();
    let (global, context) = api.split_once("export interface ScriptContext extends ScriptHostApi {").unwrap();
    assert!(sdk.contains("const ME: ScriptGlobalHostApi;"));
    for (field, ty) in [("Alpha", "number"), ("Interactable", "boolean"), ("BlocksRaycasts", "boolean"), ("IgnoreParentGroups", "boolean")] {
        let explicit = format!("setCanvasGroup{field}(target: EntityId | null, value: {ty}): void;");
        assert!(global.contains(&explicit) && context.contains(&explicit));
        assert!(global.contains(&format!("getCanvasGroup{field}(target: EntityId | null): {ty} | null;")));
        assert!(context.contains(&format!("getCanvasGroup{field}(target?: EntityId | null): {ty} | null;")));
        let implicit = format!("setCanvasGroup{field}(value: {ty}): void;");
        assert!(context.contains(&implicit) && !global.contains(&implicit));
    }
}
