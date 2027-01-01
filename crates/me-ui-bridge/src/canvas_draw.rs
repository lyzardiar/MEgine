//! Translate Canvas nodes to one back-to-front stream consumed by the GPU quad batch.

use std::collections::HashMap;
use crate::{CanvasFrame, CanvasInlineSpriteAssets, CanvasNode, CanvasRuntime};
use crate::canvas_font::CanvasTextGeometry;
use crate::canvas_sprite_swap::{CanvasSpriteSwap, CanvasSpriteSwapAssets};
use crate::canvas_input_field::{InputVisual, input_text_opacity};
use crate::canvas_image_fill::filled_image;
use crate::canvas_projection::mat4_from_2d;
use bevy_ecs::prelude::*;
use me_base::{AssetGuid, Mat4, SpriteDrawMode, UnitPolygonList};
use me_base::sprite_geometry::{SpriteGeometry, SpriteGeometryIssue, SpriteQuadRegion, warn_sprite_geometry};
use me_gpu::{GlyphAtlas, GpuDevice, OrderedPrimitive, OrderedQuad, OrderedQuadSource, OrientedClip, ProjectedQuad, QuadFilter, TextQuadInstance};
pub use me_render::SpriteTexture as CanvasSprite;
use me_render::{QuadChannel2D, QuadVisualOverrides2D};
use me_scene::{InputContentType, SelectableTransition, UiButton, UiImage, UiInputField, UiText};
use me_ui::pointer::SelectableVisualState;
use me_ui::rect_layout::{clip_bounds, contain_aspect, intersect_rect, snap_rect};
use me_ui::{CanvasRichTextItem, CanvasTextLayout, CanvasTextStyle, FontKind, TextAlign, TextEngine, TextRun, UiRect};

pub(crate) mod drag;
mod effects;
mod gradient;
pub use gradient::evaluate_image_gradient;
use gradient::CanvasGradient;
mod scrollbar;
mod sdf_text;
mod stream;
mod text_lines;
mod tooltip;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod softness_tests;
use effects::{EffectHost, PaintProjection};

#[derive(Clone, Copy, Debug)]
pub enum CanvasPrimitive<'a> {
    Solid { corner_radius: f32 },
    Sprite(CanvasSprite),
    SpriteTile { sprite: CanvasSprite, source: [f32; 4], sample: [f32; 4] },
    RawTexture { texture: u16, uv: [f32; 4], filter: QuadFilter },
    MissingSprite,
    RenderTextureFeedback,
    Text { text: &'a str, font_size: f32, horizontal: TextAlign, layout: CanvasTextLayout, rich: Option<crate::CanvasRichTextPaint<'a>> },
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
    mask_source: bool,
    image_source: bool,
    gradient: Option<(CanvasGradient, UiRect)>,
}

impl<'a> CanvasDrawCommand<'a> {
    pub(crate) fn solid(entity: Entity, rect: UiRect, clip: UiRect, color: [f32; 4], projected: bool) -> Self {
        Self {
            entity, rect, clip, color, primitive: CanvasPrimitive::Solid { corner_radius: 0.0 },
            projected, sectors: None, text_source: None, authored_font_size: None,
            sprite_guid: None, sprite_slice_id: 0, mask_source: false, image_source: false, gradient: None,
        }
    }

    /// Project this command's original quad or its convex fill pieces, preserving their order.
    pub fn project_quad(&self, quad: OrderedQuad, local_to_plane: Mat4, plane_to_clip: Mat4, clips: &[OrientedClip], target_clip: Option<[f32; 4]>, emit: impl FnMut(ProjectedQuad)) {
        project_quad(quad, self.sectors.as_ref(), local_to_plane, plane_to_clip, clips, target_clip, emit);
    }

    pub fn is_image_source(&self) -> bool { self.image_source }

    fn apply_gradient(&self, quad: OrderedQuad) -> OrderedQuad {
        self.gradient.map_or(quad, |(gradient, rect)| gradient.apply(quad, rect))
    }

