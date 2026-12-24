//! Memory-safe QuickJS-NG (`rquickjs`) scripting VM with pre-allocated POD ArrayBuffer
//! block copy and 4-byte aligned command ring writeback.
//!
//! Zero `serde_json` dependency on the script hot path.

use me_ecs::{
    pack_pod_transforms, LocalTransform, PackedEntityTransform,
    SetPositionCommand, SetTransformCommand, World, OP_SET_LOCAL_POSITION, OP_SET_LOCAL_TRANSFORM,
};
use crate::{NoScriptHostAdapter, ScriptFault, ScriptFaultKind, ScriptHostAdapter, debug_watchdog::Watchdog, diagnostics::js_fault, host_api::{CommitOutcome, Invocation}, vm_runtime::{VmRuntime, ensure_synchronous}};
use rquickjs::{ArrayBuffer, Context, Function, Runtime, Value, context::EvalOptions, function::This};
use std::time::Instant;

pub use crate::vm_contract::{ScriptError, ScriptTickMetrics, ScriptVm, TRANSFORM_CMD_STRIDE_BYTES};

pub(crate) struct QuickJsCore {
    pub(crate) context: Context,
    pub(crate) watchdog: Watchdog,
    pub(crate) runtime: Runtime,
    cmd_capacity: usize,
}

/// QuickJS-NG scripting runtime using safe POD ArrayBuffer copies and a reusable command ring.
pub struct QuickJsVm {
    pub(crate) script: VmRuntime,
    core: Option<QuickJsCore>,
    memory_limit: usize,
    packed_transforms: Vec<PackedEntityTransform>,
    reload_generation: u64,
}

impl QuickJsVm {
    pub fn new() -> Result<Self, ScriptError> {
        Self::configured(128 * 1024 * 1024)
    }

    pub(crate) fn lazy() -> Self {
        Self {
            script: VmRuntime::default(),
            core: None,
            memory_limit: 128 * 1024 * 1024,
            packed_transforms: Vec::new(),
            reload_generation: 0,
        }
    }

    pub(crate) fn configured(bytes: usize) -> Result<Self, ScriptError> {
        let mut vm = Self::with_memory_limit(bytes)?;
        vm.initialize_core_assets()?;
        Ok(vm)
    }

    pub(crate) fn with_memory_limit(bytes: usize) -> Result<Self, ScriptError> {
        let runtime = Runtime::new().map_err(|e| ScriptError::Js(e.to_string()))?;
        runtime.set_memory_limit(bytes);
        let watchdog = Watchdog::install(&runtime);
        let context = Context::full(&runtime).map_err(|e| ScriptError::Js(e.to_string()))?;

        Ok(Self {
            script: VmRuntime::default(),
            core: Some(QuickJsCore { runtime, context, watchdog, cmd_capacity: 0 }),
            memory_limit: bytes,
            packed_transforms: Vec::with_capacity(1024),
            reload_generation: 0,
        })
    }

    fn initialize_core_assets(&mut self) -> Result<(), ScriptError> {
        self.install_sdk_constants()?;
        self.install_host()?;
        self.ensure_command_buffer(1024 * TRANSFORM_CMD_STRIDE_BYTES)?;
        if let Some(loader) = self.script.take_pending_loader() {
            self.install_loader(loader);
        }
        Ok(())
    }

    pub(crate) fn ensure_initialized(&mut self) -> Result<&mut QuickJsCore, ScriptError> {
        if self.core.is_none() {
            let runtime = Runtime::new().map_err(|e| ScriptError::Js(e.to_string()))?;
            runtime.set_memory_limit(self.memory_limit);
            let watchdog = Watchdog::install(&runtime);
            let context = Context::full(&runtime).map_err(|e| ScriptError::Js(e.to_string()))?;
            self.core = Some(QuickJsCore { runtime, context, watchdog, cmd_capacity: 0 });
            if let Err(error) = self.initialize_core_assets() {
                self.script = VmRuntime::default();
                self.core = None;
                return Err(error);
            }
            if self.packed_transforms.capacity() < 1024 {
                self.packed_transforms.reserve(1024 - self.packed_transforms.len());
            }
        }
        Ok(self.core.as_mut().expect("QuickJS core initialized"))
    }

    pub(crate) fn is_initialized(&self) -> bool { self.core.is_some() }

    pub(crate) fn context(&self) -> &Context {
        &self.core.as_ref().expect("QuickJS VM must be initialized").context
    }

    pub(crate) fn runtime(&self) -> &Runtime {
        &self.core.as_ref().expect("QuickJS VM must be initialized").runtime
    }

    pub(crate) fn watchdog(&self) -> &Watchdog {
        &self.core.as_ref().expect("QuickJS VM must be initialized").watchdog
    }

