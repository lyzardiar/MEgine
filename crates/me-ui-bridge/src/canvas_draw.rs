//! Translate Canvas nodes to one back-to-front stream consumed by the GPU quad batch.

use crate::{CanvasFrame, CanvasNode, CanvasRuntime};
use crate::canvas_font::CanvasTextGeometry;
use crate::canvas_input_field::{InputVisual, input_text_opacity};
use crate::canvas_image_fill::filled_image;
use crate::canvas_projection::mat4_from_2d;
use bevy_ecs::prelude::*;
use me_base::{AssetGuid, Mat4, SpriteDrawMode, UnitPolygonList};
use me_base::sprite_geometry::{SpriteGeometry, SpriteGeometryIssue, warn_sprite_geometry};
use me_gpu::{GlyphAtlas, GpuDevice, OrderedPrimitive, OrderedQuad, OrderedQuadSource, OrientedClip, ProjectedQuad, TextQuadInstance};
pub use me_render::SpriteTexture as CanvasSprite;
use me_render::{QuadChannel2D, QuadVisualOverrides2D};
use me_scene::{InputContentType, UiButton, UiImage, UiInputField, UiText, UiTextAlignH};
use me_ui::pointer::SelectableVisualState;
use me_ui::rect_layout::{clip_bounds, contain_aspect, intersect_rect, snap_rect};
use me_ui::{CanvasTextLayout, CanvasTextStyle, FontKind, TextAlign, TextEngine, TextRun, UiRect};

mod effects;
use effects::{EffectHost, PaintProjection};

#[derive(Clone, Copy, Debug)]
pub enum CanvasPrimitive<'a> {
    Solid { corner_radius: f32 },
    Sprite(CanvasSprite),
    SpriteTile { sprite: CanvasSprite, source: [f32; 4], sample: [f32; 4] },
    MissingSprite,
    Text { text: &'a str, font_size: f32, horizontal: TextAlign, layout: CanvasTextLayout },
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasDrawCommand<'a> {
    pub entity: Entity,
    pub rect: UiRect,
    pub clip: UiRect,
    pub color: [f32; 4],
    pub primitive: CanvasPrimitive<'a>,
    /// Rect and clip are in the node's top-down local space for projected commands.
    pub projected: bool,
    pub sectors: Option<UnitPolygonList>,
    text_source: Option<Entity>,
    authored_font_size: Option<f32>,
    sprite_guid: Option<AssetGuid>,
    sprite_slice_id: u32,
}

impl CanvasDrawCommand<'_> {
    /// Project this command's original quad or its convex fill pieces, preserving their order.
    pub fn project_quad(&self, quad: OrderedQuad, local_to_plane: Mat4, plane_to_clip: Mat4, clips: &[OrientedClip], target_clip: Option<[f32; 4]>, emit: impl FnMut(ProjectedQuad)) {
        project_quad(quad, self.sectors.as_ref(), local_to_plane, plane_to_clip, clips, target_clip, emit);
    }

    /// Font source for generated text, such as a dropdown row's caption.
    pub fn font_entity(&self) -> Option<Entity> {
        self.text_source
    }

    pub fn debug_source(&self) -> OrderedQuadSource {
        OrderedQuadSource { entity_bits: self.entity.to_bits(), sprite_guid: self.sprite_guid, sprite_slice_id: self.sprite_slice_id, sprite_sort_key: None }
    }
}

pub(crate) fn project_quad(quad: OrderedQuad, sectors: Option<&UnitPolygonList>, local_to_plane: Mat4, plane_to_clip: Mat4, clips: &[OrientedClip], target_clip: Option<[f32; 4]>, mut emit: impl FnMut(ProjectedQuad)) {
    if let Some(sectors) = sectors {
        for sector in sectors {
            if let Some(quad) = ProjectedQuad::from_unit_corners(quad, sector.as_slice(), local_to_plane, plane_to_clip, clips, target_clip) { emit(quad); }
        }
    } else if let Some(quad) = ProjectedQuad::new(quad, local_to_plane, plane_to_clip, clips, target_clip) { emit(quad); }
}

fn with_alpha(mut color: [f32; 4], alpha: f32) -> [f32; 4] {
    color[3] *= alpha;
    color
}

