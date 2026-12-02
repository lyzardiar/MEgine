//! Shared paint for the frame's Scrollbar track and handle.

use super::*;
use crate::canvas_scrollbar::CanvasScrollbarIssue;
use me_base::{Vec2, Vec3};
use me_scene::{CanvasBindingError, ScrollbarAxis, UiScrollbar};
use me_ui::TextAlignV;

const TRACK: [u8; 4] = [0x26, 0x2A, 0x31, 255];
const BORDER: [u8; 4] = [0x73, 0x80, 0x94, 255];
const HANDLE: [u8; 4] = [0xB8, 0xC2, 0xD0, 255];
const HOVER: [u8; 4] = [0xD7, 0xE2, 0xEF, 255];
const PRESS: [u8; 4] = [0xAE, 0xBB, 0xCB, 255];
const FOCUS: [u8; 4] = [0xE0, 0xF0, 0xFF, 255];
const NO_TRAVEL: [u8; 4] = [0x83, 0x90, 0xA2, 255];
const DISABLED: [u8; 4] = [0x88, 0x96, 0xA8, 255];
const DIAGNOSTIC: [u8; 4] = [0xF3, 0xC7, 0x7B, 255];

#[derive(Clone, Copy)]
pub(super) struct Appearance {
    pub track: UiRect,
    pub handle: Option<UiRect>,
    pub axis: ScrollbarAxis,
    pub state: SelectableVisualState,
    pub focused: bool,
    pub no_travel: bool,
    pub diagnostic: Option<&'static str>,
}

#[derive(Clone, Copy)]
struct Part { rect: UiRect, color: [u8; 4], radius: f32, transform: Mat4 }

impl Appearance {
    pub(super) fn from_frame(runtime: &CanvasRuntime, world: &World, node: &CanvasNode) -> Option<Self> {
        let status = runtime.frame().scrollbar_status(node.entity)?;
        if status.issue == Some(CanvasScrollbarIssue::ConflictingControl) { return None; }
        let bar = world.get::<UiScrollbar>(node.entity)?;
        let disabled = !bar.interactable || !node.effective_group.effective_interactable;
        let state = if disabled { SelectableVisualState::Disabled }
            else if status.adjustable { runtime.selectable_visual_state(world, node.entity) }
            else { SelectableVisualState::Normal };
        Some(Self { track: status.track_rect.top_down(), handle: status.handle_rect.map(|rect| rect.top_down()), axis: status.axis, state,
            focused: status.adjustable && runtime.focused_entity() == Some(node.entity), no_travel: status.handle_rect == Some(status.track_rect),
            diagnostic: status.issue.map(issue_text) })
    }