    fn apply_image_gradient(&self, quad: OrderedQuad) -> OrderedQuad {
        match self.primitive {
            CanvasPrimitive::Solid { .. } | CanvasPrimitive::Sprite(_) | CanvasPrimitive::SpriteTile { .. } => self.apply_gradient(quad),
            _ => quad,
        }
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

fn culls_transparent_mesh(world: &World, entity: Entity) -> bool {
    world.get::<me_scene::CanvasRendererSettings>(entity).is_none_or(|settings| settings.cull_transparent_mesh)
}

/// Only the color pass sees this copy. Layout, raycasts and mask boundaries keep the original node.
fn unmasked_color_node(frame: &CanvasFrame, world: &World, node: &CanvasNode) -> Option<CanvasNode> {
    if !node.clipped_out && node.clip_chain.is_none() && node.stencil_depth == 0 { return None; }
    if world.get::<me_scene::CanvasRendererSettings>(node.entity).is_none_or(|settings| settings.maskable) { return None; }
    let mut color = *node;
    color.clip = Some(frame.roots[node.root_index].projection.visible);
    color.clip_chain = None;
    color.clipped_out = false;
    color.stencil_depth = 0;
    Some(color)
}

fn with_alpha(mut color: [f32; 4], alpha: f32) -> [f32; 4] {
    color[3] *= alpha;
    color
}

impl CanvasFrame {
    pub(crate) fn sliced_or_tiled_image_geometry(&self, node: &CanvasNode, image: &UiImage, sprite: CanvasSprite) -> SpriteGeometry {
        let layout = self.roots[node.root_index].layout;
        let (outer, units) = if node.legacy { (layout.to_target(node.logical_rect, false), layout.target_scale()) } else { (node.local_rect.top_down(), [1.0; 2]) };
        let units_per_pixel = (100.0 / sprite.pixels_per_unit.max(1.0)) / image.effective_pixels_per_unit_multiplier();
        me_ui::image_mask::canvas_image_geometry(outer, image.draw_mode, sprite.size(), sprite.border,
            units.map(|scale| scale * units_per_pixel), false, node.pixel_perfect, image.fill_center)
    }
}

pub(crate) fn simple_image_quad(node: &CanvasNode, image: &UiImage, sprite: CanvasSprite) -> SpriteQuadRegion {
    let mut rect = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
    if image.preserve_aspect {
        rect = contain_aspect(rect, sprite.size());
        if node.pixel_perfect { rect = snap_rect(rect); }
    }
    let source = sprite.source_rect();
    SpriteQuadRegion { target: [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height], source, sample: source }
}

fn region_rect(region: &SpriteQuadRegion) -> UiRect {
    let [x, y, right, bottom] = region.target;
    UiRect { x, y, width: right - x, height: bottom - y }
}

struct ImageVisuals<'a> {
    visuals: Option<&'a QuadVisualOverrides2D>,
    slider_tints: HashMap<Entity, [f32; 4]>,
    toggles: crate::canvas_toggle::ToggleVisuals<'a>,
    dropdowns: HashMap<Entity, crate::canvas_dropdown::DropdownVisualOverride<'a>>,
    drop_tints: HashMap<Entity, [f32; 4]>,
    button_fades: HashMap<Entity, [f32; 4]>,
}

impl<'a> ImageVisuals<'a> {
    fn new(runtime: &CanvasRuntime, world: &'a World) -> Self {
        let frame = runtime.frame();
        let visuals = world.get_resource::<QuadVisualOverrides2D>();
        if frame.nodes.is_empty() {
            return Self {
                visuals,
                slider_tints: HashMap::new(),
                toggles: crate::canvas_toggle::ToggleVisuals::default(),
                dropdowns: HashMap::new(),
                drop_tints: HashMap::new(),
                button_fades: HashMap::new(),
            };
        }
        let state = |entity| runtime.selectable_visual_state(world, entity);
        let slider_tints = if world.components().component_id::<me_scene::UiSlider>().is_some() {
            crate::canvas_slider::slider_tints(frame, world, |entity, _| state(entity))
        } else {
            HashMap::new()
        };
        let toggles = if world.components().component_id::<me_scene::UiToggle>().is_some() {
            crate::canvas_toggle::ToggleVisuals::collect(world, frame, state)
        } else {
            crate::canvas_toggle::ToggleVisuals::default()
        };
        let dropdowns = if world.components().component_id::<me_scene::UiDropdown>().is_some() {
            runtime.standard.dropdown.visual_overrides(frame, world, state)
        } else {
            HashMap::new()
        };
        let drop_tints = if world.components().component_id::<me_scene::UiDropZone>().is_some() {
            runtime.canvas_drop_tints(world)
        } else {
            HashMap::new()
        };
        let button_fades = if runtime.button_tint_fades.is_empty() {
            HashMap::new()
        } else {
            runtime.button_tint_fades.iter().map(|(&entity, &(current, _))| (entity, current)).collect()
        };
        Self { visuals, slider_tints, toggles, dropdowns, drop_tints, button_fades }
    }

    fn sprite_swap(&self, world: &'a World, entity: Entity, button: Option<&'a UiButton>, state: SelectableVisualState) -> Option<(CanvasSpriteSwap<'a>, SelectableVisualState)> {
        self.toggles.sprite_swap(entity).or_else(|| button.filter(|button| button.transition == SelectableTransition::SpriteSwap)
            .and_then(|button| CanvasSpriteSwap::for_button(world, entity, button)).map(|swap| (swap, state)))
    }

    fn tint(&self, entity: Entity, image: &UiImage, field: Option<&UiInputField>, button: Option<&UiButton>, state: SelectableVisualState, uses_swap: bool) -> [f32; 4] {
        let tint = if uses_swap { [1.0; 4] } else if let Some(field) = field {
            // Keep pointer feedback relative to the authored background, including its opacity.
            let shade = |rgb: [f32; 3]| {
                let [r, g, b, a] = field.normal_color;
                [r * rgb[0], g * rgb[1], b * rgb[2], a]
            };
            match state {
                SelectableVisualState::Disabled => field.disabled_color,
                SelectableVisualState::Pressed => shade([0.78, 0.82, 0.90]),
                SelectableVisualState::Focused => field.focused_color,
                SelectableVisualState::Hovered => shade([0.92, 0.95, 1.0]),
                SelectableVisualState::Normal => field.normal_color,
            }
        } else { button.map_or([1.0; 4], |button| {
            self.button_fades.get(&entity).copied().unwrap_or_else(|| match state {
                SelectableVisualState::Normal => button.normal_color,
                SelectableVisualState::Hovered => button.hovered_color,
                SelectableVisualState::Focused => button.focused_color,
                SelectableVisualState::Pressed if button.pressed_color == [0.76, 0.80, 0.88, 1.0] => [0.78, 0.82, 0.90, 1.0],
                SelectableVisualState::Pressed => button.pressed_color,
                SelectableVisualState::Disabled => button.disabled_color,
            })
        }) };
        let image_color = if uses_swap { image.color }
            else { self.visuals.map_or(image.color, |visuals| visuals.tint(entity, QuadChannel2D::Image, image.color)) };
        let slider_tint = self.slider_tints.get(&entity).copied().unwrap_or([1.0; 4]);
        let toggle_tint = self.toggles.color_multiplier(entity);
        let dropdown_tint = self.dropdowns.get(&entity).and_then(|value| value.tint).unwrap_or([1.0; 4]);
        let drop_tint = self.drop_tints.get(&entity).copied().unwrap_or([1.0; 4]);
        let mul = if !uses_swap && field.is_none() {
            button.map_or(1.0, |b| if b.color_multiplier.is_finite() { b.color_multiplier.clamp(0.0, 5.0) } else { 1.0 })
        } else { 1.0 };
        std::array::from_fn(|i| {
            let base = image_color[i] * drop_tint[i]
                * if uses_swap { 1.0 } else { tint[i] * slider_tint[i] * toggle_tint[i] * dropdown_tint[i] };
            if i < 3 { (base * mul).clamp(0.0, 1.0) } else { base }
        })
    }
}

impl CanvasRuntime {
    /// Return the effective Image tint in straight-alpha sRGB before CanvasGroup opacity.
    pub fn effective_image_tint(&self, world: &World, entity: Entity) -> Option<[f32; 4]> {
        let image = world.get::<UiImage>(entity)?;
        if self.frame().node(entity).is_none() { return Some(image.color); }
        let visuals = ImageVisuals::new(self, world);
        let field = world.get::<UiInputField>(entity);
        let button = world.get::<UiButton>(entity);
        let state = if field.is_some() || button.is_some() {
            self.control_visual_state(world, entity, field.and_then(|_| self.hovered_input(world)))
        } else { SelectableVisualState::Normal };
        let uses_swap = visuals.sprite_swap(world, entity, button, state).is_some();
        Some(visuals.tint(entity, image, field, button, state, uses_swap))
    }