impl CanvasRuntime {
    /// Read current visual components so click-driven text/color changes appear in the same frame.
    /// The host resolves asset GUID/path and slice ID against its shared Sprite texture cache.
    pub fn draw_commands<'a>(&'a self, world: &'a World, resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>) -> Vec<CanvasDrawCommand<'a>> {
        self.collect_draw_commands(world, resolve_sprite, None)
    }

    fn collect_draw_commands<'a>(&'a self, world: &'a World, mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>,
        effect_hosts: Option<&std::collections::HashMap<Entity, EffectHost>>,
    ) -> Vec<CanvasDrawCommand<'a>> {
        let mut commands = Vec::new();
        let visuals = world.get_resource::<QuadVisualOverrides2D>();
        let slider_tints = crate::canvas_slider::slider_tints(self.frame(), world, |entity, _| self.selectable_visual_state(world, entity));
        let toggles = crate::canvas_toggle::ToggleVisuals::collect(world, self.frame(), |entity| self.selectable_visual_state(world, entity));
        let dropdowns = self.standard.dropdown.visual_overrides(self.frame(), world, |entity| self.selectable_visual_state(world, entity));
        let mut hovered_input = None;
        let coverage = effect_hosts.is_some();
        for node in &self.frame().nodes {
            if effect_hosts.is_some_and(|hosts| !hosts.contains_key(&node.entity)) { continue; }
            let alpha = if coverage { 1.0 } else { node.effective_group.effective_alpha };
            if alpha <= 0.0 || node.clipped_out || node.local_from_plane.is_none() || toggles.is_suppressed(node.entity) { continue; }
            let dropdown = dropdowns.get(&node.entity);
            let projected = !node.legacy;
            let rect = if projected { node.local_rect.top_down() } else { node.target_rect };
            let Some(clip) = (if projected || coverage { Some(rect) } else { node.clip }) else { continue; };
            let Some(visible_rect) = intersect_rect(rect, clip) else { continue; };
            let field = world.get::<UiInputField>(node.entity);
            let button = world.get::<UiButton>(node.entity);
            let input_hover = if field.is_some() { *hovered_input.get_or_insert_with(|| self.hovered_input(world)) } else { None };
            let state = if field.is_some() || button.is_some() { self.control_visual_state(world, node.entity, input_hover) } else { SelectableVisualState::Normal };
            use crate::canvas_dropdown::DropdownCaptionImage;
            let caption_image = dropdown.and_then(|value| value.image.as_ref());
            if let Some(image) = world.get::<UiImage>(node.entity).filter(|_| !matches!(caption_image, Some(DropdownCaptionImage::Hidden))) {
                let override_image;
                let image = if let Some(DropdownCaptionImage::Sprite(option)) = caption_image {
                    override_image = me_scene::UiImage { sprite_guid: option.sprite_guid, sprite_path: option.sprite_path.clone(), sprite_slice_id: option.sprite_slice_id, ..image.clone() };
                    &override_image
                } else { image };
                let has_reference = image.sprite_guid.is_some() || !image.sprite_path.is_empty() || image.sprite_slice_id != 0;
                let missing = visuals.is_some_and(|visuals| visuals.missing_frame(node.entity, QuadChannel2D::Image).is_some());
                let sprite = if has_reference && !missing { resolve_sprite(image.sprite_guid, &image.sprite_path, image.sprite_slice_id) } else { None };
                // Existing components supply their authored palette. Translate the two previous stock tokens.
                let tint = if let Some(field) = field {
                    match state {
                        SelectableVisualState::Disabled => field.disabled_color,
                        SelectableVisualState::Pressed => [0.78, 0.82, 0.90, 1.0],
                        SelectableVisualState::Focused if field.focused_color == [0.12, 0.16, 0.24, 1.0] => [0.88, 0.94, 1.0, 1.0],
                        SelectableVisualState::Focused => field.focused_color,
                        SelectableVisualState::Hovered => [0.92, 0.95, 1.0, 1.0],
                        SelectableVisualState::Normal => field.normal_color,
                    }
                } else { button.map_or([1.0; 4], |button| match state {
                    SelectableVisualState::Normal => button.normal_color,
                    SelectableVisualState::Hovered => button.hovered_color,
                    SelectableVisualState::Focused => button.focused_color,
                    SelectableVisualState::Pressed if button.pressed_color == [0.76, 0.80, 0.88, 1.0] => [0.78, 0.82, 0.90, 1.0],
                    SelectableVisualState::Pressed => button.pressed_color,
                    SelectableVisualState::Disabled => button.disabled_color,
                }) };
                let image_color = visuals.map_or(image.color, |visuals| visuals.tint(node.entity, QuadChannel2D::Image, image.color));
                let slider_tint = slider_tints.get(&node.entity).copied().unwrap_or([1.0; 4]);
                let toggle_tint = toggles.color_multiplier(node.entity);
                let dropdown_tint = dropdown.and_then(|value| value.tint).unwrap_or([1.0; 4]);
                let color = with_alpha(std::array::from_fn(|i| image_color[i] * tint[i] * slider_tint[i] * toggle_tint[i] * dropdown_tint[i]), alpha);
                if let Some(arrow) = dropdown.and_then(|value| value.arrow) {
                    if coverage { continue; }
                    let layout = me_ui::CanvasTextLayout { line_height_scale: 1.0, vertical: me_ui::TextAlignV::Middle, wrap: false, pixel_perfect: node.pixel_perfect };
                    let primitive = CanvasPrimitive::Text { text: arrow, font_size: rect.height, horizontal: TextAlign::Center, layout };
                    commands.push(CanvasDrawCommand { entity: node.entity, rect, clip: visible_rect, color, primitive, projected, sectors: None,
                        text_source: None, authored_font_size: None, sprite_guid: None, sprite_slice_id: 0 });
                } else if image.draw_mode == SpriteDrawMode::Filled {
                    let raw = self.frame().raw_fill_rect(node);
                    if let Some(fill) = filled_image(image, sprite, has_reference || missing, raw, clip, node.pixel_perfect) {
                        commands.push(CanvasDrawCommand { entity: node.entity, rect: fill.rect, clip: fill.clip, color, primitive: fill.primitive, projected,
                            sectors: fill.sectors, text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id });
                    }
                } else if let Some(sprite) = sprite && image.draw_mode != SpriteDrawMode::Simple {
                    let layout = self.frame().roots[node.root_index].layout;
                    let (outer, units) = if projected { (rect, [1.0; 2]) } else { (layout.to_target(node.logical_rect, false), layout.target_scale()) };
                    let units_per_pixel = units.map(|scale| scale * (100.0 / sprite.pixels_per_unit.max(1.0)));
                    let geometry = SpriteGeometry::build(image.draw_mode, [outer.width, outer.height], sprite.size(), sprite.border, units_per_pixel, [false; 2]);
                    let warn = |issue| warn_sprite_geometry(image.sprite_guid, &image.sprite_path, image.sprite_slice_id, issue);
                    if geometry.invalid_border { warn(SpriteGeometryIssue::InvalidBorder); }
                    if geometry.tile_limit { warn(SpriteGeometryIssue::TileLimit); }
                    for region in geometry.quads {
                        let [x0, y0, x1, y1] = region.target;
                        let x = outer.x + x0;
                        let y = outer.y + y0;
                        let rect = if node.pixel_perfect {
                            UiRect { x: x.round(), y: y.round(), width: (outer.x + x1).round() - x.round(), height: (outer.y + y1).round() - y.round() }
                        } else { UiRect { x, y, width: x1 - x0, height: y1 - y0 } };
                        if intersect_rect(rect, clip).is_some() {
                            let primitive = CanvasPrimitive::SpriteTile { sprite, source: region.source, sample: region.sample };
                            commands.push(CanvasDrawCommand { entity: node.entity, rect, clip, color, primitive, projected, sectors: None,
                                text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id });
                        }
                    }
                } else {
                    let mut rect = rect;
                    let primitive = if let Some(sprite) = sprite {
                        if image.preserve_aspect {
                            rect = contain_aspect(rect, sprite.size());
                            if node.pixel_perfect { rect = snap_rect(rect); }
                        }
                        CanvasPrimitive::Sprite(sprite)
                    } else if has_reference || missing {
                        CanvasPrimitive::MissingSprite
                    } else {
                        CanvasPrimitive::Solid { corner_radius: (image.corner_radius * node.target_scale_y).max(0.0).min(rect.width.min(rect.height) * 0.5) }
                    };
                    commands.push(CanvasDrawCommand { entity: node.entity, rect, clip, color, primitive, projected, sectors: None,
                        text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id });
                }
            }
            let mut solid = |rect, clip, color| {
                if !coverage { push_solid(&mut commands, node.entity, rect, clip, with_alpha(color, alpha), projected); }
            };
            if let Some(field) = field {
                let (width, color, dashed, outside) = if state == SelectableVisualState::Disabled {
                    (1.0, [75, 82, 99, 115], false, false)
                } else if field.read_only {
                    let color = if self.inputs.read_only_flash(node.entity) { [82, 139, 255, 255] } else { [75, 82, 99, 255] };
                    (1.0, color, true, false)
                } else if state == SelectableVisualState::Focused {
                    (2.0, [97, 175, 239, 255], false, true)
                } else if state == SelectableVisualState::Hovered {
                    (1.5, [82, 139, 255, 255], false, false)
                } else { (1.0, [62, 68, 81, 255], false, false) };
                let width = width * node.target_scale_y;
                let outer = if outside { outset(rect, width) } else { rect };
                let border_clip = if projected { outer } else { clip };
                for_each_outline(outer, width, dashed, |edge| solid(edge, border_clip, rgba(color)));
            }
            let placeholder_opacity = self.inputs.placeholder_opacity.get(&node.entity).copied().unwrap_or(1.0);
            if placeholder_opacity == 0.0 { continue; }
            if let Some(text) = world.get::<UiText>(node.entity) {
                if coverage && (self.inputs.placeholder_opacity.contains_key(&node.entity)
                    || dropdown.is_some_and(|value| value.text.is_none() && value.arrow.is_some())) { continue; }
                if let Some(&owner) = self.frame().input_text_owners.get(&node.entity) {
                    let Some(field) = world.get::<UiInputField>(owner) else { continue; };
                    let Some(visual) = self.inputs.visuals.get(&node.entity).filter(|visual| {
                        visual.owner == owner && visual.password == (field.content_type == InputContentType::Password)
                    }) else { continue; };
                    for &selection in &visual.selections { solid(selection, visible_rect, [0.24, 0.52, 0.96, 0.38]); }
                    if !visual.text.is_empty() {
                        let primitive = input_text_primitive(visual, text.font_size * node.target_scale_y);
                        let rect = UiRect { x: rect.x - visual.scroll_x, ..rect };
                        let mut color = text.color;
                        color[3] *= input_text_opacity(field, field.interactable && self.frame().group_interactable(owner));
                        let color = with_alpha(color, alpha);
                        commands.push(CanvasDrawCommand { entity: node.entity, rect, clip: visible_rect, color, primitive, projected, sectors: None, text_source: Some(node.entity), authored_font_size: Some(text.font_size), sprite_guid: None, sprite_slice_id: 0 });
                    }
                    if coverage { continue; }
                    for &underline in &visual.underlines { push_solid(&mut commands, node.entity, underline, visible_rect, with_alpha(rgba([56, 189, 248, 255]), alpha), projected); }
                    if let Some(caret) = self.inputs.visible_caret(owner, visual) {
                        push_solid(&mut commands, node.entity, caret, visible_rect, with_alpha(rgba([97, 175, 239, 255]), alpha), projected);
                    }
                    continue;
                }
                let display = dropdown.and_then(|value| value.text.or_else(|| value.arrow.filter(|_| world.get::<UiImage>(node.entity).is_none()))).unwrap_or(&text.text);
                if display.is_empty() { continue; }
                let horizontal = match text.h_align {
                    UiTextAlignH::Left => TextAlign::Left,
                    UiTextAlignH::Center => TextAlign::Center,
                    UiTextAlignH::Right => TextAlign::Right,
                };
                let layout = crate::canvas_content_fit::canvas_text_layout(text, node.pixel_perfect);
                let primitive = CanvasPrimitive::Text { text: display, font_size: text.font_size * node.target_scale_y, horizontal, layout };
                let mut color = visuals.map_or(text.color, |visuals| visuals.tint(node.entity, QuadChannel2D::Text, text.color));
                color[3] *= placeholder_opacity;
                let color = with_alpha(color, alpha);
                commands.push(CanvasDrawCommand { entity: node.entity, rect, clip: visible_rect, color, primitive, projected, sectors: None, text_source: Some(node.entity), authored_font_size: Some(text.font_size), sprite_guid: None, sprite_slice_id: 0 });
            }
        }
        commands
    }

    /// Legacy adapter for the pixel-aligned Overlay path.
    pub fn append_quads(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine, resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedQuad>) {
        let commands = self.draw_commands(world, resolve_sprite).into_iter().filter(|command| !command.projected && command.sectors.is_none());
        self.frame().fonts.with_draw_text(text_engine, |engine| self.emit_quads(commands, gpu, atlas, engine, &mut Vec::new(), |_, quad| out.push(quad)));
    }

    /// Append the full Canvas stream for `me_render::CanvasDraw`, preserving paint order.
    pub fn append_primitives(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine, mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>) {
        let frame = self.frame();
        let mut clips = Vec::new();
        let commands = self.draw_commands(world, &mut resolve_sprite);
        let mut effects = EffectHost::collect(frame, world);
        let mut glyphs = Vec::new();
        frame.fonts.with_draw_text(text_engine, |engine| {
            if !effects.is_empty() {
                let sources = self.collect_draw_commands(world, &mut resolve_sprite, Some(&effects));
                self.emit_quads(sources, gpu, atlas, engine, &mut glyphs, |command, quad| {
                    effects.get_mut(&command.entity).unwrap().source(command, quad);
                });
            }
            let mut remaining = commands.as_slice();
            for node in &frame.nodes {
                let count = remaining.iter().take_while(|command| command.entity == node.entity).count();
                let mut effect = effects.remove(&node.entity);
                if count == 0 && effect.is_none() { continue; }
                let (commands, rest) = remaining.split_at(count);
                remaining = rest;
                let projection = PaintProjection::new(frame, node, &mut clips);
                self.emit_quads(commands.iter().copied(), gpu, atlas, engine, &mut glyphs, |command, quad| {
                    if effect.as_ref().is_some_and(|effect| effect.precedes(command))
                        && let Some(primitive) = effect.take().and_then(|effect| effect.finish(&projection))
                    { out.push(primitive); }
                    projection.draw(command, quad, out);
                });
                if let Some(primitive) = effect.and_then(|effect| effect.finish(&projection)) { out.push(primitive); }
            }
        });
        if let Some(popup) = self.open_dropdown()
            && let Some(node) = frame.node(popup.host.entity) && node.effective_group.effective_alpha > 0.0
            && let Some(root) = frame.root(popup.host.canvas)
        {
            use crate::canvas_dropdown::{filled_caption, popup_root_clip, project_popup_quad};
            let alpha = node.effective_group.effective_alpha;
            let caption = crate::canvas_dropdown::caption_text_entity(world, popup.host.entity).filter(|&entity| frame.owners.get(&entity) == Some(&popup.host.canvas));
            let mut commands = Vec::new();
            let has_filled_icons = filled_caption(frame, world, root.entity, node.entity).is_some();
            clips.clear();
            let visible_filled_icons = !node.clipped_out && (!has_filled_icons || append_ancestor_clips(frame, node, &mut clips));
            clips.push(popup_root_clip(root));
            clips.reverse();
            self.standard.dropdown.draw_popup(frame, root.entity, world, resolve_sprite, |draw| {
                commands.push(CanvasDrawCommand { entity: popup.host.entity, rect: draw.rect, clip: draw.clip, color: with_alpha(draw.color, alpha),
                    primitive: draw.primitive, projected: true, sectors: draw.sectors, text_source: caption.filter(|_| matches!(draw.primitive, CanvasPrimitive::Text { .. })), authored_font_size: None, sprite_guid: draw.sprite_guid, sprite_slice_id: draw.sprite_slice_id });
            });
            frame.fonts.with_draw_text(text_engine, |engine| self.emit_quads(commands, gpu, atlas, engine, &mut glyphs, |command, quad| {
                let filled_icon = has_filled_icons && matches!(command.primitive, CanvasPrimitive::Sprite(_) | CanvasPrimitive::SpriteTile { .. } | CanvasPrimitive::MissingSprite);
                if filled_icon && !visible_filled_icons { return; }
                let clips = if filled_icon { &clips[..] } else { &clips[..1] };
                project_popup_quad(root, quad, command.sectors.as_ref(), clips, |quad| out.push(OrderedPrimitive::Projected(quad)));
            }));
        }
    }

    fn emit_quads<'a>(&self, commands: impl IntoIterator<Item = CanvasDrawCommand<'a>>, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine, glyphs: &mut Vec<TextQuadInstance>, mut emit: impl FnMut(CanvasDrawCommand<'a>, OrderedQuad)) {
        for command in commands {
            let rect = xywh(command.rect);
            let clip = Some(xywh(command.clip));
            let quad = match command.primitive {
                CanvasPrimitive::Solid { corner_radius } => OrderedQuad::solid(rect, command.color, corner_radius, clip),
                CanvasPrimitive::Sprite(sprite) => {
                    let source = sprite.source_rect();
                    let quad = OrderedQuad::sprite(rect, sprite.uv_rect(), command.color, sprite.texture, sprite.filter, clip);
                    sprite.isolate_sampling(quad, source, source)
                }
                CanvasPrimitive::SpriteTile { sprite, source, sample } => {
                    let uv = sprite.uv_for_source(source);
                    let uv_clamp = sprite.uv_clamp(sample);
                    tracing::trace!(target: "me_ui_bridge::canvas_geometry", entity = ?command.entity, target_rect = ?rect, source_rect = ?source, ?uv, ?uv_clamp, "Submit Canvas sprite region");
                    sprite.isolate_sampling(OrderedQuad::sprite(rect, uv, command.color, sprite.texture, sprite.filter, clip), source, sample)
                }
                CanvasPrimitive::MissingSprite => OrderedQuad::missing_sprite(rect, clip)
                    .with_opacity(self.frame().effective_group(command.entity).effective_alpha),
                CanvasPrimitive::Text { .. } => {
                    self.frame().emit_command_text_with_engine(gpu, atlas, text_engine, &command, glyphs);
                    for glyph in glyphs.drain(..) {
                        emit(command, OrderedQuad::glyph(glyph.bounds, glyph.uv_rect, glyph.color, clip).with_debug_source(command.debug_source()));
                    }
                    continue;
                }
            };
            emit(command, quad.with_debug_source(command.debug_source()));
        }
    }
}

