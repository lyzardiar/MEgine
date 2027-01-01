//! MEngine v2 Layer-4 Scripting crate (`me-script`).
//!
//! Ships QuickJS-NG (`rquickjs`) with memory-safe POD ArrayBuffer block copy, 4-byte aligned
//! command ring writeback, hot-reload, and `TypeRegistry` -> `@mengine/sdk` `.d.ts` codegen.

mod action_input;
pub use action_input::ScriptActionState;
mod anim_events;
pub use anim_events::*;
mod animator_state_3d;
pub use animator_state_3d::ScriptAnimatorState3D;
mod canvas_controls;
mod canvas_coordinates;
pub use canvas_coordinates::{CanvasLayoutRects, CanvasRaycastHit, ScriptCanvasCoordinates, ScriptCanvasLayoutSource, ScriptScrollRectBinding};
#[cfg(feature = "canvas-layout-replay")]
#[doc(hidden)]
pub mod canvas_layout_replay;
mod canvas_trigger;
pub use canvas_trigger::*;
pub mod virtual_list_api;
mod sorting_group;
mod canvas_group;
pub mod localization_api;
#[cfg(not(target_arch = "wasm32"))]
pub mod android_permission_api;
#[cfg(not(target_arch = "wasm32"))]
pub mod frame_pacing_api;
#[cfg(not(target_arch = "wasm32"))]
pub mod quality_api;
pub mod codegen;
pub const BEHAVIOUR_SDK_MODULE: &str = "@mengine/sdk";
#[cfg(not(target_arch = "wasm32"))]
mod debug_control;
#[cfg(not(target_arch = "wasm32"))]
mod debug_eval;
#[cfg(not(target_arch = "wasm32"))]
mod debug_hook;
#[cfg(not(target_arch = "wasm32"))]
mod debug_inspect;
#[cfg(not(target_arch = "wasm32"))]
mod debug_protocol;
#[cfg(not(target_arch = "wasm32"))]
mod debug_rewrite;
#[cfg(not(target_arch = "wasm32"))]
mod debug_watchdog;
mod diagnostics;
#[cfg(all(feature = "editor-extensions", not(target_arch = "wasm32")))]
pub mod editor_extension;
mod camera_follow;
mod host_api;
mod asset_reads;
pub use asset_reads::{ScriptAssetReadError, ScriptAssetSources};
#[cfg(not(target_arch = "wasm32"))]
mod hot_reload;
#[cfg(not(target_arch = "wasm32"))]
pub use hot_reload::*;
mod image_fill;
mod image_sprite;
mod material_api;
pub use material_api::{ScriptMaterialCommand, property_id_from_name};
mod ui_api;
pub use ui_api::{ScriptUiCommand, ScriptUiSnapshot};
mod physics_2d;
mod physics_3d;
#[cfg(not(target_arch = "wasm32"))]
mod joints_2d_host;
mod lifecycle;
mod mailbox;
#[cfg(not(target_arch = "wasm32"))]
mod loader;
#[cfg(target_arch = "wasm32")]
#[path = "web_source.rs"]
mod loader;
pub mod model;
mod runtime_api;
mod schema;
mod session;
mod sourcemap;
#[cfg(not(target_arch = "wasm32"))]
mod ts_strip;
#[cfg(not(target_arch = "wasm32"))]
pub mod vm;
mod vm_contract;
mod callback;
#[cfg(target_arch = "wasm32")]
mod web_vm;
#[cfg(target_arch = "wasm32")]
mod web_value;
#[cfg(target_arch = "wasm32")]
mod web_schema;
#[cfg(target_arch = "wasm32")]
pub use web_vm::{WebJsModules, WebJsVm};
pub use loader::VfsScriptSourceLoader;
#[cfg(not(target_arch = "wasm32"))]
mod vm_runtime;
#[cfg(target_arch = "wasm32")]
#[path = "web_runtime.rs"]
mod vm_runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod watcher;