    /// Read current visual components so click-driven text/color changes appear in the same frame.
    /// The host resolves asset GUID/path and slice ID against its shared Sprite texture cache.
    #[inline(always)]
    pub fn draw_commands<'a>(&'a self, world: &'a World, mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>) -> Vec<CanvasDrawCommand<'a>> {
        let image_visuals = ImageVisuals::new(self, world);
        self.collect_draw_commands(world, &mut resolve_sprite, &image_visuals, None, None, false)
    }

    #[inline(never)]
    fn collect_draw_commands<'a>(&'a self, world: &'a World, resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>,
        image_visuals: &ImageVisuals<'a>,
        effect_hosts: Option<&HashMap<(Entity, bool), EffectHost>>,
        mut effect_sources: Option<&mut Vec<CanvasDrawCommand<'a>>>,
        replace_scrollbar_images: bool,
    ) -> Vec<CanvasDrawCommand<'a>> {
        let mut commands = Vec::new();
        let ImageVisuals { visuals, ref toggles, ref dropdowns, .. } = *image_visuals;
        let swap_assets = world.get_resource::<CanvasSpriteSwapAssets>();
        let mut hovered_input = None;
        for node in &self.frame().nodes {
            let want_image_source = effect_hosts.is_some_and(|hosts| hosts.contains_key(&(node.entity, true)));
            let want_text_source = effect_hosts.is_some_and(|hosts| hosts.contains_key(&(node.entity, false)));
            let want_any_effect = want_image_source || want_text_source;
            let alpha = node.effective_group.effective_alpha;
            if (!want_any_effect && alpha <= 0.0) || node.local_from_plane.is_none() || toggles.is_suppressed(node.entity) { continue; }
            let unmasked = unmasked_color_node(self.frame(), world, node);
            let inherited_empty = node.clipped_out;
            let node = unmasked.as_ref().unwrap_or(node);
            if node.clipped_out && !want_any_effect { continue; }
            let dropdown = dropdowns.get(&node.entity);
            let projected = !node.legacy;
            let rect = if projected { node.local_rect.top_down() } else { node.target_rect };
            let color_clip = if projected { Some(rect) } else { node.clip };
            let emit_color = alpha > 0.0 && !node.clipped_out && color_clip.and_then(|c| intersect_rect(rect, c)).is_some();
            if !emit_color && !want_any_effect { continue; }
            let clip = color_clip.unwrap_or(rect);
            let visible_rect = intersect_rect(rect, clip).unwrap_or(rect);
            let field = world.get::<UiInputField>(node.entity);
            let button = world.get::<UiButton>(node.entity);
            let input_hover = if field.is_some() { *hovered_input.get_or_insert_with(|| self.hovered_input(world)) } else { None };
            let state = if field.is_some() || button.is_some() { self.control_visual_state(world, node.entity, input_hover) } else { SelectableVisualState::Normal };
            use crate::canvas_dropdown::DropdownCaptionImage;
            let caption_image = dropdown.and_then(|value| value.image.as_ref());
            // Layout omits stencil shapes under an empty clip. A visible mask Image can still
            // paint its own color, but a hidden or invalid source must stay hidden.
            let color_mask = if inherited_empty && let Some(mask) = world.get::<me_scene::UiMask>(node.entity).filter(|mask| mask.enabled) {
                let Ok(Some(shape)) = self.frame().resolve_mask_shape(world, node, world.get::<UiImage>(node.entity), *mask) else { continue; };
                Some(shape)
            } else { None };
            let mask = color_mask.as_ref().or_else(|| self.frame().masks.source(node));
            let swap = image_visuals.sprite_swap(world, node.entity, button, state);
            if let Some(image) = world.get::<UiImage>(node.entity).filter(|_| {
                !(replace_scrollbar_images && scrollbar::replaces_image(self.frame(), node.entity))
                    && mask.map_or(!matches!(caption_image, Some(DropdownCaptionImage::Hidden)), |shape| shape.show_graphic)
            }) {
                let replacement = swap.and_then(|(swap, state)| swap.replacement(state, |reference| {
                    if let Some(assets) = swap_assets {
                        assets.sample(&reference.into()).and_then(Result::ok).map(|loaded| loaded.texture)
                    } else { resolve_sprite(reference.guid, &reference.path, reference.slice_id) }
                }));
                let override_image;
                let image = if let Some((reference, _)) = replacement {
                    override_image = UiImage { sprite_guid: reference.guid, sprite_path: reference.path.clone(), sprite_slice_id: reference.slice_id, ..image.clone() };
                    &override_image
                } else if swap.is_none() && mask.is_none() && let Some(DropdownCaptionImage::Sprite(option)) = caption_image {
                    override_image = me_scene::UiImage { sprite_guid: option.sprite_guid, sprite_path: option.sprite_path.clone(), sprite_slice_id: option.sprite_slice_id, ..image.clone() };
                    &override_image
                } else { image };
                let has_reference = image.sprite_guid.is_some() || !image.sprite_path.is_empty() || image.sprite_slice_id != 0;
                let missing = swap.is_none() && visuals.is_some_and(|visuals| visuals.missing_frame(node.entity, QuadChannel2D::Image).is_some());
                let sprite = replacement.map(|(_, sprite)| sprite).or_else(|| {
                    (mask.is_none() && has_reference && !missing).then(|| resolve_sprite(image.sprite_guid, &image.sprite_path, image.sprite_slice_id)).flatten()
                });
                let base_color = image_visuals.tint(node.entity, image, field, button, state, swap.is_some());
                let color = with_alpha(base_color, alpha);
                let gradient = CanvasGradient::for_rect(image.linear_gradient.as_ref(), rect);
                if image.has_render_texture() && let Some(sample) = crate::render_texture::sample(world, node.entity) {
                    use crate::render_texture::CanvasSample;
                    let (rect, primitive, base_color, color) = match sample {
                        CanvasSample::Sprite(sprite) => (if image.draw_mode == me_base::SpriteDrawMode::Simple { region_rect(&simple_image_quad(node, image, sprite)) } else { rect },
                            CanvasPrimitive::Sprite(sprite), base_color, color),
                        CanvasSample::Missing => (rect, CanvasPrimitive::MissingSprite, [1.0; 4], with_alpha([1.0; 4], alpha)),
                        CanvasSample::Feedback => (rect, CanvasPrimitive::RenderTextureFeedback, [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, alpha]),
                    };
                    push_draw_cmd(&mut commands, &mut effect_sources, emit_color, CanvasDrawCommand { gradient, image_source: true, mask_source: false, entity: node.entity, rect, clip, color, primitive, projected,
                        sectors: None, text_source: None, authored_font_size: None, sprite_guid: crate::render_texture::sample_guid(world, node.entity), sprite_slice_id: 0 },
                        base_color, want_image_source, rect);
                } else if let Some(mask) = mask.filter(|_| replacement.is_none()) {
                    for region in &mask.regions {
                        let r = region_rect(region);
                        let primitive = CanvasPrimitive::SpriteTile { sprite: mask.sprite, source: region.source, sample: region.sample };
                        push_draw_cmd(&mut commands, &mut effect_sources, emit_color, CanvasDrawCommand { gradient, image_source: true, entity: node.entity, rect: r, clip, color, primitive, projected, sectors: None, mask_source: true,
                            text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id },
                            base_color, want_image_source, rect);
                    }
                } else if let Some(arrow) = dropdown.filter(|_| swap.is_none()).and_then(|value| value.arrow) {
                    if emit_color {
                        let layout = me_ui::CanvasTextLayout { line_height_scale: 1.0, vertical: me_ui::TextAlignV::Middle, wrap: false, pixel_perfect: node.pixel_perfect };
                        let primitive = CanvasPrimitive::Text { text: arrow, font_size: rect.height, horizontal: TextAlign::Center, layout, rich: None };
                        commands.push(CanvasDrawCommand { gradient: None, image_source: true, mask_source: false, entity: node.entity, rect, clip: visible_rect, color, primitive, projected, sectors: None,
                            text_source: None, authored_font_size: None, sprite_guid: None, sprite_slice_id: 0 });
                    }
                } else if image.draw_mode == SpriteDrawMode::Filled {
                    let raw = self.frame().raw_fill_rect(node);
                    if want_image_source && clip != rect {
                        if emit_color && let Some(fill) = filled_image(image, sprite, has_reference || missing, raw, clip, node.pixel_perfect) {
                            commands.push(CanvasDrawCommand { gradient, image_source: true, mask_source: false, entity: node.entity, rect: fill.rect, clip: fill.clip, color, primitive: fill.primitive, projected,
                                sectors: fill.sectors, text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id });
                        }
                        if let Some(src) = filled_image(image, sprite, has_reference || missing, raw, rect, node.pixel_perfect)
                            && let Some(sources) = effect_sources.as_mut()
                        {
                            sources.push(CanvasDrawCommand { gradient, image_source: true, mask_source: false, entity: node.entity, rect: src.rect, clip: src.clip, color: base_color, primitive: src.primitive, projected,
                                sectors: src.sectors, text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id });
                        }
                    } else if let Some(fill) = filled_image(image, sprite, has_reference || missing, raw, clip, node.pixel_perfect) {
                        push_draw_cmd(&mut commands, &mut effect_sources, emit_color, CanvasDrawCommand { gradient, image_source: true, mask_source: false, entity: node.entity, rect: fill.rect, clip: fill.clip, color, primitive: fill.primitive, projected,
                            sectors: fill.sectors, text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id },
                            base_color, want_image_source, fill.rect);
                    }
                } else if let Some(sprite) = sprite && image.draw_mode != SpriteDrawMode::Simple {
                    let geometry = self.frame().sliced_or_tiled_image_geometry(node, image, sprite);
                    let warn = |issue| warn_sprite_geometry(image.sprite_guid, &image.sprite_path, image.sprite_slice_id, issue);
                    if geometry.invalid_border { warn(SpriteGeometryIssue::InvalidBorder); }
                    if geometry.tile_limit { warn(SpriteGeometryIssue::TileLimit); }
                    for region in geometry.quads {
                        let r = region_rect(&region);
                        if intersect_rect(r, clip).is_some() || want_image_source {
                            let primitive = CanvasPrimitive::SpriteTile { sprite, source: region.source, sample: region.sample };
                            push_draw_cmd(&mut commands, &mut effect_sources, emit_color && intersect_rect(r, clip).is_some(), CanvasDrawCommand { gradient, image_source: true, mask_source: false, entity: node.entity, rect: r, clip, color, primitive, projected, sectors: None,
                                text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id },
                                base_color, want_image_source, rect);
                        }
                    }
                } else {
                    let mut r = rect;
                    let primitive = if let Some(sprite) = sprite {
                        r = region_rect(&simple_image_quad(node, image, sprite));
                        CanvasPrimitive::Sprite(sprite)
                    } else if has_reference || missing {
                        CanvasPrimitive::MissingSprite
                    } else {
                        CanvasPrimitive::Solid { corner_radius: (image.corner_radius * node.target_scale_y).max(0.0).min(r.width.min(r.height) * 0.5) }
                    };
                    push_draw_cmd(&mut commands, &mut effect_sources, emit_color, CanvasDrawCommand { gradient, image_source: true, mask_source: false, entity: node.entity, rect: r, clip, color, primitive, projected, sectors: None,
                        text_source: None, authored_font_size: None, sprite_guid: image.sprite_guid, sprite_slice_id: image.sprite_slice_id },
                        base_color, want_image_source, rect);
                }
            }
            if emit_color && world.get::<UiImage>(node.entity).is_none() && let Some(raw) = world.get::<me_scene::UiRawImage>(node.entity) {
                #[cfg(feature = "ron-format")]
                let raw_texture = crate::CanvasRawImageAssets::binding(world, node.entity);
                #[cfg(not(feature = "ron-format"))]
                let raw_texture = None;
                let mut raw_rect = rect;
                let primitive = if raw.texture.is_empty() {
                    CanvasPrimitive::Solid { corner_radius: 0.0 }
                } else if let Some((texture, filter)) = raw_texture {
                    let [x, y, w, h] = raw.preview_uv();
                    if raw.preserve_aspect {
                        let aspect = [(w * 10_000.0).round().max(1.0) as u32, (h * 10_000.0).round().max(1.0) as u32];
                        raw_rect = contain_aspect(raw_rect, aspect);
                    }
                    CanvasPrimitive::RawTexture { texture, filter, uv: [x, 1.0 - (y + h), x + w, 1.0 - y] }
                } else {
                    CanvasPrimitive::MissingSprite
                };
                // OrderedQuad accepts an sRGB tint, which the shader decodes before multiplying.
                let mut color = raw.preview_tint();
                if color[0] != 1.0 || color[1] != 1.0 || color[2] != 1.0 {
                    for rgb in &mut color[..3] {
                        if *rgb != 0.0 && *rgb != 1.0 {
                            *rgb = if *rgb <= 0.003_130_8 { *rgb * 12.92 } else { 1.055 * rgb.powf(1.0 / 2.4) - 0.055 };
                        }
                    }
                }
                commands.push(CanvasDrawCommand { gradient: None, image_source: false, mask_source: false, entity: node.entity, rect: raw_rect, clip,
                    color: with_alpha(color, alpha), primitive, projected, sectors: None, text_source: None, authored_font_size: None, sprite_guid: raw.texture.guid, sprite_slice_id: 0 });
            }
            if emit_color {
                crate::canvas_progress_bar::append_fallback_commands(world, node.entity, rect, clip, alpha, projected, &mut commands);
            }
            let mut solid = |rect, clip, color| {
                if emit_color {
                    push_solid(&mut commands, node.entity, rect, clip, with_alpha(color, alpha), projected);
                }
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
                let text_cov = want_text_source && !self.inputs.placeholder_opacity.contains_key(&node.entity)
                    && !dropdown.is_some_and(|value| value.text.is_none() && value.arrow.is_some());
                let text_color = visuals.map_or(text.color, |visuals| visuals.tint(node.entity, QuadChannel2D::Text, text.color));
                if let Some(&owner) = self.frame().input_text_owners.get(&node.entity) {
                    let Some(field) = world.get::<UiInputField>(owner) else { continue; };
                    let Some(visual) = self.inputs.visuals.get(&node.entity).filter(|visual| {
                        visual.owner == owner && visual.password == (field.content_type == InputContentType::Password)
                    }) else { continue; };
                    let edit_style = field.effective_edit_style();
                    for &selection in &visual.selections { solid(selection, visible_rect, edit_style.selection_color); }
                    if !visual.text.is_empty() {
                        let primitive = input_text_primitive(visual, text.font_size * node.target_scale_y);
                        let text_rect = UiRect { x: rect.x - visual.scroll[0], y: rect.y - visual.scroll[1], ..rect };
                        let mut base_color = text_color;
                        base_color[3] *= input_text_opacity(field, field.interactable && self.frame().group_interactable(owner));
                        let color = with_alpha(base_color, alpha);
                        push_draw_cmd(&mut commands, &mut effect_sources, emit_color, CanvasDrawCommand { gradient: None, image_source: false, mask_source: false, entity: node.entity, rect: text_rect, clip: visible_rect, color, primitive, projected, sectors: None, text_source: Some(node.entity), authored_font_size: Some(text.font_size), sprite_guid: None, sprite_slice_id: 0 },
                            base_color, text_cov, text_rect);
                    }
                    if emit_color {
                        for &underline in &visual.underlines { push_solid(&mut commands, node.entity, underline, visible_rect, with_alpha(rgba([56, 189, 248, 255]), alpha), projected); }
                        if let Some(caret) = self.inputs.visible_caret(owner, visual, edit_style.caret_blink_interval_ms) {
                            push_solid(&mut commands, node.entity, caret, visible_rect, with_alpha(edit_style.caret_color, alpha), projected);
                        }
                    }
                    continue;
                }
                let effective = crate::canvas_localization::effective_ui_text(world, node.entity).unwrap_or_default();
                let display = dropdown.and_then(|value| value.text.or_else(|| value.arrow.filter(|_| world.get::<UiImage>(node.entity).is_none()))).unwrap_or(effective);
                if display.is_empty() { continue; }
                let horizontal = crate::canvas_text_links::text_align(text.h_align);
                let layout = crate::canvas_content_fit::canvas_text_layout(text, node.pixel_perfect);
                let rich = if display == effective {
                    let (hover, press) = self.text_link_visual(node.entity);
                    self.frame().rich_paint(world, node.entity, hover, press, text.override_color_tags)
                } else { None };
                let font_size = self.frame().auto_sized_font_size(node.entity).unwrap_or(text.font_size);
                let primitive = CanvasPrimitive::Text { text: rich.map_or(display, |rich| rich.layout.parsed.text()), font_size: font_size * node.target_scale_y, horizontal, layout, rich };
                let mut base_color = text_color;
                base_color[3] *= placeholder_opacity;
                let color = with_alpha(base_color, alpha);
                // The full paint rect is stable across glyphs, line breaks and ancestor clips.
                let gradient = CanvasGradient::for_rect(text.linear_gradient.as_ref(), rect);
                push_draw_cmd(&mut commands, &mut effect_sources, emit_color, CanvasDrawCommand { gradient, image_source: false, mask_source: false, entity: node.entity, rect, clip: visible_rect, color, primitive, projected, sectors: None, text_source: Some(node.entity), authored_font_size: Some(font_size), sprite_guid: None, sprite_slice_id: 0 },
                    base_color, text_cov, rect);
            }
        }
        commands
    }

    /// Legacy adapter for the pixel-aligned Overlay path.
    #[inline(always)]
    pub fn append_quads(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine, mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedQuad>) {
        self.append_quads_dyn(world, gpu, atlas, text_engine, &mut resolve_sprite, out);
    }

    #[inline(never)]
    fn append_quads_dyn(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine, resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedQuad>) {
        let image_visuals = ImageVisuals::new(self, world);
        let commands = self.collect_draw_commands(world, resolve_sprite, &image_visuals, None, None, false);
        let mut commands = commands.into_iter().filter(|command| !command.projected && command.sectors.is_none() && self.frame().node(command.entity)
            .is_some_and(|node| node.stencil_depth == 0 || unmasked_color_node(self.frame(), world, node).is_some()));
        self.frame().fonts.with_draw_text(text_engine, |engine| {
            self.emit_quads_dyn(world, &mut commands, gpu, atlas, engine, &mut Vec::new(), &mut |command, quad| {
                if !quad.canvas_vertices_transparent() || !culls_transparent_mesh(world, command.entity) {
                    out.push(quad);
                }
            });
        });
    }

    #[inline(always)]
    fn emit_quads<'a>(&self, world: &World, commands: impl IntoIterator<Item = CanvasDrawCommand<'a>>, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine, glyphs: &mut Vec<TextQuadInstance>, mut emit: impl FnMut(CanvasDrawCommand<'a>, OrderedQuad)) {
        let mut commands = commands.into_iter();
        self.emit_quads_dyn(world, &mut commands, gpu, atlas, text_engine, glyphs, &mut emit);
    }

    #[inline(never)]
    fn emit_quads_dyn<'a>(&self, world: &World, commands: &mut dyn Iterator<Item = CanvasDrawCommand<'a>>, gpu: &GpuDevice, atlas: &mut GlyphAtlas, text_engine: &mut TextEngine, glyphs: &mut Vec<TextQuadInstance>, emit: &mut dyn FnMut(CanvasDrawCommand<'a>, OrderedQuad)) {
        for command in commands {
            let rect = xywh(command.rect);
            let clip = Some(xywh(command.clip));
            let quad = match command.primitive {
                CanvasPrimitive::Solid { corner_radius } => OrderedQuad::solid(rect, command.color, corner_radius, clip),
                CanvasPrimitive::RenderTextureFeedback => OrderedQuad::solid(rect, command.color, 0.0, clip),
                CanvasPrimitive::Sprite(sprite) => {
                    let source = sprite.source_rect();
                    let (flip_x, flip_y) = world.get::<UiImage>(command.entity).map_or((false, false), |img| (img.flip_x, img.flip_y));
                    let flipped_source = flip_uv(source, flip_x, flip_y);
                    let quad = OrderedQuad::sprite(rect, flip_uv(sprite.uv_rect(), flip_x, flip_y), command.color, sprite.texture, sprite.filter, clip);
                    sprite.isolate_sampling(quad, flipped_source, source)
                }
                CanvasPrimitive::SpriteTile { sprite, source, sample } => {
                    let (flip_x, flip_y) = world.get::<UiImage>(command.entity).map_or((false, false), |img| (img.flip_x, img.flip_y));
                    let flipped_source = flip_uv(source, flip_x, flip_y);
                    let uv = sprite.uv_for_source(flipped_source);
                    let uv_clamp = sprite.uv_clamp(sample);
                    tracing::trace!(target: "me_ui_bridge::canvas_geometry", entity = ?command.entity, target_rect = ?rect, source_rect = ?source, ?uv, ?uv_clamp, "Submit Canvas sprite region");
                    sprite.isolate_sampling(OrderedQuad::sprite(rect, uv, command.color, sprite.texture, sprite.filter, clip), flipped_source, sample)
                }
                CanvasPrimitive::RawTexture { texture, uv, filter } => OrderedQuad::sprite(rect, uv, command.color, texture, filter, clip),
                CanvasPrimitive::MissingSprite => OrderedQuad::missing_sprite(rect, clip)
                    .with_opacity(self.frame().effective_group(command.entity).effective_alpha),
                CanvasPrimitive::Text { .. } => {
                    self.frame().emit_text_quads(world, gpu, atlas, text_engine, &command, glyphs, &mut |quad| emit(command, quad));
                    continue;
                }
            };
            let mut quad = command.apply_image_gradient(quad);
            if command.mask_source {
                // A visible mask can be drawn separately from its stencil write. Keep the
                // same source-alpha test as a combined visible Push, even for a clipped-out shape.
                let cutoff = self.frame().node(command.entity).and_then(|node| self.frame().masks.source(node)).map(|shape| shape.cutoff)
                    .or_else(|| world.get::<me_scene::UiMask>(command.entity).map(|mask| me_ui::image_mask::effective_alpha_cutoff(mask.alpha_cutoff)));
                if let Some(cutoff) = cutoff { quad = quad.with_canvas_mask_cutoff(cutoff); }
            }
            emit(command, quad.with_debug_source(command.debug_source()));
        }
    }
}

