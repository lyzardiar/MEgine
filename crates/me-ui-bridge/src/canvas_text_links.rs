//! Shared Canvas text geometry, pointer identity and click dispatch.

use crate::{CanvasFrame, CanvasLocalPoint, CanvasReceiver};
use crate::canvas_font::CanvasTextGeometry;
use bevy_ecs::prelude::*;
use me_ecs::{ParentEntity, SceneActive};
use me_render::sprite_assets::SpriteReference;
use me_scene::{SceneName, TextLinkClickBinding, UiText, UiTextAlignH, UiTextLinks};
use me_ui::{CachedLayout, CanvasTextStyle, CanvasVisibleAtomKind, CanvasVisibleText, FontKind, LinkHitSegment, ParsedRichText, RichTextDiagnostic, TextAlign, TextRun, UiRect, hit_link, link_hit_segments, rect_layout::{contains_pixel, intersect_rect}};
use std::{collections::HashMap, ops::Range, sync::{Arc, LazyLock}};

static DEFAULT_LINKS: LazyLock<UiTextLinks> = LazyLock::new(UiTextLinks::default);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct LinkTarget {
    pub receiver: CanvasReceiver,
    pub span_index: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CanvasLinkClick {
    pub entity: Entity,
    pub canvas: Entity,
    pub span_index: u32,
    pub link_id: String,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasLinkCancelReason { Despawned, Deactivated, MarkupDisabled, Disabled, LinkMutated, ClippedOrMovedOut, ModalOccluded, Host, ScrollCapture }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CanvasLinkCancel {
    pub entity: Entity,
    pub canvas: Entity,
    pub span_index: u32,
    pub link_id: String,
    pub reason: CanvasLinkCancelReason,
}

#[derive(Clone, Debug)]
pub(crate) struct LinkLayout {
    pub source: String,
    pub parsed: ParsedRichText,
    pub shaped: Arc<CachedLayout>,
    pub visible: Option<CanvasVisibleText>,
    geometry: CanvasTextGeometry,
    linked_ranges: Vec<(Range<usize>, u32)>,
    pub segments: Vec<LinkHitSegment>,
    control_shields: Vec<UiRect>,
    pub sprites: HashMap<String, SpriteReference>,
    pub inline_boxes: Vec<crate::CanvasInlineSpriteBox>,
    pub thickness: f32,
    accepts_raycast: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasRichTextPaint<'a> {
    pub(crate) layout: &'a LinkLayout,
    settings: &'a UiTextLinks,
    hovered: Option<u32>,
    pressed: Option<u32>,
    enabled: bool,
    override_color_tags: bool,
}

impl CanvasRichTextPaint<'_> {
    pub fn underline(self) -> bool { self.settings.underline }

    pub(crate) fn tint(self, span: u32, authored: Option<[f32; 4]>, alpha: f32) -> [f32; 4] {
        let (state, normal) = (if !self.enabled { self.settings.disabled_color }
            else if self.pressed == Some(span) { self.settings.pressed_color }
            else if self.hovered == Some(span) { self.settings.hovered_color }
            else { self.settings.normal_color }, self.settings.normal_color);
        let Some(mut color) = authored else { return [state[0], state[1], state[2], state[3] * alpha]; };
        if state != normal {
            let luminance = |[r, g, b, _]: [f32; 4]| r * 0.2126 + g * 0.7152 + b * 0.0722;
            let brightness = luminance(state) / luminance(normal).max(f32::EPSILON);
            color[..3].iter_mut().for_each(|channel| *channel = (*channel * brightness).clamp(0.0, 1.0));
            color[3] *= state[3] / normal[3].max(f32::EPSILON);
        }
        color
    }

    fn link_color(self, scalar: usize) -> Option<[u8; 4]> {
        if self.override_color_tags { None } else { self.layout.parsed.link_color_at(scalar) }
    }

    pub(crate) fn glyph_color(self, glyph: &me_ui::RichTextGlyph, authored: [f32; 4], base: [f32; 4]) -> [f32; 4] {
        // Override at paint time so toggling color tags cannot alter the shaped
        // spans, link hit areas or overflow snapshot. Keep the effective run alpha.
        let color = if self.override_color_tags { base } else { authored };
        let alpha = base[3];
        if self.layout.visible.is_some() {
            let ranges = &self.layout.linked_ranges;
            let i = ranges.partition_point(|(range, _)| range.end <= glyph.char_range.start);
            let Some((_, span)) = ranges.get(i).filter(|(range, _)| range.start <= glyph.char_range.start && glyph.char_range.end <= range.end) else { return color; };
            return self.tint(*span, self.link_color(glyph.char_range.start).map(|_| color), alpha);
        }
        let links = self.layout.parsed.links();
        let index = links.partition_point(|span| span.char_range.end <= glyph.char_range.start);
        links.get(index).filter(|span| span.char_range.contains(&glyph.char_range.start))
            .map_or(color, |span| self.tint(span.span_index, self.link_color(glyph.char_range.start).map(|_| color), alpha))
    }

    pub(crate) fn underline_color(self, span: u32, alpha: f32) -> [f32; 4] {
        let parsed = &self.layout.parsed;
        let authored = self.link_color(parsed.links()[span as usize].char_range.start).map(|rgba| {
            let [r, g, b, a] = rgba.map(|channel| f32::from(channel) / 255.0);
            [r, g, b, a * alpha]
        });
        self.tint(span, authored, alpha)
    }
}

impl CanvasFrame {
    /// Logical size selected during the final layout pass. Input field bodies
    /// retain the fixed edit font so password content cannot affect geometry.
    pub fn auto_sized_font_size(&self, entity: Entity) -> Option<f32> { self.auto_sizes.get(&entity).copied() }

    pub(crate) fn rebuild_text_links(&mut self, world: &World, inputs: crate::canvas_font::LayoutTextInputs<'_>) {
        self.invalidate_caches();
        self.text_links.clear();
        self.auto_sizes.clear();
        let crate::canvas_font::LayoutTextInputs { has_auto_size, mut markup, overflow, overrides, displays } = inputs;
        if !has_auto_size && markup.is_empty() && overflow.is_empty() { return; }
        let mut sizes = std::mem::take(&mut self.auto_sizes);
        self.text_links = self.with_layout_text(|engine| self.nodes.iter().filter_map(|node| {
            let text = world.get::<UiText>(node.entity)?;
            let mode = overflow.get(&node.entity).copied();
            let parsed = markup.remove(&node.entity).or_else(|| mode.map(|_| {
                ParsedRichText::plain_for_layout(displays.get(&node.entity).map_or_else(String::new, |s| s.to_string()))
            }));
            let replacement = overrides.get(&node.entity).map(|value| value.parts());
            let auto = text.auto_size.enabled && !replacement.is_some_and(|(_, _, edit)| edit);
            if !auto && parsed.is_none() { return None; }
            let display = replacement.map(|(display, _, _)| display).or_else(|| displays.get(&node.entity).map(|s| s.as_ref()))?;
            let rect = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
            let geometry = if parsed.is_some() { CanvasTextGeometry::for_text(node, rect, true) }
                else { CanvasTextGeometry::new(self, node, rect) };
            let layout = crate::canvas_content_fit::canvas_text_layout(text, node.pixel_perfect && (mode.is_none() || !geometry.logical));
            let scale = if geometry.logical { 1.0 } else { node.target_scale_y };
            let mut run = TextRun { text: parsed.as_ref().map_or(display, |p| p.text()), font_size: text.font_size * scale,
                font: FontKind::Sans, color: text.color, rect: geometry.shape, clip: [0.0; 4],
                align: text_align(text.h_align), ellipsis: false };
            let style = CanvasTextStyle { layout, fonts: self.font_query(Some(node.entity)) };
            if auto {
                let size = engine.fit_canvas_font_size(parsed.as_ref(), run, style, text.auto_size.bounds(), scale, mode.is_some());
                sizes.insert(node.entity, size);
                run.font_size = size * scale;
            }
            let markup = parsed.as_ref()?;
            let visible = mode.map(|mode| engine.shape_canvas_visible_text(Some(markup), run, style, mode));
            let shaped = visible.as_ref().map_or_else(|| engine.shape_canvas_rich_text(markup, run, style), CanvasVisibleText::shared_layout);
            let settings = world.get::<UiTextLinks>(node.entity).unwrap_or(&DEFAULT_LINKS);
            let thickness = settings.underline_thickness.clamp(0.5, 8.0);
            let shape_thickness = thickness * if geometry.logical { 1.0 } else { node.target_scale_y };
            let mut segments = visible.as_ref().map_or_else(|| link_hit_segments(markup, &shaped.canvas_geometry(run, layout), shape_thickness),
                |snapshot| snapshot.link_segments(shape_thickness));
            for segment in &mut segments {
                let rect = segment.rect;
                let start = geometry.to_paint(rect);
                let end = geometry.to_paint(UiRect { x: rect.x + rect.width, y: rect.y + rect.height, ..rect });
                segment.rect = UiRect { width: end.x - start.x, height: end.y - start.y, ..start };
                segment.underline_y = geometry.to_paint(UiRect { y: segment.underline_y, ..Default::default() }).y;
            }
            let control_shields = visible.as_ref().map_or_else(Vec::new, |snapshot| {
                segments.retain(|segment| self.text_paint_rect_visible(node, segment.rect));
                overflow_control_shields(snapshot, geometry, &segments)
            });
            let linked_ranges = visible.as_ref().map_or_else(Vec::new, visible_link_ranges);
            let mut sprites = HashMap::new();
            let inline_boxes = shaped.canvas_inline_sprites(markup, run, layout).into_iter().filter_map(|item| {
                if visible.is_some() && !intersect_rect(item.rect, geometry.shape).is_some_and(|rect| self.text_paint_rect_visible(node, geometry.to_paint(rect))) {
                    return None;
                }
                if !sprites.contains_key(item.key) {
                    let binding = text.inline_sprite_bindings.iter().take(me_scene::MAX_INLINE_SPRITE_BINDINGS).find(|binding| binding.key == item.key)?;
                    sprites.insert(binding.key.clone(), binding.sprite_reference());
                }
                Some(crate::CanvasInlineSpriteBox { key: item.key.to_owned(), source_range: item.source_range, logical_index: item.logical_index,
                    line_index: item.line_index, rect: geometry.to_paint(item.rect) })
            }).collect();
            let accepts_raycast = text.raycast_target || world.get::<UiTextLinks>(node.entity).is_some();
            Some((node.entity, LinkLayout { source: display.to_owned(), parsed: parsed?, shaped, visible, geometry, linked_ranges, segments, control_shields, sprites, inline_boxes,
                thickness: shape_thickness * geometry.scale[1], accepts_raycast }))
        }).collect());
        self.auto_sizes = sizes;
    }

    /// Production snapshot in the same top-down coordinates used to shape the text.
    pub fn text_overflow(&self, entity: Entity) -> Option<&CanvasVisibleText> {
        self.text_links.get(&entity)?.visible.as_ref()
    }

    pub(crate) fn text_label_visible(&self, entity: Entity) -> bool {
        let Some((layout, visible)) = self.text_links.get(&entity).and_then(|layout| Some((layout, layout.visible.as_ref()?))) else {
            return self.clipped_screen_rect(entity).is_some();
        };
        let Some(node) = self.node(entity) else { return false; };
        let shape_visible = |rect| intersect_rect(rect, visible.text_rect()).is_some_and(|rect| self.text_paint_rect_visible(node, layout.geometry.to_paint(rect)));
        !layout.inline_boxes.is_empty() || visible.lines().iter().any(|line| {
            line.marker.is_some_and(shape_visible) || line.atoms.iter().any(|atom| atom.kind == CanvasVisibleAtomKind::Text
                && layout.parsed.text()[atom.source_bytes.clone()].chars().any(|ch| !ch.is_whitespace()) && shape_visible(atom.rect))
        })
    }

    fn text_paint_rect_visible(&self, node: &crate::CanvasNode, rect: UiRect) -> bool {
        self.clipped_paint_rect(node, rect).is_some_and(|window| self.mask_has_paint_pixel(node, window, rect))
    }

    pub fn text_link_segments(&self, entity: Entity) -> &[LinkHitSegment] {
        self.text_links.get(&entity).map_or(&[], |layout| layout.segments.as_slice())
    }

    pub fn rich_text_diagnostics(&self, entity: Entity) -> &[RichTextDiagnostic] {
        self.text_links.get(&entity).map_or(&[], |layout| layout.parsed.diagnostics())
    }

    pub fn parsed_rich_text(&self, entity: Entity) -> Option<&ParsedRichText> {
        self.text_links.get(&entity).map(|layout| &layout.parsed)
    }

    /// Static label text pinned to the same parsed snapshot used by Canvas paint.
    pub fn text_semantics(&self, entity: Entity) -> Option<&str> {
        self.parsed_rich_text(entity).map(ParsedRichText::semantic_text)
    }

    pub fn hit_test_text_link(&self, window: [f32; 2]) -> Option<(CanvasReceiver, &me_ui::ParsedLinkSpan)> {
        let target = self.link_at(window)?;
        let parsed = self.parsed_rich_text(target.receiver.entity)?;
        Some((target.receiver, parsed.links().get(target.span_index as usize)?))
    }

    pub(crate) fn raycast_text_link(&self, entity: Entity, point: CanvasLocalPoint) -> Option<LinkTarget> {
        let node = self.node(entity)?;
        if !(point.in_view && point.in_frustum && node.text_contains(point) && point.in_clip) { return None; }
        let layout = self.text_links.get(&entity).filter(|layout| layout.accepts_raycast)?;
        let point = if node.legacy { point.target } else { [point.local[0], -point.local[1]] };
        let span_index = hit_link(&layout.segments, point)?.span_index;
        Some(LinkTarget { receiver: CanvasReceiver { entity, canvas: node.canvas }, span_index })
    }

    pub(crate) fn text_raycast_candidate(&self, entity: Entity) -> bool {
        self.text_links.get(&entity).is_some_and(|layout| layout.accepts_raycast && !(layout.segments.is_empty() && layout.control_shields.is_empty()))
    }

    pub(crate) fn text_blocks_control_fallback(&self, entity: Entity, point: CanvasLocalPoint) -> bool {
        let Some(layout) = self.text_links.get(&entity).filter(|layout| layout.accepts_raycast && !layout.control_shields.is_empty()) else { return false };
        let point = if self.node(entity).is_some_and(|node| node.legacy) { point.target } else { [point.local[0], -point.local[1]] };
        layout.control_shields.iter().any(|&rect| contains_pixel(rect, point)) && hit_link(&layout.segments, point).is_none()
    }

    pub(crate) fn link_at(&self, position: [f32; 2]) -> Option<LinkTarget> {
        let hit = self.hit_test_detail(position)?;
        self.raycast_text_link(hit.entity, hit.point)
    }

    pub(crate) fn link_enabled(&self, world: &World, target: LinkTarget) -> bool {
        let CanvasReceiver { entity, canvas } = target.receiver;
        self.active_in_world(world, entity, canvas) && self.group_accepts_pointer(entity)
            && world.get::<UiText>(entity).is_some_and(|text| text.rich_text && (text.raycast_target || world.get::<UiTextLinks>(entity).is_some()))
            && world.get::<UiTextLinks>(entity).is_none_or(|links| links.interactable)
    }

    pub(crate) fn rich_paint<'a>(&'a self, world: &'a World, entity: Entity, hovered: Option<u32>, pressed: Option<u32>, override_color_tags: bool) -> Option<CanvasRichTextPaint<'a>> {
        let layout = self.text_links.get(&entity)?;
        let settings = world.get::<UiTextLinks>(entity).unwrap_or(&DEFAULT_LINKS);
        let enabled = settings.interactable && self.group_accepts_pointer(entity);
        Some(CanvasRichTextPaint { layout, settings, hovered, pressed, enabled, override_color_tags })
    }
}

fn overflow_control_shields(visible: &CanvasVisibleText, geometry: CanvasTextGeometry, segments: &[LinkHitSegment]) -> Vec<UiRect> {
    let mut shields: Vec<_> = visible.lines().iter().filter_map(|line| intersect_rect(line.marker?, visible.text_rect()))
        .map(|rect| geometry.to_paint(rect)).collect();
    let mut previous_right_edges = HashMap::new();
    // Visible fragments arrive in visual order. Only a split of the same link on the same line defines a gap.
    for segment in segments {
        let rect = segment.rect;
        if let Some(left) = previous_right_edges.insert((segment.line_index, segment.span_index), rect.x + rect.width) && left < rect.x {
            shields.push(UiRect { x: left, width: rect.x - left, ..rect });
        }
    }
    shields
}

fn visible_link_ranges(visible: &CanvasVisibleText) -> Vec<(Range<usize>, u32)> {
    let mut ranges: Vec<_> = visible.lines().iter().flat_map(|line| &line.atoms).filter_map(|atom| {
        let span = atom.link_span?;
        intersect_rect(atom.rect, visible.text_rect())?;
        Some((atom.source_scalars.clone(), span))
    }).collect();
    me_base::sort::sort_unstable_by_key(&mut ranges, |(range, _)| range.start);
    let mut joined: Vec<(Range<usize>, u32)> = Vec::new();
    for (range, span) in ranges {
        if let Some((last, previous)) = joined.last_mut() && *previous == span && last.end == range.start { last.end = range.end; }
        else { joined.push((range, span)); }
    }
    joined
}

pub(crate) fn text_align(align: UiTextAlignH) -> TextAlign {
    match align { UiTextAlignH::Left => TextAlign::Left, UiTextAlignH::Center => TextAlign::Center, UiTextAlignH::Right => TextAlign::Right }
}

#[derive(Default)]
pub(crate) struct LinkPointer {
    pub hover: Option<LinkTarget>,
    press: Option<ActiveLinkPress>,
}

struct ActiveLinkPress {
    target: LinkTarget,
    link_id: String,
    was_over: bool,
}

impl LinkPointer {
    pub fn capture(&self) -> Option<LinkTarget> { self.press.as_ref().map(|press| press.target) }

    pub fn press(&mut self, frame: &CanvasFrame, target: LinkTarget) {
        let Some(span) = frame.text_links.get(&target.receiver.entity).and_then(|layout| layout.parsed.links().get(target.span_index as usize)) else { return; };
        self.press = Some(ActiveLinkPress { target, link_id: span.link_id.clone(), was_over: true });
    }

    pub fn cancel(&mut self, reason: CanvasLinkCancelReason) -> Option<CanvasLinkCancel> {
        let press = self.press.take()?;
        Some(CanvasLinkCancel { entity: press.target.receiver.entity, canvas: press.target.receiver.canvas, span_index: press.target.span_index, link_id: press.link_id, reason })
    }

    pub fn refresh(&mut self, frame: &CanvasFrame, world: &World, position: Option<[f32; 2]>, modal: bool) -> Option<CanvasLinkCancel> {
        let hit = position.filter(|_| !modal).and_then(|position| frame.link_at(position));
        self.hover = hit.filter(|&target| frame.link_enabled(world, target));
        let press = self.press.as_ref()?;
        let CanvasReceiver { entity, canvas } = press.target.receiver;
        use CanvasLinkCancelReason::*;
        let reason = if world.get_entity(entity).is_err() || world.get_entity(canvas).is_err() { Despawned }
        else if std::iter::successors(Some(entity), |entity| world.get::<ParentEntity>(*entity).map(|parent| parent.0))
            .take(world.entities().len() as usize).any(|entity| world.get::<SceneActive>(entity).is_some_and(|active| !active.0)) { Deactivated }
        else if frame.owners.get(&entity) != Some(&canvas) { ClippedOrMovedOut }
        else if let Some(text) = world.get::<UiText>(entity).filter(|text| text.rich_text && (text.raycast_target || world.get::<UiTextLinks>(entity).is_some())) {
            if !frame.link_enabled(world, press.target) { Disabled }
            else if frame.text_links.get(&entity).is_none_or(|layout| {
                let fresh;
                let display = crate::canvas_localization::effective_ui_text(world, entity).unwrap_or_default();
                let parsed = if layout.source == display { &layout.parsed } else {
                    let Some(parsed) = crate::canvas_font::parse_canvas_display(text, display) else { return true; };
                    fresh = parsed;
                    &fresh
                };
                parsed.links().get(press.target.span_index as usize).is_none_or(|span| span.link_id != press.link_id)
            }) { LinkMutated }
            else if modal { ModalOccluded }
            else if let Some(layout) = frame.text_links.get(&entity).filter(|layout| layout.visible.is_some())
                && !layout.segments.iter().any(|segment| segment.span_index == press.target.span_index) { ClippedOrMovedOut }
            else if frame.clipped_screen_rect(entity).is_none() { ClippedOrMovedOut }
            else if (frame.text_overflow(entity).is_some() || !frame.screen.as_ref().is_some_and(|plan| plan.stacked)) && press.was_over && hit != Some(press.target) {
                if position.and_then(|position| frame.window_to_local(entity, position)).and_then(|point| frame.raycast_text_link(entity, point)) == Some(press.target) {
                    ModalOccluded
                } else { ClippedOrMovedOut }
            } else { return None; }
        } else { MarkupDisabled };
        self.cancel(reason)
    }

    pub fn move_to(&mut self, target: Option<LinkTarget>) {
        self.hover = target;
        if let Some(press) = &mut self.press { press.was_over = Some(press.target) == target; }
    }

    pub fn release(&mut self, target: Option<LinkTarget>) -> Option<(LinkTarget, String)> {
        let press = self.press.take()?;
        (Some(press.target) == target).then_some((press.target, press.link_id))
    }
}

pub(crate) fn dispatch_link_click(world: &mut World, click: &CanvasLinkClick) -> bool {
    let binding = world.get::<UiTextLinks>(click.entity).map(|links| links.on_link_click.clone()).unwrap_or_default();
    use crate::canvas_actions::named_target;
    let changed = match &binding {
        TextLinkClickBinding::SetText { target_name, template } => named_target::<UiText>(world, target_name).is_some_and(|target| {
            let Some(text) = world.get::<UiText>(target) else { return false; };
            let span = click.span_index.to_string();
            let count = click.count.to_string();
            let link_id = if text.rich_text || text.inline_sprites_enabled { me_ui::escape_rich_text(&click.link_id) } else { click.link_id.clone() };
            let value = render_template(template, &link_id, &span, &count);
            me_scene::localization::set_literal_text(world, target, value)
        }),
        TextLinkClickBinding::ToggleEntityActive { target_name } => named_target::<SceneName>(world, target_name).is_some_and(|target| {
            let active = world.get::<SceneActive>(target).is_none_or(|active| active.0);
            world.entity_mut(target).insert(SceneActive(!active));
            if crate::SCRIPT_CALLBACKS { me_script::sync_play_session(world); }
            true
        }),
        _ => false,
    };
    if !crate::SCRIPT_CALLBACKS { return changed; }
    let method = match &binding { TextLinkClickBinding::ScriptCallback { fn_name } => Some(fn_name.as_str()), _ => None };
    me_script::dispatch_canvas_link_click(world, click.canvas, click.entity, &click.link_id, click.span_index, click.count, method) || changed
}

fn render_template(template: &str, id: &str, span: &str, count: &str) -> String {
    let mut value = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(index) = rest.find('{') {
        value.push_str(&rest[..index]);
        rest = &rest[index..];
        if let Some((token, replacement)) = [("{linkId}", id), ("{spanIndex}", span), ("{clickCount}", count)].into_iter().find(|(token, _)| rest.starts_with(token)) {
            value.push_str(replacement);
            rest = &rest[token.len()..];
        } else { value.push('{'); rest = &rest[1..]; }
    }
    value.push_str(rest);
    value
}