    pub(crate) fn is_job_pending(&self) -> bool {
        self.core.as_ref().is_some_and(|core| core.runtime.is_job_pending())
    }

    pub(crate) fn run_gc(&self) {
        if let Some(core) = &self.core { core.runtime.run_gc(); }
    }

    pub(crate) fn reset_idle(&mut self) {
        self.script = VmRuntime::default();
        self.core = None;
        self.packed_transforms.clear();
        self.reload_generation = 0;
    }

    pub fn reload_generation(&self) -> u64 {
        self.reload_generation
    }

    /// Dispatch a named scene UI callback using the same entity halves as the POD bridge.
    pub fn call_canvas_click(&self, fn_name: &str, entity: me_ecs::Entity, click_count: u32) -> Result<(), ScriptError> {
        self.invoke_global_click(fn_name, entity, click_count, "mengine:legacy").map_err(Into::into)
    }

    pub(crate) fn invoke_global_click(&self, fn_name: &str, entity: me_ecs::Entity, click_count: u32, path: &str) -> Result<(), ScriptFault> {
        if !self.is_initialized() {
            return Err(ScriptFault::new(ScriptFaultKind::RuntimeException, path, format!("{fn_name} is not defined")));
        }
        let bits = entity.to_bits();
        self.budget(path, || self.context().with(|ctx| {
            let result = || {
                let globals = ctx.globals();
                let callback: Function = globals.get(fn_name)?;
                me_base::canvas_layout_probe::script_callback();
                let value: Value = callback.call((This(globals), f64::from(bits as u32), f64::from((bits >> 32) as u32), f64::from(click_count)))?;
                ensure_synchronous(&ctx, value)
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }))
    }

    pub(crate) fn budget<T>(&self, path: &str, call: impl FnOnce() -> Result<T, ScriptFault>) -> Result<T, ScriptFault> {
        self.with_budget(path, crate::debug_watchdog::CALL_BUDGET, call)
    }

    pub(crate) fn with_budget<T>(&self, path: &str, limit: impl Into<crate::debug_watchdog::Budget>, call: impl FnOnce() -> Result<T, ScriptFault>) -> Result<T, ScriptFault> {
        let core = self.core.as_ref().expect("QuickJS VM must be initialized");
        if let Some(debug) = &self.script.debug { debug.poll(); }
        let result = core.watchdog.run(&core.runtime, path, limit.into(), call);
        if let Some(debug) = &self.script.debug { debug.finish_call(); }
        if result.is_ok() && self.script.is_reload_candidate() && core.runtime.is_job_pending() {
            return Err(ScriptFault::new(ScriptFaultKind::ModuleEval, path, "hot reload requires synchronous execution and an empty job queue"));
        }
        result
    }

    pub fn debugger_stopped(&self) -> bool { self.core.as_ref().is_some_and(|core| core.watchdog.stopped()) }

    pub fn execution_mode(&self) -> crate::VmExecutionMode {
        if self.script.debug.is_some() { crate::VmExecutionMode::DebugInstrumented } else { crate::VmExecutionMode::Uninstrumented }
    }

    /// Dispatch a Canvas input event with the entity halves, display value and event count.
    pub fn call_canvas_input(&self, fn_name: &str, entity: me_ecs::Entity, text: &str, count: u32) -> Result<(), ScriptError> {
        self.invoke_global_input(fn_name, entity, text, count, "mengine:legacy").map_err(Into::into)
    }

    pub(crate) fn invoke_global_input(&self, fn_name: &str, entity: me_ecs::Entity, text: &str, count: u32, path: &str) -> Result<(), ScriptFault> {
        if !self.is_initialized() {
            return Err(ScriptFault::new(ScriptFaultKind::RuntimeException, path, format!("{fn_name} is not defined")));
        }
        let bits = entity.to_bits();
        self.budget(path, || self.context().with(|ctx| {
            let result = || {
                let globals = ctx.globals();
                let callback: Function = globals.get(fn_name)?;
                me_base::canvas_layout_probe::script_callback();
                let value: Value = callback.call((This(globals), f64::from(bits as u32), f64::from((bits >> 32) as u32), text, f64::from(count)))?;
                ensure_synchronous(&ctx, value)
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }))
    }

    fn install_sdk_constants(&self) -> Result<(), ScriptError> {
        self.context().with(|ctx| {
            let globals = ctx.globals();
            globals
                .set("ME_OP_SET_LOCAL_TRANSFORM", OP_SET_LOCAL_TRANSFORM as u32)
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            globals
                .set("ME_OP_SET_LOCAL_POSITION", OP_SET_LOCAL_POSITION as u32)
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            globals
                .set(
                    "ME_PACKED_TRANSFORM_STRIDE",
                    std::mem::size_of::<PackedEntityTransform>() as u32,
                )
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            globals
                .set(
                    "ME_CMD_TRANSFORM_PAYLOAD_BYTES",
                    std::mem::size_of::<SetTransformCommand>() as u32,
                )
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            globals
                .set(
                    "ME_CMD_POSITION_PAYLOAD_BYTES",
                    std::mem::size_of::<SetPositionCommand>() as u32,
                )
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            globals
                .set("ME_CMD_TRANSFORM_STRIDE", TRANSFORM_CMD_STRIDE_BYTES as u32)
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            Ok(())
        })
    }

    fn ensure_command_buffer(&mut self, required_bytes: usize) -> Result<(), ScriptError> {
        let core = self.core.as_mut().expect("QuickJS VM must be initialized");
        if required_bytes <= core.cmd_capacity {
            return Ok(());
        }
        let next_cap = required_bytes.max(64 * 1024).next_power_of_two();
        core.context.with(|ctx| {
            let ab = ArrayBuffer::new(ctx.clone(), vec![0u8; next_cap])
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            ctx.globals()
                .set("__me_cmd_ab", ab)
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            Ok::<_, ScriptError>(())
        })?;
        core.cmd_capacity = next_cap;
        Ok(())
    }

    pub(crate) fn tick_batch(&mut self, world: &mut World, dt: f32, adapter: &dyn ScriptHostAdapter, path: &str, collect_logs: impl FnOnce(&mut Invocation)) -> Result<(ScriptTickMetrics, CommitOutcome), ScriptError> {
        if !self.is_initialized() {
            return Ok((ScriptTickMetrics::default(), CommitOutcome::default()));
        }
        let t_total = Instant::now();
        let func = self.budget(path, || self.context().with(|ctx| {
            let callback: Value = ctx.globals().get("onBatchUpdate")
                .map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))?;
            Ok(callback.into_function().map(|function| rquickjs::Persistent::save(&ctx, function)))
        }))?;
        let Some(func) = func else { return Ok((ScriptTickMetrics::default(), CommitOutcome::default())); };

        let t_pack = Instant::now();
        let count = pack_pod_transforms(world, &mut self.packed_transforms);
        let pack_us = t_pack.elapsed().as_secs_f64() * 1e6;
        if count == 0 {
            return Ok((ScriptTickMetrics { pack_us, total_us: t_total.elapsed().as_secs_f64() * 1e6, ..Default::default() }, CommitOutcome::default()));
        }
        self.ensure_command_buffer(count * TRANSFORM_CMD_STRIDE_BYTES)?;
        let cmd_capacity = self.core.as_ref().expect("QuickJS VM must be initialized").cmd_capacity;
        let input_bytes: &[u8] = bytemuck::cast_slice(&self.packed_transforms);
        self.script.host.begin(world, adapter, None);

        let t_js = Instant::now();
        let call = self.script.host.with_raycast(world, adapter, || self.budget(path, || self.context().with(|ctx| {
            let result = || {
                let globals = ctx.globals();
                let func = func.restore(&ctx)?;
                let input = ArrayBuffer::new_copy(ctx.clone(), input_bytes)?;
                let command: ArrayBuffer = globals.get("__me_cmd_ab")?;
                let value: Value = func.call((dt, count as u32, input, command.clone()))?;
                let written = value.as_number().filter(|number| number.is_finite() && *number >= 0.0 && number.fract() == 0.0)
                    .ok_or_else(|| rquickjs::Exception::throw_range(&ctx, "invalid command ring writeback length"))? as usize;
                if written > cmd_capacity { return Ok(Err(ScriptError::InvalidCommandLength { written, capacity: cmd_capacity })); }
                // SAFETY: No JS runs while the single-threaded VM copies the buffer to owned bytes.
                let bytes = unsafe { command.as_bytes() }.and_then(|bytes| bytes.get(..written))
                    .ok_or_else(|| rquickjs::Exception::throw_range(&ctx, "command ArrayBuffer detached or resized"))?;
                Ok(Ok(bytes.to_vec()))
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        })));
        let js_exec_us = t_js.elapsed().as_secs_f64() * 1e6;
        let mut invocation = self.script.host.finish();
        collect_logs(&mut invocation);
        let bytes = call??;
        if let Some(reason) = invocation.invalid() { return Err(ScriptFault::new(ScriptFaultKind::RuntimeException, path, reason).into()); }

        let t_commit = Instant::now();
        let applied = invocation.stage_pod(&bytes)?;
        let outcome = self.script.host.commit(invocation, world, adapter, None);
        let commit_us = t_commit.elapsed().as_secs_f64() * 1e6;

        Ok((ScriptTickMetrics {
            entity_count: count, pack_us, js_exec_us, commit_us, total_us: t_total.elapsed().as_secs_f64() * 1e6,
            command_bytes: bytes.len(), commands_applied: applied,
        }, outcome))
    }

    pub(crate) fn eval_named(&self, source: &str, path: &str) -> Result<(), ScriptFault> {
        let mut options = EvalOptions::default();
        options.filename = Some(path.to_owned());
        self.budget(path, || self.context().with(|ctx| {
            ctx.eval_with_options::<Value, _>(source, options).map(|_| ())
                .map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::SyntaxError))
        }))
    }
}

