use super::*;
use crate::{CanvasControlCommand, CanvasControlValue, CanvasValueChange, LoadedScriptModule, ScriptError, ScriptRuntimeCommand, ScriptSourceLoader,
    callback::{Hook, SlotArgs, SlotCallback}, diagnostics::js_fault};
use me_base::AssetGuid;
use me_ecs::{Component, Resource, bevy_ecs};
use std::sync::Arc;

const PATH: &str = "scripts/reload.js";

#[derive(Component, Debug, PartialEq)]
struct Fields { text: String, order: i32, color: [f32; 4] }

#[derive(Component)]
struct NativeButton;

#[derive(Default, Resource, Debug, PartialEq)]
struct Effects { runtime: usize, canvas: usize, animations: Vec<Entity> }

struct Adapter;

impl ScriptHostAdapter for Adapter {
    fn has_native_component(&self, world: &World, entity: Entity, component: crate::ScriptComponentType) -> bool {
        component == crate::ScriptComponentType::Button && world.get::<NativeButton>(entity).is_some()
    }
    fn check_particle_emit_2d(&self, world: &World, entity: Entity, staged: usize) -> Result<me_vfx::ParticleScriptEmitTarget2D, me_vfx::ParticleScriptEmitResult2D> {
        me_vfx::check_particle_script_emit_2d(world, entity, staged)
    }
    fn commit_particle_emit_2d(&self, world: &mut World, entity: Entity, target: me_vfx::ParticleScriptEmitTarget2D, count: u32) {
        assert!(me_vfx::commit_particle_script_emit_2d(world, entity, target, count));
    }
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> {
        world.get::<Fields>(entity).map(|_| "subject")
    }
    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { Some(&world.get::<Fields>(entity)?.text) }
    fn get_sprite_order(&self, world: &World, entity: Entity) -> Option<i32> { Some(world.get::<Fields>(entity)?.order) }
    fn get_sprite_color(&self, world: &World, entity: Entity) -> Option<[f32; 4]> { Some(world.get::<Fields>(entity)?.color) }
    fn set_text(&self, world: &mut World, entity: Entity, text: String) { world.get_mut::<Fields>(entity).unwrap().text = text; }
    fn set_sprite_order(&self, world: &mut World, entity: Entity, order: i32) { world.get_mut::<Fields>(entity).unwrap().order = order; }
    fn set_sprite_color(&self, world: &mut World, entity: Entity, color: [f32; 4]) { world.get_mut::<Fields>(entity).unwrap().color = color; }
    fn apply_canvas_control(&self, world: &mut World, entity: Entity, command: CanvasControlCommand) -> Vec<CanvasValueChange> {
        world.resource_mut::<Effects>().canvas += 1;
        let CanvasControlCommand::SetToggleOn(value) = command else { return Vec::new(); };
        vec![CanvasValueChange { entity, value: CanvasControlValue::Toggle(value) }]
    }
    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        let mut effects = world.resource_mut::<Effects>();
        effects.runtime += 1;
        if matches!(command, ScriptRuntimeCommand::ReplayAnimation) { effects.animations.push(entity); }
    }
}

