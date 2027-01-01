//! Single-pass Canvas MTSDF glyph emission with inline outline, soft shadow, and bitmap fallback.

use super::gradient::linear_rgba;
use super::{CanvasDrawCommand, CanvasFrame, CanvasPrimitive, clip_bounds, for_each_outline, xywh};
use crate::CanvasInlineSpriteAssets;
use crate::canvas_font::CanvasTextGeometry;
use bevy_ecs::prelude::*;
use me_gpu::{GlyphAtlas, GpuDevice, OrderedQuad, OrderedQuadSource, SdfGlyphParams};
use me_render::sprite_assets::InlineSpriteState;
use me_scene::{UiOutline, UiShadow, UiText, UiTextRenderMode};
use me_ui::{CanvasTextLayout, CanvasTextStyle, SdfGlyphQuad, TextEngine, TextRun, UiRect};

/// Cap dilation strictly inside the `0.5` normalized SDF band.
const MAX_DILATION_SDF: f32 = 0.45;
/// Cap combined `dilation + outline_width_sdf` below `0.5` so saturated border texels never expand.
const MAX_TOTAL_SDF_EXPANSION: f32 = 0.44;
/// Cap outline thickness and shadow softness inside the `0.5` normalized SDF band.
const MAX_SDF_PARAM: f32 = 0.45;
/// Cap quad expansion padding relative to `font_size` so normal drop shadows are not clipped.
const MAX_PAD_EM: f32 = 2.0;

#[inline]
pub(super) fn is_sdf_text(world: &World, command: &CanvasDrawCommand<'_>) -> bool {
    command
        .font_entity()
        .and_then(|owner| world.get::<UiText>(owner))
        .is_some_and(|text| text.render_mode == UiTextRenderMode::Sdf)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_inline_sprite(
    assets: Option<&CanvasInlineSpriteAssets>,
    entity: Entity,
    rich: &crate::CanvasRichTextPaint<'_>,
    item: &me_ui::CanvasInlineSprite<'_>,
    geometry: Option<CanvasTextGeometry>,
    alpha: f32,
    clip: Option<[f32; 4]>,
    source: OrderedQuadSource,
    emit: &mut dyn FnMut(OrderedQuad),
) {
    let Some(reference) = rich.layout.sprites.get(item.key) else { return; };
    let source = OrderedQuadSource { sprite_guid: reference.guid, sprite_slice_id: reference.slice_id, ..source };
    let to_paint = |rect| geometry.map_or(rect, |geometry| geometry.to_paint(rect));
    let color = [1.0, 1.0, 1.0, alpha];
    let sample = assets.and_then(|assets| assets.sample(reference));
    if let (Some(assets), Some(sample)) = (assets, sample) { assets.report(entity, item.key, sample); }
    if let Some(InlineSpriteState::Ready { sprite, .. }) = sample.map(|sample| &sample.state) {
        let sprite = sprite.texture;
        let region = sprite.source_rect();
        let quad = OrderedQuad::sprite(xywh(to_paint(item.rect)), sprite.uv_rect(), color, sprite.texture, sprite.filter, clip);
        emit(sprite.isolate_sampling(quad, region, region).with_debug_source(source));
    } else {
        for_each_outline(item.rect, 1.0, false, |edge| {
            emit(OrderedQuad::solid(xywh(to_paint(edge)), color, 0.0, clip).with_debug_source(source));
        });
    }
}

#[inline]
fn normalized_dilation(value: f32) -> f32 {
    if value.is_finite() { value.clamp(-MAX_DILATION_SDF, MAX_DILATION_SDF) } else { 0.0 }
}

#[inline]
fn normalized_softness(value: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 0.5) } else { 0.0 }
}

#[inline]
fn active_outline(world: &World, entity: Entity) -> Option<UiOutline> {
    world
        .get::<UiOutline>(entity)
        .filter(|effect| effect.enabled && effect.is_valid() && effect.color[3] > 0.0 && effect.width > 0.0)
        .copied()
}

#[inline]
fn active_shadow(world: &World, entity: Entity) -> Option<UiShadow> {
    world
        .get::<UiShadow>(entity)
        .filter(|effect| effect.enabled && effect.is_valid() && effect.color[3] > 0.0)
        .copied()
}

