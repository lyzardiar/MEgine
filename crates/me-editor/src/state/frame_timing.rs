use std::fmt::Write;
use std::time::{Duration, Instant};
use super::EditorState;

#[derive(Default)]
pub(super) struct StatusLabel {
    updated_at: Option<Instant>,
    label: String,
    fps_len: usize,
}

impl EditorState {
    pub(crate) fn defer_profiler_start(&mut self) {
        self.profiler_recording = false;
        self.profiler_start_pending = true;
    }

    pub(crate) fn start_pending_profiler(&mut self, drawable: bool) {
        if drawable && std::mem::take(&mut self.profiler_start_pending) { self.profiler_recording = true; }
    }

    pub(crate) fn with_frame_status_label(&self, now: Instant, draw: impl FnOnce(Option<&str>)) {
        self.with_cached_frame_status(now, |status| draw(status.map(|status| status.label.as_str())));
    }

    pub(crate) fn with_editor_fps_label(&self, now: Instant, draw: impl FnOnce(Option<&str>)) {
        self.with_cached_frame_status(now, |status| draw(status.map(|status| &status.label[..status.fps_len])));
    }

    fn with_cached_frame_status(&self, now: Instant, draw: impl FnOnce(Option<&StatusLabel>)) {
        if self.fps_ewma <= 0.0 || self.primary_fps_stale || self.script_debug.paused.is_some() { return draw(None); }
        let mut cache = self.frame_status_label.borrow_mut();
        if cache.updated_at.is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_millis(250)) {
            cache.updated_at = Some(now);
            cache.label.clear();
            let precision = if self.fps_ewma < 1.0 { 2 } else { 0 };
            let _ = write!(cache.label, "{:.*} FPS", precision, self.fps_ewma);
            cache.fps_len = cache.label.len();
            let _ = write!(cache.label, "  {:.2} ms CPU", self.render_cpu_ms);
        }
        draw(Some(&cache));
    }

    pub(crate) fn suspend_present_timing(&mut self, last: &mut Option<Instant>) {
        *last = None;
        self.fps_ewma = 0.0;
        self.primary_fps_stale = false;
        self.render_cpu_ms = 0.0;
        self.frame_status_label.get_mut().updated_at = None;
    }

    pub(crate) fn record_primary_present_miss(&mut self, last: Option<Instant>, now: Instant) {
        if self.primary_fps_stale || self.fps_ewma <= 0.0 { return; }
        // Allow at least two recent frame intervals before hiding the rate during retries.
        let grace_secs = (2.0 / self.fps_ewma).max(1.0);
        self.primary_fps_stale = last.is_some_and(|prev| now.saturating_duration_since(prev).as_secs_f32() >= grace_secs);
    }

    #[cfg(test)]
    pub(crate) fn profiler_needs_redraw(&self) -> bool {
        self.profiler_recording && !self.external_projects.active() && crate::dock_host::panel_visible(self, "profiler")
    }

    pub(crate) fn presented_profiler_page(&self, primary: bool, floating: impl Fn(u64) -> bool) -> &'static str {
        if !crate::dock_host::panel_visible_on(self, "profiler", primary, floating) { "none" }
        else if self.audio.profiler_open { "audio" }
        else if self.tools.gpu_profiler.gpu_tab { "gpu" }
        else { "cpu" }
    }

    pub(crate) fn record_present(&mut self, last: &mut Option<Instant>, presented: Instant, cpu_to_submit: Duration, acquire: Duration, primary_presented: bool) -> (f32, f32) {
        let cpu_ms = cpu_to_submit.saturating_sub(acquire).as_secs_f32() * 1000.0;
        let interval_ms = if primary_presented {
            // Keep failed acquire attempts in the interval while the primary window is active.
            if last.is_none() { self.suspend_present_timing(last); }
            let interval_ms = last.replace(presented).map_or(0.0, |prev| presented.saturating_duration_since(prev).as_secs_f32() * 1000.0);
            self.record_frame_timing(cpu_ms, interval_ms);
            if self.primary_fps_stale {
                self.primary_fps_stale = false;
                self.frame_status_label.get_mut().updated_at = None;
            }
            interval_ms
        } else {
            self.record_primary_present_miss(*last, presented);
            self.record_cpu_sample(cpu_ms);
            0.0
        };
        (interval_ms, cpu_ms)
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
    fn presented_page_tracks_the_output_and_audio_overrides_the_last_tab() {
        let mut state = EditorState::default();
        state.open_dock_panel("profiler", "Profiler", &["project", "console"]);
        assert_eq!(state.presented_profiler_page(true, |_| false), "cpu");
        state.tools.gpu_profiler.gpu_tab = true;
        assert_eq!(state.presented_profiler_page(true, |_| false), "gpu");
        state.audio.profiler_open = true;
        assert_eq!(state.presented_profiler_page(true, |_| false), "audio");
        assert_eq!(state.presented_profiler_page(false, |_| true), "none");
        let (path, index) = state.dock.tab_location("profiler").unwrap();
        let wid = state.dock.float_existing_tab(&path, index, [10.0; 2], [500.0; 2]).unwrap();
        state.native_docks.enabled = true;
        assert_eq!(state.presented_profiler_page(true, |_| false), "none");
        assert_eq!(state.presented_profiler_page(false, |id| id == wid.0), "audio");
    }

    #[test]
    fn native_profiler_starts_for_visible_main_and_floating_layouts() {
        for floating in [false, true] {
            let mut state = EditorState::default();
            state.open_dock_panel("profiler", "Profiler", &["project", "console"]);
            let wid = if floating {
                let (path, index) = state.dock.tab_location("profiler").unwrap();
                state.native_docks.enabled = true;
                Some(state.dock.float_existing_tab(&path, index, [10.0; 2], [500.0; 2]).unwrap().0)
            } else { None };
            state.defer_profiler_start();
            let visible = |state: &EditorState, shown| crate::dock_host::panel_visible_on(state, "profiler", !floating && shown, |id| shown && Some(id) == wid);
            for shown in [false, true] {
                let drawable = visible(&state, shown);
                assert_eq!(drawable, shown);
                state.start_pending_profiler(drawable);
                assert_eq!(state.profiler_recording, shown);
                assert_eq!(state.profiler_start_pending, !shown);
            }

            if let Some(wid) = wid {
                state.tools.prof_frames.push_back(crate::tool_state::ProfilerFrameSample::new(3, Default::default(), Default::default()));
                assert!(crate::gpu_profiler_ui::command("ProfGpuBar_3", &mut state));
                assert!(state.dock.redock_native_window(wid));
                assert!(state.dock.floating.is_empty());
                let drawable = crate::dock_host::panel_visible_on(&state, "profiler", true, |_| false);
                assert!(drawable);
                state.start_pending_profiler(drawable);
                assert_eq!(state.tools.prof_selected_frame_no, Some(3));
            } else {
                assert!(crate::gpu_profiler_ui::command("ProfRecordBtn", &mut state));
                state.start_pending_profiler(true);
            }
            assert!(!state.profiler_recording && !state.profiler_start_pending);
        }
    }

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

        let (path, index) = state.dock.tab_location("profiler").unwrap();
        let wid = state.dock.float_existing_tab(&path, index, [10.0; 2], [500.0; 2]).unwrap();
        state.dock.maximized = Some(me_ui::DockTab::new("scene_view", "Scene", true));
        assert!(state.profiler_needs_redraw());
        assert!(!crate::dock_host::panel_visible_on(&state, "profiler", false, |_| true));
        state.native_docks.enabled = true;
        assert!(!state.profiler_needs_redraw());
        assert!(crate::dock_host::panel_visible_on(&state, "profiler", false, |id| id == wid.0));
        state.native_docks.test_region(wid.0, me_ui::UiRect { x: 10.0, y: 10.0, width: 500.0, height: 500.0 });
        assert!(state.profiler_needs_redraw());
        assert!(!crate::dock_host::panel_visible_on(&state, "profiler", true, |_| false));
    }

    #[test]
    fn present_intervals_keep_failed_attempts_and_exclude_idle_time() {
        let mut state = EditorState::default();
        state.profiler_recording = true;
        let mut last = None;
        let start = Instant::now();
        let ms = Duration::from_millis;
        state.record_present(&mut last, start, ms(701), ms(640), true);
        assert_eq!(state.fps_ewma, 0.0);
        // A floating window can present while the primary swapchain retries.
        state.record_present(&mut last, start + ms(250), ms(20), ms(12), false);
        assert_eq!((last, state.fps_ewma), (Some(start), 0.0));
        state.record_present(&mut last, start + ms(500), ms(20), ms(12), true);
        assert_eq!((state.fps_ewma, state.render_cpu_ms), (2.0, 8.0));

        state.suspend_present_timing(&mut last);
        assert_eq!((last, state.fps_ewma, state.frame_ms_history.len()), (None, 0.0, 3));
        state.record_present(&mut last, start + ms(60_500), ms(9), ms(1), false);
        assert_eq!(last, None);
        state.record_present(&mut last, start + ms(60_520), ms(10), ms(2), true);
        assert_eq!(state.fps_ewma, 0.0);
        state.record_present(&mut last, start + ms(60_540), ms(10), ms(2), true);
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
        state.record_present(&mut last, start, ms(11), ms(0), true);
        state.record_present(&mut last, start + ms(50), ms(11), ms(0), true);
        assert_eq!(label(&state, start + ms(50)).as_deref(), Some("20 FPS  11.00 ms CPU"));
        state.record_frame_timing(11.0, 10.0);
        state.with_editor_fps_label(start + ms(52), |fps| assert_eq!(fps, Some("20 FPS")));

        state.script_debug.paused = Some(crate::script_debug_ui::PausedSite {
            location: me_script::SourceLocation { script_path: "assets/DebugMover.ts".into(), line: 21, col: 25 },
            function: "onUpdate".into(), reason: "Breakpoint", entity: None,
        });
        assert_eq!(label(&state, start + ms(55)), None);
        state.with_editor_fps_label(start + ms(55), |fps| assert!(fps.is_none()));
        state.script_debug.paused = None;
        state.suspend_present_timing(&mut last);
        assert_eq!(label(&state, start + ms(60)), None);
        state.record_present(&mut last, start + ms(100), ms(90), ms(5), true);
        assert_eq!(label(&state, start + ms(100)), None);
        state.record_present(&mut last, start + ms(110), ms(3), ms(1), true);
        state.with_editor_fps_label(start + ms(110), |fps| assert_eq!(fps, Some("100 FPS")));
        assert_eq!(label(&state, start + ms(110)).as_deref(), Some("100 FPS  2.00 ms CPU"));
    }

    #[test]
    fn fps_labels_tolerate_short_misses_and_refresh_after_a_stall() {
        let mut state = EditorState::default();
        state.profiler_recording = true;
        let mut last = None;
        let start = Instant::now();
        let ms = Duration::from_millis;
        state.record_present(&mut last, start, ms(11), ms(0), true);
        state.record_present(&mut last, start + ms(50), ms(11), ms(0), true);
        state.record_present(&mut last, start + ms(100), ms(11), ms(0), false);
        state.with_editor_fps_label(start + ms(100), |fps| assert_eq!(fps, Some("20 FPS")));
        state.with_frame_status_label(start + ms(1000), |label| assert_eq!(label, Some("20 FPS  11.00 ms CPU")));

        state.record_present(&mut last, start + ms(1050), ms(11), ms(0), false);
        state.with_frame_status_label(start + ms(1050), |label| assert!(label.is_none()));
        state.with_editor_fps_label(start + ms(1050), |fps| assert!(fps.is_none()));
        assert_eq!((last, state.fps_ewma, state.frame_ms_history.len()), (Some(start + ms(50)), 20.0, 4));

        state.record_present(&mut last, start + ms(1100), ms(11), ms(0), true);
        assert!((state.fps_ewma - 1000.0 / 170.0).abs() < 0.001);
        state.with_editor_fps_label(start + ms(1100), |fps| assert_eq!(fps, Some("6 FPS")));
    }

    #[test]
    fn fps_labels_keep_real_one_and_two_fps_during_surface_retries() {
        let ms = Duration::from_millis;
        for (interval, label) in [(ms(1000), "1 FPS"), (ms(500), "2 FPS")] {
            let mut state = EditorState::default();
            let mut last = None;
            let start = Instant::now();
            state.record_present(&mut last, start, ms(11), ms(0), true);
            state.record_present(&mut last, start + interval, ms(11), ms(0), true);

            let retry = start + interval * 3 - ms(1);
            state.record_primary_present_miss(last, retry);
            state.with_editor_fps_label(retry, |fps| assert_eq!(fps, Some(label)));
            let recovered = retry + ms(1);
            state.record_present(&mut last, recovered, ms(11), ms(0), true);
            state.with_editor_fps_label(recovered + ms(250), |fps| assert!(fps.is_some()));
        }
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