pub use canvas_controls::{CanvasControlCommand, CanvasControlValue, CanvasValueChange, CanvasValueEvent, MAX_SCRIPT_DROPDOWN_OPTIONS, MAX_UI_CALLBACK_DEPTH, ScriptDropdownOption};
pub use sorting_group::{SortingGroupState, SortingGroupWrite};
pub use canvas_group::{CanvasGroupState, CanvasGroupWrite, take_canvas_group_layout_changed};
mod canvas_sibling_order;
pub use canvas_sibling_order::canvas_sibling_order_revision;
pub use codegen::{BEHAVIOUR_SDK_JS, generate_sdk_dts};
#[cfg(not(target_arch = "wasm32"))]
pub use debug_protocol::*;
#[cfg(not(target_arch = "wasm32"))]
pub use debug_rewrite::{DebugFunction, DebugModule, DebugRewrite, StatementSite, rewrite_script_module};
pub use diagnostics::{ScriptFault, ScriptFaultKind, ScriptLog, ScriptLogLevel, ScriptLogOrigin, SourceLocation, StackFrameMapper};
#[cfg(not(target_arch = "wasm32"))]
pub use diagnostics::{DebugResumeAction, JsStackInspector, ScriptDebugHook};
pub use host_api::{NoScriptHostAdapter, ScriptFixedRect, ScriptHostAdapter, ScriptOneWaySupport2D, ScriptSnapshotAccess};
pub use host_api::{PreparedScriptPrefab, ScriptEntityCreate, ScriptRuntimeComponent};
pub use camera_follow::ScriptCameraFollowCommand;
pub use image_fill::{ScriptImageFillPatch, ScriptImageFillState};
pub use image_sprite::ScriptImageSprite;
pub use physics_2d::{ScriptBoxCastHit2D, ScriptBoxCastQuery2D, ScriptCapsuleAxis2D, ScriptCapsuleCastHit2D, ScriptCapsuleCastQuery2D, ScriptColliderDistance2D, ScriptColliderDistanceRef2D, ScriptCapsuleOverlapHit2D, ScriptCapsuleOverlapQuery2D, ScriptColliderSlot2D, ScriptOverlapPointQuery2D};
pub use physics_2d::{ScriptPhysicsEvent2D, ScriptPhysicsEventCursor2D, ScriptQueryFilter2D, ScriptRayHit2D, ScriptRayQuery2D};
mod contacts_2d;
pub use contacts_2d::{ScriptContactPoint2D, ScriptContactQuery2D};
pub use physics_3d::{ScriptPhysicsEvent3D, ScriptPhysicsEventCursor3D, ScriptPhysicsEventKind3D, ScriptRayHit3D, ScriptRayQuery3D};
pub use physics_3d::{ScriptCapsuleAxis3D, ScriptCharacterMovement3D, ScriptOverlapHit3D, ScriptQueryShape3D, ScriptShapeCastHit3D, ScriptShapeQuery3D};
pub use lifecycle::ScriptSlotStatus;
pub use loader::{LoadedScriptModule, ScriptSourceLoader};
#[cfg(not(target_arch = "wasm32"))]
pub use loader::{CachedTsTranspileLoader, RawJsSourceLoader, visit_script_imports};
#[cfg(not(target_arch = "wasm32"))]
pub use loader::revision as source_revision;
pub use model::{MAX_SCRIPT_LIST_LEN, ScriptAssetItem, ScriptComponents, ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
#[cfg(feature = "navigation")]
mod navigation_api;
#[cfg(not(feature = "navigation"))]
#[path = "navigation_api_stub.rs"]
mod navigation_api;
pub use navigation_api::ScriptAgentStatus3D;
mod navigation_2d;
pub use navigation_2d::{ScriptNavPathQuery2D, ScriptNavPathResult2D, ScriptNavPathStatus2D};
mod device_input;
pub use device_input::{GamepadVibration, ScriptPointerInput, ScriptTouch, ScriptTouchGesture, ScriptTouchInput, ScriptTouchPhase};
pub use runtime_api::{ScriptAnimationRun, ScriptBodyMassProperties2D, ScriptBodyMotion2D, ScriptCanvasState, ScriptFixedJoint2D, ScriptGameInput, ScriptHingeJoint2D, ScriptInputSample, ScriptRagdollBone, ScriptRuntimeCommand};
mod scene_gizmos;
pub use scene_gizmos::{ScriptGizmoLine, ScriptSceneGizmos};
pub use runtime_api::{ScriptAudioCommand, ScriptAudioCurve, ScriptAudioGroup};
#[cfg(not(target_arch = "wasm32"))]
pub use runtime_api::{ScriptMixerEffect, ScriptVoice, ScriptVoiceAction, ScriptVoiceOcclusion, ScriptVoiceSpatial, ScriptVoiceState};
mod joints_3d_host;
pub use joints_3d_host::{ScriptFixedJoint3D, ScriptHingeJoint3D, ScriptJoint3DCommand, ScriptJoint3DState};
mod joints_3d_extended;
pub use joints_3d_extended::{
    ScriptConfigurableAxis3D, ScriptConfigurableJoint3D, ScriptDistanceJoint3D,
    ScriptJointDrive3D, ScriptJointMotion3D, ScriptJointSpringModel,
    ScriptPrismaticJoint3D, ScriptSpringJoint3D,
};
mod joints_2d_extended;
pub use joints_2d_extended::{
    ScriptDistanceJoint2D, ScriptJoint2DExtendedCommand, ScriptPrismaticJoint2D,
    ScriptSpringJoint2D,
};
pub use schema::{ScriptComponentType, ScriptFieldInspector, ScriptFieldOption, ScriptFieldSchema, ScriptFieldStatus, ScriptFieldType, ScriptSchema, is_valid_script_field_name};
#[cfg(not(target_arch = "wasm32"))]
pub use schema::{ScriptSchemaCache, query_script_schema};
mod drag_drop;
pub use drag_drop::*;
pub use session::{ScriptPreflightError, ScriptSessionMode, ScriptSessionOptions, ScriptSessionStartError, begin_play_session, call_canvas_action, call_canvas_input, call_canvas_entity_click, call_canvas_entity_value, call_canvas_global_callback, call_canvas_global_input, call_canvas_global_value, dispatch_canvas_click, drain_canvas_value_events, end_play_session, preflight, sync_canvas_value_session, sync_play_session};
pub use session::dispatch_canvas_link_click;
pub use session::{PreparedPlaySession, prepare_play_session};
pub use session::{activate_scene_entities, destroy_scene_entities};
pub use sourcemap::{SourceMapError, SourceMapV3};
#[cfg(not(target_arch = "wasm32"))]
pub use vm::QuickJsVm;
pub use vm_contract::{QuickJsMemorySample, ScriptError, ScriptTickMetrics, ScriptVm, TRANSFORM_CMD_STRIDE_BYTES};
#[cfg(not(target_arch = "wasm32"))]
pub type PlatformScriptVm = QuickJsVm;
#[cfg(target_arch = "wasm32")]
pub type PlatformScriptVm = WebJsVm;
#[cfg(not(target_arch = "wasm32"))]
pub use watcher::ScriptWatcher;

use me_app::{App, Plugin, Stage, Time};
use me_ecs::{Entity, IntoScheduleConfigs, World, bevy_ecs::schedule::SystemSet};
use session::{ScriptDiagnostics, with_host};
#[cfg(not(target_arch = "wasm32"))]
use std::{cell::Cell, time::{Duration, Instant}};

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy)]
struct CachedQuickJsMemory {
    sampled_at: Instant,
    generations: (u64, u64),
    sample: QuickJsMemorySample,
}