impl CanvasRuntime {
    /// None when no eligible text is visible. Otherwise reports if any of it benefits from a denser atlas.
    pub fn scene_text_atlas_requirement(&self, world: &World) -> Option<bool> {
        let frame = self.frame();
        let mut visible = false;
        for node in &frame.nodes {
            if (node.clipped_out && unmasked_color_node(frame, world, node).is_none()) || node.effective_group.effective_alpha <= 0.0
                || self.inputs.placeholder_opacity.get(&node.entity) == Some(&0.0) { continue; }
            let Some(text) = world.get::<UiText>(node.entity) else { continue; };
            if text.rich_text || text.inline_sprites_enabled { continue; }
            let has_text = if frame.input_text_owners.contains_key(&node.entity) {
                self.inputs.visuals.get(&node.entity).is_some_and(|visual| !visual.text.trim().is_empty())
            } else { !crate::canvas_localization::effective_ui_text(world, node.entity).unwrap_or_default().trim().is_empty() };
            let root = frame.roots[node.root_index];
            if has_text && intersect_rect(node.target_rect, root.projection.visible).is_some()
                && let Some(scale) = frame.scene_text_scale(node)
            {
                if scale > 1.0 { return Some(true); }
                visible = true;
            }
        }
        visible.then_some(false)
    }
}