impl CanvasFrame {
    /// Paint the same text command in a host-owned projection (e.g. Scene guides).
    pub fn emit_command_text(&self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, command: &CanvasDrawCommand<'_>, glyphs: &mut Vec<TextQuadInstance>) {
        self.with_layout_text(|engine| self.emit_command_text_with_engine(gpu, atlas, engine, command, glyphs));
    }

    fn emit_command_text_with_engine(&self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, engine: &mut TextEngine, command: &CanvasDrawCommand<'_>, glyphs: &mut Vec<TextQuadInstance>) {
        let Some((run, layout, edit, geometry)) = self.command_text_run(command) else { return; };
        let start = glyphs.len();
        let mut shaping_layout = layout;
        if geometry.is_some_and(|geometry| geometry.logical) { shaping_layout.pixel_perfect = false; }
        let style = CanvasTextStyle { layout: shaping_layout, fonts: self.font_query(command.font_entity()) };
        engine.emit_canvas_text_with_fonts(gpu, atlas, run, style, edit, glyphs);
        if let Some(geometry) = geometry.filter(|geometry| geometry.logical) {
            for glyph in &mut glyphs[start..] {
                let [x, y, width, height] = glyph.bounds;
                let paint = geometry.to_paint(UiRect { x, y, width, height });
                let [x, y] = if layout.pixel_perfect { [paint.x.round(), paint.y.round()] } else { [paint.x, paint.y] };
                glyph.bounds = [x, y, paint.width, paint.height];
            }
        }
    }

