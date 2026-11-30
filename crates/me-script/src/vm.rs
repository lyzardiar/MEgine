//! Memory-safe QuickJS-NG (`rquickjs`) scripting VM with pre-allocated POD ArrayBuffer
//! block copy and 4-byte aligned command ring writeback.
//!
//! Zero `serde_json` dependency on the script hot path.

use me_ecs::{
    apply_pod_transform_commands, pack_pod_transforms, LocalTransform, PackedEntityTransform,
    SetPositionCommand, SetTransformCommand, World, OP_SET_LOCAL_POSITION, OP_SET_LOCAL_TRANSFORM,
};
use rquickjs::{ArrayBuffer, Context, Function, Runtime, Value};
use std::time::Instant;

/// Command record stride in bytes: 8B `PodCommandHeader` + 56B `SetTransformCommand` = 64B.
pub const TRANSFORM_CMD_STRIDE_BYTES: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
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
    _runtime: Runtime,
    context: Context,
    packed_transforms: Vec<PackedEntityTransform>,
    cmd_capacity: usize,
    reload_generation: u64,
}

impl QuickJsVm {
    pub fn new() -> Result<Self, ScriptError> {
        let runtime = Runtime::new().map_err(|e| ScriptError::Js(e.to_string()))?;
        // Generous 128 MiB limit for batch TypedArray workloads without unbounded leaks.
        runtime.set_memory_limit(128 * 1024 * 1024);
        let context = Context::full(&runtime).map_err(|e| ScriptError::Js(e.to_string()))?;

        let mut vm = Self {
            _runtime: runtime,
            context,
            packed_transforms: Vec::with_capacity(1024),
            cmd_capacity: 0,
            reload_generation: 0,
        };
        vm.install_sdk_constants()?;
        vm.ensure_command_buffer(1024 * TRANSFORM_CMD_STRIDE_BYTES)?;
        Ok(vm)
    }

    pub fn reload_generation(&self) -> u64 {
        self.reload_generation
    }

    /// Dispatch a named scene UI callback using the same entity halves as the POD bridge.
    pub fn call_canvas_click(&self, fn_name: &str, entity: me_ecs::Entity, click_count: u32) -> Result<(), ScriptError> {
        let bits = entity.to_bits();
        self.context.with(|ctx| {
            let globals = ctx.globals();
            let call = || {
                let callback: Function<'_> = globals.get(fn_name)?;
                // JS numbers represent all u32 values exactly without QuickJS's signed-int conversion.
                callback.call::<_, ()>((rquickjs::function::This(globals), f64::from(bits as u32), f64::from((bits >> 32) as u32), f64::from(click_count)))
            };
            call().map_err(|err| ScriptError::Js(format_js_error(&ctx, err)))
        })
    }

    /// Dispatch a Canvas input event with the entity halves, display value and event count.
    pub fn call_canvas_input(&self, fn_name: &str, entity: me_ecs::Entity, text: &str, count: u32) -> Result<(), ScriptError> {
        let bits = entity.to_bits();
        self.context.with(|ctx| {
            let globals = ctx.globals();
            let call = || {
                let callback: Function<'_> = globals.get(fn_name)?;
                callback.call::<_, ()>((rquickjs::function::This(globals), f64::from(bits as u32), f64::from((bits >> 32) as u32), text, f64::from(count)))
            };
            call().map_err(|err| ScriptError::Js(format_js_error(&ctx, err)))
        })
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

    fn eval_source(&self, source: &str) -> Result<(), ScriptError> {
        self.context.with(|ctx| {
            ctx.eval::<Value, _>(source)
                .map_err(|e| ScriptError::Js(format_js_error(&ctx, e)))?;
            Ok(())
        })
    }
}

fn format_js_error(ctx: &rquickjs::Ctx<'_>, err: rquickjs::Error) -> String {
    if matches!(err, rquickjs::Error::Exception) {
        let exc = ctx.catch();
        if let Some(obj) = exc.as_object()
            && let Ok(msg) = obj.get::<_, String>("message")
        {
            return msg;
        }
        return format!("JS exception: {exc:?}");
    }
    err.to_string()
}

impl ScriptVm for QuickJsVm {
    fn backend_name(&self) -> &'static str {
        "quickjs-ng"
    }