/// Non-Send script runtime host stored on the main simulation thread.
pub struct ScriptHost {
    // Drop persistent slot objects before their QuickJS runtime.
    pub(crate) session: Option<lifecycle::PlaySession>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) hot_reload: Option<hot_reload::PlayHotReload>,
    #[cfg(not(target_arch = "wasm32"))]
    quickjs_memory: Cell<Option<CachedQuickJsMemory>>,
    pub vm: PlatformScriptVm,
    pub last_metrics: ScriptTickMetrics,
    pub enabled: bool,
    pub(crate) diagnostics: ScriptDiagnostics,
    pub(crate) mode: ScriptSessionMode,
}

impl ScriptHost {
    pub fn new() -> Result<Self, ScriptError> {
        #[cfg(not(target_arch = "wasm32"))]
        let vm = PlatformScriptVm::lazy();
        #[cfg(target_arch = "wasm32")]
        let vm = PlatformScriptVm::new()?;
        Ok(Self {
            session: None, vm, last_metrics: ScriptTickMetrics::default(),
            #[cfg(not(target_arch = "wasm32"))]
            hot_reload: None,
            #[cfg(not(target_arch = "wasm32"))]
            quickjs_memory: Cell::new(None),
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

    /// Sample outside JS callbacks. Changes to a published generation start a new observed peak.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn sample_quickjs_memory(&self, now: Instant) -> QuickJsMemorySample {
        if !self.enabled { return QuickJsMemorySample::default(); }
        let generations = (self.vm.reload_generation(), self.hot_reload.as_ref().map_or(0, hot_reload::PlayHotReload::generation));
        let previous = self.quickjs_memory.get().filter(|entry| entry.generations == generations);
        if let Some(entry) = previous && now.saturating_duration_since(entry.sampled_at) < Duration::from_millis(250) {
            return entry.sample;
        }
        let mut sample = QuickJsMemorySample::default();
        self.vm.accumulate_memory_sample(&mut sample);
        if let Some(session) = &self.session { session.accumulate_memory_sample(&mut sample); }
        sample.peak_allocated_bytes = previous.map_or(0, |entry| entry.sample.peak_allocated_bytes).max(sample.allocated_bytes);
        self.quickjs_memory.set(Some(CachedQuickJsMemory { sampled_at: now, generations, sample }));
        sample
    }

    pub fn slot_status(&self, entity: Entity, slot_id: u32) -> Option<&ScriptSlotStatus> {
        self.session.as_ref()?.status(entity, slot_id)
    }

    /// Active slot session, live behavior instances, and started/enabled instances.
    pub fn lifecycle_counts(&self) -> (bool, usize, usize) {
        let Some(session) = &self.session else { return (false, 0, 0); };
        let (instances, running) = session.lifecycle_counts();
        (true, instances, running)
    }

    /// Read after the first scheduled step to gate Ready on deferred onStart callbacks.
    pub fn initialization_fault(&self) -> Option<&ScriptFault> {
        self.session.as_ref()?.initialization_fault()
    }

    pub fn drain_logs(&mut self) -> Vec<ScriptLog> { self.diagnostics.drain() }

    /// Consume all pending logs, keeping faults and the first one displaced by console overflow.
    pub fn drain_faults(&mut self) -> impl Iterator<Item = ScriptLog> + '_ { self.diagnostics.drain_faults() }

    /// The play owner can now finish Stop and restore its authoring snapshot.
    pub fn debugger_stopped(&self) -> bool {
        self.session.as_ref().map_or_else(|| self.vm.debugger_stopped(), |session| session.debugger_stopped(&self.vm))
    }

    pub fn poll_debugger(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(debug) = &self.vm.script.debug { debug.poll(); }
        self.debugger_stopped()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn debugger_reload_gate(&self) -> Option<ScriptReloadGate> {
        self.vm.script.debug.as_ref()?.reload_gate()
    }

    /// Consume a runtime-slot fault signal for the Editor's Error Pause toggle.
    pub fn take_error_pause_request(&mut self) -> bool { std::mem::take(&mut self.diagnostics.pause_requested) }
}

/// A public ordering point for fixed-step consumers such as physics.
#[derive(SystemSet, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ScriptFixedUpdate;

#[derive(SystemSet, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ScriptPhysicsEvents;

/// Opt in to diagnostics for successful Disable/Destroy callbacks, including read-only retirement.
#[derive(me_ecs::Resource)]
pub struct ScriptTeardownTrace;

pub fn script_fixed_update_system(world: &mut World) {
    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.begin_fixed_update(); }
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(reload) = &mut host.hot_reload { reload.fixed_boundary(world, session, &mut host.vm, &mut host.diagnostics); }
            session.fixed_update(world, &mut host.vm, &mut host.diagnostics);
        }
    });
    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.end_fixed_update(); }
}

