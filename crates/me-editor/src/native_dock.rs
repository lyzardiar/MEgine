//! Desktop dock windows share one editor, one frame clock and one retained set of resources.
//! UI coordinates are packed into disjoint horizontal lanes. OS coordinates stay signed,
//! so a window to the left of the primary monitor is never mistaken for the main dock.
mod acquire_retry;
#[cfg(windows)]
mod drag_preview;
mod events;
mod hosts;
mod wake;

pub(crate) use acquire_retry::AcquireRetry;

pub(crate) use hosts::{Hosts, acquire_frame, cancel_acquire_retry, present_frames, resize_surface, surface_limit, surface_size, window_can_acquire};
use me_ui::UiRect;

const LANE_WIDTH: f32 = 32768.0;
const MIN_SIZE: [u32; 2] = [260, 180];

fn physical_lane(lane: u32, scale: f32) -> f32 {
    let scale = scale.clamp(0.5, 4.0);
    // Taffy rounds logical positions. Give each surface an integer logical origin.
    (LANE_WIDTH / scale).ceil() * lane as f32 * scale
}

pub(crate) fn logical_point([x, y]: [f64; 2], scale: f32) -> [f32; 2] {
    let scale = f64::from(scale.clamp(0.5, 4.0));
    [(x / scale) as f32, (y / scale) as f32]
}

pub(crate) fn logical_rect(rect: UiRect, scale: f32) -> UiRect {
    let [x, y] = logical_point([rect.x.into(), rect.y.into()], scale);
    let [width, height] = logical_point([rect.width.into(), rect.height.into()], scale);
    UiRect { x, y, width, height }
}

#[derive(Default)]
pub(crate) struct Layout {
    pub(crate) enabled: bool,
    /// Physical rectangles in the compositor's coordinate space.
    regions: Vec<(u64, UiRect)>,
    popup_owner: Option<u64>,
    /// Physical cursor in main-client coordinates, including positions outside every client.
    cursor: Option<[f32; 2]>,
    desktop_drag_preview: bool,
}

impl Layout {
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn regions(&self) -> &[(u64, UiRect)] {
        &self.regions
    }

    pub(crate) fn region(&self, wid: u64) -> Option<UiRect> {
        self.regions
            .iter()
            .find_map(|(id, rect)| (*id == wid).then_some(*rect))
    }

    pub(crate) fn logical_region(&self, wid: u64, scale: f32) -> Option<UiRect> {
        self.region(wid).map(|rect| logical_rect(rect, scale))
    }

    pub(crate) fn popup_rect(&self, scale: f32) -> Option<UiRect> {
        self.logical_region(self.popup_owner?, scale)
    }

    pub(crate) fn desktop_drag_preview(&self) -> bool { self.desktop_drag_preview }

    pub(crate) fn detach_position(&self, fallback: [f32; 2]) -> [f32; 2] {
        let [x, y] = self.cursor.unwrap_or(fallback);
        [x - 36.0, y - 12.0]
    }

    #[cfg(test)]
    pub(crate) fn test_region(&mut self, wid: u64, rect: UiRect) {
        self.enabled = true;
        self.regions.push((wid, rect));
        self.popup_owner = Some(wid);
    }
}

/// Preserve a usable title bar on any connected monitor (including negative origins).
/// Fall back near the main window when restoring a layout from a disconnected display.
fn reachable_position(
    pos: [f32; 2],
    size: [u32; 2],
    monitors: &[UiRect],
    main: [f32; 2],
) -> [i32; 2] {
    let [x, y] = pos;
    let usable = |r: &UiRect| {
        y >= r.y
            && y + 24.0 <= r.y + r.height
            && x + size[0] as f32 >= r.x + 72.0
            && x <= r.x + r.width - 72.0
    };
    if x.is_finite() && y.is_finite() && (monitors.is_empty() || monitors.iter().any(usable)) {
        return [x.round() as i32, y.round() as i32];
    }
    let mut result = [main[0] + 36.0, main[1] + 60.0];
    if let Some(r) = monitors
        .iter()
        .find(|r| r.contains(main[0], main[1]))
        .or(monitors.first())
    {
        result[0] = x.clamp(r.x, (r.x + r.width - size[0] as f32).max(r.x));
        result[1] = y.clamp(r.y, (r.y + r.height - 52.0).max(r.y));
        if !x.is_finite() {
            result[0] = r.x + 36.0;
        }
        if !y.is_finite() {
            result[1] = r.y + 60.0;
        }
    }
    result.map(|v| v.round() as i32)
}

#[cfg(test)]
mod tests;
