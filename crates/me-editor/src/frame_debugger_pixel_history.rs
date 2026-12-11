use super::frame_debugger_actions::{Attachment, FrameDebuggerUiState, Status};
use me_gpu::GpuDevice;
use me_render::{EditorOverlayRenderer, SceneRenderer, frame_debugger::{PixelHistoryQuery, PixelHistoryReadback, PixelHistoryResult, PixelHistoryRow, PixelHistoryTarget, remap_pixel_history_texel}};
use std::cell::Cell;
use winit::keyboard::KeyCode;

pub(crate) const PICK_DRAG_DISTANCE: f32 = 3.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PixelPickGeometry {
    pub(crate) image: [f32; 4],
    pub(crate) clip: [f32; 4],
    pub(crate) size: [u32; 2],
}

impl PixelPickGeometry {
    pub(crate) fn new(image: [f32; 4], clip: [f32; 4], size: [u32; 2]) -> Option<Self> {
        let geometry = Self { image, clip, size };
        (!size.contains(&0) && geometry.visible().is_some()).then_some(geometry)
    }

    fn visible(self) -> Option<[f32; 4]> {
        let [ix, iy, iw, ih] = self.image;
        let [cx, cy, cw, ch] = self.clip;
        let [l, t, r, b] = [ix.max(cx), iy.max(cy), (ix + iw).min(cx + cw), (iy + ih).min(cy + ch)];
        (self.image.into_iter().chain(self.clip).all(f32::is_finite) && r > l && b > t).then_some([l, t, r, b])
    }

    pub(crate) fn pixel_at(self, [x, y]: [f32; 2]) -> Option<[u32; 2]> {
        let [l, t, r, b] = self.visible()?;
        (x >= l && x < r && y >= t && y < b).then(|| self.quantize([x, y]))
    }

    fn quantize(self, point: [f32; 2]) -> [u32; 2] {
        std::array::from_fn(|axis| {
            let u = (point[axis] as f64 - self.image[axis] as f64) / self.image[axis + 2] as f64;
            ((u * self.size[axis] as f64).floor() as u32).min(self.size[axis] - 1)
        })
    }

    pub(crate) fn center(self) -> Option<[u32; 2]> {
        let [l, t, r, b] = self.visible()?;
        self.pixel_at([(l + r) * 0.5, (t + b) * 0.5])
    }

    pub(crate) fn texel_rect(self, pixel: [u32; 2]) -> [f32; 4] {
        let step = [self.image[2] / self.size[0] as f32, self.image[3] / self.size[1] as f32];
        [self.image[0] + pixel[0] as f32 * step[0], self.image[1] + pixel[1] as f32 * step[1], step[0], step[1]]
    }

