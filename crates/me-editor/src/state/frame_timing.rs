use std::fmt::Write;
use std::time::{Duration, Instant};
use super::EditorState;

#[derive(Default)]
pub(super) struct StatusLabel {
    updated_at: Option<Instant>,
    label: String,
}

impl EditorState {
    pub(crate) fn with_frame_status_label(&self, now: Instant, draw: impl FnOnce(Option<&str>)) {
        if self.fps_ewma <= 0.0 || self.script_debug.paused.is_some() { return draw(None); }
        let mut cache = self.frame_status_label.borrow_mut();
        if cache.updated_at.is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_millis(250)) {
            cache.updated_at = Some(now);
            cache.label.clear();
            let precision = if self.fps_ewma < 1.0 { 2 } else { 0 };
            let _ = write!(cache.label, "{:.*} FPS  {:.2} ms CPU", precision, self.fps_ewma, self.render_cpu_ms);
        }
        draw(Some(&cache.label));
    }

    pub(crate) fn suspend_present_timing(&mut self, last: &mut Option<Instant>) {
        *last = None;
        self.fps_ewma = 0.0;
        self.render_cpu_ms = 0.0;
        self.frame_status_label.get_mut().updated_at = None;
    }

    pub(crate) fn profiler_needs_redraw(&self) -> bool {
        self.profiler_recording && !self.external_projects.active() && crate::dock_host::panel_visible(self, "profiler")
    }

    pub(crate) fn record_present(&mut self, last: &mut Option<Instant>, presented: Instant, cpu_to_submit: Duration, acquire: Duration, primary_presented: bool, floating_present_count: usize) {
        let cpu_ms = cpu_to_submit.saturating_sub(acquire).as_secs_f32() * 1000.0;
        let interval_ms = if primary_presented {
            // Keep failed acquire attempts in the interval while the primary window is active.
            if last.is_none() { self.suspend_present_timing(last); }
            let interval_ms = last.replace(presented).map_or(0.0, |prev| presented.saturating_duration_since(prev).as_secs_f32() * 1000.0);
            self.record_frame_timing(cpu_ms, interval_ms);
            interval_ms
        } else {
            self.record_cpu_sample(cpu_ms);
            0.0
        };
        tracing::trace!(target: "me_editor::slow_frame", frame_no = self.tools.prof_frame_counter, interval_ms, cpu_ms,
            acquire_ms = acquire.as_secs_f32() * 1000.0, fps = self.fps_ewma, recording = self.profiler_recording,
            visible = crate::dock_host::panel_visible(self, "profiler"), gpu_tab = self.tools.gpu_profiler.gpu_tab,
            primary_presented, floating_present_count, "editor present");
    }

    pub fn record_frame_timing(&mut self, cpu_ms: f32, frame_dt_ms: f32) {
        if !cpu_ms.is_finite() || cpu_ms < 0.0 { return; }
        self.render_cpu_ms = if self.fps_ewma == 0.0 { cpu_ms } else { self.render_cpu_ms * 0.85 + cpu_ms * 0.15 };
        self.record_cpu_sample(cpu_ms);
        if frame_dt_ms.is_finite() && frame_dt_ms > 0.05 {
            // Smooth durations so a slow frame contributes its full time to the displayed rate.
            let ms = if self.fps_ewma > 0.0 { 1000.0 / self.fps_ewma * 0.88 + frame_dt_ms * 0.12 } else { frame_dt_ms };
            self.fps_ewma = 1000.0 / ms;
        }
    }

    fn record_cpu_sample(&mut self, cpu_ms: f32) {
        self.last_frame_ms = cpu_ms;
        if self.profiler_recording {
            if self.frame_ms_history.len() >= 60 { self.frame_ms_history.pop_front(); }
            self.frame_ms_history.push_back(cpu_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiler_redraw_requires_visible_recording_tab() {
        let mut state = EditorState::default();
        state.open_dock_panel("profiler", "Profiler", &["project", "console"]);
        state.profiler_recording = true;
        assert!(state.profiler_needs_redraw());
        state.profiler_recording = false;
        assert!(!state.profiler_needs_redraw());
        state.open_dock_panel("project", "Project", &["profiler", "console"]);
        state.profiler_recording = true;
        assert!(state.dock.is_tab_present("profiler"));
        assert!(!state.profiler_needs_redraw());

        let wid = state.dock.detach_to_floating(me_ui::DockTab::new("profiler", "Profiler", true), [10.0; 2], [500.0; 2]);
        state.dock.maximized = Some(me_ui::DockTab::new("scene_view", "Scene", true));
        assert!(state.profiler_needs_redraw());
        state.native_docks.enabled = true;
        assert!(!state.profiler_needs_redraw());
        state.native_docks.test_region(wid.0, me_ui::UiRect { x: 10.0, y: 10.0, width: 500.0, height: 500.0 });
        assert!(state.profiler_needs_redraw());
    }

    #[test]
    fn present_intervals_keep_failed_attempts_and_exclude_idle_time() {
        let mut state = EditorState::default();
        state.profiler_recording = true;
        let mut last = None;
        let start = Instant::now();
        let ms = Duration::from_millis;
        state.record_present(&mut last, start, ms(701), ms(640), true, 0);
        assert_eq!(state.fps_ewma, 0.0);
        // A floating window can present while the primary swapchain retries.
        state.record_present(&mut last, start + ms(250), ms(20), ms(12), false, 1);
        assert_eq!((last, state.fps_ewma), (Some(start), 0.0));
        state.record_present(&mut last, start + ms(500), ms(20), ms(12), true, 0);
        assert_eq!((state.fps_ewma, state.render_cpu_ms), (2.0, 8.0));

        state.suspend_present_timing(&mut last);
        assert_eq!((last, state.fps_ewma, state.frame_ms_history.len()), (None, 0.0, 3));
        state.record_present(&mut last, start + ms(60_500), ms(9), ms(1), false, 2);
        assert_eq!(last, None);
        state.record_present(&mut last, start + ms(60_520), ms(10), ms(2), true, 0);
        assert_eq!(state.fps_ewma, 0.0);
        state.record_present(&mut last, start + ms(60_540), ms(10), ms(2), true, 0);
        assert_eq!((state.fps_ewma, state.render_cpu_ms, state.last_frame_ms), (50.0, 8.0, 8.0));
    }

    #[test]
    fn status_label_clears_and_reseeds_inside_the_cache_window() {
        let mut state = EditorState::default();
        let mut last = None;
        let start = Instant::now();
        let ms = Duration::from_millis;
        let label = |state: &EditorState, now| {
            let mut text = None;
            state.with_frame_status_label(now, |label| text = label.map(str::to_owned));
            text
        };
        assert_eq!(label(&state, start), None);
        state.record_present(&mut last, start, ms(11), ms(0), true, 0);
        state.record_present(&mut last, start + ms(50), ms(11), ms(0), true, 0);
        assert_eq!(label(&state, start + ms(50)).as_deref(), Some("20 FPS  11.00 ms CPU"));

        state.script_debug.paused = Some(crate::script_debug_ui::PausedSite {
            location: me_script::SourceLocation { script_path: "assets/DebugMover.ts".into(), line: 21, col: 25 },
            function: "onUpdate".into(), reason: "Breakpoint", entity: None,
        });
        assert_eq!(label(&state, start + ms(55)), None);
        state.script_debug.paused = None;
        state.suspend_present_timing(&mut last);
        assert_eq!(label(&state, start + ms(60)), None);
        state.record_present(&mut last, start + ms(100), ms(90), ms(5), true, 0);
        assert_eq!(label(&state, start + ms(100)), None);
        state.record_present(&mut last, start + ms(110), ms(3), ms(1), true, 0);
        assert_eq!(label(&state, start + ms(110)).as_deref(), Some("100 FPS  2.00 ms CPU"));
    }

    #[test]
    fn frame_timing_seeds_from_actual_frame_and_keeps_slow_samples() {
        let mut state = EditorState::default();
        state.profiler_recording = true;
        state.record_frame_timing(655.0, 0.0);
        state.record_frame_timing(24.0, 50.0);
        assert_eq!((state.fps_ewma, state.render_cpu_ms), (20.0, 24.0));
        state.record_frame_timing(24.0, 0.0);
        state.record_frame_timing(24.0, f32::INFINITY);
        state.record_frame_timing(f32::NAN, 1.0);
        assert_eq!((state.fps_ewma, state.frame_ms_history.len()), (20.0, 4));
        state.record_frame_timing(24.0, 500.0);
        assert!((state.fps_ewma - 1000.0 / 104.0).abs() < 0.001);
        state.profiler_recording = false;
        for _ in 0..120 { state.record_frame_timing(24.0, 625.0); }
        assert!((state.fps_ewma - 1.6).abs() < 0.001);
        assert_eq!(state.frame_ms_history.len(), 5);
    }
}
