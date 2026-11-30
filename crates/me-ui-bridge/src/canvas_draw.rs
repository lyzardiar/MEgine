//! Translate Canvas nodes to one back-to-front stream consumed by the GPU quad batch.

use crate::CanvasRuntime;
use bevy_ecs::prelude::*;
use me_base::{AssetGuid, SpriteDrawMode};
use me_base::sprite_geometry::{SpriteGeometry, SpriteGeometryIssue, warn_sprite_geometry};
use me_gpu::{GlyphAtlas, GpuDevice, OrderedQuad};
pub use me_render::SpriteTexture as CanvasSprite;
use me_scene::{UiButton, UiImage, UiText, UiTextAlignH, UiTextAlignV};
use me_ui::pointer::ButtonState;
use me_ui::rect_layout::{clip_bounds, contain_aspect, intersect_rect, snap_rect};
use me_ui::{CanvasTextLayout, FontKind, TextAlign, TextAlignV, TextEngine, TextRun, UiRect};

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
}

impl CanvasRuntime {
    /// Read current visual components so click-driven text/color changes appear in the same frame.
    /// The host resolves asset GUID/path and slice ID against its shared Sprite texture cache.
    pub fn draw_commands<'a>(&self, world: &'a World, mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>) -> Vec<CanvasDrawCommand<'a>> {
        let mut commands = Vec::new();
        for node in &self.frame().nodes {
            let Some(clip) = node.clip else { continue };
            let Some(visible_rect) = intersect_rect(node.target_rect, clip) else { continue };
            if let Some(image) = world.get::<UiImage>(node.entity) {
                let has_reference = image.sprite_guid.is_some() || !image.sprite_path.is_empty() || image.sprite_slice_id != 0;
                let sprite = if has_reference { resolve_sprite(image.sprite_guid, &image.sprite_path, image.sprite_slice_id) } else { None };
                let tint = world.get::<UiButton>(node.entity).map_or([1.0; 4], |button| match self.button_state(node.entity, button.interactable) {
                    ButtonState::Normal => button.normal_color,
                    ButtonState::Hovered => button.hovered_color,
                    ButtonState::Pressed => button.pressed_color,
                    ButtonState::Disabled => button.disabled_color,
                });
                let color = std::array::from_fn(|i| image.color[i] * tint[i]);
                if let Some(sprite) = sprite && image.draw_mode != SpriteDrawMode::Simple {
                    let layout = self.frame().layout(node.canvas).expect("Canvas layout is present for each node");
                    let outer = layout.to_target(node.logical_rect, false);
                    let units_per_pixel = layout.target_scale().map(|scale| scale * (100.0 / sprite.pixels_per_unit.max(1.0)));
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
                            commands.push(CanvasDrawCommand { entity: node.entity, rect, clip, color, primitive });
                        }
                    }
                } else {
                    let mut rect = node.target_rect;
                    let primitive = if let Some(sprite) = sprite {
                        if image.preserve_aspect {
                            rect = contain_aspect(rect, sprite.size());
                            if node.pixel_perfect { rect = snap_rect(rect); }
                        }
                        CanvasPrimitive::Sprite(sprite)
                    } else if has_reference {
                        CanvasPrimitive::MissingSprite
                    } else {
                        CanvasPrimitive::Solid { corner_radius: (image.corner_radius * node.target_scale_y).max(0.0).min(rect.width.min(rect.height) * 0.5) }
                    };
                    commands.push(CanvasDrawCommand { entity: node.entity, rect, clip, color, primitive });
                }
            }
            if let Some(text) = world.get::<UiText>(node.entity) && !text.text.is_empty() {
                let horizontal = match text.h_align {
                    UiTextAlignH::Left => TextAlign::Left,
                    UiTextAlignH::Center => TextAlign::Center,
                    UiTextAlignH::Right => TextAlign::Right,
                };
                let vertical = match text.v_align {
                    UiTextAlignV::Top => TextAlignV::Top,
                    UiTextAlignV::Middle => TextAlignV::Middle,
                    UiTextAlignV::Bottom => TextAlignV::Bottom,
                };
                let layout = CanvasTextLayout { line_height_scale: text.line_height_scale, vertical, wrap: text.wrap, pixel_perfect: node.pixel_perfect };
                let primitive = CanvasPrimitive::Text { text: &text.text, font_size: text.font_size * node.target_scale_y, horizontal, layout };
                commands.push(CanvasDrawCommand { entity: node.entity, rect: node.target_rect, clip: visible_rect, color: text.color, primitive });
            }
        }
        commands
    }

    /// Append the complete Canvas overlay in draw order. The text engine and atlas are a persistent pair.
    pub fn append_quads(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine, resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedQuad>) {
        let mut glyphs = Vec::new();
        for command in self.draw_commands(world, resolve_sprite) {
            let rect = xywh(command.rect);
            let clip = Some(xywh(command.clip));
            match command.primitive {
                CanvasPrimitive::Solid { corner_radius } => out.push(OrderedQuad::solid(rect, command.color, corner_radius, clip)),
                CanvasPrimitive::Sprite(sprite) => {
                    let source = sprite.source_rect();
                    let quad = OrderedQuad::sprite(rect, sprite.uv_rect(), command.color, sprite.texture, sprite.filter, clip);
                    out.push(sprite.isolate_sampling(quad, source, source));
                }
                CanvasPrimitive::SpriteTile { sprite, source, sample } => {
                    let uv = sprite.uv_for_source(source);
                    let uv_clamp = sprite.uv_clamp(sample);
                    tracing::trace!(target: "me_ui_bridge::canvas_geometry", entity = ?command.entity, target_rect = ?rect, source_rect = ?source, ?uv, ?uv_clamp, "Submit Canvas sprite region");
                    out.push(sprite.isolate_sampling(OrderedQuad::sprite(rect, uv, command.color, sprite.texture, sprite.filter, clip), source, sample));
                }
                CanvasPrimitive::MissingSprite => out.push(OrderedQuad::missing_sprite(rect, clip)),
                CanvasPrimitive::Text { text, font_size, horizontal, layout } => {
                    let run = TextRun { text, font_size, font: FontKind::Sans, color: command.color, rect: command.rect, clip: clip_bounds(command.clip), align: horizontal, ellipsis: false };
                    text_engine.emit_canvas_text(gpu, atlas, run, layout, &mut glyphs);
                    out.extend(glyphs.drain(..).map(|glyph| OrderedQuad::glyph(glyph.bounds, glyph.uv_rect, glyph.color, clip)));
                }
            }
        }
    }
}

fn xywh(rect: UiRect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}