    pub(crate) fn exposes(self, pixel: [u32; 2]) -> bool {
        let Some([l, t, r, b]) = self.visible() else { return false };
        let [x, y, w, h] = self.texel_rect(pixel);
        x < r && x + w > l && y < b && y + h > t
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PresentedPixelPreview {
    pub(crate) capture_id: u64,
    pub(crate) step: usize,
    pub(crate) target_id: u64,
    pub(crate) geometry: PixelPickGeometry,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum PixelFocus { #[default] None, PickButton, Image, Rows }

#[derive(Default)]
pub(crate) struct PixelHistoryUi {
    pub(crate) page: bool,
    pub(crate) picking: bool,
    pub(crate) focus: PixelFocus,
    pub(crate) presented: Option<PresentedPixelPreview>,
    pub(crate) hovered: Option<[f32; 2]>,
    pub(crate) pointer_active: bool,
    keyboard: Option<[u32; 2]>,
    pub(crate) selected: Option<PixelHistoryQuery>,
    pub(crate) result: Option<PixelHistoryResult>,
    pub(crate) target_name: String,
    pub(crate) error: Option<String>,
    pending: Option<PixelHistoryReadback>,
    running: Option<PixelHistoryQuery>,
    next_request: u64,
    pub(crate) reveal_pass: Option<usize>,
    pub(crate) reveal_event: Option<usize>,
    pub(crate) focused_row: usize,
    pub(crate) expanded_row: Option<usize>,
    pub(crate) scroll: Cell<f32>,
    pub(crate) scroll_max: Cell<f32>,
    pub(crate) scroll_to_row: Cell<bool>,
}

impl PixelHistoryUi {
    pub(crate) fn reset_capture(&mut self) {
        let pending = self.pending.take();
        let next_request = self.next_request;
        *self = Self { pending, next_request, ..Self::default() };
    }

    pub(crate) fn cancel_pick(&mut self) {
        self.picking = false;
        self.keyboard = None;
        self.hovered = None;
        self.pointer_active = false;
        if self.focus == PixelFocus::Image { self.focus = PixelFocus::PickButton; }
    }

    pub(crate) fn clear_reveal(&mut self) {
        self.reveal_pass = None;
        self.reveal_event = None;
    }

    pub(crate) fn status(&self) -> &'static str {
        if self.running.is_some() && self.selected == self.running { "Reading pixel history…" }
        else { "Waiting to read pixel…" }
    }

    fn next_query(&self) -> Option<PixelHistoryQuery> {
        self.selected.filter(|query| self.pending.is_none() && Some(*query) != self.running)
    }

    fn activate(&mut self, capture_id: u64, target: PixelHistoryTarget, pixel: [u32; 2]) {
        self.cancel_pick();
        self.page = true;
        let matches = |query: &PixelHistoryQuery| query.capture_id == capture_id && query.target_id == target.id && query.pixel == pixel && query.source_size == target.size;
        if let Some(query) = self.selected.filter(matches) {
            self.focus = if self.result.as_ref().is_some_and(|result| !result.rows.is_empty() && result.query.request_id == query.request_id) { PixelFocus::Rows } else { PixelFocus::PickButton };
            return;
        }
        let in_flight = self.running.filter(|query| self.pending.is_some() && matches(query));
        self.selected = Some(in_flight.unwrap_or_else(|| {
            self.next_request += 1;
            PixelHistoryQuery { capture_id, request_id: self.next_request, target_id: target.id, pixel, source_size: target.size }
        }));
        self.target_name = target.name;
        self.result = None;
        self.error = None;
        self.focus = PixelFocus::PickButton;
        self.focused_row = 0;
        self.expanded_row = None;
        self.scroll.set(0.0);
        self.clear_reveal();
    }
}

impl FrameDebuggerUiState {
    pub(crate) fn pixel_readiness(&self) -> Result<(u64, PixelHistoryTarget), &'static str> {
        if self.status != Status::Frozen || self.options.attachment != Attachment::Color { return Err("Select a Color0 output"); }
        let attachment = self.attachment(Attachment::Color).ok_or("Color0 preview unavailable")?;
        if attachment.size.contains(&0) { return Err("Color0 preview unavailable"); }
        let session = self.session.as_ref().ok_or("Color0 preview unavailable")?;
        if self.preview.is_none() { return Err("Color0 preview unavailable"); }
        let target = session.pixel_history_target(self.selected).filter(|target| target.size == attachment.size)
            .ok_or("Cannot identify the Color0 target")?;
        let capture_id = session.capture_id().ok_or("Cannot identify the Color0 target")?;
        Ok((capture_id, target))
    }

    pub(crate) fn pixel_geometry(&self) -> Option<PixelPickGeometry> {
        let (capture_id, target) = self.pixel_readiness().ok()?;
        let presented = self.pixel_history.presented?;
        (capture_id == presented.capture_id && self.selected == presented.step && target.id == presented.target_id
            && target.size == presented.geometry.size).then_some(presented.geometry)
    }

    pub(crate) fn begin_pixel_pick(&mut self) {
        if self.pixel_history.picking { self.pixel_history.cancel_pick(); return; }
        if self.pixel_readiness().is_err() { return; }
        self.pixel_history.picking = true;
        self.pixel_history.page = false;
        self.pixel_history.focus = PixelFocus::Image;
    }

    pub(crate) fn confirm_pixel_at(&mut self, point: [f32; 2]) -> bool {
        if !self.pixel_history.picking { return false; }
        let Some(pixel) = self.pixel_geometry().and_then(|geometry| geometry.pixel_at(point)) else { return false };
        self.confirm_pixel(pixel)
    }

    fn confirm_pixel(&mut self, pixel: [u32; 2]) -> bool {
        let Ok((capture_id, target)) = self.pixel_readiness() else { return false };
        self.pixel_history.activate(capture_id, target, pixel);
        true
    }

    pub(crate) fn picked_preview_pixel(&self, geometry: PixelPickGeometry) -> Option<[u32; 2]> {
        let history = &self.pixel_history;
        if history.picking {
            if history.pointer_active { return history.hovered.and_then(|point| geometry.pixel_at(point)); }
            return self.keyboard_pixel(geometry);
        }
        let query = history.selected?;
        let (capture_id, target) = self.pixel_readiness().ok()?;
        if query.capture_id != capture_id || query.target_id != target.id { return None; }
        let pixel = remap_pixel_history_texel(query.pixel, query.source_size, geometry.size)?;
        geometry.exposes(pixel).then_some(pixel)
    }

    fn keyboard_pixel(&self, geometry: PixelPickGeometry) -> Option<[u32; 2]> {
        let history = &self.pixel_history;
        if let Some(pixel) = history.keyboard.filter(|&pixel| geometry.exposes(pixel)) { return Some(pixel); }
        let from_selected = history.selected.and_then(|query| {
            let (capture_id, target) = self.pixel_readiness().ok()?;
            if query.capture_id != capture_id || query.target_id != target.id { return None; }
            remap_pixel_history_texel(query.pixel, query.source_size, geometry.size)
        });
        from_selected.filter(|&pixel| geometry.exposes(pixel)).or_else(|| geometry.center())
    }

    pub(crate) fn accept_pixel_result(&mut self, result: PixelHistoryResult) {
        let current = self.pixel_history.selected;
        if self.status == Status::Frozen && self.session.as_ref().and_then(|session| session.capture_id()) == Some(result.query.capture_id)
            && current.is_some_and(|query| query.capture_id == result.query.capture_id && query.request_id == result.query.request_id) {
            self.pixel_history.result = Some(result);
        }
    }

    pub(crate) fn update_pixel_history(&mut self, gpu: &GpuDevice, renderer: &mut SceneRenderer, overlay: &EditorOverlayRenderer) {
        let completed = self.pixel_history.pending.as_mut().and_then(|pending| pending.poll(gpu));
        if let Some(result) = completed {
            self.pixel_history.pending = None;
            self.accept_pixel_result(result);
        }
        let history = &mut self.pixel_history;
        if self.status != Status::Frozen { return; }
        let Some(query) = history.next_query() else { return };
        let Some(session) = &self.session else { return };
        history.running = Some(query);
        match session.read_pixel_history(gpu, renderer, overlay, query) {
            Ok(mut batch) => match batch.poll(gpu) {
                Some(result) => self.accept_pixel_result(result),
                None => history.pending = Some(batch),
            },
            Err(error) => { history.error = Some(error); }
        }
    }

    pub(crate) fn pixel_row_pass(&self, row: &PixelHistoryRow) -> Option<(usize, usize, Option<usize>)> {
        let report = self.report()?;
        let pass_index = row.pass_index as usize;
        let submit = row.submit_index as usize;
        let pass = report.passes.get(pass_index).filter(|pass| pass.submit == submit)?;
        let step = (!pass.range.is_empty()).then(|| pass.range.end - 1);
        (step == row.last_event.map(|id| id as usize)).then_some((submit, pass_index, step))
    }

    pub(crate) fn jump_pixel_history(&mut self, index: usize) -> bool {
        let Some((submit, pass, step)) = self.pixel_history.result.as_ref().and_then(|result| {
            let live = self.session.as_ref().and_then(|session| session.capture_id());
            if self.status != Status::Frozen || live != Some(result.query.capture_id) { return None; }
            self.pixel_row_pass(result.rows.get(index)?)
        }) else { return false };
        if let Some(step) = step { self.set_step(step); }
        self.collapsed_submits.remove(&submit);
        if step.is_some() { self.collapsed.remove(&pass); }
        self.reveal.set(true);
        let history = &mut self.pixel_history;
        history.focus = PixelFocus::Rows;
        history.focused_row = index;
        history.expanded_row = Some(index);
        history.reveal_pass = Some(pass);
        history.reveal_event = step;
        history.scroll_to_row.set(true);
        true
    }

    pub(crate) fn pixel_key(&mut self, code: KeyCode, ctrl: bool, shift: bool, alt: bool) -> bool {
        if self.status != Status::Frozen || ctrl || alt { return false; }
        let width = self.graph.panel_width.get();
        if self.graph.view == super::frame_debugger_graph_actions::RgView::Graph
            || width < 860.0 && (self.details || self.graph.view == super::frame_debugger_graph_actions::RgView::Split) { return false; }
        let history = &mut self.pixel_history;
        if code == KeyCode::Escape && history.picking { history.cancel_pick(); return true; }
        let rows = history.page && history.result.as_ref().is_some_and(|result| !result.rows.is_empty());
        if code == KeyCode::Tab {
            history.focus = match (history.focus, rows, shift) {
                (PixelFocus::None, true, true) => PixelFocus::Rows,
                (PixelFocus::None, _, _) if history.page || history.presented.is_some() => PixelFocus::PickButton,
                (PixelFocus::PickButton, true, false) | (PixelFocus::Rows, _, true) => {
                    if shift { PixelFocus::PickButton } else { PixelFocus::Rows }
                }
                (PixelFocus::Image, _, _) => { history.cancel_pick(); PixelFocus::PickButton }
                _ => { history.focus = PixelFocus::None; return false; }
            };
            if history.focus == PixelFocus::Rows { history.scroll_to_row.set(true); }
            if history.focus == PixelFocus::PickButton { history.scroll.set(0.0); }
            return true;
        }
        let activate = matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space);
        match history.focus {
            PixelFocus::PickButton if activate => self.begin_pixel_pick(),
            PixelFocus::Image if history.picking && !shift => {
                let Some(geometry) = self.pixel_geometry() else { return activate; };
                let Some(pixel) = self.keyboard_pixel(geometry) else { return false; };
                if activate { return self.confirm_pixel(pixel); }
                let (axis, delta) = match code {
                    KeyCode::ArrowLeft => (0, -1), KeyCode::ArrowRight => (0, 1),
                    KeyCode::ArrowUp => (1, -1), KeyCode::ArrowDown => (1, 1),
                    _ => return false,
                };
                let history = &mut self.pixel_history;
                let mut next = pixel;
                next[axis] = pixel[axis].saturating_add_signed(delta).min(geometry.size[axis] - 1);
                history.hovered = None;
                history.pointer_active = false;
                history.keyboard = Some(if geometry.exposes(next) { next } else { pixel });
            }
            PixelFocus::Rows if rows => {
                let history = &mut self.pixel_history;
                let len = history.result.as_ref().map_or(0, |result| result.rows.len());
                history.focused_row = match code {
                    KeyCode::ArrowUp => history.focused_row.saturating_sub(1),
                    KeyCode::ArrowDown => (history.focused_row + 1).min(len - 1),
                    KeyCode::Home => 0,
                    KeyCode::End => len - 1,
                    KeyCode::Enter | KeyCode::NumpadEnter => { let index = history.focused_row; self.jump_pixel_history(index); return true; }
                    _ => return false,
                };
                history.scroll_to_row.set(true);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
#[path = "frame_debugger_pixel_history_tests.rs"]
mod tests;