#[test]
fn particle_emit_reload_rollback_and_success_pse10() {
    use me_vfx::{MAX_PARTICLE_SCRIPT_EMIT_REQUESTS_2D, ParticleScriptEmitResult2D, ParticleSystem2D, begin_particle_script_emit_session_2d, check_particle_script_emit_2d};
    let (mut world, entity, mut vm) = setup();
    world.entity_mut(entity).insert(ParticleSystem2D::default());
    begin_particle_script_emit_session_2d(&mut world);
    let almost_full = MAX_PARTICLE_SCRIPT_EMIT_REQUESTS_2D - 1;
    let mut diagnostics = ScriptDiagnostics::default();
    for fail in [true, false] {
        let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
        batch.run_callback(&mut vm, origin(entity, 1), |vm, _| vm.script.host.with_raycast(&world, &Adapter, || {
            eval(vm, r#"
                if (ME.emitParticles2D(ME.findEntityByName('subject'), 2) !== 'Queued') throw Error('emit rejected');
            "#)
        })).unwrap();
        if fail {
            assert!(stage(&mut batch, &mut vm, entity, 2, "throw Error('candidate failed');").is_err());
            assert!(batch.prepare(&mut world, &Adapter, PATH).is_err());
            assert!(check_particle_script_emit_2d(&world, entity, almost_full).is_ok());
        } else {
            batch.prepare(&mut world, &Adapter, PATH).unwrap().publish(&mut diagnostics, |_| {});
            assert_eq!(check_particle_script_emit_2d(&world, entity, almost_full), Err(ParticleScriptEmitResult2D::QueueFull));
        }
    }
}

fn setup() -> (World, Entity, QuickJsVm) {
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, Fields { text: "baseline".into(), order: 1, color: [1.0; 4] })).id();
    world.insert_resource(Effects::default());
    (world, entity, QuickJsVm::new().unwrap())
}

fn origin(entity: Entity, slot: u32) -> ScriptLogOrigin {
    ScriptLogOrigin { entity_bits: Some(entity.to_bits()), slot_id: Some(slot), hook: "onAwake".into(), script_path: PATH.into(), ..Default::default() }
}

fn eval(vm: &QuickJsVm, script: &str) -> Result<(), ScriptFault> {
    vm.context().with(|ctx| ctx.eval(script).map_err(|error| js_fault(&ctx, error, PATH, ScriptFaultKind::RuntimeException)))
}

fn stage(batch: &mut ReloadHostBatch, vm: &mut QuickJsVm, entity: Entity, slot: u32, body: &str) -> Result<(), ScriptFault> {
    let script = format!("(() => {{ const target = ME.findEntityByName('subject'); {body} }})()");
    batch.run_callback(vm, origin(entity, slot), |vm, _| eval(vm, &script))
}

fn assert_no_writes(world: &World, entity: Entity, vm: &mut QuickJsVm, diagnostics: &mut ScriptDiagnostics) {
    assert_eq!(world.get::<LocalTransform>(entity), Some(&LocalTransform::IDENTITY));
    assert_eq!(world.get::<Fields>(entity).unwrap().text, "baseline");
    assert_eq!((world.get::<Fields>(entity).unwrap().order, world.get::<Fields>(entity).unwrap().color), (1, [1.0; 4]));
    assert_eq!(*world.resource::<Effects>(), Effects::default());
    assert!(vm.script.host.drain_canvas_events().is_empty());
    assert!(diagnostics.drain().is_empty());
}