    fn parts(self, mut emit: impl FnMut(Part)) {
        let solid = |rect, color, radius| Part { rect, color, radius, transform: Mat4::IDENTITY };
        emit(solid(self.track, TRACK, 0.0));
        let disabled = self.state == SelectableVisualState::Disabled;
        let pressed = self.state == SelectableVisualState::Pressed;
        let hovered = self.state == SelectableVisualState::Hovered;
        let interactive = !disabled && !self.no_travel && self.diagnostic.is_none();
        let focused = interactive && self.focused;
        if self.diagnostic.is_none() && let Some(handle) = self.handle.filter(|rect| has_area(*rect)) {
            let color = if disabled { DISABLED } else if self.no_travel { NO_TRAVEL } else { match self.state {
                SelectableVisualState::Pressed => PRESS,
                SelectableVisualState::Hovered => HOVER,
                _ => HANDLE,
            }};
            let short = handle.width.min(handle.height);
            emit(solid(handle, color, (short * 0.25).min(3.0)));
            let [long, cross] = self.dimensions(handle);
            let cross_length = (cross * 0.45).min(10.0);
            if disabled {
                let center = self.point(handle, long * 0.5, cross * 0.5);
                let arm = (short * 0.30).min(7.0);
                let offset = Vec2::new(arm, -arm);
                let thickness = (short * 0.15).min(1.5);
                let length = 2.0 * offset.length();
                let rect = UiRect { x: -length * 0.5, y: -thickness * 0.5, width: length, height: thickness };
                let transform = Mat4::from_translation(center.extend(0.0)) * Mat4::from_rotation_z(offset.y.atan2(offset.x));
                emit(Part { transform, ..solid(rect, TRACK, 0.0) });
            } else if self.no_travel {
                let inset = (long * 0.25).min(3.0);
                let width = inset.min(1.0);
                for along in [inset, long - inset - width] {
                    emit(solid(self.cross_line(handle, along, width, cross, cross_length), TRACK, 0.0));
                }
            } else if long >= 12.0 && cross >= 12.0 {
                let strokes: &[(f32, f32)] = if pressed { &[(0.0, 2.0)] } else { &[(-2.0, 1.0), (2.0, 1.0)] };
                for &(offset, width) in strokes {
                    emit(solid(self.cross_line(handle, long * 0.5 + offset - width * 0.5, width, cross, cross_length), TRACK, 0.0));
                }
            }
        }
        for_each_outline(self.track, 1.0, false, |edge| emit(solid(edge, BORDER, 0.0)));
        if focused { for_each_outline(outset(self.track, -1.0), 2.0, false, |edge| emit(solid(edge, FOCUS, 0.0))); }
        if interactive && (pressed || hovered && !focused) {
            let inset = if focused { 3.0 } else { 1.0 };
            let color = if pressed { PRESS } else { HOVER };
            for_each_outline(outset(self.track, -inset), 1.0, false, |edge| emit(solid(edge, color, 0.0)));
        }
    }

    fn dimensions(self, rect: UiRect) -> [f32; 2] {
        match self.axis { ScrollbarAxis::Horizontal => [rect.width, rect.height], ScrollbarAxis::Vertical => [rect.height, rect.width] }
    }

    fn point(self, rect: UiRect, along: f32, across: f32) -> Vec2 {
        let offset = match self.axis { ScrollbarAxis::Horizontal => Vec2::new(along, across), ScrollbarAxis::Vertical => Vec2::new(across, along) };
        Vec2::new(rect.x, rect.y) + offset
    }

    fn cross_line(self, rect: UiRect, along: f32, width: f32, cross: f32, length: f32) -> UiRect {
        let p = self.point(rect, along, (cross - length) * 0.5);
        let [width, height] = match self.axis { ScrollbarAxis::Horizontal => [width, length], ScrollbarAxis::Vertical => [length, width] };
        UiRect { x: p.x, y: p.y, width, height }
    }

    fn label_bounds(self) -> (UiRect, Mat4) {
        let [long, cross] = self.dimensions(self.track);
        let rect = UiRect { x: 0.0, y: 0.0, width: long, height: cross };
        let transform = match self.axis {
            ScrollbarAxis::Horizontal => Mat4::from_translation(Vec3::new(self.track.x, self.track.y, 0.0)),
            ScrollbarAxis::Vertical => Mat4::from_cols(Vec3::Y.extend(0.0), Vec3::NEG_X.extend(0.0), Vec3::Z.extend(0.0), Vec3::new(self.track.x + cross, self.track.y, 0.0).extend(1.0)),
        };
        (rect, transform)
    }