#[inline]
fn inline_sdf_outline(text: &UiText) -> Option<UiOutline> {
    let outline = UiOutline {
        enabled: true,
        color: text.sdf_outline_color,
        width: text.sdf_outline_width,
    };
    (outline.is_valid() && outline.color[3] > 0.0 && outline.width > 0.0).then_some(outline)
}

#[inline]
fn inline_sdf_underlay(text: &UiText) -> Option<UiShadow> {
    let shadow = UiShadow {
        enabled: true,
        color: text.sdf_underlay_color,
        offset: text.sdf_underlay_offset,
        softness: text.sdf_underlay_softness,
    };
    (shadow.is_valid() && shadow.color[3] > 0.0).then_some(shadow)
}

fn map_sdf_glyph_to_paint(glyph: &mut SdfGlyphQuad, layout: CanvasTextLayout, geometry: Option<CanvasTextGeometry>) {
    let Some(geometry) = geometry.filter(|geometry| geometry.logical) else { return; };
    let [x, y, width, height] = glyph.bounds;
    let paint = geometry.to_paint(UiRect { x, y, width, height });
    let [x, y] = if layout.pixel_perfect { [paint.x.round(), paint.y.round()] } else { [paint.x, paint.y] };
    glyph.bounds = [x, y, paint.width, paint.height];
}

/// Convert logical outline/shadow properties into normalized SDF shader units,
/// expanding quad bounds and linearly extrapolating `uv_rect` for shifted/soft shadows
/// while keeping `uv_clamp` strictly locked to the glyph's atlas texel interior.
#[allow(clippy::too_many_arguments)]
fn build_sdf_quad(
    glyph: SdfGlyphQuad,
    font_size_paint: f32,
    unit_scale: [f32; 2],
    dilation: f32,
    edge_softness: f32,
    outline: Option<UiOutline>,
    shadow: Option<UiShadow>,
    group_alpha: f32,
) -> ([f32; 4], [f32; 4], SdfGlyphParams) {
    let px_range = glyph.px_range.max(1e-4);
    let em_scale = glyph.em_scale.max(1e-4);
    let paint_per_sd = (px_range / em_scale) * font_size_paint;
    let inv_paint_per_sd = if paint_per_sd > 1e-4 { 1.0 / paint_per_sd } else { 0.0 };
    let max_outline_sdf = (MAX_TOTAL_SDF_EXPANSION - dilation).clamp(0.0, MAX_SDF_PARAM);

    let (outline_color, outline_width_sdf, outline_pad) = if let Some(outline) = outline {
        let mut color = linear_rgba(outline.color);
        color[3] *= group_alpha;
        let width_paint = outline.width * unit_scale[1];
        let width_sdf = (width_paint * inv_paint_per_sd).clamp(0.0, max_outline_sdf);
        (color, width_sdf, width_paint)
    } else {
        ([0.0; 4], 0.0, 0.0)
    };

    let [x, y, w, h] = glyph.bounds;
    let [u0, v0, u1, v1] = glyph.uv_rect;
    let du_per_paint = (u1 - u0) / w.max(1e-4);
    let dv_per_paint = (v1 - v0) / h.max(1e-4);

    let (shadow_color, shadow_softness_sdf, shadow_uv_offset, shadow_offset_paint, shadow_soft_pad) =
        if let Some(shadow) = shadow {
            let mut color = linear_rgba(shadow.color);
            color[3] *= group_alpha;
            let softness_paint = shadow.softness * unit_scale[1];
            let softness_sdf = (softness_paint * inv_paint_per_sd).clamp(0.0, MAX_SDF_PARAM);
            let dx = shadow.offset[0] * unit_scale[0];
            let dy = shadow.offset[1] * unit_scale[1];
            (color, softness_sdf, [dx * du_per_paint, dy * dv_per_paint], [dx, dy], softness_paint)
        } else {
            ([0.0; 4], 0.0, [0.0; 2], [0.0; 2], 0.0)
        };

    let max_pad = MAX_PAD_EM * font_size_paint.max(0.0);
    let [dx, dy] = shadow_offset_paint;
    let pad_l = ((-dx).max(0.0) + shadow_soft_pad).max(outline_pad).min(max_pad);
    let pad_r = (dx.max(0.0) + shadow_soft_pad).max(outline_pad).min(max_pad);
    let pad_t = ((-dy).max(0.0) + shadow_soft_pad).max(outline_pad).min(max_pad);
    let pad_b = (dy.max(0.0) + shadow_soft_pad).max(outline_pad).min(max_pad);

    let expanded_bounds = [x - pad_l, y - pad_t, w + pad_l + pad_r, h + pad_t + pad_b];
    let expanded_uv = [
        u0 - pad_l * du_per_paint,
        v0 - pad_t * dv_per_paint,
        u1 + pad_r * du_per_paint,
        v1 + pad_b * dv_per_paint,
    ];
    let params = SdfGlyphParams {
        px_range,
        dilation,
        edge_softness,
        uv_clamp: glyph.uv_clamp,
        outline_color,
        outline_width_sdf,
        shadow_color,
        shadow_softness_sdf,
        shadow_uv_offset,
    };
    (expanded_bounds, expanded_uv, params)
}