impl ScriptVm for QuickJsVm {
    fn backend_name(&self) -> &'static str {
        "quickjs-ng"
    }

    fn load_module(&mut self, source: &str) -> Result<(), ScriptError> {
        self.ensure_initialized()?;
        self.eval_named(source, "mengine:legacy").map_err(Into::into)
    }

    fn reload_module(&mut self, source: &str) -> Result<(), ScriptError> {
        self.ensure_initialized()?;
        self.eval_named(source, "mengine:legacy")?;
        self.reload_generation += 1;
        tracing::info!(
            generation = self.reload_generation,
            "hot-reloaded QuickJS script module"
        );
        Ok(())
    }

    fn tick_batch_transforms(
        &mut self,
        world: &mut World,
        dt: f32,
    ) -> Result<ScriptTickMetrics, ScriptError> {
        if !self.is_initialized() {
            return Ok(ScriptTickMetrics::default());
        }
        self.script.host.invalidate_snapshot();
        self.tick_batch(world, dt, &NoScriptHostAdapter, "mengine:legacy", |invocation| {
            for (level, message) in invocation.logs.drain(..) {
                match level {
                    crate::ScriptLogLevel::Info => tracing::info!(%message),
                    crate::ScriptLogLevel::Warn => tracing::warn!(%message),
                    crate::ScriptLogLevel::Error => tracing::error!(%message),
                }
            }
        }).map(|(metrics, outcome)| {
            for target in outcome.missing_canvas_groups { tracing::warn!(message = %crate::canvas_group::missing_group_message(target)); }
            metrics
        })
    }

    fn tick_per_entity_callback(
        &mut self,
        world: &mut World,
        dt: f32,
    ) -> Result<ScriptTickMetrics, ScriptError> {
        let t_total = Instant::now();
        let t_pack = Instant::now();
        let count = pack_pod_transforms(world, &mut self.packed_transforms);
        let pack_us = t_pack.elapsed().as_secs_f64() * 1e6;
        if count == 0 {
            return Ok(ScriptTickMetrics::default());
        }

        self.ensure_initialized()?;
        let t_js = Instant::now();
        let mut updates: Vec<(me_ecs::Entity, LocalTransform)> = Vec::with_capacity(count);
        self.budget("mengine:legacy", || self.context().with(|ctx| {
            let globals = ctx.globals();
            let func: Function = globals
                .get("onEntityUpdate")
                .map_err(|error| js_fault(&ctx, error, "mengine:legacy", ScriptFaultKind::RuntimeException))?;
            for rec in &self.packed_transforms {
                let next_x: f32 = func
                    .call((
                        dt,
                        rec.entity_lo,
                        rec.entity_hi,
                        rec.transform.translation[0],
                        rec.transform.translation[1],
                        rec.transform.translation[2],
                    ))
                    .map_err(|error| js_fault(&ctx, error, "mengine:legacy", ScriptFaultKind::RuntimeException))?;
                let mut tr = rec.transform;
                tr.translation[0] = next_x;
                let bits = (rec.entity_lo as u64) | ((rec.entity_hi as u64) << 32);
                updates.push((me_ecs::Entity::from_bits(bits), tr));
            }
            Ok(())
        }))?;
        let js_exec_us = t_js.elapsed().as_secs_f64() * 1e6;

        let t_commit = Instant::now();
        let mut applied = 0usize;
        for (entity, tr) in updates {
            if let Ok(mut e) = world.get_entity_mut(entity)
                && let Some(mut local) = e.get_mut::<LocalTransform>()
            {
                *local = tr;
                applied += 1;
            }
        }
        let commit_us = t_commit.elapsed().as_secs_f64() * 1e6;

        Ok(ScriptTickMetrics {
            entity_count: count,
            pack_us,
            js_exec_us,
            commit_us,
            total_us: t_total.elapsed().as_secs_f64() * 1e6,
            command_bytes: 0,
            commands_applied: applied,
        })
    }
}
