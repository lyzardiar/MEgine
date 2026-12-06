//! Opt-in native redraw timing for investigating low Present rates.

use std::time::{Duration, Instant};

use crate::state::EditorState;

const SLOW_FRAME: Duration = Duration::from_millis(100);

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
}

impl Timing {
    pub(super) fn start(previous_redraw_end: Option<Instant>) -> Option<Self> {
        tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::DEBUG).then(|| {
            let redraw_started = Instant::now();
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
            }
        })
    }

    pub(super) fn report(&self, redraw_end: Instant, state: &EditorState, surface_size: Option<[u32; 2]>) {
        let redraw = redraw_end.duration_since(self.redraw_started);
        if redraw + self.idle.unwrap_or_default() < SLOW_FRAME { return; }
        let ms = |duration: Duration| duration.as_secs_f64() * 1000.0;
        let between = |start: Option<Instant>, end: Option<Instant>| {
            start.zip(end).map(|(start, end)| ms(end.duration_since(start)))
        };
        tracing::debug!(target: "me_editor::slow_frame",
            viewport = ?state.viewport_tab, playing = state.is_playing, scene = ?state.active_scene_path,
            ?surface_size, view_sizes = ?self.view_sizes, presented = self.present_finished.is_some(),
            redraw_ms = ms(redraw), redraw_gap_ms = ?self.idle.map(ms),
            update_ms = ?between(Some(self.redraw_started), self.ui_started),
            ui_ms = ?between(self.ui_started, self.views_started),
            prepare_views_ms = ?between(self.views_started, self.acquire_started),
            acquire_ms = ?between(self.acquire_started, self.acquire_finished),
            render_submit_ms = ?between(self.acquire_finished, self.present_started),
            present_ms = ?between(self.present_started, self.present_finished),
            frame_tail_ms = ?between(self.present_finished, Some(redraw_end)),
            "slow editor redraw");
    }
}