    pub(crate) fn command_text_run<'a>(&self, command: &CanvasDrawCommand<'a>) -> Option<(TextRun<'a>, CanvasTextLayout, bool, Option<CanvasTextGeometry>)> {
        let CanvasPrimitive::Text { text, font_size, horizontal, layout } = command.primitive else { return None; };
        let geometry = command.authored_font_size.and_then(|_| self.node(command.entity)).map(|node| CanvasTextGeometry::new(self, node, command.rect));
        let rect = geometry.map_or(command.rect, |geometry| geometry.shape);
        let font_size = command.authored_font_size.filter(|_| geometry.is_some_and(|geometry| geometry.logical)).unwrap_or(font_size);
        let edit = command.authored_font_size.is_some() && self.input_text_owners.contains_key(&command.entity);
        let run = TextRun { text, font_size, font: FontKind::Sans, color: command.color, rect, clip: clip_bounds(command.clip), align: horizontal, ellipsis: false };
        Some((run, layout, edit, geometry))
    }

    /// Layout of the actual draw command, including substituted captions, masks and IME.
    pub fn shape_command_text(&self, command: &CanvasDrawCommand<'_>) -> Option<std::sync::Arc<me_ui::CachedLayout>> {
        let (run, layout, edit, _) = self.command_text_run(command)?;
        Some(self.fonts.shape(command.font_entity(), run.text, run.font_size, layout, Some(run.rect.width), edit))
    }
}

