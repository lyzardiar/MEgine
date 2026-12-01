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

/// Command record stride in bytes: 8B `PodCommandHeader` + 56B `SetTransformCommand` = 64B.
pub const TRANSFORM_CMD_STRIDE_BYTES: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
    #[error(transparent)]
    Fault(#[from] ScriptFault),
    #[error("QuickJS runtime error: {0}")]
    Js(String),
    #[error("missing script entry point `{0}`")]
    MissingEntryPoint(&'static str),
    #[error("invalid command ring writeback length {written} (capacity {capacity})")]
    InvalidCommandLength { written: usize, capacity: usize },
    #[error("POD command decode failed: {0}")]
    PodFrame(#[from] me_base::PodFrameError),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScriptTickMetrics {
    pub entity_count: usize,
    pub pack_us: f64,
    pub js_exec_us: f64,
    pub commit_us: f64,
    pub total_us: f64,
    pub command_bytes: usize,
    pub commands_applied: usize,
}

/// Pluggable scripting VM contract (QuickJS-NG in M4, V8 optional in M6).
pub trait ScriptVm {
    fn backend_name(&self) -> &'static str;
    fn load_module(&mut self, source: &str) -> Result<(), ScriptError>;
    fn reload_module(&mut self, source: &str) -> Result<(), ScriptError>;
    fn tick_batch_transforms(
        &mut self,
        world: &mut World,
        dt: f32,
    ) -> Result<ScriptTickMetrics, ScriptError>;
    fn tick_per_entity_callback(
        &mut self,
        world: &mut World,
        dt: f32,
    ) -> Result<ScriptTickMetrics, ScriptError>;
}

/// QuickJS-NG scripting runtime using safe POD ArrayBuffer copies and a reusable command ring.
pub struct QuickJsVm {
    pub(crate) script: VmRuntime,
    pub(crate) context: Context,
    pub(crate) runtime: Runtime,
    pub(crate) watchdog: Watchdog,
    packed_transforms: Vec<PackedEntityTransform>,
    cmd_capacity: usize,
    reload_generation: u64,
}

impl QuickJsVm {
    pub fn new() -> Result<Self, ScriptError> {
        Self::with_memory_limit(128 * 1024 * 1024)?.initialize_session()
    }

    pub(crate) fn with_memory_limit(bytes: usize) -> Result<Self, ScriptError> {
        let runtime = Runtime::new().map_err(|e| ScriptError::Js(e.to_string()))?;
        runtime.set_memory_limit(bytes);
        Self::with_runtime(runtime)
    }

    fn with_runtime(runtime: Runtime) -> Result<Self, ScriptError> {
        let watchdog = Watchdog::install(&runtime);
        let context = Context::full(&runtime).map_err(|e| ScriptError::Js(e.to_string()))?;

        Ok(Self {
            script: VmRuntime::default(),
            context,
            runtime,
            watchdog,
            packed_transforms: Vec::with_capacity(1024),
            cmd_capacity: 0,
            reload_generation: 0,
        })
    }

    fn initialize_session(mut self) -> Result<Self, ScriptError> {
        self.install_sdk_constants()?;
        self.install_host()?;
        self.ensure_command_buffer(1024 * TRANSFORM_CMD_STRIDE_BYTES)?;
        Ok(self)
    }

    pub(crate) fn reset_session(self) -> Result<Self, ScriptError> {
        let Self { script, context, runtime, .. } = self;
        drop(script);
        drop(context);
        runtime.run_gc();
        // Pending Promise jobs retain their old context. Dropping the runtime discards them without executing them.
        if runtime.is_job_pending() {
            drop(runtime);
            return Self::new();
        }
        runtime.set_loader(rquickjs::loader::BuiltinResolver::default(), rquickjs::loader::BuiltinLoader::default());
        Self::with_runtime(runtime)?.initialize_session()
    }

    pub fn reload_generation(&self) -> u64 {
        self.reload_generation
    }

    /// Dispatch a named scene UI callback using the same entity halves as the POD bridge.
    pub fn call_canvas_click(&self, fn_name: &str, entity: me_ecs::Entity, click_count: u32) -> Result<(), ScriptError> {
        self.invoke_global_click(fn_name, entity, click_count, "mengine:legacy").map_err(Into::into)
    }

    pub(crate) fn invoke_global_click(&self, fn_name: &str, entity: me_ecs::Entity, click_count: u32, path: &str) -> Result<(), ScriptFault> {
        let bits = entity.to_bits();
        self.budget(path, || self.context.with(|ctx| {
            let result = || {
                let globals = ctx.globals();
                let callback: Function = globals.get(fn_name)?;
                let value: Value = callback.call((This(globals), f64::from(bits as u32), f64::from((bits >> 32) as u32), f64::from(click_count)))?;
                ensure_synchronous(&ctx, value)
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }))
    }

    pub(crate) fn budget<T>(&self, path: &str, call: impl FnOnce() -> Result<T, ScriptFault>) -> Result<T, ScriptFault> {
        if let Some(debug) = &self.script.debug { debug.poll(); }
        let result = self.watchdog.run(&self.runtime, path, call);
        if let Some(debug) = &self.script.debug { debug.finish_call(); }
        result
    }

    pub fn debugger_stopped(&self) -> bool { self.watchdog.stopped() }

    pub fn execution_mode(&self) -> crate::VmExecutionMode {
        if self.script.debug.is_some() { crate::VmExecutionMode::DebugInstrumented } else { crate::VmExecutionMode::Uninstrumented }
    }

    /// Dispatch a Canvas input event with the entity halves, display value and event count.
    pub fn call_canvas_input(&self, fn_name: &str, entity: me_ecs::Entity, text: &str, count: u32) -> Result<(), ScriptError> {
        self.invoke_global_input(fn_name, entity, text, count, "mengine:legacy").map_err(Into::into)
    }

    pub(crate) fn invoke_global_input(&self, fn_name: &str, entity: me_ecs::Entity, text: &str, count: u32, path: &str) -> Result<(), ScriptFault> {
        let bits = entity.to_bits();
        self.budget(path, || self.context.with(|ctx| {
            let result = || {
                let globals = ctx.globals();
                let callback: Function = globals.get(fn_name)?;
                let value: Value = callback.call((This(globals), f64::from(bits as u32), f64::from((bits >> 32) as u32), text, f64::from(count)))?;
                ensure_synchronous(&ctx, value)
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }))
    }

    fn install_sdk_constants(&self) -> Result<(), ScriptError> {
        self.context.with(|ctx| {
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
        if required_bytes <= self.cmd_capacity {
            return Ok(());
        }
        let next_cap = required_bytes.max(64 * 1024).next_power_of_two();
        self.context.with(|ctx| {
            let ab = ArrayBuffer::new(ctx.clone(), vec![0u8; next_cap])
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            ctx.globals()
                .set("__me_cmd_ab", ab)
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            Ok::<_, ScriptError>(())
        })?;
        self.cmd_capacity = next_cap;
        Ok(())
    }

    pub(crate) fn tick_batch(&mut self, world: &mut World, dt: f32, adapter: &dyn ScriptHostAdapter, path: &str, collect_logs: impl FnOnce(&mut Invocation)) -> Result<(ScriptTickMetrics, CommitOutcome), ScriptError> {
        let t_total = Instant::now();
        let func = self.budget(path, || self.context.with(|ctx| {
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
        let cmd_capacity = self.cmd_capacity;
        let input_bytes: &[u8] = bytemuck::cast_slice(&self.packed_transforms);
        self.script.host.begin(world, adapter, None);

        let t_js = Instant::now();
        let call = self.budget(path, || self.context.with(|ctx| {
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
        }));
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
        self.budget(path, || self.context.with(|ctx| {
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
        self.eval_named(source, "mengine:legacy").map_err(Into::into)
    }

    fn reload_module(&mut self, source: &str) -> Result<(), ScriptError> {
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

        let t_js = Instant::now();
        let mut updates: Vec<(me_ecs::Entity, LocalTransform)> = Vec::with_capacity(count);
        self.budget("mengine:legacy", || self.context.with(|ctx| {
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