impl CanvasFrame {
    pub fn font_publication_identity(&self) -> (u64, usize) { self.fonts.identity() }

    fn scene_text_scale(&self, node: &CanvasNode) -> Option<f32> {
        let view = self.view()?;
        let root = self.roots[node.root_index];
        if view.id != 0 || view.overlay_preview.is_none() || node.legacy || !root.is_projected_overlay() { return None; }
        root.projection.scene_text_raster_scale(node.paint_to_plane)
    }

    /// Emit atlas glyphs with their base tints. Use `emit_command_text_quads` to include
    /// the per-pixel gradient, decorations and inline sprites in a host-owned projection.
    pub fn emit_command_text(&self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, command: &CanvasDrawCommand<'_>, glyphs: &mut Vec<TextQuadInstance>) {
        self.with_layout_text(|engine| self.emit_command_text_with_engine(gpu, atlas, engine, command, glyphs));
    }

    /// Emit the complete text draw in production paint order for a host-owned projection.
    #[inline(always)]
    pub fn emit_command_text_quads(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, command: &CanvasDrawCommand<'_>, glyphs: &mut Vec<TextQuadInstance>, mut emit: impl FnMut(OrderedQuad)) {
        self.with_layout_text(|engine| self.emit_text_quads(world, gpu, atlas, engine, command, glyphs, &mut emit));
    }

