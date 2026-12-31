//! Schedule a redraw at the requested time without polling a suspended window.

use std::time::{Duration, Instant};
use winit::{event_loop::{ActiveEventLoop, ControlFlow}, window::Window};

#[derive(Default)]
pub struct RedrawPacer(Option<Instant>);

impl RedrawPacer {
    pub fn can_draw(&self, now: Instant) -> bool { self.0.is_none_or(|deadline| now >= deadline) }

    pub fn next(&mut self, events: &ActiveEventLoop, window: &Window, frame_start: Instant, period: Option<Duration>) {
        if let Some(deadline) = period.map(|period| frame_start + period).filter(|deadline| *deadline > Instant::now()) {
            self.0 = Some(deadline);
            events.set_control_flow(ControlFlow::WaitUntil(deadline));
        } else {
            self.reset(events);
            window.request_redraw();
        }
    }

    pub fn wake(&mut self, events: &ActiveEventLoop, window: Option<&Window>) {
        if self.0.is_some_and(|deadline| Instant::now() >= deadline) {
            self.reset(events);
            if let Some(window) = window { window.request_redraw(); }
        }
    }

    pub fn reset(&mut self, events: &ActiveEventLoop) {
        if self.0.take().is_some() { events.set_control_flow(ControlFlow::Wait); }
    }
}