fn append_ancestor_clips(frame: &CanvasFrame, node: &CanvasNode, clips: &mut Vec<OrientedClip>) -> bool {
    for clip in frame.clips().chain(node.clip_chain) {
        let Some(inv) = clip.plane_to_local else { return false; };
        let size = clip.rect.size();
        clips.push(OrientedClip::new([clip.rect.min[0], clip.rect.min[1], size.x, size.y], mat4_from_2d(inv)));
    }
    true
}

fn push_solid(commands: &mut Vec<CanvasDrawCommand<'_>>, entity: Entity, rect: UiRect, clip: UiRect, color: [f32; 4], projected: bool) {
    if intersect_rect(rect, clip).is_some() {
        commands.push(CanvasDrawCommand { entity, rect, clip, color, primitive: CanvasPrimitive::Solid { corner_radius: 0.0 }, projected, sectors: None, text_source: None, authored_font_size: None, sprite_guid: None, sprite_slice_id: 0 });
    }
}

fn xywh(rect: UiRect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn input_text_primitive(visual: &InputVisual, font_size: f32) -> CanvasPrimitive<'_> {
    CanvasPrimitive::Text { text: &visual.text, font_size, horizontal: TextAlign::Left, layout: visual.layout }
}

fn rgba(color: [u8; 4]) -> [f32; 4] { color.map(|channel| f32::from(channel) / 255.0) }