    #[inline(never)]
    fn emit_text_quads(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, engine: &mut TextEngine, command: &CanvasDrawCommand<'_>,
        glyphs: &mut Vec<TextQuadInstance>, emit: &mut dyn FnMut(OrderedQuad),
    ) {
        let clip = Some(xywh(command.clip));
        let source = command.debug_source();
        // Only glyphs and decorations use the text tint. Inline sprites (including
        // their missing-asset outlines) keep their own RGB and shared opacity.
        let ink = |quad| command.apply_gradient(quad).with_debug_source(source);
        if sdf_text::is_sdf_text(world, command) {
            self.emit_sdf_text_quads(world, gpu, atlas, engine, command, emit);
        } else if let CanvasPrimitive::Text { rich: Some(rich), .. } = command.primitive
            && (rich.layout.visible.is_some() || !rich.layout.inline_boxes.is_empty())
            && let Some((run, layout, _, geometry)) = self.command_text_run(command)
        {
            let mut shaping_layout = layout;
            if geometry.is_some_and(|geometry| geometry.logical) { shaping_layout.pixel_perfect = false; }
            let style = CanvasTextStyle { layout: shaping_layout, fonts: self.font_query(command.font_entity()) };
            let assets = world.get_resource::<CanvasInlineSpriteAssets>();
            let emit_item = |item| {
                match item {
                    CanvasRichTextItem::Glyph(mut glyph) => {
                        map_glyph_to_paint(&mut glyph, layout, geometry);
                        emit(ink(OrderedQuad::glyph(glyph.bounds, glyph.uv_rect, glyph.color, clip)));
                    }
                    CanvasRichTextItem::InlineSprite(item) => {
                        sdf_text::emit_inline_sprite(assets, command.entity, &rich, &item, geometry, run.color[3], clip, source, emit);
                    }
                }
            };
            let color = |glyph: &me_ui::RichTextGlyph, color| rich.glyph_color(glyph, color, run.color);
            if let Some(visible) = &rich.layout.visible {
                let raster_scale = geometry.map_or(1.0, CanvasTextGeometry::glyph_raster_scale);
                engine.emit_canvas_visible_items(gpu, atlas, &rich.layout.parsed, run, style, visible, raster_scale, emit_item, color);
            } else {
                engine.emit_shaped_canvas_rich_items(gpu, atlas, &rich.layout.parsed, run, style, &rich.layout.shaped, emit_item, color);
            }
        } else {
            self.emit_command_text_with_engine(gpu, atlas, engine, command, glyphs);
            for glyph in glyphs.drain(..) {
                emit(ink(OrderedQuad::glyph(glyph.bounds, glyph.uv_rect, glyph.color, clip)));
            }
        }
        self.emit_text_lines(world, engine, command, |rect, color| {
            emit(ink(OrderedQuad::solid(xywh(rect), color, 0.0, clip)));
        });
        if let CanvasPrimitive::Text { rich: Some(rich), .. } = command.primitive
            && rich.underline()
            && !command.font_entity().and_then(|owner| world.get::<UiText>(owner)).is_some_and(|text| text.underline)
        {
            for segment in &rich.layout.segments {
                let bounds = [segment.rect.x, segment.underline_y, segment.rect.width, rich.layout.thickness];
                let color = rich.underline_color(segment.span_index, command.color[3]);
                emit(ink(OrderedQuad::solid(bounds, color, 0.0, clip)));
            }
        }
    }

