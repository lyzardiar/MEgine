//! Opt-in native redraw timing for investigating low Present rates.

use std::time::{Duration, Instant};

use me_ui::{UiTree, WidgetKind};

use crate::state::EditorState;

const SLOW_FRAME: Duration = Duration::from_millis(100);

impl crate::NativeEditorRunner {
    pub(super) fn suspend_window_timing(&mut self) {
        self.editor_state.suspend_present_timing(&mut self.last_present);
        self.last_traced_redraw_end = None;
    }
}

#[derive(Default)]
pub(super) struct TailTiming {
    frame_no: Option<u64>,
    present_interval: Option<Duration>,
    primary_presented: bool,
    floating_present_count: usize,
    record_started: Option<Instant>,
    pub(super) record_finished: Option<Instant>,
    pub(super) profile_finished: Option<Instant>,
    pub(super) paint_recycled: Option<Instant>,
    pub(super) tree_replaced: Option<Instant>,
    pub(super) prefab_finished: Option<Instant>,
    pub(super) redraw_scheduled: Option<Instant>,
}

#[derive(Default)]
struct Hud<'a> {
    main_fps: &'a str,
    game_fps: &'a str,
    cpu_frame: &'a str,
    profiler_status: &'a str,
}

pub(super) struct Timing {
    redraw_started: Instant,
    idle: Option<Duration>,
    pub(super) ui_started: Option<Instant>,
    pub(super) views_started: Option<Instant>,
    pub(super) acquire_started: Option<Instant>,
    pub(super) acquire_finished: Option<Instant>,
    pub(super) present_started: Option<Instant>,
    pub(super) present_finished: Option<Instant>,
    pub(super) view_sizes: [Option<[u32; 2]>; 3],
    pub(super) tail: TailTiming,
}