impl CanvasFrame {
    pub(super) fn emit_sdf_text_quads(
        &self,
        world: &World,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        engine: &mut TextEngine,
        command: &CanvasDrawCommand<'_>,
        emit: &mut dyn FnMut(OrderedQuad),
    ) {
        let Some(owner) = command.font_entity() else { return; };
        let Some(text_component) = world.get::<UiText>(owner) else { return; };
        let Some((run, layout, edit, geometry)) = self.command_text_run(command) else { return; };
        let mut shaping_layout = layout;
        if geometry.is_some_and(|geometry| geometry.logical) { shaping_layout.pixel_perfect = false; }
        let style = CanvasTextStyle { layout: shaping_layout, fonts: self.font_query(command.font_entity()) };
        let raster_scale = geometry.map_or(1.0, CanvasTextGeometry::glyph_raster_scale);
        let clip = Some(xywh(command.clip));
        let source = command.debug_source();

        let mut sdf_glyphs = Vec::new();
        if let CanvasPrimitive::Text { rich: Some(rich), .. } = command.primitive {
            let color = |glyph: &me_ui::RichTextGlyph, color| rich.glyph_color(glyph, color, run.color);
            let (sprite_run, shaped_layout) = if let Some(visible) = &rich.layout.visible {
                (TextRun { rect: visible.text_rect(), clip: clip_bounds(command.clip), ..run }, visible.layout())
            } else {
                (run, &*rich.layout.shaped)
            };
            engine.emit_shaped_canvas_sdf_glyphs(gpu, atlas, sprite_run, shaping_layout, shaped_layout, raster_scale, &mut sdf_glyphs, color);
            if !rich.layout.inline_boxes.is_empty() {
                let assets = world.get_resource::<CanvasInlineSpriteAssets>();
                for item in shaped_layout.canvas_inline_sprites(&rich.layout.parsed, sprite_run, shaping_layout) {
                    emit_inline_sprite(assets, command.entity, &rich, &item, geometry, run.color[3], clip, source, emit);
                }
            }
        } else {
            let shaped = engine.shape_canvas_text(run.text, run.font_size, run.font, style, Some(run.rect.width), edit);
            engine.emit_shaped_canvas_sdf_glyphs(gpu, atlas, run, shaping_layout, &shaped, raster_scale, &mut sdf_glyphs, |_, color| color);
        }

        let group_alpha = self.effective_group(command.entity).effective_alpha;
        let outline = inline_sdf_outline(text_component).or_else(|| active_outline(world, owner));
        let shadow = inline_sdf_underlay(text_component).or_else(|| active_shadow(world, owner));
        let dilation = normalized_dilation(text_component.sdf_dilation);
        let edge_softness = normalized_softness(text_component.sdf_softness);
        let node_scale_y = self.node(command.entity).map_or(1.0, |node| node.target_scale_y);
        let (unit_scale, size_scale_y) = if let Some(geometry) = geometry.filter(|geometry| geometry.logical) {
            (geometry.scale, geometry.scale[1])
        } else {
            ([node_scale_y; 2], 1.0)
        };

        for mut glyph in sdf_glyphs {
            map_sdf_glyph_to_paint(&mut glyph, layout, geometry);
            if glyph.is_sdf {
                let font_size_paint = if glyph.font_size.is_finite() && glyph.font_size > 0.0 {
                    glyph.font_size * size_scale_y
                } else {
                    run.font_size * size_scale_y
                };
                // `kind == 8u` reuses the `CANVAS_GRADIENT` attribute slots for outline/shadow colors,
                // so per-glyph tint sampling is intentional for SDF text.
                let face_color = command
                    .gradient
                    .map_or(glyph.color, |(gradient, rect)| gradient.sample_srgb_tint(rect, glyph.bounds, glyph.color));
                let (bounds, uv_rect, params) = build_sdf_quad(
                    glyph,
                    font_size_paint,
                    unit_scale,
                    dilation,
                    edge_softness,
                    outline,
                    shadow,
                    group_alpha,
                );
                emit(OrderedQuad::sdf_glyph(bounds, uv_rect, face_color, clip, params).with_debug_source(source));
            } else {
                let quad = command.apply_gradient(OrderedQuad::glyph(glyph.bounds, glyph.uv_rect, glyph.color, clip));
                emit(quad.with_debug_source(source));
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "expected {b}, got {a}");
    }

    #[test]
    fn build_sdf_quad_expands_bounds_extrapolates_uv_and_converts_colors_to_linear() {
        let base = SdfGlyphQuad {
            bounds: [100.0, 50.0, 40.0, 40.0],
            uv_rect: [0.2, 0.3, 0.6, 0.7],
            uv_clamp: [0.205, 0.305, 0.595, 0.695],
            color: [1.0, 1.0, 1.0, 1.0],
            clip_rect: [0.0, 0.0, 320.0, 180.0],
            px_range: 8.0,
            font_size: 48.0,
            em_scale: 48.0,
            is_sdf: true,
        };
        let outline = UiOutline { enabled: true, color: [0.0, 0.5, 1.0, 0.8], width: 2.0 };
        let shadow = UiShadow { enabled: true, color: [0.5, 0.0, 0.0, 0.6], offset: [6.0, -4.0], softness: 2.0 };
        let (bounds, uv, params) = build_sdf_quad(base, 48.0, [1.0, 1.0], 0.05, 0.02, Some(outline), Some(shadow), 0.5);

        // At font_size == em_scale (48.0), 1 SD == px_range (8.0) logical units.
        approx(params.outline_width_sdf, 0.25);
        approx(params.shadow_softness_sdf, 0.25);
        approx(params.dilation, 0.05);
        approx(params.edge_softness, 0.02);

        // Outline & shadow colors must be linear RGB with alpha modulated by group_alpha (0.5).
        approx(params.outline_color[0], 0.0);
        approx(params.outline_color[1], ((0.5_f32 + 0.055) / 1.055).powf(2.4));
        approx(params.outline_color[2], 1.0);
        approx(params.outline_color[3], 0.4);
        approx(params.shadow_color[0], ((0.5_f32 + 0.055) / 1.055).powf(2.4));
        approx(params.shadow_color[3], 0.3);

        // Expansion pads left/bottom by max(softness, outline)=2.0, right by 6+2=8, top by 4+2=6.
        assert_eq!(bounds, [98.0, 44.0, 50.0, 48.0]);
        // UV must remain anchored 1:1 on the original glyph edges while uv_clamp stays locked.
        let du = (0.6 - 0.2) / 40.0;
        let dv = (0.7 - 0.3) / 40.0;
        approx(params.shadow_uv_offset[0], 6.0 * du);
        approx(params.shadow_uv_offset[1], -4.0 * dv);
        approx(uv[0], 0.2 - 2.0 * du);
        approx(uv[1], 0.3 - 6.0 * dv);
        approx(uv[2], 0.6 + 8.0 * du);
        approx(uv[3], 0.7 + 2.0 * dv);
        assert_eq!(params.uv_clamp, base.uv_clamp);
    }

    #[cfg(feature = "font")]
    mod render_tests {
        use super::super::*;
        use crate::canvas_draw::effects::EffectHost;
        use crate::{CanvasRuntime, CanvasView, CanvasViewport};
        use me_app::{App, CorePlugin};
        use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
        use me_gpu::{
            BindlessTextureTable, CanvasEffectStats, GpuDeviceConfig, OffscreenCaptureTarget,
            OrderedPrimitive, OrderedPrimitivePass, OrderedQuadRenderer, OrderedQuadSpace, wgpu,
        };
        use me_render::{Camera3D, CameraClearFlags, CameraProjection, ExtractedScene, RenderPlugin};
        use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectTransform, RuntimeCanvasCameraBinding, UiCanvas, UiTextAlignH};

        const SIZE: [u32; 2] = [320, 180];

        fn rect(x: f32, y: f32, width: f32, height: f32) -> RectTransform {
            RectTransform {
                anchor_min: [0.0, 1.0],
                anchor_max: [0.0, 1.0],
                pivot: [0.0, 1.0],
                size_delta: [width, height],
                anchored_position: [x, -y],
                ..Default::default()
            }
        }

        #[test]
        fn sdf_text_skips_effect_host_and_renders_single_pass_while_bitmap_keeps_effect_host() {
            let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig::default()) else { return; };
            let mut textures = BindlessTextureTable::new(&gpu, 8);
            let mut glyphs = GlyphAtlas::new(&gpu, 512);
            let mut text = me_ui::TextEngine::new();
            let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
            let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);