#[test]
fn reload_host_overlay_is_ordered_and_logs_publish_after_slot_swap() {
    let (mut world, entity, mut vm) = setup();
    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    stage(&mut batch, &mut vm, entity, 1, "
        if (ME.getNodeInfo(target)?.name !== 'subject' || !ME.isActive(target)) throw Error('hierarchy baseline');
        ME.setTransform(target, { position: [2, 3, 4], rotation: [0, 0, 1, 0], scale: [3, 4, 5] });
        ME.setPosition(target, [5, 6, 7]);
        ME.setText(target, 'A'); ME.setSpriteOrder(target, 18); ME.setSpriteColor(target, [1, 0.25, 0, 1]);
        if (ME.getText(target) !== 'A' || ME.getTransform(target).scale[1] !== 4) throw Error('same callback overlay');
        ME.log.info('first');
    ").unwrap();
    stage(&mut batch, &mut vm, entity, 2, "
        const trs = ME.getTransform(target);
        if (trs.position[0] !== 5 || trs.rotation[2] !== 1 || trs.scale[0] !== 3 ||
            ME.getText(target) !== 'A' || ME.getSpriteOrder(target) !== 18 || ME.getSpriteColor(target)[1] !== 0.25)
            throw Error('prior callback overlay');
        ME.setPosition(target, [trs.position[0] + 2, 0, 0]); ME.setText(target, 'B'); ME.setSpriteOrder(target, -7);
        ME.log.warn('second');
    ").unwrap();
    let mut diagnostics = ScriptDiagnostics::default();
    assert_no_writes(&world, entity, &mut vm, &mut diagnostics);
    let checked = batch.prepare(&mut world, &Adapter, PATH).unwrap();
    let mut installed = false;
    checked.publish(&mut diagnostics, |world| {
        installed = true;
        let transform = world.get::<LocalTransform>(entity).unwrap();
        assert_eq!((transform.translation, transform.rotation, transform.scale), ([7.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [3.0, 4.0, 5.0]));
        assert_eq!(*world.get::<Fields>(entity).unwrap(), Fields { text: "B".into(), order: -7, color: [1.0, 0.25, 0.0, 1.0] });
        vm.script.host.invalidate_snapshot();
    });
    assert!(installed);
    assert_eq!(diagnostics.drain().iter().map(|log| (log.origin.slot_id, log.level, log.message.as_str())).collect::<Vec<_>>(),
        [(Some(1), ScriptLogLevel::Info, "first"), (Some(2), ScriptLogLevel::Warn, "second")]);
}

#[test]
fn reload_host_later_exception_discards_every_write_and_log() {
    let (mut world, entity, mut vm) = setup();
    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    stage(&mut batch, &mut vm, entity, 1, "ME.setPosition(target, [9, 0, 0]); ME.log.info('first');").unwrap();
    let error = stage(&mut batch, &mut vm, entity, 2, "ME.getNodeInfo(target); ME.isActive(target); ME.setText(target, 'second'); ME.log.error('second'); throw Error('later slot');").unwrap_err();
    assert!(error.message.contains("later slot"));
    assert!(matches!(batch.prepare(&mut world, &Adapter, PATH), Err(fault) if fault == error));
    assert_no_writes(&world, entity, &mut vm, &mut ScriptDiagnostics::default());
}

#[test]
fn reload_host_rechecks_world_baseline_before_any_publication() {
    let (mut world, entity, mut vm) = setup();
    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    stage(&mut batch, &mut vm, entity, 1, "ME.setText(target, 'candidate'); ME.log.info('candidate');").unwrap();
    world.get_mut::<Fields>(entity).unwrap().order = 42;
    assert!(matches!(batch.prepare(&mut world, &Adapter, PATH), Err(fault) if fault.message.contains("baseline changed")));
    assert_eq!(world.get::<Fields>(entity).unwrap().order, 42);
    world.get_mut::<Fields>(entity).unwrap().order = 1;
    assert_no_writes(&world, entity, &mut vm, &mut ScriptDiagnostics::default());
}

#[test]
fn reload_host_caught_invalid_writes_and_effects_poison_the_group() {
    for rejected in [
        "ME.setText(null, 'stale')", "ME.setText({lo: 123456, hi: 1}, 'stale')",
        "ME.setText(target, 'x'.repeat(16385))", "ME.setPosition(target, [Infinity, 0, 0])",
        "ME.setSpriteOrder(target, 2147483648)", "ME.setSpriteOrder(target, 3.5)", "ME.setSpriteColor(target, [1.00000001,0,0,1])",
        "ME.setActive(target, false)", "ME.setToggleOn(target, true, true)", "ME.replayAnimation(target)",
        "ME.setBodyVelocity2D(target, [1, 2])", "ME.consumeCanvasInput()", "ME.snapCameraFollow(target)",
        "ME.log.info('x'.repeat(16385))", "for (let i = 0; i < 65; i++) ME.log.info('overflow')",
        "queueMicrotask(() => ME.setText(target, 'queued'))",
        "globalThis.held = {}; new FinalizationRegistry(() => ME.setText(target, 'gc')).register(globalThis.held, 1)",
    ] {
        let (mut world, entity, mut vm) = setup();
        let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
        stage(&mut batch, &mut vm, entity, 1, "ME.setText(target, 'prior'); ME.log.info('prior');").unwrap();
        let body = format!("try {{ {rejected}; }} catch (_) {{}}");
        assert!(stage(&mut batch, &mut vm, entity, 2, &body).is_err(), "{rejected}");
        assert!(!vm.is_job_pending(), "{rejected}");
        assert!(batch.prepare(&mut world, &Adapter, PATH).is_err());
        assert_no_writes(&world, entity, &mut vm, &mut ScriptDiagnostics::default());
    }
}

#[test]
fn capsule_cast_2d_preserves_reload_snapshot_boundary() {
    let (mut world, entity, mut vm) = setup();
    let query = "ME.capsuleCast2D([0,0], [4,2], 'horizontal', 0, [1,0], 10)";
    eval(&vm, &format!("if ({query} !== null) throw Error('missing live snapshot');")).unwrap();
    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    let error = stage(&mut batch, &mut vm, entity, 1, &format!("try {{ {query}; }} catch (_) {{}}")).unwrap_err();
    assert!(error.message.contains("live capsule casts are unavailable"), "{error:?}");
    assert!(batch.prepare(&mut world, &Adapter, PATH).is_err());
}

#[test]
fn overlap_point_2d_rejects_reload_callbacks_even_when_caught() {
    let (mut world, entity, mut vm) = setup();
    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    let error = stage(&mut batch, &mut vm, entity, 1, "try { ME.overlapPoint2D([0,0]); } catch (_) {}").unwrap_err();
    assert!(error.message.contains("live point overlaps are unavailable"), "{error:?}");
    assert!(batch.prepare(&mut world, &Adapter, PATH).is_err());
}

#[test]
fn physics_3d_reload_rejects_live_reads_and_movement_even_when_caught() {
    for (operation, reason) in [
        ("ME.shapeCast3D({kind:'sphere', radius:1}, [0,0,0], [0,0,0,1], [1,0,0], 1)", "live 3D physics reads are unavailable"),
        ("ME.overlapShape3D({kind:'sphere', radius:1}, [0,0,0], [0,0,0,1])", "live 3D physics reads are unavailable"),
        ("ME.hasCharacterController3D(target)", "live 3D physics reads are unavailable"),
        ("ME.hasNativeComponent(target, 'CharacterController3D')", "live 3D physics reads are unavailable"),
        ("ME.getCharacterMovement3D(target)", "live 3D physics reads are unavailable"),
        ("ME.moveCharacter3D(target, [1,0,0])", "operation is not supported in a reload host batch"),
    ] {
        let (mut world, entity, mut vm) = setup();
        let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
        let error = stage(&mut batch, &mut vm, entity, 1, &format!("try {{ {operation}; }} catch (_) {{}}")).unwrap_err();
        assert!(error.message.contains(reason), "{operation}: {error:?}");
        assert!(batch.prepare(&mut world, &Adapter, PATH).is_err());
    }
}

#[test]
fn native_component_reads_follow_live_component_removal() {
    let (mut world, entity, mut vm) = setup();
    world.entity_mut(entity).insert(NativeButton);
    for attached in [true, false] {
        if !attached { world.entity_mut(entity).remove::<NativeButton>(); }
        vm.script.host.begin(&mut world, &Adapter, Some(entity));
        vm.script.host.with_raycast(&world, &Adapter, || eval(&vm, &format!("(() => {{
            const button = ME.findEntityByName('subject');
            if (ME.hasNativeComponent(button, 'Button') !== {attached}) throw Error('stale component presence');
        }})()"))).unwrap();
        assert_eq!(vm.script.host.finish().operation_count(), 0);
    }
}

#[test]
fn native_component_reads_use_the_reload_baseline_and_guard_publication() {
    let (mut world, entity, mut vm) = setup();
    world.entity_mut(entity).insert(NativeButton);
    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    world.entity_mut(entity).remove::<NativeButton>();
    stage(&mut batch, &mut vm, entity, 1, "
        if (!ME.hasNativeComponent(target, 'Button') || ME.hasNativeComponent(target, 'Text') ||
            ME.hasNativeComponent(target, 'button') || ME.hasNativeComponent(null, 'Button') ||
            ME.hasNativeComponent({...target, __meWorld: 'foreign'}, 'Button')) throw Error('wrong component snapshot');
        ME.setText(target, 'candidate');
    ").unwrap();
    let error = batch.prepare(&mut world, &Adapter, PATH).err().unwrap();
    assert!(error.message.contains("reload host world baseline changed"));
    assert_eq!(world.get::<Fields>(entity).unwrap().text, "baseline");

    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    stage(&mut batch, &mut vm, entity, 1, "
        if (ME.hasNativeComponent(target, 'Button')) throw Error('removed component returned');
    ").unwrap();
    assert!(batch.prepare(&mut world, &Adapter, PATH).is_ok());
}

#[test]
fn reload_host_missing_component_and_batch_capacity_reject_atomically() {
    let (mut world, entity, mut vm) = setup();
    world.entity_mut(entity).remove::<LocalTransform>();
    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    let error = stage(&mut batch, &mut vm, entity, 1, "try { ME.setPosition(target, [1, 2, 3]); } catch (_) {}").unwrap_err();
    assert!(error.message.contains("missing the required component"));
    world.entity_mut(entity).insert(LocalTransform::IDENTITY);

    for (writes, overflow) in [("for (let i=0; i<4096; i++) ME.setSpriteOrder(target, i)", "ME.setSpriteOrder(target, 0)"),
        ("for (let i=0; i<64; i++) ME.setText(target, 'x'.repeat(16384))", "ME.log.info('x')")] {
        let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
        stage(&mut batch, &mut vm, entity, 1, writes).unwrap();
        let error = stage(&mut batch, &mut vm, entity, 2, &format!("try {{ {overflow}; }} catch (_) {{}}")).unwrap_err();
        assert!(error.message.contains("batch exceeds"));
        assert!(batch.prepare(&mut world, &Adapter, PATH).is_err());
    }
    assert_no_writes(&world, entity, &mut vm, &mut ScriptDiagnostics::default());
}

#[test]
fn reload_host_rejects_pending_and_unresolved_promise_work_without_pumping_jobs() {
    for code in ["Promise.resolve().then(() => ME.setText(target, 'queued'))", "new Promise(() => {}).then(() => ME.setText(target, 'latent'))",
        "(async () => { await new Promise(() => {}); ME.setText(target, 'async'); })()"] {
        let (mut world, entity, mut vm) = setup();
        let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
        stage(&mut batch, &mut vm, entity, 1, "ME.setText(target, 'prior'); ME.log.warn('prior');").unwrap();
        assert!(stage(&mut batch, &mut vm, entity, 2, code).unwrap_err().message.contains("asynchronous"));
        assert!(batch.prepare(&mut world, &Adapter, PATH).is_err());
        assert_no_writes(&world, entity, &mut vm, &mut ScriptDiagnostics::default());
    }
}

struct MemoryLoader;
impl ScriptSourceLoader for MemoryLoader {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        if path == "scripts/shared.js" { return Ok(source(path, "export const baseline = 'baseline';")); }
        Err(ScriptError::Js(format!("unexpected import {path}")))
    }
}

fn source(path: &str, script: &str) -> LoadedScriptModule {
    LoadedScriptModule { module_specifier: path.into(), executable_js: script.into(), source_map_v3: None, content_blake3: [0; 32] }
}

#[test]
fn scene_session_debugger_and_reload_disallow_writes_but_can_read() {
    let (mut world, entity, mut vm) = setup();
    let mut queue = crate::SceneSwitchQueue::new(crate::ActiveRuntimeScene {
        name: "Main".into(), path: "assets/Main.mscene.ron".into(), build_index: Some(0), enabled_count: 1,
    });
    assert!(queue.session_values.set("chapter", Some("2")));
    world.insert_resource(queue);
    let read = "if (ME.scene.getSessionValue('chapter') !== '2') throw Error('wrong chapter')";
    let write = "ME.scene.setSessionValue('chapter', null)";
    vm.script.host.begin(&mut world, &Adapter, Some(entity));
    vm.script.host.read_only.set(true);
    eval(&vm, read).unwrap();
    let fault = eval(&vm, write).unwrap_err();
    assert!(fault.message.contains("debugger evaluation"), "{fault:?}");
    vm.script.host.read_only.set(false);
    assert_eq!(vm.script.host.finish().operation_count(), 0);

    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    stage(&mut batch, &mut vm, entity, 1, read).unwrap();
    let fault = stage(&mut batch, &mut vm, entity, 2, &format!("try {{ {write}; }} catch (_) {{}}")).unwrap_err();
    assert!(fault.message.contains("reload host batch"), "{fault:?}");
    assert!(batch.prepare(&mut world, &Adapter, PATH).is_err());
    assert_eq!(world.resource::<crate::SceneSwitchQueue>().session_values.get("chapter"), Some("2"));
}

#[test]
fn reload_host_module_and_retirement_guards_keep_live_queues() {
    let (mut world, entity, mut vm) = setup();
    vm.configure_loader(Arc::new(MemoryLoader));
    vm.script.host.begin(&mut world, &Adapter, Some(entity));
    eval(&vm, "const live = ME.findEntityByName('subject'); ME.setToggleOn(live, true, true); ME.replayAnimation(live);").unwrap();
    let invocation = vm.script.host.finish();
    vm.script.host.commit(invocation, &mut world, &Adapter, None);

    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    let (behavior, instance) = batch.run_module(&mut vm, PATH, |vm| {
        let module = source(PATH, "import { baseline } from './shared.js'; export default { onDisable(ctx) {
            if (ctx.getText() !== baseline) throw Error('bad read');
            try { ctx.setText('retired'); } catch (_) {}
        } }");
        let behavior = vm.load_behavior(module).0?;
        let instance = vm.instantiate(&behavior)?;
        Ok((behavior, instance))
    }).unwrap();
    let error = batch.run_module(&mut vm, "scripts/guard.js", |vm| vm.load_behavior(source("scripts/guard.js",
        "try { ME.setText(ME.findEntityByName('subject'), 'module'); } catch (_) {} export default {};")).0.map(|_| ())).unwrap_err();
    assert_eq!(error.kind, ScriptFaultKind::ModuleEval);
    assert!(error.message.contains("module preparation"));

    let fault = retire_read_only(&mut vm, &mut world, &Adapter, &origin(entity, 1), |vm, token| {
        vm.call_behavior(&instance, &behavior, SlotCallback { args: SlotArgs::Lifecycle(Hook::Disable), token, entity, slot_id: 1, time: ScriptTime::default() })
    }).unwrap_err();
    assert!(fault.message.contains("retirement"));
    assert_eq!(world.get::<Fields>(entity).unwrap().text, "baseline");
    assert_eq!(*world.resource::<Effects>(), Effects { runtime: 1, canvas: 1, animations: vec![entity] });
    let events = vm.script.host.drain_canvas_events();
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].entity(), events[0].value()), (entity, &CanvasControlValue::Toggle(true)));
}

#[test]
fn reload_host_module_rejects_latent_promise_work() {
    let (mut world, entity, mut vm) = setup();
    vm.configure_loader(Arc::new(MemoryLoader));
    let mut batch = ReloadHostBatch::new(&mut world, &Adapter);
    let error = batch.run_module(&mut vm, PATH, |vm| vm.load_behavior(source(PATH,
        "new Promise(() => {}).then(() => ME.setText(null, 'latent')); export default {};")).0.map(|_| ())).unwrap_err();
    assert!(error.message.contains("asynchronous"));
    assert_no_writes(&world, entity, &mut vm, &mut ScriptDiagnostics::default());
}