fn outset(rect: UiRect, distance: f32) -> UiRect {
    UiRect { x: rect.x - distance, y: rect.y - distance, width: rect.width + 2.0 * distance, height: rect.height + 2.0 * distance }
}

fn for_each_outline(rect: UiRect, width: f32, dashed: bool, mut emit: impl FnMut(UiRect)) {
    let width = width.min(rect.width.min(rect.height) * 0.5);
    if width <= 0.0 { return; }
    let x = rect.x;
    let y = rect.y;
    for (edge, horizontal) in [
        (UiRect { x, y, width: rect.width, height: width }, true),
        (UiRect { x, y: y + rect.height - width, width: rect.width, height: width }, true),
        (UiRect { x, y: y + width, width, height: rect.height - 2.0 * width }, false),
        (UiRect { x: x + rect.width - width, y: y + width, width, height: rect.height - 2.0 * width }, false),
    ] {
        if !dashed { emit(edge); continue; }
        let length = if horizontal { edge.width } else { edge.height };
        let mut offset = 0.0;
        let dash = 5.0 * width;
        let step = (8.0 * width).max(length / 256.0);
        while offset < length {
            let end = (length - offset).min(dash);
            emit(if horizontal { UiRect { x: edge.x + offset, width: end, ..edge } }
                else { UiRect { y: edge.y + offset, height: end, ..edge } });
            offset += step;
        }
    }
}
