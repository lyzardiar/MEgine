//! MEngine v2 Layer-4 Scripting crate (`me-script`).
//!
//! Ships QuickJS-NG (`rquickjs`) with memory-safe POD ArrayBuffer block copy, 4-byte aligned
//! command ring writeback, hot-reload, and `TypeRegistry` -> `@mengine/sdk` `.d.ts` codegen.

mod canvas_controls;
mod canvas_group;
pub mod codegen;
mod debug_control;
mod debug_eval;
mod debug_hook;
mod debug_inspect;
mod debug_protocol;
mod debug_rewrite;
mod debug_watchdog;
mod diagnostics;
mod camera_follow;
mod host_api;
mod image_fill;
mod physics_3d;
mod lifecycle;
mod loader;
pub mod model;
mod runtime_api;
mod schema;
mod session;
mod sourcemap;
mod ts_strip;
pub mod vm;
mod vm_runtime;
pub mod watcher;

pub use canvas_controls::{CanvasControlCommand, CanvasControlValue, CanvasValueChange, CanvasValueEvent, MAX_SCRIPT_DROPDOWN_OPTIONS, MAX_UI_CALLBACK_DEPTH, ScriptDropdownOption};
pub use canvas_group::{CanvasGroupState, CanvasGroupWrite, take_canvas_group_layout_changed};
pub use codegen::generate_sdk_dts;
pub use debug_protocol::*;
pub use debug_rewrite::{DebugFunction, DebugModule, DebugRewrite, StatementSite, rewrite_script_module};
pub use diagnostics::{DebugResumeAction, JsStackInspector, ScriptDebugHook, ScriptFault, ScriptFaultKind, ScriptLog, ScriptLogLevel, ScriptLogOrigin, SourceLocation, StackFrameMapper};
pub use host_api::{NoScriptHostAdapter, ScriptHostAdapter};
pub use camera_follow::ScriptCameraFollowCommand;
pub use image_fill::{ScriptImageFillPatch, ScriptImageFillState};
pub use physics_3d::{ScriptPhysicsEvent3D, ScriptPhysicsEventCursor3D, ScriptPhysicsEventKind3D, ScriptRayHit3D, ScriptRayQuery3D};
pub use lifecycle::ScriptSlotStatus;
pub use loader::{CachedTsTranspileLoader, LoadedScriptModule, RawJsSourceLoader, ScriptSourceLoader};
pub use model::{ScriptComponents, ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
pub use runtime_api::{ScriptBodyMotion2D, ScriptCanvasState, ScriptFixedJoint2D, ScriptGameInput, ScriptHingeJoint2D, ScriptInputSample, ScriptRuntimeCommand};
mod joints_3d_host;
pub use joints_3d_host::{ScriptFixedJoint3D, ScriptHingeJoint3D, ScriptJoint3DCommand, ScriptJoint3DState};
pub use schema::{ScriptFieldSchema, ScriptFieldStatus, ScriptFieldType, ScriptSchema, ScriptSchemaCache, is_valid_script_field_name, query_script_schema};
pub use session::{ScriptPreflightError, ScriptSessionMode, ScriptSessionOptions, ScriptSessionStartError, begin_play_session, call_canvas_action, call_canvas_input, call_canvas_entity_click, call_canvas_entity_value, call_canvas_global_callback, call_canvas_global_input, call_canvas_global_value, dispatch_canvas_click, drain_canvas_value_events, end_play_session, preflight, sync_canvas_value_session, sync_play_session};
pub use sourcemap::{SourceMapError, SourceMapV3};
pub use vm::{QuickJsVm, ScriptError, ScriptTickMetrics, ScriptVm, TRANSFORM_CMD_STRIDE_BYTES};
pub use watcher::ScriptWatcher;

use me_app::{App, Plugin, Stage, Time};
use me_ecs::{Entity, IntoScheduleConfigs, World, bevy_ecs::schedule::SystemSet};
use session::{ScriptDiagnostics, with_host};

/// Non-Send QuickJS runtime host stored on the main simulation thread.
pub struct ScriptHost {
    // Drop persistent slot objects before their QuickJS runtime.
    pub(crate) session: Option<lifecycle::PlaySession>,
    pub vm: QuickJsVm,
    pub last_metrics: ScriptTickMetrics,
    pub enabled: bool,
    pub(crate) diagnostics: ScriptDiagnostics,
    pub(crate) mode: ScriptSessionMode,
}

impl ScriptHost {
    pub fn new() -> Result<Self, ScriptError> {
        Ok(Self {
            session: None, vm: QuickJsVm::new()?, last_metrics: ScriptTickMetrics::default(),
            enabled: false, diagnostics: ScriptDiagnostics::default(), mode: ScriptSessionMode::Editor,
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

    pub fn slot_status(&self, entity: Entity, slot_id: u32) -> Option<&ScriptSlotStatus> {
        self.session.as_ref()?.status(entity, slot_id)
    }

    pub fn drain_logs(&mut self) -> Vec<ScriptLog> { self.diagnostics.drain() }

    /// The play owner can now finish Stop and restore its authoring snapshot.
    pub fn debugger_stopped(&self) -> bool { self.vm.debugger_stopped() }

    pub fn poll_debugger(&self) -> bool {
        if let Some(debug) = &self.vm.script.debug { debug.poll(); }
        self.debugger_stopped()
    }

    /// Consume a runtime-slot fault signal for the Editor's Error Pause toggle.
    pub fn take_error_pause_request(&mut self) -> bool { std::mem::take(&mut self.diagnostics.pause_requested) }
}

/// A public ordering point for fixed-step consumers such as physics.
#[derive(SystemSet, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ScriptFixedUpdate;

#[derive(SystemSet, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ScriptPhysicsEvents;

pub fn script_fixed_update_system(world: &mut World) {
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session { session.fixed_update(world, &mut host.vm, &mut host.diagnostics); }
    });
    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.consume_edges(); }
}

fn script_physics_events_system(world: &mut World) {
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session { session.physics_events(world, &mut host.vm, &mut host.diagnostics); }
    });
}

/// Exclusive ECS system executing slot updates, then the optional legacy POD batch.
pub fn script_update_system(world: &mut World) {
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session {
            host.last_metrics = session.update(world, &mut host.vm, &mut host.diagnostics);
        } else {
            let dt = world.resource::<Time>().delta_seconds;
            match host.vm.tick_batch_transforms(world, dt) {
                Ok(metrics) => host.last_metrics = metrics,
                Err(err) => tracing::error!(error = %err, "script batch tick failed"),
            }
        }
    });
}

pub struct ScriptPlugin;

impl Plugin for ScriptPlugin {
    fn name(&self) -> &'static str { "me.script" }

    fn build(&self, app: &mut App) {
        match ScriptHost::new() {
            Ok(host) => {
                app.world.insert_non_send(host);
                app.add_systems(Stage::FixedUpdate, script_fixed_update_system.in_set(ScriptFixedUpdate).before(me_app::PhysicsFixedUpdate));
                app.add_systems(Stage::FixedUpdate, script_physics_events_system.in_set(ScriptPhysicsEvents).after(me_app::PhysicsFixedUpdate));
                app.add_systems(Stage::ScriptUpdate, script_update_system);
            }
            Err(err) => tracing::error!(error = %err, "failed to initialize QuickJsVm"),
        }
    }
}

#[cfg(test)]
mod lifecycle_tests;

#[cfg(test)]
mod debug_tests;
#[cfg(test)]
mod debug_rewrite_tests;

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
