//! Emit mask boundaries and color in Canvas preorder.

use super::*;
use me_gpu::{CanvasMask, CanvasSoftClip};
use crate::{CanvasOwner, CanvasRoot, CanvasScreenSpan};
use std::{collections::HashMap, sync::Arc};

impl CanvasRuntime {
    /// Append the complete production Canvas stream in paint order.
    #[inline(always)]
    pub fn append_primitives(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine,
        mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>,
    ) {
        self.append_primitives_dyn(world, gpu, atlas, text_engine, &mut resolve_sprite, out);
    }

    #[inline(never)]
    fn append_primitives_dyn(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine,
        resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>,
    ) {
        self.append_canvas_nodes(world, gpu, atlas, text_engine, resolve_sprite, &|_| Some(None), &mut |_, _| {}, out);
        self.append_drag_previews(world, gpu, atlas, text_engine, resolve_sprite, out);
        self.append_popup(world, gpu, atlas, text_engine, resolve_sprite, out);
        self.append_tooltip(world, gpu, atlas, text_engine, out);
    }

    /// Partition one paint stream at camera boundaries without repeating layout or drawing.
    #[inline(always)]
    pub fn append_screen_primitives(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine,
        mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>, spans: &mut Vec<CanvasScreenSpan>,
    ) {
        self.append_screen_primitives_dyn(world, gpu, atlas, text_engine, &mut resolve_sprite, out, spans);
    }

    #[inline(never)]
    fn append_screen_primitives_dyn(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine,
        resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>, spans: &mut Vec<CanvasScreenSpan>,
    ) {
        let mut current = None;
        let mut begin_band = |band, start| {
            if current.is_some_and(|(previous, _)| previous == band) { return; }
            if let Some(((owner, mode), previous)) = current.replace((band, start)) && previous < start {
                spans.push(CanvasScreenSpan { owner, mode, primitives: previous..start });
            }
        };
        self.append_canvas_nodes(world, gpu, atlas, text_engine, resolve_sprite, &|_| Some(None), &mut |root, start| begin_band((root.owner, root.mode), start), out);
        // The dropdown is a screen-wide modal and shares the final overlay paint band.
        if self.open_dropdown().is_some() || self.drag_drop.previews().next().is_some() || self.tooltip_paint(world).is_some() {
            begin_band((CanvasOwner::Overlay, me_scene::CanvasRenderMode::ScreenSpaceOverlay), out.len());
            self.append_drag_previews(world, gpu, atlas, text_engine, resolve_sprite, out);
            self.append_popup(world, gpu, atlas, text_engine, resolve_sprite, out);
            self.append_tooltip(world, gpu, atlas, text_engine, out);
        }
        if let Some(((owner, mode), start)) = current && start < out.len() { spans.push(CanvasScreenSpan { owner, mode, primitives: start..out.len() }); }
    }

    /// Paint selected Canvas roots from the Scene camera while retaining their layout and mask order.
    #[inline(always)]
    pub fn append_scene_camera_primitives(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine,
        mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, projection: impl Fn(CanvasRoot) -> Option<(Mat4, [f32; 4])>,
        out: &mut Vec<OrderedPrimitive>,
    ) {
        self.append_canvas_nodes(world, gpu, atlas, text_engine, &mut resolve_sprite, &|root| projection(root).map(Some), &mut |_, _| {}, out);
    }