    fn emit_command_text_with_engine(&self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, engine: &mut TextEngine, command: &CanvasDrawCommand<'_>, glyphs: &mut Vec<TextQuadInstance>) {
        let Some((run, layout, edit, geometry)) = self.command_text_run(command) else { return; };
        let start = glyphs.len();
        let mut shaping_layout = layout;
        if geometry.is_some_and(|geometry| geometry.logical) { shaping_layout.pixel_perfect = false; }
        let style = CanvasTextStyle { layout: shaping_layout, fonts: self.font_query(command.font_entity()) };
        if let CanvasPrimitive::Text { rich: Some(rich), .. } = command.primitive {
            let color = |glyph: &me_ui::RichTextGlyph, color| rich.glyph_color(glyph, color, run.color);
            if let Some(visible) = &rich.layout.visible {
                let raster_scale = geometry.map_or(1.0, CanvasTextGeometry::glyph_raster_scale);
                engine.emit_canvas_visible_items(gpu, atlas, &rich.layout.parsed, run, style, visible, raster_scale,
                    |item| { if let CanvasRichTextItem::Glyph(glyph) = item { glyphs.push(glyph); } }, color);
            } else {
                engine.emit_shaped_canvas_rich_text(gpu, atlas, run, style, &rich.layout.shaped, glyphs, color);
            }
        } else if command.projected && engine.is_scene_canvas_atlas(atlas)
            && let Some(scale) = self.node(command.entity).and_then(|node| self.scene_text_scale(node))
            && scale > 1.0
        {
            engine.emit_scene_canvas_text(gpu, atlas, run, style, edit, scale, glyphs);
        } else { engine.emit_canvas_text_with_fonts(gpu, atlas, run, style, edit, glyphs); }
        for glyph in &mut glyphs[start..] { map_glyph_to_paint(glyph, layout, geometry); }
    }

