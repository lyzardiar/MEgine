//! MEngine v2 Layer-4 Scripting crate (`me-script`).
//!
//! Ships QuickJS-NG (`rquickjs`) with memory-safe POD ArrayBuffer block copy, 4-byte aligned
//! command ring writeback, hot-reload, and `TypeRegistry` -> `@mengine/sdk` `.d.ts` codegen.

pub mod codegen;
pub mod vm;
pub mod watcher;

pub use codegen::generate_sdk_dts;
pub use vm::{QuickJsVm, ScriptError, ScriptTickMetrics, ScriptVm, TRANSFORM_CMD_STRIDE_BYTES};
pub use watcher::ScriptWatcher;

use me_app::{App, Plugin, Stage, Time};
use me_ecs::World;

/// Non-Send QuickJS runtime host stored on the main simulation thread.
pub struct ScriptHost {
    pub vm: QuickJsVm,
    pub last_metrics: ScriptTickMetrics,
    pub enabled: bool,
}

impl ScriptHost {
    pub fn new() -> Result<Self, ScriptError> {
        Ok(Self {
            vm: QuickJsVm::new()?,
            last_metrics: ScriptTickMetrics::default(),
            enabled: false,
        })
    }

    pub fn load_module(&mut self, source: &str) -> Result<(), ScriptError> {
        self.vm.load_module(source)?;
        self.enabled = true;
        Ok(())
    }

    pub fn reload_module(&mut self, source: &str) -> Result<(), ScriptError> {
        self.vm.reload_module(source)?;
        self.enabled = true;
        Ok(())
    }
}

/// Exclusive ECS system executing the active QuickJS batch script during `Stage::ScriptUpdate`.
pub fn script_update_system(world: &mut World) {
    let dt = world.resource::<Time>().delta_seconds;
    let Some(mut host) = world.remove_non_send::<ScriptHost>() else {
        return;
    };
    if host.enabled {
        match host.vm.tick_batch_transforms(world, dt) {
            Ok(metrics) => host.last_metrics = metrics,
            Err(err) => tracing::error!(error = %err, "script batch tick failed"),
        }
    }
    world.insert_non_send(host);
}

/// Plugin installing QuickJS-NG scripting on `Stage::ScriptUpdate`.
pub struct ScriptPlugin;

impl Plugin for ScriptPlugin {
    fn name(&self) -> &'static str {
        "me.script"
    }

    fn build(&self, app: &mut App) {
        match ScriptHost::new() {
            Ok(host) => {
                app.world.insert_non_send(host);
                app.add_systems(Stage::ScriptUpdate, script_update_system);
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to initialize QuickJsVm");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_app::AppTypeRegistry;
    use me_base::Vec3;
    use me_ecs::{LocalTransform, WorldTransform};

    const BATCH_SCRIPT_V1: &str = r#"
        globalThis.onBatchUpdate = function(dt, count, inBuf, cmdBuf) {
            const inU32 = new Uint32Array(inBuf);
            const inF32 = new Float32Array(inBuf);
            const outU32 = new Uint32Array(cmdBuf);
            const outF32 = new Float32Array(cmdBuf);
            const op = ME_OP_SET_LOCAL_TRANSFORM >>> 0;
            const payloadBytes = ME_CMD_TRANSFORM_PAYLOAD_BYTES >>> 0;
            let o = 0;
            for (let i = 0; i < count; i++) {
                const b = i * 14;
                outU32[o] = op;
                outU32[o + 1] = payloadBytes;
                outU32[o + 2] = inU32[b];
                outU32[o + 3] = inU32[b + 1];
                outF32[o + 4] = inF32[b + 2] + 10.0 * dt;
                outF32[o + 5] = inF32[b + 3];
                outF32[o + 6] = inF32[b + 4];
                outF32[o + 7] = 0.0;
                outF32[o + 8] = inF32[b + 6];
                outF32[o + 9] = inF32[b + 7];
                outF32[o + 10] = inF32[b + 8];
                outF32[o + 11] = inF32[b + 9];
                outF32[o + 12] = inF32[b + 10];
                outF32[o + 13] = inF32[b + 11];
                outF32[o + 14] = inF32[b + 12];
                outF32[o + 15] = 0.0;
                o += 16;
            }
            return o * 4;
        };
    "#;

    const BATCH_SCRIPT_V2_HOT_RELOAD: &str = r#"
        globalThis.onBatchUpdate = function(dt, count, inBuf, cmdBuf) {
            const inU32 = new Uint32Array(inBuf);
            const inF32 = new Float32Array(inBuf);
            const outU32 = new Uint32Array(cmdBuf);
            const outF32 = new Float32Array(cmdBuf);
            let o = 0;
            for (let i = 0; i < count; i++) {
                const b = i * 14;
                outU32[o] = ME_OP_SET_LOCAL_TRANSFORM >>> 0;
                outU32[o + 1] = ME_CMD_TRANSFORM_PAYLOAD_BYTES >>> 0;
                outU32[o + 2] = inU32[b];
                outU32[o + 3] = inU32[b + 1];
                outF32[o + 4] = inF32[b + 2];
                outF32[o + 5] = inF32[b + 3] + 100.0 * dt;
                outF32[o + 6] = inF32[b + 4];
                outF32[o + 7] = 0.0;
                outF32[o + 8] = inF32[b + 6];
                outF32[o + 9] = inF32[b + 7];
                outF32[o + 10] = inF32[b + 8];
                outF32[o + 11] = inF32[b + 9];
                outF32[o + 12] = inF32[b + 10];
                outF32[o + 13] = inF32[b + 11];
                outF32[o + 14] = inF32[b + 12];
                outF32[o + 15] = 0.0;
                o += 16;
            }
            return o * 4;
        };
    "#;

    #[test]
    fn quickjs_pod_batch_hot_reload_and_sdk_codegen() {
        let mut app = App::new();
        app.add_plugin(ScriptPlugin);

        let entity = app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(1.0, 2.0, 3.0)),
                WorldTransform::IDENTITY,
            ))
            .id();

        app.world
            .non_send_mut::<ScriptHost>()
            .load_module(BATCH_SCRIPT_V1)
            .expect("load v1");
        app.tick(0.1);
        let t1 = app.world.get::<LocalTransform>(entity).unwrap().translation;
        assert!((t1[0] - 2.0).abs() < 1e-4, "expected x=2.0, got {t1:?}");

        // Hot-reload to v2 without resetting World state.
        app.world
            .non_send_mut::<ScriptHost>()
            .reload_module(BATCH_SCRIPT_V2_HOT_RELOAD)
            .expect("reload v2");
        app.tick(0.1);
        let t2 = app.world.get::<LocalTransform>(entity).unwrap().translation;
        assert!((t2[0] - 2.0).abs() < 1e-4);
        assert!((t2[1] - 12.0).abs() < 1e-4, "expected y=12.0, got {t2:?}");
        assert_eq!(
            app.world
                .non_send::<ScriptHost>()
                .vm
                .reload_generation(),
            1
        );

        let dts = generate_sdk_dts(&app.world.resource::<AppTypeRegistry>().0);
        assert!(dts.contains("export interface LocalTransform"));
        assert!(dts.contains("export declare const LocalTransform_LAYOUT"));
        assert!(dts.contains("export interface EntityId"));
    }
}