fn script_physics_events_system(world: &mut World) {
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session { session.physics_events(world, &mut host.vm, &mut host.diagnostics); }
    });
}

/// Settle the outgoing VM's scene listeners before a successful Single replacement destroys it.
pub fn flush_scene_load_callbacks(world: &mut World) {
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session {
            session.deliver_async_loads(world, &mut host.vm, &mut host.diagnostics);
        }
    });
}

/// Exclusive ECS system executing slot updates, then the optional legacy POD batch.
pub fn script_update_system(world: &mut World) {
    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.begin_frame_update(); }
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session {
            host.last_metrics = session.update(world, &mut host.vm, &mut host.diagnostics);
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            if !host.vm.is_initialized() { return; }
            let dt = world.resource::<Time>().delta_seconds;
            match host.vm.tick_batch_transforms(world, dt) {
                Ok(metrics) => host.last_metrics = metrics,
                Err(err) => tracing::error!(error = %err, "script batch tick failed"),
            }
        }
    });
    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.end_frame_update(); }
}

pub struct ScriptPlugin;

impl Plugin for ScriptPlugin {
    fn name(&self) -> &'static str { "me.script" }

    fn build(&self, app: &mut App) {
        match ScriptHost::new() {
            Ok(host) => {
                app.world.insert_non_send(host);
                app.add_systems(Stage::FixedUpdate, script_fixed_update_system.in_set(ScriptFixedUpdate).before(me_app::PhysicsFixedUpdate));
                app.add_systems(Stage::FixedUpdate, script_physics_events_system.in_set(ScriptPhysicsEvents).after(me_app::PhysicsFixedUpdate).after(me_app::ParticleFixedUpdate2D));
                app.add_systems(Stage::ScriptUpdate, script_update_system);
            }
            Err(err) => tracing::error!(error = %err, "failed to initialize script VM"),
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod lifecycle_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod debug_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod debug_rewrite_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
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
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) mod net;
#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
mod net_tests;
mod local_storage;
mod scene_switch;
pub use scene_switch::{ActiveRuntimeScene, SceneSwitchQueue, SceneSwitchTarget};
mod async_load;
pub use async_load::{AsyncSceneLoadQueue, AsyncSceneProgressEvent, AsyncSceneRequest};
mod render_texture;
pub use render_texture::{RenderTextureIdentifier, RenderTextureResizes, RenderTextureSizes};
mod wave12_api;
pub use wave12_api::{ScriptBehaviorAction, ScriptBlackboardValue, ScriptPerceivedTarget, ScriptVehicleInput, ScriptVehicleTelemetry};
mod wave13_api;
pub use wave13_api::{ScriptDlcMountInfo, ScriptNetPropValue, ScriptNetRpc, ScriptNetStatus};
