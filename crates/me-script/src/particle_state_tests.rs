use me_app::{App, Time};
use me_base::AssetGuid;
use me_ecs::{Component, Entity, LocalTransform, World, WorldTransform};
#[cfg(not(target_arch = "wasm32"))]
use crate as me_script;
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptHostAdapter, ScriptPlugin, ScriptSessionOptions, ScriptSlot,
    ScriptSourceLoader, begin_play_session, call_canvas_entity_click};
use me_vfx::{ParticleBurst, ParticleColorKey, ParticlePause2D, ParticlePlugin2D, ParticleRingBuffer2D, ParticleRuntime2D, ParticleSeed, ParticleShape,
    ParticleSimulation2D, ParticleSystem2D, begin_particle_script_emit_session_2d, check_particle_script_emit_2d, commit_particle_script_emit_2d,
    detach_particle_runtime_target_2d, initialize_particle_simulation_2d, reset_particle_simulation_2d};

fn config() -> ParticleSystem2D {
    ParticleSystem2D { duration: 0.5, lifetime: [0.25; 2], rate_per_second: 0.0, seed: ParticleSeed::Fixed(7), max_particles: 8,
        shape: ParticleShape::Point, start_speed: [0.0; 2], acceleration: [0.0; 2], looping: true, ..Default::default() }
}

fn burst(looping: bool) -> ParticleSystem2D {
    ParticleSystem2D { looping, duration: if looping { 0.5 } else { 0.25 }, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], ..config() }
}

#[derive(Component)]
struct Name(&'static str);

struct ReplayHost;
impl ScriptHostAdapter for ReplayHost {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { Some(world.get::<Name>(entity)?.0) }
}

const PATH: &str = "assets/state.js";
struct ReplaySource;
impl ScriptSourceLoader for ReplaySource {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: format!("export default (() => {{{SCRIPT}}})();"), content_blake3: [7; 32],
            #[cfg(not(target_arch = "wasm32"))]
            source_map_v3: None })
    }
}

fn trace(world: &mut World) -> Vec<String> {
    world.non_send_mut::<ScriptHost>().drain_logs().into_iter().map(|entry| entry.message).collect()
}

struct Replay { app: App, emitter: Entity, reader: Entity }

const SCRIPT: &str = r#"
            let target;
            let fixed = 0;
            function probe(ctx, label, entity = target) {
                const first = ME.getParticleState2D(entity);
                const original = JSON.stringify(first);
                const next = ME.getParticleState2D(entity);
                if (first !== null) {
                    if (first === next || typeof first.particleCount !== 'number' || !Number.isInteger(first.particleCount) ||
                        typeof first.isPlaying !== 'boolean' || typeof first.isPaused !== 'boolean') throw Error('state field types or identity');
                    first.particleCount = -1;
                    first.isPlaying = first.isPaused = true;
                }
                if (original !== JSON.stringify(next) || original !== JSON.stringify(ME.getParticleState2D(entity))) throw Error('read changed state');
                ctx.log.info(label + ':' + (next === null ? 'null' : [next.particleCount, +next.isPlaying, +next.isPaused].join(',')));
            }
            return {
                onAwake(ctx) {
                    target = ME.findEntityByName('emitter');
                    probe(ctx, 'awake');
                    for (const call of [() => ME.getParticleState2D(), () => ME.getParticleState2D(null),
                        () => ME.getParticleState2D({lo: '0', hi: 0}), () => ME.getParticleState2D({lo: 1.5, hi: 0})]) {
                        let rejected = false;
                        try { call(); } catch (error) { rejected = error instanceof TypeError; }
                        if (!rejected) throw Error('invalid entity accepted');
                    }
                    if (ME.getParticleState2D(ctx.entity) !== null) throw Error('non-emitter returned state');
                },
                onCanvasClick(ctx) {
                    probe(ctx, 'probe');
                    const current = ME.findEntityByName('emitter');
                    if (current && (current.lo !== target.lo || current.hi !== target.hi)) probe(ctx, 'replacement', current);
                },
                onFixedUpdate(ctx) { probe(ctx, 'fixed' + (++fixed)); },
                onUpdate(ctx) { probe(ctx, 'frame' + fixed); },
            };
"#;