    pub(crate) fn command_text_run<'a>(&self, command: &CanvasDrawCommand<'a>) -> Option<(TextRun<'a>, CanvasTextLayout, bool, Option<CanvasTextGeometry>)> {
        let CanvasPrimitive::Text { text, font_size, horizontal, layout, rich } = command.primitive else { return None; };
        let geometry = command.authored_font_size.and_then(|_| self.node(command.entity)).map(|node| if rich.is_some() {
            CanvasTextGeometry::for_text(node, command.rect, true)
        } else { CanvasTextGeometry::new(self, node, command.rect) });
        let rect = geometry.map_or(command.rect, |geometry| geometry.shape);
        let font_size = command.authored_font_size.filter(|_| geometry.is_some_and(|geometry| geometry.logical)).unwrap_or(font_size);
        let edit = command.authored_font_size.is_some() && self.input_text_owners.contains_key(&command.entity);
        let run = TextRun { text, font_size, font: FontKind::Sans, color: command.color, rect, clip: clip_bounds(command.clip), align: horizontal, ellipsis: false };
        Some((run, layout, edit, geometry))
    }

    /// Layout of the actual draw command, including substituted captions, masks and IME.
    pub fn shape_command_text(&self, command: &CanvasDrawCommand<'_>) -> Option<std::sync::Arc<me_ui::CachedLayout>> {
        if let CanvasPrimitive::Text { rich: Some(rich), .. } = command.primitive { return Some(rich.layout.shaped.clone()); }
        let (run, layout, edit, _) = self.command_text_run(command)?;
        Some(self.fonts.shape(command.font_entity(), run.text, run.font_size, layout, Some(run.rect.width), edit))
    }
}

fn map_glyph_to_paint(glyph: &mut TextQuadInstance, layout: CanvasTextLayout, geometry: Option<CanvasTextGeometry>) {
    let Some(geometry) = geometry.filter(|geometry| geometry.logical) else { return; };
    let [x, y, width, height] = glyph.bounds;
    let paint = geometry.to_paint(UiRect { x, y, width, height });
    let [x, y] = if layout.pixel_perfect { [paint.x.round(), paint.y.round()] } else { [paint.x, paint.y] };
    glyph.bounds = [x, y, paint.width, paint.height];
}

fn append_ancestor_clips(frame: &CanvasFrame, node: &CanvasNode, clips: &mut Vec<OrientedClip>, mut target: Option<&mut UiRect>) -> bool {
    let screen = frame.roots[node.root_index].projection.screen;
    for clip in frame.clips().chain(node.clip_chain) {
        if let Some((rect, screen)) = clip.target_rect.zip(screen) {
            if let Some(target) = target.as_deref_mut() {
                let Some(visible) = intersect_rect(*target, rect) else { return false; };
                *target = visible;
            } else {
                clips.push(OrientedClip::new(xywh(rect), screen.target_from_plane()));
            }
            continue;
        }
        let Some(inv) = clip.plane_to_local else { return false; };
        let size = clip.rect.size();
        clips.push(OrientedClip::new([clip.rect.min[0], clip.rect.min[1], size.x, size.y], mat4_from_2d(inv)));
    }
    true
}

fn push_draw_cmd<'a>(
    commands: &mut Vec<CanvasDrawCommand<'a>>,
    effect_sources: &mut Option<&mut Vec<CanvasDrawCommand<'a>>>,
    emit_color: bool,
    cmd: CanvasDrawCommand<'a>,
    base_color: [f32; 4],
    want_cov: bool,
    cov_clip: UiRect,
) {
    if want_cov && let Some(sources) = effect_sources.as_mut() {
        sources.push(CanvasDrawCommand { color: base_color, clip: cov_clip, ..cmd });
    }
    if emit_color {
        commands.push(cmd);
    }
}

fn push_solid(commands: &mut Vec<CanvasDrawCommand<'_>>, entity: Entity, rect: UiRect, clip: UiRect, color: [f32; 4], projected: bool) {
    if intersect_rect(rect, clip).is_some() {
        commands.push(CanvasDrawCommand { gradient: None, image_source: false, mask_source: false, entity, rect, clip, color, primitive: CanvasPrimitive::Solid { corner_radius: 0.0 }, projected, sectors: None, text_source: None, authored_font_size: None, sprite_guid: None, sprite_slice_id: 0 });
    }
}

fn flip_uv(mut uv: [f32; 4], flip_x: bool, flip_y: bool) -> [f32; 4] {
    if flip_x { uv.swap(0, 2); }
    if flip_y { uv.swap(1, 3); }
    uv
}

fn xywh(rect: UiRect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn input_text_primitive(visual: &InputVisual, font_size: f32) -> CanvasPrimitive<'_> {
    CanvasPrimitive::Text { text: &visual.text, font_size, horizontal: TextAlign::Left, layout: visual.layout, rich: None }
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
        let step = (8.0 * width).max(length / 32.0);
        while offset < length {
            let end = (length - offset).min(dash);
            emit(if horizontal { UiRect { x: edge.x + offset, width: end, ..edge } }
                else { UiRect { y: edge.y + offset, height: end, ..edge } });
            offset += step;
        }
    }
}
