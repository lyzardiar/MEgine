use super::*;
use me_base::{ImageFillConfig, ImageFillMethod, SpriteDrawMode};

#[derive(Component)]
struct Image(ScriptImageFillState);

struct ImageAdapter;

impl ScriptHostAdapter for ImageAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }
    fn set_text(&self, world: &mut World, entity: Entity, text: String) { TestAdapter.set_text(world, entity, text); }
    fn get_image_fill(&self, world: &World, entity: Entity) -> Option<ScriptImageFillState> { Some(world.get::<Image>(entity)?.0) }

    fn apply_image_fill(&self, world: &mut World, entity: Entity, patch: ScriptImageFillPatch) -> Option<bool> {
        let before = world.get::<Image>(entity)?.0;
        let next = patch.apply(before);
        if next == before { return Some(false); }
        world.get_mut::<Image>(entity)?.0 = next;
        Some(true)
    }
}

const INITIAL: ScriptImageFillState = ScriptImageFillState { draw_mode: SpriteDrawMode::Sliced,
    fill: ImageFillConfig { origin: 3, amount: 0.375, ..ImageFillConfig::DEFAULT } };

fn start(world: &mut World, project: &Project, entry: Option<&str>) {
    begin_play_session(world, ScriptSessionOptions::editor(project.root(), entry.map(str::to_owned)).with_adapter(ImageAdapter)).unwrap();
}

#[test]
fn image_fill_global_and_component_overloads_read_frozen_callback_snapshots() {
    let project = Project::new();
    project.write("assets/image.js", r#"
        export default {
            onCanvasClick(ctx) {
                const same = (a, b) => { if (a !== b) throw Error(a + " !== " + b); };
                const peer = ME.findEntityByName("peer");
                const snapshot = ctx.getImageFill();
                same(Object.isFrozen(snapshot), true);
                same(Object.keys(snapshot).sort().join(","), "amount,clockwise,drawMode,method,origin");
                same(snapshot.drawMode, "Sliced");
                same(snapshot.method, "Radial360");
                same(snapshot.origin, 3);
                same(snapshot.amount, 0.375);
                same(snapshot.clockwise, true);
                same(Reflect.set(snapshot, "amount", 1), false);
                same(ME.getImageFill(ctx.entity).amount, 0.375);
                same(ctx.getImageFill(ctx.entity).amount, 0.375);
                same(ME.getImageFillAmount(ctx.entity), 0.375);
                same(ctx.getImageFillAmount(), 0.375);
                for (const invalid of [null, 7, {}, {lo: 1.5, hi: 0}, ctx.findEntityByName("plain")]) {
                    same(ctx.getImageFill(invalid), null);
                    same(ME.getImageFillAmount(invalid), null);
                }
                for (const read of [ME.getImageFill, ME.getImageFillAmount]) {
                    let error;
                    try { read(); } catch (problem) { error = problem; }
                    same(error instanceof TypeError, true);
                }
                ctx.setImageFillAmount(0.5);
                ctx.setImageFillAmount(ctx.entity, 0.625);
                ME.setImageFillAmount(ctx.entity, 0.75);
                ctx.setImageFill({method: "Horizontal", clockwise: false});
                ctx.setImageFillAmount(null, 0.125);
                ME.setImageFill(peer, {drawMode: "Filled", method: "Radial180", origin: 1000000});
                ctx.setImageFill(peer, {amount: -Number.MAX_VALUE, origin: -10});
                ME.setImageFill(ctx.findEntityByName("plain"), {amount: 0.75});
                same(ctx.getImageFillAmount(), 0.375);
                same(snapshot.amount, 0.375);
            },
            onUpdate(ctx) {
                const after = ctx.getImageFill();
                const peer = ctx.getImageFill(ctx.findEntityByName("peer"));
                if (after.drawMode !== "Sliced" || after.amount !== 0.75 || after.origin !== 1
                    || after.method !== "Horizontal" || after.clockwise) throw Error("actor commit missing");
                if (peer.drawMode !== "Filled" || peer.method !== "Radial180" || !Object.is(peer.amount, 0)
                    || peer.origin !== 0) throw Error("peer commit missing");
                ME.setImageFillAmount(ctx.entity, Number.MAX_VALUE);
                ctx.log.info("committed");
            }
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn((TestScene::new("actor", 1), Image(INITIAL), ScriptComponents::from_slots(vec![slot(1, "assets/image.js")], 2))).id();
    let peer = app.world.spawn((TestScene::new("peer", 2), Image(INITIAL))).id();
    let plain = app.world.spawn(TestScene::new("plain", 3)).id();
    start(&mut app.world, &project, None);
    dispatch_canvas_click(&mut app.world, actor, 1, None).unwrap();
    assert_eq!(app.world.get::<Image>(actor).unwrap().0, ScriptImageFillState { draw_mode: SpriteDrawMode::Sliced,
        fill: ImageFillConfig { method: ImageFillMethod::Horizontal, origin: 1, amount: 0.75, clockwise: false } });
    assert_eq!(app.world.get::<Image>(peer).unwrap().0, ScriptImageFillState { draw_mode: SpriteDrawMode::Filled,
        fill: ImageFillConfig { method: ImageFillMethod::Radial180, amount: 0.0, ..ImageFillConfig::DEFAULT } });
    assert!(app.world.get::<Image>(plain).is_none());
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["committed"]);
    let actor = app.world.get::<Image>(actor).unwrap().0;
    assert_eq!(actor.draw_mode, SpriteDrawMode::Sliced);
    assert_eq!(actor.fill.amount, 1.0);
}

#[test]
fn image_fill_invalid_patches_throw_and_rollback_the_callback() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.invalidFill = (lo, hi) => {
            const entity = {lo, hi};
            const cases = [
                [() => ME.setImageFillAmount(entity, NaN), RangeError],
                [() => ME.setImageFillAmount(entity, Infinity), RangeError],
                [() => ME.setImageFillAmount(entity, "0.5"), TypeError],
                [() => ME.setImageFill(entity, {amount: -Infinity}), RangeError],
                [() => ME.setImageFill(entity, {amount: null}), TypeError],
                [() => ME.setImageFill(entity, {origin: NaN}), RangeError],
                [() => ME.setImageFill(entity, {origin: 1.5}), RangeError],
                [() => ME.setImageFill(entity, {origin: "1"}), TypeError],
                [() => ME.setImageFill(entity, {clockwise: 0}), TypeError],
                [() => ME.setImageFill(entity, {drawMode: "filled"}), TypeError],
                [() => ME.setImageFill(entity, {method: "Radial 90"}), TypeError],
                [() => ME.setImageFill(entity, []), TypeError],
                [() => ME.setImageFill(entity, null), TypeError],
                [() => ME.setImageFill(entity), TypeError],
                [() => ME.setImageFillAmount(0.5), TypeError],
                [() => ME.setImageFillAmount(undefined, 0.5), TypeError],
                [() => ME.setImageFill({lo: "1", hi: 0}, {}), TypeError],
            ];
            ME.setText(entity, "must roll back");
            ME.setImageFill(entity, {drawMode: "Filled", amount: 0.25});
            for (const [write, expected] of cases) {
                let error;
                try { write(); } catch (problem) { error = problem; }
                if (!(error instanceof expected)) throw Error("wrong error " + error);
            }
            ME.log.info("validated");
        };
        globalThis.thrownFill = (lo, hi) => {
            ME.setImageFillAmount({lo, hi}, 0.5);
            throw Error("rollback");
        };
        globalThis.rememberFill = (lo, hi) => { globalThis.stale = {lo, hi}; };
        globalThis.staleFill = () => {
            if (ME.getImageFill(stale) !== null || ME.getImageFillAmount(stale) !== null) throw Error("stale target was readable");
            ME.setImageFill(stale, {drawMode: "Filled"});
        };
    "#);
    let mut app = app();
    let target = app.world.spawn((TestScene::new("target", 1), Image(INITIAL))).id();
    let stale = app.world.spawn(Image(INITIAL)).id();
    start(&mut app.world, &project, Some("scripts/main.js"));
    call_canvas_global_callback(&mut app.world, stale, "rememberFill", 1).unwrap();
    assert!(app.world.despawn(stale));
    let replacement = app.world.spawn(Image(INITIAL)).id();
    call_canvas_global_callback(&mut app.world, target, "staleFill", 1).unwrap();
    assert_eq!(app.world.get::<Image>(replacement).unwrap().0, INITIAL);
    let error = call_canvas_global_callback(&mut app.world, target, "invalidFill", 1).unwrap_err();
    assert!(error.to_string().contains("invalid host write"), "{error}");
    assert!(trace(&mut app.world).contains(&"validated".to_owned()));
    assert!(call_canvas_global_callback(&mut app.world, target, "thrownFill", 1).unwrap_err().to_string().contains("rollback"));
    assert_eq!(app.world.get::<Image>(target).unwrap().0, INITIAL);
    assert!(app.world.get::<TestScene>(target).unwrap().text.is_empty());
}

