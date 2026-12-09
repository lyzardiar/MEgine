use super::*;
use me_ecs::WorldTransform;
use me_vfx::{ParticlePlugin2D, ParticleRuntime2D, ParticleScriptEmitResult2D as ResultCode, ParticleScriptEmitTarget2D, ParticleSeed, ParticleStats2D, ParticleSystem2D, begin_particle_script_emit_session_2d, check_particle_script_emit_2d, commit_particle_script_emit_2d, initialize_particle_simulation_2d, reset_particle_simulation_2d};

struct RoutedHost;

impl ScriptHostAdapter for RoutedHost {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }

    fn check_particle_emit_2d(&self, world: &World, entity: Entity, staged: usize) -> Result<ParticleScriptEmitTarget2D, ResultCode> {
        let checked = check_particle_script_emit_2d(world, entity, staged);
        // The test route represents actual GPU Compute. "fallback" resolves to the CPU path.
        if !matches!(checked, Err(ResultCode::Unavailable | ResultCode::TargetMissing)) && self.entity_name(world, entity) == Some("gpu") {
            return Err(ResultCode::UnsupportedBackend);
        }
        checked
    }

    fn commit_particle_emit_2d(&self, world: &mut World, entity: Entity, target: ParticleScriptEmitTarget2D, count: u32) {
        commit_particle_script_emit_2d(world, entity, target, count);
    }
    fn entity_deactivated(&self, world: &mut World, entity: Entity) {
        me_vfx::invalidate_particle_script_emit_target_2d(world, entity);
    }
}

fn fixture(source: &str, open_queue: bool) -> (App, Entity, Entity) {
    let project = Project::new();
    project.write("assets/emitter.js", source);
    let mut app = app();
    app.add_plugin(ParticlePlugin2D);
    let emitter = ParticleSystem2D { rate_per_second: 0.0, seed: ParticleSeed::Fixed(7), max_particles: 8, lifetime: [0.5; 2], ..Default::default() };
    let gpu = app.world.spawn((TestScene::new("gpu", 1), LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParticleSystem2D { enabled: false, ..emitter.clone() })).id();
    let cpu = app.world.spawn((TestScene::new("fallback", 2), LocalTransform::IDENTITY, WorldTransform::IDENTITY, emitter)).id();
    app.world.spawn(TestScene::new("missing", 3));
    app.world.spawn((TestScene::new("script owner", 4), LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(1, "assets/emitter.js")], 2)));
    if open_queue { begin_particle_script_emit_session_2d(&mut app.world); }
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(RoutedHost)).unwrap();
    initialize_particle_simulation_2d(&mut app.world).unwrap();
    (app, cpu, gpu)
}

fn stats(app: &App, emitter: Entity) -> ParticleStats2D {
    app.world.resource::<ParticleRuntime2D>().simulation().stats(emitter.to_bits()).unwrap()
}

#[test]
fn particle_emit_commits_in_script_operation_order_pse06() {
    let (mut app, cpu, _) = fixture(r#"
        export default { onAwake(ctx) {
            const target = ME.findEntityByName("fallback");
            ctx.log.info(ME.emitParticles2D(target, 1));
            ME.setActive(target, false);
            ME.setActive(target, true);
            ctx.log.info(ME.emitParticles2D(target, 2));
        }, onEnable(ctx) {
            ctx.log.info(ME.emitParticles2D(ME.findEntityByName("fallback"), 3));
        }};
    "#, true);
    assert_eq!(trace(&mut app.world), ["Queued", "Queued", "Queued"]);
    app.tick_fixed_once();
    assert_eq!(stats(&app, cpu).requested, 3);
    assert_eq!(app.world.resource::<ParticleRuntime2D>().simulation().alive_ordinals(cpu.to_bits()), Some([0, 2]));
}

#[test]
fn particle_emit_startup_and_backend_results_pse07() {
    let (mut app, cpu, gpu) = fixture(r#"
        export default { onAwake(ctx) {
            const cpu = ME.findEntityByName("fallback");
            const gpu = ME.findEntityByName("gpu");
            const missing = ME.findEntityByName("missing");
            for (const value of [-1, 1.5, NaN, Infinity, 4294967296, "2"]) {
                try { ME.emitParticles2D(cpu, value); } catch (error) { ctx.log.info(error.name); }
            }
            for (const target of [null, undefined, {lo: 1, hi: -1}, {lo: "1", hi: 1}]) {
                try { ME.emitParticles2D(target, 0); } catch (error) { ctx.log.info(error.name); }
            }
            ctx.log.info(ME.emitParticles2D(missing, 0));
            ctx.log.info(ME.emitParticles2D(missing, 2));
            ctx.log.info(ME.emitParticles2D(gpu, 2));
            ctx.log.info(ME.emitParticles2D(cpu, 2));
        }};
    "#, true);
    assert_eq!(trace(&mut app.world), ["RangeError", "RangeError", "RangeError", "RangeError", "RangeError", "TypeError",
        "TypeError", "TypeError", "TypeError", "TypeError", "NoOp", "TargetMissing", "UnsupportedBackend", "Queued"]);
    assert_eq!(stats(&app, cpu).requested, 0);
    app.tick_fixed_once();
    assert_eq!(stats(&app, gpu).requested, 0);
    assert_eq!(stats(&app, cpu).spawned, 2);
    assert_eq!(app.world.resource::<ParticleRuntime2D>().simulation().alive_ordinals(cpu.to_bits()), Some([0, 1]));
    reset_particle_simulation_2d(&mut app.world);
    assert_eq!(check_particle_script_emit_2d(&app.world, cpu, 0), Err(ResultCode::Unavailable));

    let (mut app, _, _) = fixture(r#"
        export default { onAwake(ctx) {
            const target = ME.findEntityByName("missing");
            ctx.log.info(ME.emitParticles2D(target, 0));
            ctx.log.info(ME.emitParticles2D(target, 2));
        }};
    "#, false);
    assert_eq!(trace(&mut app.world), ["NoOp", "Unavailable"]);
}

#[test]
fn particle_emit_capacity_and_callback_rollback_pse10() {
    for (script, expected_trace, expected) in [
        (r#"
            for (let i = 0; i < 4096; i++) {
                if (ME.emitParticles2D(target, 1) !== "Queued") throw Error("early rejection " + i);
            }
            ctx.log.info(ME.emitParticles2D(target, 1));
        "#, "QueueFull", (4096, 8, 4088, 8)),
        (r#"ctx.log.info(ME.emitParticles2D(target, 4294967295));"#, "Queued", (4294967295, 8, 4294967287, 8)),
        (r#"ctx.log.info(ME.emitParticles2D(target, 2)); throw Error("rollback");"#, "Queued", (0, 0, 0, 0)),
    ] {
        let source = format!(r#"export default {{ onAwake(ctx) {{
            const target = ME.findEntityByName("fallback");
            {script}
        }} }};"#);
        let (mut app, cpu, _) = fixture(&source, true);
        assert!(trace(&mut app.world).iter().any(|entry| entry == expected_trace));
        app.tick_fixed_once();
        let actual = stats(&app, cpu);
        assert_eq!((actual.requested, actual.spawned, actual.dropped_capacity, actual.alive), expected);
        if expected.0 == 0 {
            let token = check_particle_script_emit_2d(&app.world, cpu, 0).unwrap();
            assert!(commit_particle_script_emit_2d(&mut app.world, cpu, token, 1));
            app.tick_fixed_once();
            assert_eq!(app.world.resource::<ParticleRuntime2D>().simulation().alive_ordinals(cpu.to_bits()), Some([0, 0]));
        }
    }
}