            let mut world = World::new();
            let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
            let label = world.spawn((
                ParentEntity(root),
                rect(40.0, 40.0, 120.0, 80.0),
                UiText {
                    text: "O".into(),
                    font_size: 48.0,
                    color: [1.0, 1.0, 1.0, 1.0],
                    render_mode: UiTextRenderMode::Sdf,
                    ..Default::default()
                },
                UiOutline { enabled: true, color: [0.0, 1.0, 1.0, 1.0], width: 2.0 },
                UiShadow { enabled: true, color: [1.0, 0.0, 0.0, 1.0], offset: [8.0, 6.0], softness: 2.0 },
            )).id();

            let mut runtime = CanvasRuntime::default();
            runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
            assert!(EffectHost::collect(runtime.frame(), &world).is_empty(), "SDF text must skip offscreen EffectHost");

            let mut stream = Vec::new();
            runtime.append_primitives(&world, &gpu, &mut glyphs, &mut text, |_, _, _| None, &mut stream);
            assert!(stream.iter().any(|p| matches!(p, OrderedPrimitive::Quad(_))));
            assert!(stream.iter().all(|p| !matches!(p, OrderedPrimitive::CanvasEffect(_))));

            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let (_, stats) = renderer.render_canvas_primitives(&gpu, &mut encoder, &mut textures, OrderedPrimitivePass {
                target: &target.view,
                space: OrderedQuadSpace::Screen(SIZE),
                primitives: &stream,
                glyph_atlas: Some(&glyphs),
                clear: Some(wgpu::Color::TRANSPARENT),
            }, None, None);
            gpu.queue.submit([encoder.finish()]);
            let pixels = target.readback_rgba8(&gpu).unwrap();
            assert_eq!(stats.coverage_hosts, 0);