impl Replay {
    fn new(config: ParticleSystem2D) -> Self {
        let mut app = App::new();
        app.add_plugin(ScriptPlugin).add_plugin(ParticlePlugin2D);
        app.world.resource_mut::<Time>().fixed_dt = 0.125;
        app.world.insert_resource(ParticlePause2D::default());
        let emitter = app.world.spawn((Name("emitter"), LocalTransform::IDENTITY, WorldTransform::IDENTITY, config)).id();
        let reader = app.world.spawn((Name("reader"), LocalTransform::IDENTITY,
            ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: PATH.into(), ..Default::default() }], 2))).id();
        #[cfg(target_arch = "wasm32")]
        {
            let namespace = js_sys::eval(&format!("({{ default: (() => {{{SCRIPT}}})() }})")).unwrap();
            let mut modules = me_script::WebJsModules::default();
            modules.insert(PATH, [7; 32], namespace).unwrap();
            app.world.insert_non_send(modules);
        }
        begin_particle_script_emit_session_2d(&mut app.world);
        let mut options = ScriptSessionOptions::player(".", None).with_adapter(ReplayHost);
        options.loader = Some(std::sync::Arc::new(ReplaySource));
        begin_play_session(&mut app.world, options).unwrap();
        assert_eq!(trace(&mut app.world), ["awake:null"]);
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        Self { app, emitter, reader }
    }

    fn probe(&mut self, expected: &str) {
        call_canvas_entity_click(&mut self.app.world, self.reader, 1);
        assert_eq!(trace(&mut self.app.world), [format!("probe:{expected}")]);
    }

    fn tick(&mut self, delta: f32, expected: &[&str]) {
        self.app.tick(delta);
        assert_eq!(trace(&mut self.app.world), expected);
    }

    fn pause(&mut self, paused: bool) { self.app.world.resource::<ParticlePause2D>().set(paused); }

    fn control(&mut self, op: fn(&mut ParticleSimulation2D, u64) -> bool) {
        assert!(op(self.app.world.resource_mut::<ParticleRuntime2D>().simulation_mut(), self.emitter.to_bits()));
    }

    fn queue(&mut self, count: u32) {
        let target = check_particle_script_emit_2d(&self.app.world, self.emitter, 0).unwrap();
        assert!(commit_particle_script_emit_2d(&mut self.app.world, self.emitter, target, count));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
fn pst_01_and_02_startup_and_natural_completion() {
    let mut empty = Replay::new(config());
    empty.probe("0,1,0");
    empty.tick(0.0, &["frame0:0,1,0"]);
    empty.tick(0.25, &["fixed1:0,1,0", "fixed2:0,1,0", "frame2:0,1,0"]);
    let mut stopped = Replay::new(ParticleSystem2D { play_on_awake: false, ..config() });
    stopped.probe("0,0,0");
    stopped.tick(0.125, &["fixed1:0,0,0", "frame1:0,0,0"]);
    stopped.pause(true);
    stopped.probe("0,0,0");
    stopped.pause(false);
    stopped.probe("0,0,0");
    let mut finite = Replay::new(burst(false));
    finite.probe("0,1,0");
    finite.tick(0.125, &["fixed1:0,1,0", "frame1:2,1,0"]);
    finite.tick(0.125, &["fixed2:2,1,0", "frame2:2,1,0"]);
    finite.tick(0.125, &["fixed3:2,1,0", "frame3:0,0,0"]);
    finite.tick(0.125, &["fixed4:0,0,0", "frame4:0,0,0"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
fn pst_03_pause_zero_steps_and_resume() {
    let mut replay = Replay::new(burst(true));
    replay.probe("0,1,0");
    replay.tick(0.125, &["fixed1:0,1,0", "frame1:2,1,0"]);
    replay.pause(true);
    replay.probe("2,0,1");
    replay.tick(0.0, &["frame1:2,0,1"]);
    replay.tick(0.0, &["frame1:2,0,1"]);
    replay.app.tick_fixed_once();
    assert_eq!(trace(&mut replay.app.world), ["fixed2:2,0,1", "frame2:2,0,1"]);
    replay.pause(false);
    replay.probe("2,1,0");
    replay.tick(0.125, &["fixed3:2,1,0", "frame3:0,1,0"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
fn pst_04_clear_stop_and_restart() {
    let mut replay = Replay::new(burst(true));
    replay.probe("0,1,0");
    replay.tick(0.125, &["fixed1:0,1,0", "frame1:2,1,0"]);
    replay.queue(1);
    for _ in 0..2 {
        replay.control(ParticleSimulation2D::clear_emitter);
        replay.probe("0,1,0");
    }
    replay.tick(0.0, &["frame1:0,1,0"]);
    replay.queue(1);
    replay.tick(0.125, &["fixed2:0,1,0", "frame2:1,1,0"]);
    replay.control(ParticleSimulation2D::stop);
    replay.probe("0,0,0");
    replay.tick(0.125, &["fixed3:0,0,0", "frame3:0,0,0"]);
    replay.control(ParticleSimulation2D::restart);
    replay.probe("0,1,0");
    replay.tick(0.125, &["fixed4:0,1,0", "frame4:2,1,0"]);

    let mut finite = Replay::new(burst(false));
    finite.tick(0.25, &["fixed1:0,1,0", "fixed2:2,1,0", "frame2:2,1,0"]);
    finite.pause(true);
    finite.control(ParticleSimulation2D::clear_emitter);
    finite.probe("0,0,1");
    finite.app.tick_fixed_once();
    assert_eq!(trace(&mut finite.app.world), ["fixed3:0,0,1", "frame3:0,0,0"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
fn pst_05_multistep_and_pst_07_session_reset() {
    let mut replay = Replay::new(burst(false));
    // Carry one pending step into the frame because Time caps frame deltas at 0.25 s.
    replay.app.world.resource_mut::<Time>().fixed_accumulator = 0.125;
    replay.tick(0.25, &["fixed1:0,1,0", "fixed2:2,1,0", "fixed3:2,1,0", "frame3:0,0,0"]);
    replay.tick(0.0, &["frame3:0,0,0"]);
    reset_particle_simulation_2d(&mut replay.app.world);
    replay.probe("null");
    begin_particle_script_emit_session_2d(&mut replay.app.world);
    replay.probe("null");
    initialize_particle_simulation_2d(&mut replay.app.world).unwrap();
    replay.probe("0,1,0");
    replay.tick(0.125, &["fixed4:0,1,0", "frame4:2,1,0"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
fn pst_06_stale_sdk_handle_and_replacement() {
    let mut replay = Replay::new(burst(true));
    replay.tick(0.125, &["fixed1:0,1,0", "frame1:2,1,0"]);
    replay.app.world.entity_mut(replay.emitter).remove::<ParticleSystem2D>();
    detach_particle_runtime_target_2d(&mut replay.app.world, replay.emitter);
    replay.probe("null");
    replay.app.world.entity_mut(replay.emitter).insert(burst(true));
    replay.probe("null");
    replay.tick(0.125, &["fixed2:null", "frame2:2,1,0"]);
    let replacement = replay.app.world.despawn_no_free(replay.emitter).unwrap();
    replay.probe("null");
    replay.app.world.spawn_at(replacement, (Name("emitter"), LocalTransform::IDENTITY, WorldTransform::IDENTITY, burst(true))).unwrap();
    assert_eq!(replay.emitter.index(), replacement.index());
    assert_ne!(replay.emitter, replacement);
    call_canvas_entity_click(&mut replay.app.world, replay.reader, 1);
    assert_eq!(trace(&mut replay.app.world), ["probe:null", "replacement:null"]);
    replay.tick(0.125, &["fixed3:null", "frame3:null"]);
    call_canvas_entity_click(&mut replay.app.world, replay.reader, 1);
    assert_eq!(trace(&mut replay.app.world), ["probe:null", "replacement:2,1,0"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
fn pst_08_manual_and_retained_particles() {
    let mut manual = Replay::new(ParticleSystem2D { play_on_awake: false, ..config() });
    manual.probe("0,0,0");
    manual.queue(1);
    manual.tick(0.125, &["fixed1:0,0,0", "frame1:1,1,0"]);
    manual.tick(0.125, &["fixed2:1,1,0", "frame2:1,1,0"]);
    manual.tick(0.125, &["fixed3:1,1,0", "frame3:0,1,0"]);
    manual.tick(0.125, &["fixed4:0,1,0", "frame4:0,1,0"]);
    let mut retained = Replay::new(ParticleSystem2D { duration: 0.125, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }],
        ring_buffer: ParticleRingBuffer2D::PauseUntilReplaced, color_gradient: vec![ParticleColorKey { t: 0.0, value: [1.0; 4] },
            ParticleColorKey { t: 1.0, value: [0.0; 4] }], ..burst(false) });
    retained.probe("0,1,0");
    retained.tick(0.125, &["fixed1:0,1,0", "frame1:1,1,0"]);
    retained.tick(0.25, &["fixed2:1,1,0", "fixed3:1,1,0", "frame3:1,1,0"]);
    retained.tick(0.125, &["fixed4:1,1,0", "frame4:1,1,0"]);
    retained.control(ParticleSimulation2D::clear_emitter);
    retained.probe("0,1,0");
    retained.tick(0.125, &["fixed5:0,1,0", "frame5:0,0,0"]);
}

#[cfg(target_arch = "wasm32")]
pub fn run_wasm() {
    pst_01_and_02_startup_and_natural_completion();
    pst_03_pause_zero_steps_and_resume();
    pst_04_clear_stop_and_restart();
    pst_05_multistep_and_pst_07_session_reset();
    pst_06_stale_sdk_handle_and_replacement();
    pst_08_manual_and_retained_particles();
}
