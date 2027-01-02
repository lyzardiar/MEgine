use super::{DebugAction, PausedSite, PlayRequest};
use crate::{EditorCompositor, profiler_cpu::app_stage_scope, script_hot_reload, state::EditorState};
use me_app::App;
use me_gpu::{GpuDevice, wgpu};
use me_script::{ScriptReloadGate, ScriptReloadWatch};
use std::{cell::{Cell, RefCell}, ptr, sync::Arc, time::Instant};
use winit::{event::WindowEvent, event_loop::ActiveEventLoop};

#[cfg(windows)]
mod windows;

#[derive(Clone, Copy)]
struct Callback {
    data: *mut (),
    call: unsafe fn(*mut (), &PausedSite) -> Option<DebugAction>,
}

thread_local! { static ACTIVE: Cell<Option<Callback>> = const { Cell::new(None) }; }
thread_local! { static RELOAD_WATCH: RefCell<Option<Arc<ScriptReloadWatch>>> = const { RefCell::new(None) }; }

struct Reset(Option<Callback>);
impl Drop for Reset {
    fn drop(&mut self) { ACTIVE.set(self.0); }
}

pub(crate) fn with_pause_callback<F: FnMut(&PausedSite) -> Option<DebugAction>, T>(mut callback: F, tick: impl FnOnce() -> T) -> T {
    unsafe fn invoke<F: FnMut(&PausedSite) -> Option<DebugAction>>(data: *mut (), site: &PausedSite) -> Option<DebugAction> {
        // The owning scope keeps the callback live and exclusively borrowed.
        unsafe { (&mut *data.cast::<F>())(site) }
    }
    let _reset = Reset(ACTIVE.replace(Some(Callback { data: ptr::from_mut(&mut callback).cast(), call: invoke::<F> })));
    tick()
}

pub(crate) fn route_window_event(runner: &mut crate::NativeEditorRunner, event_loop: &ActiveEventLoop, event: WindowEvent, play_wake: bool) {
    let watch = runner.editor_state.code.hot_reload.pause_watch();
    with_reload_watch(watch, || dispatch_window_event(runner, event_loop, event, play_wake));
}

fn with_reload_watch<T>(watch: Option<Arc<ScriptReloadWatch>>, dispatch: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<ScriptReloadWatch>>);
    impl Drop for Restore { fn drop(&mut self) { RELOAD_WATCH.replace(self.0.take()); } }
    let _restore = Restore(RELOAD_WATCH.replace(watch));
    dispatch()
}

fn reload_gate(gate: ScriptReloadGate) {
    RELOAD_WATCH.with_borrow(|watch| { if let Some(watch) = watch { watch.set_gate(gate); } });
}

fn dispatch_window_event(runner: &mut crate::NativeEditorRunner, event_loop: &ActiveEventLoop, event: WindowEvent, play_wake: bool) {
    #[cfg(windows)]
    if runner.editor_state.code.debugger.port().is_some()
        && let Some(window) = runner.window.clone()
        && let Some(fallback) = windows::Fallback::new(window, runner.last_tree.as_ref(), &runner.editor_state) {
        let outcome = fallback.run(|| runner.handle_window_event_with_play_wake(event_loop, event, play_wake));
        if outcome.waited || runner.editor_state.code.debugger.reload_gate() == Some(me_script::ScriptReloadGate::DebuggerPaused) {
            runner.editor_state.release_game_input();
            runner.controls.finish_gizmo_drag(&mut runner.editor_state, &mut runner.app, false);
            runner.controls.finish_transform_scrub(&mut runner.editor_state, &mut runner.app, false);
            runner.controls.active_drag = None;
            if outcome.stop { runner.editor_state.code.debugger.action = Some(DebugAction::Stop); }
            super::frame_unwound(&mut runner.editor_state, &mut runner.app);
            runner.last_frame_instant = Instant::now();
            runner.sync_game_text_window();
            if outcome.close { runner.request_close(event_loop); }
        }
        return;
    }
    runner.handle_window_event_with_play_wake(event_loop, event, play_wake);
}

