use crate::{NativeEditorRunner, dock_host, gpu_profiler_host, menus, player_build, script_hot_reload};
use std::{sync::Arc, time::{Duration, Instant}};
use winit::{event::WindowEvent, event_loop::{ActiveEventLoop, ControlFlow}, window::Window};

fn editor_wake_deadline(previous: Option<Instant>, now: Instant, drawable: bool, game_live: bool, redraw: bool) -> Option<Instant> {
    let delay = match (drawable, game_live, redraw) {
        (true, _, true) => return None,
        (false, true, _) => Duration::from_millis(16),
        _ => Duration::from_millis(100),
    };
    let deadline = now + delay;
    // Earlier input wakeups must not move the pending timer later.
    Some(previous.map_or(deadline, |previous| previous.min(deadline)))
}

impl NativeEditorRunner {
    pub(crate) fn shutdown_editor(&mut self) {
        self.editor_state.tools.reflection_probe.shutdown();
        self.slow_log.flush(true);
        if self.editor_state.game_input.captured { self.editor_state.game_window_focus(&mut self.app, false); }
    }

    pub(crate) fn background_redraw(window: &Arc<Window>) -> impl Fn() + Send + Sync + 'static {
        let window = Arc::downgrade(window);
        move || { if let Some(window) = window.upgrade() { window.request_redraw(); } }
    }

    pub(crate) fn primary_layout_suspended(&self) -> bool {
        self.window.as_ref().is_none_or(|window| {
            let size = window.inner_size();
            size.width == 0 || size.height == 0 || window.is_minimized() == Some(true)
        })
    }

    fn primary_window_visible(&self) -> bool {
        !self.primary_occluded && self.window.as_ref().is_some_and(|window| window.is_visible() != Some(false))
    }

    pub(crate) fn workspace_drawable(&self, layout_suspended: bool) -> bool {
        self.editor_state.external_projects.active() || !layout_suspended && (self.primary_window_visible() || self.docks.has_drawable_output(&self.editor_state))
    }

    pub(crate) fn workspace_acquire_ready(&self, layout_suspended: bool) -> bool {
        if self.editor_state.external_projects.active() { return true; }
        if layout_suspended { return false; }
        if !cfg!(windows) || self.gpu.as_ref().is_none_or(|gpu| gpu.caps.backend != me_gpu::wgpu::Backend::Vulkan) {
            return self.workspace_drawable(false);
        }
        let now = Instant::now();
        self.primary_window_visible() && self.primary_acquire_retry.can_acquire(now)
            || self.docks.has_acquirable_output(&self.editor_state, now)
    }

    pub(crate) fn profiler_output_drawable(&self) -> bool {
        let state = &self.editor_state;
        !state.external_projects.active() && !self.primary_layout_suspended()
            && dock_host::panel_visible_on(state, "profiler", self.primary_window_visible(), |id| {
                !state.external_projects.routed() && self.docks.window_drawable(id)
            })
    }

    pub(crate) fn run_scheduled_wake(&mut self, event_loop: &ActiveEventLoop, play_advanced: bool) {
        self.editor_state.poll_reflection_probe_bake();
        self.editor_state.poll_lightmap_gi_bake();
        let terrain_ready = crate::sprite_importer::terrain::poll(&mut self.editor_state);
        let player_logs_ready = crate::console_panel::io::poll(&mut self.editor_state);
        if (self.editor_state.tools.reflection_probe.take_redraw() || self.editor_state.tools.lightmap_gi.take_redraw() || terrain_ready || player_logs_ready) && let Some(window) = &self.window { window.request_redraw(); }
        if let Some(window) = &self.window && crate::scene_recovery::tick(&mut self.editor_state, &mut self.app, Instant::now(), self.controls.active_drag.is_some()) { window.request_redraw(); }
        if self.wake_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            self.wake_deadline = None;
            if self.editor_state.game_live() && !self.workspace_acquire_ready(self.primary_layout_suspended()) {
                // Keep Play ticking during cooldown and avoid an extra step after a real redraw.
                if !play_advanced {
                    if let Some(gpu) = &self.gpu { gpu_profiler_host::poll_idle(&mut self.editor_state, gpu); }
                    crate::script_debug_ui::route_window_event(self, event_loop, WindowEvent::RedrawRequested, true);
                }
                return;
            }
            let rev = self.editor_state.asset_index_revision;
            let build = self.editor_state.player_build.running();
            let refresh = self.editor_state.asset_refresh.running();
            player_build::poll(&mut self.editor_state, self.window.as_deref());
            menus::creator_import::poll(&mut self.editor_state);
            self.editor_state.poll_asset_refresh(&mut self.app);
            let vcs_changed = self.editor_state.git_vcs.poll(&self.editor_state.project_root);
            script_hot_reload::poll(&mut self.editor_state, &mut self.app);
            let profile_changed = self.gpu.as_ref().is_some_and(|gpu| gpu_profiler_host::poll_idle(&mut self.editor_state, gpu));
            let render_texture_changed = !self.editor_state.external_projects.active() && self.compositor.as_mut().is_some_and(|comp| comp.canvas.poll_render_texture_index(&mut self.editor_state, Instant::now()));
            if rev != self.editor_state.asset_index_revision
                || build != self.editor_state.player_build.running()
                || refresh != self.editor_state.asset_refresh.running()
                || self.needs_continuous_redraw()
            {
                self.idle_settle_frames = 4;
            } else if !vcs_changed && !render_texture_changed && (!profile_changed || !self.profiler_output_drawable()) {
                return;
            }
            if let Some(w) = &self.window { w.request_redraw(); }
        }
    }

    pub(crate) fn schedule_editor_wake(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let layout_suspended = self.primary_layout_suspended();
        let drawable = self.workspace_drawable(layout_suspended);
        let game_live = self.editor_state.game_live();
        let play_only = game_live && !self.workspace_acquire_ready(layout_suspended);
        let redraw = drawable && (self.needs_continuous_redraw() || self.idle_settle_frames > 0);
        self.wake_deadline = editor_wake_deadline(self.wake_deadline, now, drawable && !play_only, game_live, redraw);
        let (mut retry_deadline, mut retry_redraw) = self.docks.acquire_retry_wake(now, &self.editor_state, !layout_suspended && !self.editor_state.external_projects.routed());
        if self.primary_acquire_retry.active() {
            if !layout_suspended && !self.primary_occluded && self.window.as_ref().is_some_and(|window| super::window_can_acquire(window)) {
                let (next, due) = self.primary_acquire_retry.wake(now);
                retry_deadline = retry_deadline.into_iter().chain(next).min();
                retry_redraw |= due;
            } else if let Some(surface) = &self.surface {
                super::cancel_acquire_retry(surface, &mut self.primary_acquire_retry);
            }
        }
        if retry_redraw && let Some(window) = &self.window { window.request_redraw(); }
        let background = self.editor_state.tools.reflection_probe.running() || crate::sprite_importer::terrain::running(&self.editor_state);
        let deadline = self.wake_deadline.into_iter().chain(retry_deadline).chain(background.then(|| now + Duration::from_millis(100))).min();
        event_loop.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

#[cfg(test)]
mod editor_wake_tests {
    use super::*;
    use crate::{EditorState, script_debug_ui};
    use me_app::App;

    #[test]
    fn visible_redraw_and_hidden_play_choose_distinct_wakes() {
        let now = Instant::now();
        let idle = Duration::from_millis(100);
        let play = Duration::from_millis(16);
        assert_eq!(editor_wake_deadline(None, now, true, true, true), None);
        assert_eq!(editor_wake_deadline(None, now, true, false, false), Some(now + idle));
        assert_eq!(editor_wake_deadline(None, now, false, false, true), Some(now + idle));

        let deadline = editor_wake_deadline(Some(now + idle), now, false, true, true);
        assert_eq!(deadline, Some(now + play));
        assert_eq!(editor_wake_deadline(deadline, now + Duration::from_millis(8), false, true, true), deadline);
        assert_eq!(editor_wake_deadline(deadline, now + play, true, true, true), None);
    }

    #[test]
    fn hidden_play_at_double_speed_preserves_fixed_steps() {
        let mut state = EditorState::default();
        state.is_playing = true;
        state.time_scale = 2.0;
        let mut app = App::new();
        let mut now = Instant::now();
        state.play_clock = Some(now);
        let mut fixed_steps = 0;
        for _ in 0..60 {
            now = editor_wake_deadline(None, now, false, state.game_live(), true).unwrap();
            script_debug_ui::advance_clock_frame(&mut state, &mut app, now, |_, app, dt| {
                fixed_steps += app.world.resource_mut::<me_app::Time>().advance(dt);
            });
        }
        assert_eq!(fixed_steps, 115);
        assert!((app.world.resource::<me_app::Time>().elapsed_seconds - 1.92).abs() < 0.000_01);

        state.is_paused = true;
        assert_eq!(editor_wake_deadline(None, now, false, state.game_live(), true), Some(now + Duration::from_millis(100)));
    }
}