    #[inline(never)]
    fn append_canvas_nodes(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine,
        resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>,
        projection: &dyn Fn(CanvasRoot) -> Option<Option<(Mat4, [f32; 4])>>, paint_owner: &mut dyn FnMut(CanvasRoot, usize), out: &mut Vec<OrderedPrimitive>,
    ) {
        let frame = self.frame();
        let mut clips = Vec::new();
        let mut soft_chains = HashMap::new();
        // The bar paints its track and handle together at the root. Mask boundaries are emitted separately below.
        let mut effects = EffectHost::collect(frame, world);
        let mut effect_sources = Vec::new();
        let image_visuals = ImageVisuals::new(self, world);
        let commands = self.collect_draw_commands(
            world,
            resolve_sprite,
            &image_visuals,
            (!effects.is_empty()).then_some(&effects),
            (!effects.is_empty()).then_some(&mut effect_sources),
            true,
        );
        let mut glyphs = Vec::new();
        let mut pops = Vec::new();
        frame.fonts.with_draw_text(text_engine, |engine| {
            if !effect_sources.is_empty() {
                self.emit_quads(world, effect_sources, gpu, atlas, engine, &mut glyphs, |command, quad| {
                    let image = !matches!(command.primitive, CanvasPrimitive::Text { .. });
                    if (image || command.font_entity() == Some(command.entity))
                        && let Some(effect) = effects.get_mut(&(command.entity, image)) { effect.source(command, quad); }
                });
            }
            let mut remaining = commands.as_slice();
            for node in &frame.nodes {
                let count = remaining.iter().take_while(|command| command.entity == node.entity).count();
                let (commands, rest) = remaining.split_at(count);
                remaining = rest;
                let mask = frame.masks.source(node);
                let parent_depth = node.stencil_depth - u8::from(mask.is_some());
                while pops.len() > usize::from(parent_depth) {
                    if let Some(pop) = pops.pop().flatten() { out.push(pop); }
                }
                let root = frame.roots[node.root_index];
                paint_owner(root, out.len());
                let Some(preview) = projection(root) else { continue; };
                let unmasked = unmasked_color_node(frame, world, node);
                let parent_empty = pops.last().is_some_and(Option::is_none);
                if unmasked.is_none() && (node.clipped_out || parent_empty) {
                    if mask.is_some() { pops.push(None); }
                    continue;
                }
                let image_effect = effects.remove(&(node.entity, true));
                let mut text_effect = effects.remove(&(node.entity, false));
                let scrollbar = scrollbar::Appearance::from_frame(self, world, node);
                if commands.is_empty() && mask.is_none() && image_effect.is_none() && text_effect.is_none() && scrollbar.is_none() { continue; }
                // A maskable=false graphic still establishes the original boundary for its descendants.
                // Keep a failed projection on the stack as an empty mask, even while painting this node.
                if unmasked.is_some() && let Some(source) = mask {
                    let pair = if parent_empty { None } else {
                        let boundary = PaintProjection::new(frame, node, &mut clips, None, preview, false);
                        mask_pair(world, source, &boundary, None, parent_depth)
                    };
                    pops.push(pair.map(|(push, pop)| { out.push(push); pop }));
                }
                let node = unmasked.as_ref().unwrap_or(node);
                let mask = mask.filter(|_| unmasked.is_none());
                let parent_depth = node.stencil_depth - u8::from(mask.is_some());
                let soft_clips = frame.clips.soft_chain_id(node.clip_chain).map(|id| {
                    &*soft_chains.entry(id).or_insert_with(|| {
                        frame.clips.soft_chain(id).filter_map(|(rect, softness)| CanvasSoftClip::new(rect.min, rect.max, softness))
                            .collect::<Arc<[_]>>()
                    })
                }).filter(|clips| !clips.is_empty());
                let paint = PaintProjection::new(frame, node, &mut clips, soft_clips, preview, culls_transparent_mesh(world, node.entity));
                if let Some(mask) = mask {
                    let graphic = commands.iter().find(|command| command.mask_source);
                    let Some((push, pop)) = mask_pair(world, mask, &paint, graphic, parent_depth) else {
                        pops.push(None);
                        continue;
                    };
                    append_effect(out, image_effect, &paint, parent_depth);
                    let replacement = commands.iter().copied().filter(|command| command.is_image_source() && !command.mask_source);
                    self.emit_quads(world, replacement, gpu, atlas, engine, &mut glyphs, |command, quad| {
                        let start = out.len();
                        paint.draw(command, quad, parent_depth, out);
                        if out.len() != start && matches!(command.primitive, CanvasPrimitive::RenderTextureFeedback) {
                            crate::render_texture::note_feedback(world, command.entity);
                        }
                    });
                    out.push(push);
                    pops.push(Some(pop));
                } else {
                    append_effect(out, image_effect, &paint, parent_depth);
                }
                let depth = node.stencil_depth;
                if let Some(scrollbar) = scrollbar { scrollbar.append(node, &paint, gpu, atlas, engine, &mut glyphs, out); }
                let commands = commands.iter().copied().filter(|command| !(mask.is_some() && command.is_image_source()));
                self.emit_quads(world, commands, gpu, atlas, engine, &mut glyphs, |command, quad| {
                    if command.font_entity() == Some(command.entity) { append_effect(out, text_effect.take(), &paint, depth); }
                    let start = out.len();
                    paint.draw(command, quad, depth, out);
                    if out.len() != start && matches!(command.primitive, CanvasPrimitive::RenderTextureFeedback) {
                        crate::render_texture::note_feedback(world, command.entity);
                    }
                });
                append_effect(out, text_effect, &paint, depth);
            }
        });
        out.extend(pops.into_iter().rev().flatten());
    }