            let mut has_cyan = false;
            let mut has_red = false;
            let mut has_white = false;
            for px in pixels.chunks_exact(4) {
                if px[3] == 0 { continue; }
                if px[0] > 200 && px[1] > 200 && px[2] > 200 { has_white = true; }
                if px[1] > px[0].saturating_add(40) && px[2] > px[0].saturating_add(40) { has_cyan = true; }
                if px[0] > px[1].saturating_add(40) && px[0] > px[2].saturating_add(40) { has_red = true; }
            }
            assert!(has_white && has_cyan && has_red, "expected white face, cyan outline, and red shadow (w={has_white}, c={has_cyan}, r={has_red})");

            // Switching back to Bitmap must restore the offscreen EffectHost pipeline.
            world.get_mut::<UiText>(label).unwrap().render_mode = UiTextRenderMode::Bitmap;
            runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
            let hosts = EffectHost::collect(runtime.frame(), &world);
            assert!(hosts.contains_key(&(label, false)), "Bitmap text must retain offscreen EffectHost");
            let mut bitmap_stream = Vec::new();
            runtime.append_primitives(&world, &gpu, &mut glyphs, &mut text, |_, _, _| None, &mut bitmap_stream);
            assert!(bitmap_stream.iter().any(|p| matches!(p, OrderedPrimitive::CanvasEffect(_))));
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let (_, bitmap_stats) = renderer.render_canvas_primitives(&gpu, &mut encoder, &mut textures, OrderedPrimitivePass {
                target: &target.view,
                space: OrderedQuadSpace::Screen(SIZE),
                primitives: &bitmap_stream,
                glyph_atlas: Some(&glyphs),
                clear: Some(wgpu::Color::TRANSPARENT),
            }, None, None);
            gpu.queue.submit([encoder.finish()]);
            assert_eq!(bitmap_stats.coverage_hosts, 1);
        }

        #[test]
        fn world_space_sdf_text_emits_projected_quads_without_effect_host() {
            let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig::default()) else { return; };
            let mut textures = BindlessTextureTable::new(&gpu, 8);
            let mut glyphs = GlyphAtlas::new(&gpu, 512);
            let mut text = me_ui::TextEngine::new();
            let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
            let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);

            let mut app = App::new();
            app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
            let camera = app.world.spawn((
                Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 5.0, clear_flags: CameraClearFlags::SolidColor, ..Default::default() },
                LocalTransform::from_translation(me_base::Vec3::new(0.0, 0.0, 10.0)),
                WorldTransform::IDENTITY,
            )).id();
            let canvas = app.world.spawn((
                UiCanvas { render_mode: CanvasRenderMode::WorldSpace, camera_binding: RuntimeCanvasCameraBinding::bind(camera), ..Default::default() },
                RectTransform { size_delta: [400.0, 200.0], ..Default::default() },
                LocalTransform::from_trs(me_base::Vec3::ZERO, me_base::Quat::IDENTITY, me_base::Vec3::splat(2.0)),
                WorldTransform::IDENTITY,
            )).id();
            app.world.spawn((
                ParentEntity(canvas),
                RectTransform { size_delta: [300.0, 120.0], ..Default::default() },
                UiText {
                    text: "W".into(),
                    font_size: 64.0,
                    color: [1.0, 1.0, 1.0, 1.0],
                    render_mode: UiTextRenderMode::Sdf,
                    ..Default::default()
                },
                UiOutline { enabled: true, color: [0.0, 1.0, 1.0, 1.0], width: 2.0 },
                UiShadow { enabled: true, color: [1.0, 0.0, 0.0, 1.0], offset: [6.0, 6.0], softness: 2.0 },
            ));
            app.tick_edit_only();

            let view = CanvasView::from_extracted(1, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0), app.world.resource::<ExtractedScene>(), 4096);
            let mut runtime = CanvasRuntime::default();
            runtime.layout_frame(&mut app.world, view);
            assert!(EffectHost::collect(runtime.frame(), &app.world).is_empty());

            let mut stream = Vec::new();
            runtime.append_primitives(&app.world, &gpu, &mut glyphs, &mut text, |_, _, _| None, &mut stream);
            assert!(stream.iter().any(|p| matches!(p, OrderedPrimitive::Projected(_))));
            assert!(stream.iter().all(|p| !matches!(p, OrderedPrimitive::CanvasEffect(_))));

            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let (_, stats) = renderer.render_canvas_primitives(&gpu, &mut encoder, &mut textures, OrderedPrimitivePass {
                target: &target.view,
                space: OrderedQuadSpace::Screen(SIZE),
                primitives: &stream,
                glyph_atlas: Some(&glyphs),
                clear: Some(wgpu::Color::TRANSPARENT),
            }, None, None);
            gpu.queue.submit([encoder.finish()]);
            assert_eq!(stats, CanvasEffectStats::default());
            let pixels = target.readback_rgba8(&gpu).unwrap();
            assert!(pixels.chunks_exact(4).any(|px| px[3] > 0), "WorldSpace SDF text should render visible pixels");
        }

        fn render_sdf_scene(label_text: UiText, outline: Option<UiOutline>, shadow: Option<UiShadow>) -> Option<(Vec<OrderedPrimitive>, Vec<u8>)> {
            let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).ok()?;
            let mut textures = BindlessTextureTable::new(&gpu, 8);
            let mut glyphs = GlyphAtlas::new(&gpu, 512);
            let mut text = me_ui::TextEngine::new();
            let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
            let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
            let mut world = World::new();
            let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
            let mut entity = world.spawn((ParentEntity(root), rect(28.0, 14.0, 200.0, 100.0), label_text));
            if let Some(o) = outline { entity.insert(o); }
            if let Some(s) = shadow { entity.insert(s); }
            let mut runtime = CanvasRuntime::default();
            runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
            let mut stream = Vec::new();
            runtime.append_primitives(&world, &gpu, &mut glyphs, &mut text, |_, _, _| None, &mut stream);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            renderer.render_canvas_primitives(&gpu, &mut encoder, &mut textures, OrderedPrimitivePass {
                target: &target.view,
                space: OrderedQuadSpace::Screen(SIZE),
                primitives: &stream,
                glyph_atlas: Some(&glyphs),
                clear: Some(wgpu::Color::TRANSPARENT),
            }, None, None);
            gpu.queue.submit([encoder.finish()]);
            Some((stream, target.readback_rgba8(&gpu).unwrap()))
        }

        #[test]
        fn sdf_text_extreme_outline_shadow_dilation_has_no_box_artifact() {
            let Some((stream, pixels)) = render_sdf_scene(
                UiText { text: "O".into(), font_size: 48.0, color: [1.0; 4], h_align: UiTextAlignH::Center, render_mode: UiTextRenderMode::Sdf, sdf_dilation: 0.2, ..Default::default() },
                Some(UiOutline { enabled: true, color: [0.0, 1.0, 1.0, 1.0], width: 4.0 }),
                Some(UiShadow { enabled: true, color: [1.0, 0.0, 0.0, 1.0], offset: [0.0, 0.0], softness: 10.0 }),
            ) else { return; };
            let bounds = stream.iter().find_map(|p| match p {
                OrderedPrimitive::Quad(q) => q.canvas_coverage_bounds(),
                _ => None,
            }).expect("emitted SDF quad");
            let [l, t, r, b] = [bounds[0].floor() as u32, bounds[1].floor() as u32, bounds[2].ceil() as u32, bounds[3].ceil() as u32];
            let alpha = |x: u32, y: u32| pixels[((y * SIZE[0] + x) * 4 + 3) as usize];
            for x in l..r {
                assert_eq!(alpha(x, t), 0, "top edge box leak at ({x},{t})");
                assert_eq!(alpha(x, b - 1), 0, "bottom edge box leak at ({x},{})", b - 1);
            }
            for y in t..b {
                assert_eq!(alpha(l, y), 0, "left edge box leak at ({l},{y})");
                assert_eq!(alpha(r - 1, y), 0, "right edge box leak at ({},{y})", r - 1);
            }
            assert!(pixels.chunks_exact(4).any(|px| px[3] > 200), "interior glyph should remain visible");
        }

        #[test]
        fn hollow_sdf_text_renders_visible_outline_with_default_cull_transparent_mesh() {
            let Some((stream, pixels)) = render_sdf_scene(
                UiText { text: "H".into(), font_size: 48.0, color: [1.0, 1.0, 1.0, 0.0], render_mode: UiTextRenderMode::Sdf, ..Default::default() },
                Some(UiOutline { enabled: true, color: [0.0, 1.0, 1.0, 1.0], width: 2.0 }),
                None,
            ) else { return; };
            assert!(stream.iter().any(|p| matches!(p, OrderedPrimitive::Quad(_))), "hollow SDF text must not be culled");
            assert!(pixels.chunks_exact(4).any(|px| px[3] > 0 && px[1] > 100 && px[2] > 100), "expected visible cyan outline");
            assert!(!pixels.chunks_exact(4).any(|px| px[3] > 200 && px[0] > 200 && px[1] > 200 && px[2] > 200), "face must stay transparent");
        }

        #[test]
        fn rich_sdf_text_size_spans_emit_distinct_scaled_glyph_bounds() {
            let Some((stream, _)) = render_sdf_scene(
                UiText { text: "<size=16>A</size><size=48>A</size>".into(), font_size: 24.0, rich_text: true, color: [1.0; 4], h_align: UiTextAlignH::Center, render_mode: UiTextRenderMode::Sdf, ..Default::default() },
                None,
                None,
            ) else { return; };
            let rects: Vec<[f32; 4]> = stream.iter().filter_map(|p| match p {
                OrderedPrimitive::Quad(q) => q.canvas_coverage_bounds(),
                _ => None,
            }).collect();
            assert_eq!(rects.len(), 2, "expected 2 rich SDF glyph quads, got {rects:?}");
            let (w0, h0) = (rects[0][2] - rects[0][0], rects[0][3] - rects[0][1]);
            let (w1, h1) = (rects[1][2] - rects[1][0], rects[1][3] - rects[1][1]);
            assert!((w1 / w0 - 3.0).abs() < 0.1 && (h1 / h0 - 3.0).abs() < 0.1, "expected 3x size span bounds: {rects:?}");
        }
    }
}
