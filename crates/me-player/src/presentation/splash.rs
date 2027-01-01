//! Optional startup splash screen overlay for windowed desktop launches.

use me_gpu::{OrderedPrimitive, OrderedQuad};
use me_project::player_settings::SplashSettings;
use me_scene::CanvasRenderMode;
use me_ui_bridge::{CanvasOwner, CanvasScreenSpan};

/// Time-based splash screen state composited above the first frames of a windowed player.
#[derive(Clone, Debug)]
pub(crate) struct SplashOverlayState {
    background: [f32; 4],
    duration: f32,
    fade_out: f32,
    elapsed: f32,
    skipped: bool,
}

impl SplashOverlayState {
    /// Returns `None` when disabled, in headless/capture mode, or with zero total duration.
    pub(crate) fn from_settings(splash: &SplashSettings, headless_or_capture: bool) -> Option<Self> {
        if !splash.enabled || headless_or_capture { return None; }
        let clean = splash.sanitized();
        if clean.duration_seconds + clean.fade_out_seconds <= 0.0 { return None; }
        Some(Self {
            background: clean.background_color,
            duration: clean.duration_seconds,
            fade_out: clean.fade_out_seconds,
            elapsed: 0.0,
            skipped: false,
        })
    }

    /// Advances elapsed time and returns `true` while the overlay remains visible.
    pub(crate) fn tick(&mut self, dt: f32) -> bool {
        if self.skipped { return false; }
        if dt.is_finite() && dt > 0.0 { self.elapsed += dt; }
        self.elapsed < self.duration + self.fade_out
    }

    /// Dismisses the splash screen immediately (Escape, Space, or click).
    pub(crate) fn skip(&mut self) {
        self.skipped = true;
        self.elapsed = self.duration + self.fade_out;
    }

    /// Returns `1.0` during hold, linearly fades `1.0 -> 0.0` during fade-out, then `0.0`.
    pub(crate) fn overlay_alpha(&self) -> f32 {
        if self.skipped { return 0.0; }
        if self.elapsed < self.duration { return 1.0; }
        if self.fade_out <= 0.0 { return 0.0; }
        (1.0 - (self.elapsed - self.duration) / self.fade_out).clamp(0.0, 1.0)
    }

    /// Background color with its alpha channel scaled by `overlay_alpha()`.
    pub(crate) fn background_color(&self) -> [f32; 4] {
        let [r, g, b, a] = self.background;
        [r, g, b, a * self.overlay_alpha()]
    }

    /// Appends full-viewport background, emblem badge, and progress bar above Canvas draws.
    pub(crate) fn append_overlay(
        &self,
        size: [u32; 2],
        primitives: &mut Vec<OrderedPrimitive>,
        spans: &mut Vec<CanvasScreenSpan>,
        has_screen: bool,
    ) {
        let alpha = self.overlay_alpha();
        if alpha <= 0.0 || size[0] == 0 || size[1] == 0 { return; }
        let [w, h] = [size[0] as f32, size[1] as f32];
        let total = (self.duration + self.fade_out).max(f32::EPSILON);
        let progress = (self.elapsed / total).clamp(0.0, 1.0);
        let bar_w = (w * 0.28).clamp(96.0, 360.0).min(w * 0.8);
        let bar_h = 4.0f32.min(h);
        let (bar_x, bar_y) = ((w - bar_w) * 0.5, (h * 0.58).min(h - bar_h));
        let badge_size = (w.min(h) * 0.12).clamp(32.0, 96.0);
        let overlay = [
            OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, w, h], self.background_color(), 0.0, None)),
            OrderedPrimitive::Quad(OrderedQuad::solid(
                [(w - badge_size) * 0.5, (bar_y - badge_size - 24.0).max(0.0), badge_size, badge_size],
                [0.90, 0.92, 0.96, 0.18 * alpha], badge_size * 0.22, None,
            )),
            OrderedPrimitive::Quad(OrderedQuad::solid([bar_x, bar_y, bar_w, bar_h], [1.0, 1.0, 1.0, 0.16 * alpha], bar_h * 0.5, None)),
            OrderedPrimitive::Quad(OrderedQuad::solid([bar_x, bar_y, bar_w * progress.max(0.04), bar_h], [0.92, 0.94, 0.98, 0.85 * alpha], bar_h * 0.5, None)),
        ];
        if !has_screen {
            primitives.extend(overlay);
            return;
        }
        if let Some(span) = spans.iter_mut().find(|s| s.owner == CanvasOwner::Overlay && s.mode == CanvasRenderMode::ScreenSpaceOverlay) {
            if span.primitives.end != primitives.len() {
                let start = primitives.len();
                primitives.extend_from_within(span.primitives.clone());
                span.primitives = start..primitives.len();
            }
            primitives.extend(overlay);
            span.primitives.end = primitives.len();
        } else {
            let start = primitives.len();
            primitives.extend(overlay);
            spans.push(CanvasScreenSpan { owner: CanvasOwner::Overlay, mode: CanvasRenderMode::ScreenSpaceOverlay, primitives: start..primitives.len() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(enabled: bool, duration: f32, fade_out: f32) -> SplashSettings {
        SplashSettings { enabled, logo_guid: None, background_color: [0.2, 0.3, 0.4, 1.0], duration_seconds: duration, fade_out_seconds: fade_out }
    }

    #[test]
    fn splash_disabled_headless_and_zero_duration_return_none() {
        assert!(SplashOverlayState::from_settings(&settings(false, 1.0, 0.5), false).is_none());
        assert!(SplashOverlayState::from_settings(&settings(true, 1.0, 0.5), true).is_none());
        assert!(SplashOverlayState::from_settings(&settings(true, 0.0, 0.0), false).is_none());
    }

    #[test]
    fn splash_timeline_holds_fades_finishes_and_skips() {
        let mut splash = SplashOverlayState::from_settings(&settings(true, 1.0, 0.5), false).unwrap();
        assert_eq!(splash.overlay_alpha(), 1.0);
        assert_eq!(splash.background_color(), [0.2, 0.3, 0.4, 1.0]);
        assert!(splash.tick(0.5));
        assert_eq!(splash.overlay_alpha(), 1.0);
        assert!(splash.tick(0.75));
        assert!((splash.overlay_alpha() - 0.5).abs() < 1e-5);
        assert!((splash.background_color()[3] - 0.5).abs() < 1e-5);
        assert!(!splash.tick(0.25));
        assert_eq!(splash.overlay_alpha(), 0.0);
        assert_eq!(splash.background_color()[3], 0.0);
        let mut skipped = SplashOverlayState::from_settings(&settings(true, 2.0, 1.0), false).unwrap();
        skipped.skip();
        assert_eq!(skipped.overlay_alpha(), 0.0);
        assert!(!skipped.tick(0.016));
    }
}