impl Timing {
    pub(super) fn start(previous_redraw_end: Option<Instant>) -> Option<Self> {
        tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::DEBUG).then(|| Self::start_at(Instant::now(), previous_redraw_end))
    }

    fn start_at(redraw_started: Instant, previous_redraw_end: Option<Instant>) -> Self {
        Self {
            redraw_started,
            idle: previous_redraw_end.map(|end| redraw_started.duration_since(end)),
            ui_started: None,
            views_started: None,
            acquire_started: None,
            acquire_finished: None,
            present_started: None,
            present_finished: None,
            view_sizes: [None; 3],
            tail: TailTiming::default(),
        }
    }

    pub(super) fn begin_present_record(&mut self, frame_no: u64, previous: Option<Instant>, primary_time: Option<Instant>, floating_present_count: usize) {
        self.tail.record_started = Some(Instant::now());
        self.tail.frame_no = Some(frame_no);
        self.tail.present_interval = primary_time.zip(previous).map(|(presented, previous)| presented.duration_since(previous));
        self.tail.primary_presented = primary_time.is_some();
        self.tail.floating_present_count = floating_present_count;
    }

    fn slow_reasons(&self, redraw_end: Instant) -> (bool, bool) {
        let redraw = redraw_end.duration_since(self.redraw_started);
        (redraw + self.idle.unwrap_or_default() >= SLOW_FRAME, self.tail.present_interval.is_some_and(|interval| interval >= SLOW_FRAME))
    }

    fn hud<'a>(&self, tree: Option<&'a UiTree>) -> Hud<'a> {
        let mut hud = Hud::default();
        let Some(tree) = tree.filter(|_| self.tail.tree_replaced.is_some() && self.present_finished.is_some()) else { return hud };
        for (_, node) in tree.iter() {
            let WidgetKind::Label { text, .. } = &node.kind else { continue };
            match node.name.as_str() {
                "StatusPerf" if self.tail.primary_presented => hud.main_fps = text,
                "GameStats::editor::value" => hud.game_fps = text,
                "ProfDetailBar::cpu_frame" => hud.cpu_frame = text,
                "ProfilerBar::status" => hud.profiler_status = text,
                _ => {}
            }
        }
        hud
    }

    pub(super) fn finish(&self, state: &EditorState, tree: Option<&UiTree>, surface_size: Option<[u32; 2]>, redraw_requested: bool) -> Option<Instant> {
        // Track synchronous diagnostics in the next gap only if another frame was requested.
        let redraw_end = Instant::now();
        let next_redraw_seed = redraw_requested.then_some(redraw_end);
        let (slow_redraw_cycle, slow_present_interval) = self.slow_reasons(redraw_end);
        if !slow_redraw_cycle && !slow_present_interval { return next_redraw_seed; }
        // UI text was built before this redraw recorded its samples.
        let hud = self.hud(tree);
        let redraw = redraw_end.duration_since(self.redraw_started);
        let tail = &self.tail;
        let ms = |duration: Duration| duration.as_secs_f64() * 1000.0;
        let between = |start: Option<Instant>, end: Option<Instant>| {
            start.zip(end).map(|(start, end)| ms(end.duration_since(start)))
        };
        tracing::debug!(target: "me_editor::slow_frame",
            viewport = ?state.viewport_tab, playing = state.is_playing, scene = ?state.active_scene_path,
            ?surface_size, view_sizes = ?self.view_sizes, presented = self.present_finished.is_some(),
            primary_presented = tail.primary_presented, floating_present_count = tail.floating_present_count,
            slow_redraw_cycle, slow_present_interval, redraw_ms = ms(redraw), redraw_gap_ms = ?self.idle.map(ms),
            update_ms = ?between(Some(self.redraw_started), self.ui_started),
            ui_ms = ?between(self.ui_started, self.views_started),
            prepare_views_ms = ?between(self.views_started, self.acquire_started),
            acquire_ms = ?between(self.acquire_started, self.acquire_finished),
            render_submit_ms = ?between(self.acquire_finished, self.present_started),
            present_ms = ?between(self.present_started, self.present_finished),
            frame_tail_ms = ?between(self.present_finished, Some(redraw_end)),
            frame_no = ?tail.frame_no, present_interval_ms = ?tail.present_interval.map(ms),
            post_present_startup_and_puffin_ms = ?between(self.present_finished, tail.record_started),
            record_present_ms = ?between(tail.record_started, tail.record_finished),
            profiler_counters_and_history_ms = ?between(tail.record_finished, tail.profile_finished),
            recycle_paint_ms = ?between(tail.profile_finished.or(tail.record_finished), tail.paint_recycled),
            replace_tree_ms = ?between(tail.paint_recycled, tail.tree_replaced),
            prefab_finish_ms = ?between(tail.tree_replaced, tail.prefab_finished),
            redraw_request_ms = ?between(tail.prefab_finished, tail.redraw_scheduled),
            ime_sync_ms = ?between(tail.redraw_scheduled, Some(redraw_end)),
            hud_main_fps = ?hud.main_fps, hud_game_fps = ?hud.game_fps,
            hud_cpu_frame = ?hud.cpu_frame, hud_profiler_status = ?hud.profiler_status,
            profiler_recording = state.profiler_recording, profiler_selected_frame_no = ?state.tools.prof_selected_frame_no,
            profiler_latest_cpu_frame_no = ?state.tools.prof_frames.back().map(|frame| frame.frame_no),
            "slow editor frame");
        next_redraw_seed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_present_has_no_interval_and_can_be_floating_only() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let mut first = Timing::start_at(start, None);
        first.present_finished = Some(start + ms(5));
        first.begin_present_record(0, Some(start), None, 2);
        assert_eq!(first.tail.present_interval, None);
        assert_eq!((first.tail.primary_presented, first.tail.floating_present_count), (false, 2));
        assert_eq!(first.slow_reasons(start + ms(99)), (false, false));
        assert_eq!(first.slow_reasons(start + ms(100)), (true, false));
    }

    #[test]
    fn idle_redraw_does_not_seed_the_next_redraw_gap() {
        let state = EditorState::default();
        let start = Instant::now();
        let timing = Timing::start_at(start, None);
        for (scheduled, expected) in [(false, (false, false)), (true, (true, false))] {
            let previous = timing.finish(&state, None, None, scheduled);
            let resumed = Instant::now() + Duration::from_millis(500);
            let timing = Timing::start_at(resumed, previous);
            assert_eq!(timing.slow_reasons(resumed + Duration::from_millis(10)), expected);
        }
    }

    #[test]
    fn hud_reads_only_labels_built_for_this_completed_redraw() {
        let start = Instant::now();
        let mut timing = Timing::start_at(start, None);
        let mut tree = UiTree::new();
        for (name, text) in [
            ("StatusPerf", "32 FPS  8.00 ms CPU"),
            ("GameStats::editor::value", "32.0 FPS · 8.00 ms CPU"),
            ("ProfDetailBar::cpu_frame", "Frame #4 · 500.00 ms (2.0 FPS)"),
            ("ProfilerBar::status", "FROZEN CPU #4 (500.00 ms) · GPU N/A"),
        ] {
            tree.spawn(name, WidgetKind::Label { text: text.into(), font_size: 11.0 }, Default::default());
        }
        timing.present_finished = Some(start);
        assert_eq!(timing.hud(Some(&tree)).cpu_frame, "");
        timing.present_finished = None;
        timing.tail.tree_replaced = Some(start);
        assert_eq!(timing.hud(Some(&tree)).cpu_frame, "");

        timing.present_finished = Some(start);
        let hud = timing.hud(Some(&tree));
        assert_eq!(hud.main_fps, "");
        assert_eq!(hud.game_fps, "32.0 FPS · 8.00 ms CPU");
        assert_eq!(hud.cpu_frame, "Frame #4 · 500.00 ms (2.0 FPS)");
        assert_eq!(hud.profiler_status, "FROZEN CPU #4 (500.00 ms) · GPU N/A");

        timing.tail.primary_presented = true;
        assert_eq!(timing.hud(Some(&tree)).main_fps, "32 FPS  8.00 ms CPU");
        assert_eq!(timing.hud(Some(&UiTree::new())).cpu_frame, "");
    }

    #[test]
    fn consecutive_frames_distinguish_previous_tail_from_current_redraw_cycle() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let mut first = Timing::start_at(start, None);
        first.present_finished = Some(start + ms(5));
        first.begin_present_record(0, None, first.present_finished, 0);
        let first_end = start + ms(120);
        assert_eq!(first.slow_reasons(first_end), (true, false));

        let mut next = Timing::start_at(start + ms(150), Some(first_end));
        next.present_finished = Some(start + ms(160));
        next.begin_present_record(1, first.present_finished, Some(start + ms(158)), 1);
        assert_eq!(next.idle, Some(ms(30)));
        assert_eq!(next.tail.present_interval, Some(ms(153)));
        assert_eq!(next.slow_reasons(start + ms(160)), (false, true));
        assert_eq!(next.slow_reasons(start + ms(220)), (true, true));
    }
}