#[test]
fn image_fill_updates_the_cached_snapshot_between_slots_in_the_same_update() {
    let project = Project::new();
    project.write("assets/writer.js", r#"
        export default {
            onUpdate(ctx) {
                ctx.setImageFillAmount(0.5);
                ctx.setImageFill({drawMode: "Filled", method: "Vertical"});
                ctx.setImageFill({clockwise: false});
            }
        };
    "#);
    project.write("assets/reader.js", r#"
        export default {
            onUpdate(ctx) {
                const state = ctx.getImageFill();
                if (state.drawMode !== "Filled" || state.method !== "Vertical" || state.origin !== 1 || state.clockwise
                    || ctx.getImageFillAmount() !== 0.5) throw Error("cached snapshot stale");
                ctx.setImageFill({amount: 0.75, origin: 255});
                ctx.setImageFill({amount: undefined});
                ctx.log.info("same update");
            }
        };
    "#);
    let mut app = app();
    let entity = app.world.spawn((Image(INITIAL), ScriptComponents::from_slots(vec![slot(1, "assets/writer.js"), slot(2, "assets/reader.js")], 3))).id();
    start(&mut app.world, &project, None);
    app.tick(0.0);
    assert_eq!(trace(&mut app.world), ["same update"]);
    let state = app.world.get::<Image>(entity).unwrap().0;
    assert_eq!(state, ScriptImageFillState { draw_mode: SpriteDrawMode::Filled,
        fill: ImageFillConfig { method: ImageFillMethod::Vertical, origin: 1, amount: 0.75, clockwise: false } });
}