    pub(super) fn append(self, node: &CanvasNode, paint: &PaintProjection<'_>, gpu: &GpuDevice, atlas: &mut GlyphAtlas, engine: &mut TextEngine,
        glyphs: &mut Vec<TextQuadInstance>, out: &mut Vec<OrderedPrimitive>,
    ) {
        let alpha = node.effective_group.effective_alpha;
        if !has_area(self.track) || alpha <= 0.0 || node.local_from_plane.is_none() { return; }
        let Some(local_to_paint) = paint.local_to_paint() else { return; };
        let source = OrderedQuadSource { entity_bits: node.entity.to_bits(), sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: None };
        let mut draw = |quad: OrderedQuad, transform| {
            if let Some(quad) = paint.transformed_quad(quad.with_debug_source(source), local_to_paint * transform) {
                out.push(OrderedPrimitive::Projected(quad).with_stencil_depth(node.stencil_depth));
            }
        };
        self.parts(|part| {
            if has_area(part.rect) { draw(OrderedQuad::solid(xywh(part.rect), with_alpha(rgba(part.color), alpha), part.radius, None), part.transform); }
        });
        let Some(reason) = self.diagnostic else { return; };
        let (rect, transform) = self.label_bounds();
        let layout = CanvasTextLayout { line_height_scale: 1.0, vertical: TextAlignV::Middle, wrap: false, pixel_perfect: node.pixel_perfect };
        let font_size = (rect.height - 4.0).min(11.0);
        let text = diagnostic_text(reason, rect, |text| if font_size >= 8.0 { engine.measure_canvas_text(text, font_size, layout, None).width } else { f32::INFINITY });
        if text == "!" {
            let color = with_alpha(rgba(DIAGNOSTIC), alpha);
            let height = rect.width.min(rect.height).min(10.0) * 0.75;
            let width = (height * 0.24).min(2.0);
            let x = (rect.width - width) * 0.5;
            let y = (rect.height - height) * 0.5;
            for bounds in [[x, y, width, height * 0.63], [x, y + height * 0.77, width, height * 0.23]] {
                draw(OrderedQuad::solid(bounds, color, 0.0, Some(xywh(rect))), transform);
            }
            return;
        }
        let run = TextRun { text, font_size, font: FontKind::Sans, color: with_alpha(rgba(DIAGNOSTIC), alpha), rect, clip: xywh(rect), align: TextAlign::Center, ellipsis: false };
        engine.emit_canvas_text(gpu, atlas, run, layout, glyphs);
        for glyph in glyphs.drain(..) { draw(OrderedQuad::glyph(glyph.bounds, glyph.uv_rect, glyph.color, Some(xywh(rect))), transform); }
    }
}

pub(super) fn replaces_image(frame: &CanvasFrame, entity: Entity) -> bool {
    frame.scrollbar_handle_owner(entity).is_some()
        || frame.scrollbar_status(entity).is_some_and(|status| status.issue != Some(CanvasScrollbarIssue::ConflictingControl))
}

fn issue_text(issue: CanvasScrollbarIssue) -> &'static str {
    use CanvasBindingError::*;
    use CanvasScrollbarIssue::*;
    match issue {
        HandleBinding(Missing(_) | Unassigned) => "! Handle missing",
        HandleBinding(InactiveHierarchy(_)) => "! Handle inactive",
        HandleBinding(_) | InvalidHandleGeometry => "! Invalid handle",
        TargetBinding(Missing(_)) => "! Target missing",
        TargetBinding(ScrollRectAxisDisabled(_)) => "! Axis disabled",
        TargetBinding(ScrollRectUnrestricted) => "! Target uses Unrestricted",
        TargetBinding(InactiveHierarchy(_) | ScrollRectDisabled) => "! Target inactive",
        TargetBinding(DifferentCanvas | CanvasMissing) => "! Different Canvas",
        TargetBinding(ScrollRectViewportInvalid) => "! Invalid viewport",
        TargetBinding(ScrollRectContentInvalid) => "! Invalid content",
        TargetBinding(ScrollbarInsideContent) => "! Inside target content",
        TargetBinding(ComponentMissing) => "! ScrollRect missing",
        TargetBinding(_) | InvalidTargetGeometry => "! Invalid target",
        InvalidTrackGeometry => "! Invalid track",
        ConflictingControl => "! Unavailable",
    }
}

fn has_area(rect: UiRect) -> bool { rect.width > 0.0 && rect.height > 0.0 && xywh(rect).into_iter().all(f32::is_finite) }

fn diagnostic_text(reason: &'static str, rect: UiRect, mut width: impl FnMut(&str) -> f32) -> &'static str {
    if rect.height < 12.0 { return "!"; }
    [reason, "! Unavailable"].into_iter().find(|text| width(text) <= rect.width - 4.0).unwrap_or("!")
}

#[cfg(test)]
mod tests;