pub(crate) struct NativePauseFrame<'a> {
    #[cfg(windows)]
    pub(crate) acquire_retry: &'a mut crate::native_dock::AcquireRetry,
    pub window: Option<&'a Arc<winit::window::Window>>,
    pub gpu: &'a GpuDevice,
    pub surface: &'a mut wgpu::Surface<'static>,
    pub config: &'a mut wgpu::SurfaceConfiguration,
    pub compositor: &'a mut EditorCompositor,
    pub close: &'a mut bool,
}

// The VM hook invokes this on the same thread from its 16 ms paused wait.
// Stop must be delivered to the VM interrupt path before frame_unwound restores the world.
pub(crate) fn keep_alive(site: &PausedSite) -> Option<DebugAction> {
    // No World access is possible while the callback owns the live JS stack.
    reload_gate(ScriptReloadGate::DebuggerPaused);
    let action = if let Some(callback) = ACTIVE.take() {
        let _restore = Reset(Some(callback));
        // The slot is empty during the call, so recursive dispatch cannot borrow it again.
        unsafe { (callback.call)(callback.data, site) }
    } else {
        #[cfg(windows)]
        { windows::fallback_keep_alive() }
        #[cfg(not(windows))]
        { let _ = site; None }
    };
    if matches!(action, Some(DebugAction::StepInto | DebugAction::StepOver | DebugAction::StepOut)) {
        reload_gate(ScriptReloadGate::DebuggerStep);
    }
    action
}

impl NativePauseFrame<'_> {
    pub(crate) fn advance(&mut self, state: &mut EditorState, app: &mut App, now: Instant) -> bool {
        if state.code.debugger.action == Some(DebugAction::Stop) || app.world.get_non_send::<me_script::ScriptHost>().is_some_and(me_script::ScriptHost::poll_debugger) {
            return super::frame_unwound(state, app);
        }
        script_hot_reload::poll(state, app);
        if let Some(request) = state.code.debugger.take_play_request() {
            if !state.is_playing {
                use crate::scene_ops::PlayStartup;
                state.enter_play_mode_dispatching(app, |state, app, stage| self.run(state, || match stage {
                    PlayStartup::Scripts(scripts) => me_script::begin_play_session(&mut app.world, scripts),
                    PlayStartup::AnimationEvents => {
                        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
                        Ok(())
                    }
                }));
            }
            if request == PlayRequest::Step && state.code.debugger.action != Some(DebugAction::Stop) {
                state.step_play_frame_with(app, |state, app| {
                    self.compositor.canvas.advance_scene(app, state, &mut self.compositor.scene_renderer);
                    self.run(state, || app.tick_fixed_once());
                });
            }
        } else {
            advance_clock_frame_with_edit(state, app, now, |state, app, dt| {
                if state.code.debugger.port().is_some() { self.run(state, || app.tick_with_scopes(dt, app_stage_scope)); }
                else { app.tick_with_scopes(dt, app_stage_scope); }
            }, |app| app.tick_edit_only_with_scopes(app_stage_scope));
        }
        let waited = super::frame_unwound(state, app);
        if waited { script_hot_reload::poll(state, app); }
        crate::inspector_panel::script_ui::consume_diagnostics(state, app);
        waited
    }

    pub(crate) fn run<T>(&mut self, state: &mut EditorState, tick: impl FnOnce() -> T) -> T {
        let watch = state.code.hot_reload.pause_watch();
        with_reload_watch(watch, || {
            #[cfg(windows)]
            { windows::run(self, state, tick) }
            #[cfg(not(windows))]
            { let _ = (self, state); tick() }
        })
    }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn advance_clock_frame(state: &mut EditorState, app: &mut App, now: Instant, tick: impl FnOnce(&mut EditorState, &mut App, f32)) {
    advance_clock_frame_with_edit(state, app, now, tick, App::tick_edit_only);
}

fn advance_clock_frame_with_edit(state: &mut EditorState, app: &mut App, now: Instant, tick: impl FnOnce(&mut EditorState, &mut App, f32), tick_edit: impl FnOnce(&mut App)) {
    if state.game_live() {
        if let Some(last) = state.play_clock.replace(now) {
            tick(state, app, now.duration_since(last).as_secs_f32() * state.time_scale.clamp(0.0, 4.0));
            return;
        }
    } else {
        state.play_clock = None;
    }
    tick_edit(app);
}