    #[inline(never)]
    fn append_popup(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine,
        resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>,
    ) {
        let frame = self.frame();
        let mut glyphs = Vec::new();
        let mut clips = Vec::new();
        if let Some(popup) = self.open_dropdown()
            && let Some(node) = frame.node(popup.host.entity) && node.effective_group.effective_alpha > 0.0
            && let Some(root) = frame.root(popup.host.canvas)
        {
            use crate::canvas_dropdown::{filled_caption, popup_root_clip, project_popup_quad};
            let alpha = node.effective_group.effective_alpha;
            let caption = crate::canvas_dropdown::caption_text_entity(world, popup.host.entity).filter(|&entity| frame.owners.get(&entity) == Some(&popup.host.canvas));
            let mut commands = Vec::new();
            let has_filled_icons = node.hit_mask.is_none() && filled_caption(frame, world, root.entity, node.entity).is_some();
            clips.clear();
            let visible_filled_icons = !node.clipped_out && (!has_filled_icons || append_ancestor_clips(frame, node, &mut clips, None));
            clips.push(popup_root_clip(root));
            clips.reverse();
            self.standard.dropdown.draw_popup(frame, root.entity, world, resolve_sprite, |draw| {
                commands.push(CanvasDrawCommand { gradient: None, image_source: false, mask_source: false, entity: popup.host.entity, rect: draw.rect, clip: draw.clip, color: with_alpha(draw.color, alpha),
                    primitive: draw.primitive, projected: true, sectors: draw.sectors, text_source: caption.filter(|_| matches!(draw.primitive, CanvasPrimitive::Text { .. })), authored_font_size: None, sprite_guid: draw.sprite_guid, sprite_slice_id: draw.sprite_slice_id });
            });
            frame.fonts.with_draw_text(text_engine, |engine| self.emit_quads(world, commands, gpu, atlas, engine, &mut glyphs, |command, quad| {
                let filled_icon = has_filled_icons && matches!(command.primitive, CanvasPrimitive::Sprite(_) | CanvasPrimitive::SpriteTile { .. } | CanvasPrimitive::MissingSprite);
                if filled_icon && !visible_filled_icons { return; }
                let clips = if filled_icon { &clips[..] } else { &clips[..1] };
                project_popup_quad(root, quad, command.sectors.as_ref(), clips, |quad| out.push(OrderedPrimitive::Projected(quad)));
            }));
        }
    }
}

fn append_effect(out: &mut Vec<OrderedPrimitive>, effect: Option<EffectHost>, paint: &PaintProjection<'_>, depth: u8) {
    if let Some(primitive) = effect.and_then(|effect| effect.finish(paint)) { out.push(primitive.with_stencil_depth(depth)); }
}

fn mask_pair(world: &World, mask: &crate::canvas_mask::MaskShape, paint: &PaintProjection<'_>, graphic: Option<&CanvasDrawCommand<'_>>, parent_depth: u8)
    -> Option<(OrderedPrimitive, OrderedPrimitive)>
{
    let image = world.get::<UiImage>(mask.entity)?;
    let source = OrderedQuadSource { entity_bits: mask.entity.to_bits(), sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id, sprite_sort_key: None };
    let sprite = mask.sprite;
    let show_graphic = mask.show_graphic && graphic.is_some_and(|command| {
        // One visible mask Image can cover many pieces of the same gradient.
        let rect = command.gradient.map_or(command.rect, |(_, rect)| rect);
        let quad = OrderedQuad::solid(xywh(rect), command.color, 0.0, None);
        !paint.culls_transparent(&command.apply_image_gradient(quad))
    });
    let pieces = mask.regions.iter().filter_map(|region| {
        let [x, y, right, bottom] = region.target;
        let quad = OrderedQuad::sprite([x, y, right - x, bottom - y], sprite.uv_for_source(region.source), graphic.map_or([1.0; 4], |command| command.color), sprite.texture, sprite.filter, None);
        let quad = sprite.isolate_sampling(quad, region.source, region.sample).with_debug_source(source);
        let quad = graphic.map_or(quad, |command| command.apply_image_gradient(quad));
        paint.mask_quad(quad, show_graphic)
    }).collect();
    CanvasMask::new(pieces, mask.cutoff)?.pair(parent_depth, show_graphic)
}