    fn load_module(&mut self, source: &str) -> Result<(), ScriptError> {
        self.eval_source(source)
    }

    fn reload_module(&mut self, source: &str) -> Result<(), ScriptError> {
        self.eval_source(source)?;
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
        let t_total = Instant::now();

        let t_pack = Instant::now();
        let count = pack_pod_transforms(world, &mut self.packed_transforms);
        let pack_us = t_pack.elapsed().as_secs_f64() * 1e6;
        if count == 0 {
            return Ok(ScriptTickMetrics {
                pack_us,
                total_us: t_total.elapsed().as_secs_f64() * 1e6,
                ..Default::default()
            });
        }

        let required_cmd_bytes = count * TRANSFORM_CMD_STRIDE_BYTES;
        self.ensure_command_buffer(required_cmd_bytes)?;

        let input_bytes: &[u8] = bytemuck::cast_slice(&self.packed_transforms);
        let cmd_capacity = self.cmd_capacity;

        let t_js = Instant::now();
        let (written, cmd_copy): (usize, Vec<u8>) = self.context.with(|ctx| {
            let globals = ctx.globals();
            let func: Function = globals
                .get("onBatchUpdate")
                .map_err(|_| ScriptError::MissingEntryPoint("onBatchUpdate"))?;
            let in_ab = ArrayBuffer::new_copy(ctx.clone(), input_bytes)
                .map_err(|e| ScriptError::Js(e.to_string()))?;
            let cmd_ab: ArrayBuffer = globals
                .get("__me_cmd_ab")
                .map_err(|e| ScriptError::Js(e.to_string()))?;

            let written_u32: u32 = func
                .call((dt, count as u32, in_ab, cmd_ab.clone()))
                .map_err(|e| ScriptError::Js(format_js_error(&ctx, e)))?;
            let written = written_u32 as usize;
            if written > cmd_capacity {
                return Err(ScriptError::InvalidCommandLength {
                    written,
                    capacity: cmd_capacity,
                });
            }
            // SAFETY: QuickJS `Context` is single-threaded and no JS code executes while
            // we copy `bytes[..written]` out of the backing buffer into an owned Rust `Vec<u8>`.
            let bytes = unsafe { cmd_ab.as_bytes() }
                .ok_or_else(|| ScriptError::Js("command ArrayBuffer detached".to_string()))?;
            Ok((written, bytes[..written].to_vec()))
        })?;
        let js_exec_us = t_js.elapsed().as_secs_f64() * 1e6;

        let t_commit = Instant::now();
        let applied = apply_pod_transform_commands(world, &cmd_copy)?;
        let commit_us = t_commit.elapsed().as_secs_f64() * 1e6;

        Ok(ScriptTickMetrics {
            entity_count: count,
            pack_us,
            js_exec_us,
            commit_us,
            total_us: t_total.elapsed().as_secs_f64() * 1e6,
            command_bytes: written,
            commands_applied: applied,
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
        self.context.with(|ctx| {
            let globals = ctx.globals();
            let func: Function = globals
                .get("onEntityUpdate")
                .map_err(|_| ScriptError::MissingEntryPoint("onEntityUpdate"))?;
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
                    .map_err(|e| ScriptError::Js(format_js_error(&ctx, e)))?;
                let mut tr = rec.transform;
                tr.translation[0] = next_x;
                let bits = (rec.entity_lo as u64) | ((rec.entity_hi as u64) << 32);
                updates.push((me_ecs::Entity::from_bits(bits), tr));
            }
            Ok::<_, ScriptError>(())
        })?;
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
