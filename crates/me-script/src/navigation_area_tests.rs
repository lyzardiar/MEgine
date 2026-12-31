use super::*;
use me_nav::NavAreaFilter3D;

#[derive(Component, Default)]
struct TestAgent(NavAreaFilter3D);

struct NavigationAdapter;

impl ScriptHostAdapter for NavigationAdapter {
    fn navigation_agent_area_filter(&self, world: &World, entity: Entity) -> Option<NavAreaFilter3D> {
        world.get::<TestAgent>(entity).map(|agent| agent.0)
    }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        let Some(mut agent) = world.get_mut::<TestAgent>(entity) else { return; };
        match command {
            ScriptRuntimeCommand::SetAgentAreaMask3D(mask) => agent.0.set_area_mask(mask),
            ScriptRuntimeCommand::SetAgentAreaCost3D { area, cost } => assert!(agent.0.set_area_cost(area, cost)),
            _ => panic!("unexpected navigation test command"),
        }
    }
}

#[test]
fn navigation_area_script_reads_committed_filter_and_rejects_invalid_writes() {
    let project = Project::new();
    project.write("assets/areas.js", r#"
        const expectError = (write, expected) => {
            try { write(); } catch (error) { if (error instanceof expected) return; throw error; }
            throw Error("invalid navigation area input accepted");
        };
        export default {
            onAwake(ctx) {
                if (ctx.getAgentAreaMask() !== 0xffffffff || ME.getAgentAreaCost(ctx.entity, 31) !== 1) throw Error("default area filter");
                if (ctx.getAgentAreaMask(null) !== null || ME.getAgentAreaCost(null, 0) !== null) throw Error("null target");
                expectError(() => ctx.getAgentAreaCost(32), RangeError);
                ctx.setAgentAreaMask(0);
                ME.setAgentAreaMask(ctx.entity, 0x80000001);
                ctx.setAgentAreaCost(0, 2);
                ctx.setAgentAreaCost(ctx.entity, 31, 4);
                ME.setAgentAreaCost(ctx.entity, 31, 8);
                if (ctx.getAgentAreaMask() !== 0xffffffff || ctx.getAgentAreaCost(31) !== 1) throw Error("uncommitted area filter");
            },
            onCanvasClick(ctx) {
                if (ctx.getAgentAreaMask(ctx.entity) !== 0x80000001 || ctx.getAgentAreaCost(ctx.entity, 0) !== 2 || ctx.getAgentAreaCost(31) !== 8) throw Error("committed area filter");
                ctx.setAgentAreaMask(0);
                ctx.setPosition([8, 0, 0]);
                for (const mask of [-1, 4294967296, 1.5, NaN, Infinity]) expectError(() => ctx.setAgentAreaMask(mask), RangeError);
                for (const area of [-1, 32, 1.5, NaN, Infinity]) expectError(() => ctx.setAgentAreaCost(area, 1), RangeError);
                for (const cost of [0, -1, NaN, Infinity, 1e40, 1e-100]) expectError(() => ctx.setAgentAreaCost(31, cost), RangeError);
                expectError(() => ctx.setAgentAreaMask("1"), TypeError);
                expectError(() => ctx.setAgentAreaCost("0", 1), TypeError);
                expectError(() => ctx.setAgentAreaCost(0, "1"), TypeError);
                ctx.log.info("area values rejected");
            },
        };
    "#);
    project.write("assets/throw.js", r#"
        export default { onCanvasClick(ctx) { ctx.setAgentAreaCost(0, 42); throw Error("area callback failed"); } };
    "#);
    let mut app = app();
    let scripts = ScriptComponents::from_slots(vec![slot(1, "assets/areas.js"), slot(2, "assets/throw.js")], 3);
    let owner = app.world.spawn((TestAgent::default(), LocalTransform::IDENTITY, scripts)).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(NavigationAdapter)).unwrap();
    let committed = app.world.get::<TestAgent>(owner).unwrap().0;
    assert_eq!((committed.area_mask(), committed.area_cost(0), committed.area_cost(31)), (0x80000001, Some(2.0), Some(8.0)));
    call_canvas_entity_click(&mut app.world, owner, 1);
    let reports = logs(&mut app.world);
    assert!(reports.iter().any(|log| log.message == "area values rejected"), "{reports:?}");
    let host = app.world.non_send::<ScriptHost>();
    for id in [1, 2] { assert!(host.slot_status(owner, id).unwrap().fault.is_some()); }
    assert_eq!(app.world.get::<TestAgent>(owner).unwrap().0, committed);
    assert_eq!(app.world.get::<LocalTransform>(owner).unwrap().translation, [0.0; 3]);
}
