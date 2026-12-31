//! Frame rendering and three-tier UI/viewport GPU compositing for `EditorCompositor`.

use super::{
    Arc, BlitParams, DebugBlit, EditorCompositor, ExtractedScene, Frame2dStats, FrameDebugTarget,
    LiveGpuTimingSink, LodHudContext, LodHudPaint, LodViewportPlans, PREVIEW_VIEW_ID,
    PaintOutput, ViewportBlitRenderer, ViewportOverlayConfig, dock_outputs, frame_debugger_view,
    inspector_preview, lod_viewport, thumbnails, viewport_overlay, wgpu,
};
#[cfg(test)]
use super::project_probe;

impl EditorCompositor {
    pub fn render_frame(
        &mut self,
        scenes: &[(u32, &ExtractedScene, u32, u32)],
        overlay: ViewportOverlayConfig,
        game_gizmos: bool,
        paint: &PaintOutput,
        swapchain_view: &wgpu::TextureView,
        swapchain_size: [u32; 2],
    ) -> Option<Frame2dStats> {
        self.render_composite(scenes, overlay, game_gizmos, paint, swapchain_view, swapchain_size, None, &[None, None], None, (0, None), None)
    }

    pub(crate) fn set_external_frame(&mut self, pixels: Option<&Arc<image::RgbaImage>>) {
        let Some(pixels) = pixels else { self.external_frame = None; return; };
        if self.external_frame.as_ref().is_some_and(|(previous, _)| Arc::ptr_eq(previous, pixels)) { return; }
        let size = wgpu::Extent3d { width: pixels.width(), height: pixels.height(), depth_or_array_layers: 1 };
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("external-project-preview"), size, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        self.gpu.queue.write_texture(texture.as_image_copy(), pixels.as_raw(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * size.width), rows_per_image: Some(size.height) }, size);
        self.external_frame = Some((Arc::clone(pixels), texture.create_view(&Default::default())));
        self.ensure_blitter(crate::external_project_ui::VIEW_ID);
    }

    pub(super) fn render_composite(
        &mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], overlay: ViewportOverlayConfig,
        game_gizmos: bool, paint: &PaintOutput, swapchain_view: &wgpu::TextureView, swapchain_size: [u32; 2],
        debug: Option<DebugBlit<'_>>, lod_plans: &LodViewportPlans, lod_hud: Option<LodHudContext>, (profile_id, mut timing): (u32, Option<LiveGpuTimingSink<'_>>),
        inspector: Option<inspector_preview::Key>,
    ) -> Option<Frame2dStats> {
        me_base::profile_function!();
        // Profiling Scene or Game must not force a static Inspector submission:
        // it would evict the sampled scene's shadow history every frame.
        let mut inspector = inspector.filter(|_| debug.is_none() && !(profile_id == 1 && timing.is_some()));
        if inspector.is_none() { self.inspector_preview = None; }
        let mut overlay = overlay;
        overlay.show_gizmos &= !self.canvas.tile_brush_active;
        if self.canvas.tile_brush_active { overlay.gizmo_origin = None; }
        let texture_limit = self.gpu.device.limits().max_texture_dimension_2d;
        let mut pixel_game = false;
        let mut game_stats = None;
        self.lighting_stats = Default::default();
        self.skin_telemetry.clear();
        self.scene_renderer.prepare_viewport_shadows(scenes.iter().filter_map(|&(id, scene, w, h)| {
            (matches!(id, 0 | 2) && w > 0 && h > 0 && debug.as_ref().is_none_or(|d| d.target != id)).then_some(scene)
        }));
        for &(view_id, scene, w, h) in scenes {
            if w == 0 || h == 0 || debug.as_ref().is_some_and(|debug| debug.target == view_id) { continue; }
            self.ensure_blitter(view_id);
            let layout = if view_id == 2 { scene.pixel_perfect_layout([w, h], texture_limit).ok().flatten() } else { None };
            if layout.is_some() {
                self.pixel_game_blitter.get_or_insert_with(|| ViewportBlitRenderer::new_nearest(&self.gpu, self.output_format));
                pixel_game = true;
            }
            let [width, height] = self.viewport_target_size(view_id, scene, [w, h]);
            self.ensure_viewport_size(view_id, width, height);
            if let Some(rt) = self.viewports.iter().find(|v| v.view_id == view_id) {
                if view_id == 1 && inspector.is_some() && self.inspector_preview == inspector {
                    // Only skip the offscreen draw. Normal UI blitting below still
                    // samples this same persistent attachment at today's slot rect.
                    #[cfg(test)]
                    project_probe::inspector_reused([width, height]);
                    continue;
                }
                let target = me_render::FrameTarget { color: &rt.view, depth: Some(&rt.depth_view), size: [rt.width, rt.height], format: self.output_format };
                let lod = lod_viewport::view_index(view_id).and_then(|index| lod_plans[index].as_ref());
                let primitives = self.canvas.primitives(view_id);
                let atlas = if view_id == 0 { self.canvas.scene_glyph_atlas().unwrap_or(&self.canvas_atlas) }
                    else { &self.canvas_atlas };
                let canvas = me_render::CanvasDraw { primitives, glyph_atlas: (!primitives.is_empty()).then_some(atlas) };
                let preview = if view_id == 0 { self.scene_lighting_preview } else { me_render::Lighting2DPreview::Enabled };
                let mut sink = if view_id == profile_id { timing.take() } else { None };
                let trace = self.lod_draws.is_some() && matches!(view_id, 0 | 2);
                #[cfg(test)]
                let view_probe = project_probe::ViewRenderSample::begin(self.scene_renderer.probe_urp_allocations());
                let stats = if let Some(screen) = self.canvas.game_screen.as_ref().filter(|_| view_id == 2) {
                    match screen.with_draws(scene, primitives, &self.canvas.game_spans, canvas.glyph_atlas, |input| {
                        if let Some(draws) = self.lod_draws.as_mut() {
                            let (stats, evidence) = self.scene_renderer.render_camera_stack_2d_with_draw_evidence(input, target, lod)?;
                            draws.push(evidence);
                            Ok(stats)
                        } else if let Some(sink) = &mut sink { self.scene_renderer.render_camera_stack_2d_profiled(input, target, sink, lod) }
                        else if let Some(plan) = lod { self.scene_renderer.render_camera_stack_2d_with_lod_plan(input, target, plan) }
                        else { self.scene_renderer.render_camera_stack_2d(input, target) }
                    }) {
                        Ok(stats) => {
                            self.lighting_stats.multi_camera_game = stats.members.len() > 1;
                            stats.frame_2d()
                        }
                        Err(error) => { tracing::error!(%error, "Game camera stack presentation failed"); continue; }
                    }
                } else if trace {
                    let viewport = if view_id == 0 { FrameDebugTarget::SceneView } else { FrameDebugTarget::GameView };
                    let (stats, evidence) = self.scene_renderer.render_frame_with_draw_evidence(scene, target, canvas, viewport, preview, lod);
                    self.lod_draws.as_mut().unwrap().push(evidence);
                    stats
                } else if let Some(sink) = &mut sink {
                    self.scene_renderer.render_frame_profiled_lod(scene, target, canvas, preview, sink, lod)
                } else if let Some(plan) = lod {
                    self.scene_renderer.render_frame_with_draws_lod_plan(scene, target, canvas, preview, plan)
                } else { self.scene_renderer.render_frame_with_draws_lighting(scene, target, canvas, preview, None) };
                #[cfg(test)]
                if let Some(probe) = view_probe {
                    probe.record(view_id, [width, height], self.scene_renderer.probe_urp_allocations());
                }
                if sink.is_some() && let Some(geometry) = stats.geometry {
                    tracing::trace!(target: "me_editor::native_profiler", view_id, mesh_draws = geometry.mesh_draws,
                        shadow_draws = geometry.shadow_draws, reused_shadow_views = geometry.reused_shadow_views, "profiled viewport geometry");
                }
                if view_id == 1 {
                    self.inspector_preview = inspector.take().filter(|_| stats.geometry.is_some_and(|g| g.mesh_draws > 0));
                }
                if view_id == 0 || view_id == 2 {
                    for draw in scene.draws.iter().filter(|draw| draw.skin.is_some()) {
                        if let Some(telemetry) = self.scene_renderer.skin_instance_telemetry(draw.entity) {
                            self.skin_telemetry.entry(draw.entity).or_insert(telemetry);
                        }
                    }
                }
                self.lighting_stats.record(view_id, scene.active_camera.is_some(), stats.lighting);
                self.particle_gpu_preview.drawn(view_id, stats.gpu_particle_indirect);
                if view_id == 2 { game_stats = Some(stats); }
                if let Some((mut overlay, projection, depth)) = viewport_overlay(view_id, scene, [width, height], texture_limit, overlay.clone(), game_gizmos, lod, lod_hud) {
                    overlay.resolved_msaa_depth = stats.geometry.is_some_and(|geometry| geometry.resolved_msaa_depth);
                    let depth = depth.then_some(&rt.depth_view);
                    #[cfg(test)]
                    let _probe = project_probe::render_scope(project_probe::RenderStep::Overlay);
                    if let Some(sink) = &mut sink {
                        self.overlay_renderer.render_desc_with_debug(&self.gpu, &rt.view, depth, projection, overlay, profile_id, view_id, game_gizmos, sink);
                    } else {
                        self.overlay_renderer.render_desc_with_depth(&self.gpu, &rt.view, depth, projection, overlay);
                    }
                }
                if let Some(sink) = sink { sink.finish(&self.gpu); }
            }
        }
        drop(timing);
        let mut rendered = std::collections::HashSet::new();
        use crate::inspector_canvas_sprite_swap::{BUTTON_VIEW_ID, TOGGLE_VIEW_ID};
        for slot in paint.viewports.iter().filter(|slot| matches!(slot.view_id, crate::sprite_importer::VIEW_ID | crate::sprite_importer::EDITOR_VIEW_ID | crate::sprite_atlas_ui::ATLAS_VIEW_ID | crate::inspector_panel::tile_inspector_actions::preview::VIEW_ID | BUTTON_VIEW_ID | TOGGLE_VIEW_ID | crate::inspector_2d::sprite_browser::IMAGE_VIEW) || slot.view_id >= crate::timeline_2d_panel::FIRST_THUMBNAIL) {
            let id = slot.view_id;
            let size = [slot.rect.width.round().max(1.0) as u32, slot.rect.height.round().max(1.0) as u32];
            if !rendered.insert(id) { continue; }
            self.ensure_viewport_size(id, size[0], size[1]);
            let rt = self.viewports.iter().find(|target| target.view_id == id).unwrap();
            let mut scene = ExtractedScene::default();
            scene.camera.projection = me_render::CameraProjection::Orthographic;
            scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
            scene.camera.clear_color = [0.16, 0.17, 0.19, 1.0];
            let target = me_render::FrameTarget { color: &rt.view, depth: None, size, format: self.output_format };
            let scene = if id == crate::sprite_importer::VIEW_ID { self.canvas.importer_lit_scene().unwrap_or(&scene) } else { &scene };
            self.scene_renderer.render_frame(scene, target, me_render::CanvasOverlay { quads: self.canvas.quads(id), glyph_atlas: None });
        }
        if let Some(slot) = paint.viewports.iter().find(|slot| slot.view_id == crate::inspector_virtual_camera_2d::VIEW_ID)
            && self.virtual_camera_preview.is_some()
        {
            let size = [slot.rect.width.round().max(1.0) as u32, slot.rect.height.round().max(1.0) as u32];
            self.ensure_viewport_size(slot.view_id, size[0], size[1]);
            let rt = self.viewports.iter().find(|target| target.view_id == slot.view_id).unwrap();
            let target = me_render::FrameTarget { color: &rt.view, depth: Some(&rt.depth_view), size, format: self.output_format };
            if let Some(scene) = &self.virtual_camera_preview {
                self.scene_renderer.render_frame(scene, target, me_render::CanvasOverlay { quads: &[], glyph_atlas: None });
            }
        }
        for slot in &paint.viewports {
            if thumbnails::slot(slot.view_id) || crate::surface_preview::slot(slot.view_id) { continue; }
            if slot.view_id != PREVIEW_VIEW_ID && !crate::color_picker::gpu::slot(slot.view_id) && debug.as_ref().is_none_or(|debug| debug.target != slot.view_id) { self.ensure_blitter(slot.view_id); }
        }
        let outputs = std::mem::take(&mut self.dock_outputs);
        let primary = (!std::mem::take(&mut self.skip_primary)).then_some(swapchain_view);
        if primary.is_none() && outputs.is_empty() { return game_stats; }
        let hosts = dock_outputs::hosts(primary.map(|_| swapchain_size), &outputs);
        // A skipped primary can supply a placeholder view. Use the first actual
        // output for thumbnail capture-mode detection as well as UI submission.
        let first_view = primary.unwrap_or_else(|| &outputs[0].1);
        crate::profiler_cpu::measure(crate::profiler_cpu::Scope::ThumbnailPrepare, || {
            #[cfg(test)]
            let _probe = project_probe::render_scope(project_probe::RenderStep::Thumbnails);
            if hosts.is_empty() {
                self.project_thumbnails.prepare(&self.gpu, self.output_format, paint, swapchain_view, swapchain_size);
            } else {
                self.project_thumbnails.prepare_hosts(&self.gpu, self.output_format, paint, first_view, &hosts);
            }
        });

        if hosts.is_empty() {
            self.composite_output(scenes, paint, swapchain_view, swapchain_size, debug.as_ref(), lod_plans, lod_hud, game_stats.is_some(), pixel_game, 0, None);
        } else {
            let views = primary.into_iter().chain(outputs.iter().map(|(_, view)| view));
            for (index, (host, view)) in hosts.into_iter().zip(views).enumerate() {
                let local = dock_outputs::local_paint(paint, host);
                let debug = debug.as_ref().map(|debug| debug.for_host(host));
                self.composite_output(scenes, &local, view, [host.width as u32, host.height as u32], debug.as_ref(),
                    lod_plans, lod_hud, game_stats.is_some(), pixel_game, index, Some(host));
            }
        }
        game_stats
    }

    fn composite_output(&mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], paint: &PaintOutput,
        swapchain_view: &wgpu::TextureView, swapchain_size: [u32; 2], debug: Option<&DebugBlit<'_>>, lod_plans: &LodViewportPlans,
        lod_hud: Option<LodHudContext>, game_available: bool, pixel_game: bool, output_index: usize, host: Option<me_ui::UiRect>) {
        use crate::inspector_canvas_sprite_swap::{BUTTON_VIEW_ID, TOGGLE_VIEW_ID};
        #[derive(Clone, Copy)]
        enum UiLayer { Base, Overlay, Popup }
        #[derive(Clone, Copy)]
        enum BlitterRef { Pool(usize), PixelGame }
        #[derive(Clone, Copy)]
        enum ExternalStep { DebugSlot(usize), Thumbnails(thumbnails::Layer), SurfacePreview(bool), FontSpecimen, ColorWheel }
        enum CompositeStep {
            Sdf(UiLayer, u32),
            Text(UiLayer, wgpu::BindGroup, u32),
            Blit { blitter: BlitterRef, bg: wgpu::BindGroup, scissor: Option<[u32; 4]> },
            External(ExternalStep),
        }
        fn begin_composite_pass<'a>(enc: &'a mut wgpu::CommandEncoder, view: &'a wgpu::TextureView, cleared: &mut bool) -> wgpu::RenderPass<'a> {
            let load = if *cleared {
                wgpu::LoadOp::Load
            } else {
                *cleared = true;
                wgpu::LoadOp::Clear(wgpu::Color { r: 0.0025, g: 0.003, b: 0.0045, a: 1.0 })
            };
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("me-editor-ui-composite-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            })
        }

        #[cfg(test)]
        let ui_probe = project_probe::render_scope(project_probe::RenderStep::UiEncode);
        // Compute LOD HUD overlay before preparing any text layer so glyph atlas uploads finish first.
        let mut lod_paint = None;
        for slot in &paint.viewports {
            let Some(index) = lod_viewport::view_index(slot.view_id) else { continue; };
            let debug = debug.as_ref().filter(|debug| debug.target == slot.view_id);
            let (plan, hud) = if let Some(debug) = debug { (debug.lod_plan, debug.lod_hud) }
                else { (lod_plans[index].as_ref(), lod_hud) };
            let (Some(plan), Some(hud)) = (plan, hud) else { continue; };
            let Some(selection) = plan.selection(hud.group) else { continue; };
            let (rects, text) = lod_paint.get_or_insert_with(|| (paint.overlay_sdf_rects.clone(), paint.overlay_text_quads.clone()));
            let rows = lod_viewport::status_lines(selection, hud.read_only);
            let center = if slot.view_id == 0 { selection.world_sphere.zip(plan.frame_camera()).and_then(|(sphere, camera)|
                me_render::LodReferenceOverlay { sphere, camera }.center_target_px()) } else { None };
            let center_workspace = center.map(|[x, y]| {
                let rect = slot.rect;
                let [left, top, w, h] = debug.map_or([rect.x.round(), rect.y.round(), rect.width.round().max(2.0), rect.height.round().max(2.0)], |debug| debug.target_rect(rect));
                let [tw, th] = plan.target_size();
                [left + x * w / tw.max(1) as f32, top + y * h / th.max(1) as f32]
            });
            let painted = lod_viewport::paint_hud(slot.rect, swapchain_size, &rows, center_workspace, &self.gpu, &mut self.glyph_atlas, &mut self.text_engine, rects, text);
            if let (Some(records), Some((rect, count))) = (&mut self.lod_hud_paint, painted) {
                records.push(LodHudPaint { view_id: slot.view_id, rect, reference_center_target: center, reference_center_workspace: center_workspace,
                    rows: rows.into_iter().take(count).collect() });
            }
        }

        // Phase 1: prepare all owned UI, text, and blit draws into isolated buffers before opening any pass.
        for (_, blitter) in &mut self.blitters { blitter.reset_prepared(); }
        if let Some(blitter) = &mut self.pixel_game_blitter { blitter.reset_prepared(); }
        let mut steps = Vec::new();
        let base_sdf = self.ui_renderer.prepare(&self.gpu, &paint.sdf_rects, swapchain_size);
        if base_sdf > 0 { steps.push(CompositeStep::Sdf(UiLayer::Base, base_sdf)); }
        if let Some((bg, count)) = self.text_renderer.prepare(&self.gpu, &paint.text_quads, &self.glyph_atlas, swapchain_size) {
            steps.push(CompositeStep::Text(UiLayer::Base, bg, count));
        }
        for (slot_idx, slot) in paint.viewports.iter().enumerate().filter(|(_, slot)| slot.view_id < crate::timeline_2d_panel::PICKER_THUMBNAIL) {
            if thumbnails::slot(slot.view_id) || crate::surface_preview::slot(slot.view_id) { continue; }
            if slot.view_id == crate::external_project_ui::VIEW_ID {
                if let Some((_, view)) = &self.external_frame
                    && let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id)
                    && let Some(scissor) = frame_debugger_view::scissor(paint.viewport_clips.iter().find(|(id, _)| *id == slot.view_id).map_or(slot.rect, |(_, clip)| *clip), swapchain_size)
                {
                    let dst = slot.rect;
                    let params = BlitParams { dst_size: swapchain_size, rect_px: [dst.x, dst.y, dst.width, dst.height], corner_radius: 0.0 };
                    let preview = Some(me_gpu::viewport_blit::BlitPreviewOptions { scissor, checker: None });
                    if let Some((bg, scissor)) = self.blitters[pos].1.prepare_blit(&self.gpu, view, params, preview) {
                        steps.push(CompositeStep::Blit { blitter: BlitterRef::Pool(pos), bg, scissor });
                    }
                }
                continue;
            }
            if slot.view_id == me_ui_bridge::render_texture::RT_PREVIEW_VIEW_ID {
                if let Some(view) = self.canvas.render_texture_preview.and_then(|guid| self.scene_renderer.render_texture_view(guid))
                    && let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id)
                {
                    let dst = slot.rect;
                    let params = BlitParams { dst_size: swapchain_size, rect_px: [dst.x, dst.y, dst.width, dst.height], corner_radius: 0.0 };
                    if let Some((bg, scissor)) = self.blitters[pos].1.prepare_blit(&self.gpu, &view, params, None) {
                        steps.push(CompositeStep::Blit { blitter: BlitterRef::Pool(pos), bg, scissor });
                    }
                }
                continue;
            }
            if let Some(debug) = &debug && (slot.view_id == PREVIEW_VIEW_ID || debug.target == slot.view_id)
                && self.frame_debug_blitters.is_some()
            {
                if !paint.floating_viewports.contains(&slot.view_id) {
                    steps.push(CompositeStep::External(ExternalStep::DebugSlot(slot_idx)));
                }
                continue;
            }
            if slot.view_id == PREVIEW_VIEW_ID || (slot.view_id == 2 && !game_available)
                || (slot.view_id == 1 && !scenes.iter().any(|s| s.0 == 1))
                || scenes.iter().any(|&(id, _, w, h)| id == slot.view_id && (w == 0 || h == 0)) { continue; }
            let dst = if slot.view_id == 2 {
                let Some(rect) = crate::game_input::physical_game_slot(slot.rect) else { continue; };
                rect
            } else { slot.rect };
            let Some(rt) = self.viewports.iter().find(|v| v.view_id == slot.view_id) else { continue; };
            let params = BlitParams {
                dst_size: swapchain_size,
                rect_px: [
                    dst.x.round(), dst.y.round(),
                    if slot.view_id == 2 { dst.width } else { dst.width.round().max(2.0) },
                    if slot.view_id == 2 { dst.height } else { dst.height.round().max(2.0) },
                ],
                corner_radius: 0.0,
            };
            let clip = matches!(slot.view_id, crate::sprite_importer::VIEW_ID | crate::sprite_atlas_ui::ATLAS_VIEW_ID | BUTTON_VIEW_ID | TOGGLE_VIEW_ID | crate::inspector_2d::sprite_browser::IMAGE_VIEW)
                .then(|| paint.viewport_clips.iter().find(|(id, _)| *id == slot.view_id)).flatten();
            let preview = if let Some((_, clip)) = clip {
                let Some(scissor) = frame_debugger_view::scissor(*clip, swapchain_size) else { continue; };
                Some(me_gpu::viewport_blit::BlitPreviewOptions { scissor, checker: None })
            } else { None };
            let (blitter, prepared) = if slot.view_id == 2 && pixel_game {
                let Some(blitter) = self.pixel_game_blitter.as_mut() else { continue; };
                (BlitterRef::PixelGame, blitter.prepare_blit(&self.gpu, &rt.view, params, preview))
            } else {
                let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id) else { continue; };
                (BlitterRef::Pool(pos), self.blitters[pos].1.prepare_blit(&self.gpu, &rt.view, params, preview))
            };
            if let Some((bg, scissor)) = prepared { steps.push(CompositeStep::Blit { blitter, bg, scissor }); }
        }
        let has_thumb = |layer: thumbnails::Layer| paint.viewports.iter().any(|v| thumbnails::slot(v.view_id) && match layer {
            thumbnails::Layer::Base => v.view_id >= thumbnails::INSPECTOR_PREVIEW && !paint.floating_viewports.contains(&v.view_id),
            thumbnails::Layer::Floating => v.view_id >= thumbnails::INSPECTOR_PREVIEW && paint.floating_viewports.contains(&v.view_id),
            thumbnails::Layer::Popup => v.view_id < thumbnails::INSPECTOR_PREVIEW,
        });
        let has_surface = |floating: bool| paint.viewports.iter().any(|v| {
            crate::surface_preview::slot(v.view_id) && paint.floating_viewports.contains(&v.view_id) == floating
        });
        if has_thumb(thumbnails::Layer::Base) { steps.push(CompositeStep::External(ExternalStep::Thumbnails(thumbnails::Layer::Base))); }
        if has_surface(false) { steps.push(CompositeStep::External(ExternalStep::SurfacePreview(false))); }
        if let Some(debug) = &debug && self.frame_debug_blitters.is_some() {
            for (slot_idx, slot) in paint.viewports.iter().enumerate() {
                if slot.view_id == debug.target && debug.lod_hud.is_some() && paint.floating_viewports.contains(&slot.view_id) {
                    steps.push(CompositeStep::External(ExternalStep::DebugSlot(slot_idx)));
                }
            }
        }
        let (overlay_rects, overlay_text) = lod_paint.as_ref().map_or(
            (paint.overlay_sdf_rects.as_slice(), paint.overlay_text_quads.as_slice()),
            |(rects, text)| (rects.as_slice(), text.as_slice()),
        );
        let overlay_sdf = self.overlay_ui_renderer.prepare(&self.gpu, overlay_rects, swapchain_size);
        if overlay_sdf > 0 { steps.push(CompositeStep::Sdf(UiLayer::Overlay, overlay_sdf)); }
        if let Some((bg, count)) = self.overlay_text_renderer.prepare(&self.gpu, overlay_text, &self.glyph_atlas, swapchain_size) {
            steps.push(CompositeStep::Text(UiLayer::Overlay, bg, count));
        }
        if has_thumb(thumbnails::Layer::Floating) { steps.push(CompositeStep::External(ExternalStep::Thumbnails(thumbnails::Layer::Floating))); }
        if has_surface(true) { steps.push(CompositeStep::External(ExternalStep::SurfacePreview(true))); }
        if let Some(debug) = &debug && self.frame_debug_blitters.is_some() {
            for (slot_idx, slot) in paint.viewports.iter().enumerate() {
                if (slot.view_id == PREVIEW_VIEW_ID || slot.view_id == debug.target && debug.lod_hud.is_none())
                    && paint.floating_viewports.contains(&slot.view_id)
                {
                    steps.push(CompositeStep::External(ExternalStep::DebugSlot(slot_idx)));
                }
            }
        }
        for slot in paint.viewports.iter().filter(|slot| slot.view_id >= crate::timeline_2d_panel::PICKER_THUMBNAIL && !crate::inspector_2d::sprite_browser::slot(slot.view_id)) {
            let Some(rt) = self.viewports.iter().find(|target| target.view_id == slot.view_id) else { continue; };
            let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id) else { continue; };
            let params = BlitParams { dst_size: swapchain_size, rect_px: [slot.rect.x.round(), slot.rect.y.round(), rt.width as f32, rt.height as f32], corner_radius: 0.0 };
            if let Some((bg, scissor)) = self.blitters[pos].1.prepare_blit(&self.gpu, &rt.view, params, None) {
                steps.push(CompositeStep::Blit { blitter: BlitterRef::Pool(pos), bg, scissor });
            }
        }
        if self.font_specimen.as_ref().is_some_and(|preview| !preview.quads.is_empty()) {
            steps.push(CompositeStep::External(ExternalStep::FontSpecimen));
        }
        let popup_sdf = self.popup_ui_renderer.prepare(&self.gpu, &paint.popup_sdf_rects, swapchain_size);
        if popup_sdf > 0 { steps.push(CompositeStep::Sdf(UiLayer::Popup, popup_sdf)); }
        if has_thumb(thumbnails::Layer::Popup) { steps.push(CompositeStep::External(ExternalStep::Thumbnails(thumbnails::Layer::Popup))); }
        for slot in paint.viewports.iter().filter(|slot| crate::inspector_2d::sprite_browser::slot(slot.view_id)) {
            let Some(rt) = self.viewports.iter().find(|target| target.view_id == slot.view_id) else { continue; };
            let Some(pos) = self.blitters.iter().position(|(id, _)| *id == slot.view_id) else { continue; };
            let params = BlitParams { dst_size: swapchain_size, rect_px: [slot.rect.x.round(), slot.rect.y.round(), rt.width as f32, rt.height as f32], corner_radius: 0.0 };
            if let Some((bg, scissor)) = self.blitters[pos].1.prepare_blit(&self.gpu, &rt.view, params, None) {
                steps.push(CompositeStep::Blit { blitter: BlitterRef::Pool(pos), bg, scissor });
            }
        }
        if self.color_wheel.is_some() && paint.viewports.iter().any(|v| crate::color_picker::gpu::slot(v.view_id)) {
            steps.push(CompositeStep::External(ExternalStep::ColorWheel));
        }
        if let Some((bg, count)) = self.popup_text_renderer.prepare(&self.gpu, &paint.popup_text_quads, &self.glyph_atlas, swapchain_size) {
            steps.push(CompositeStep::Text(UiLayer::Popup, bg, count));
        }

        // Phase 2: encode all contiguous owned draws into a single RenderPass, splitting only around active external drawers.
        let mut enc = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("me-editor-ui-composite"),
        });
        let mut cleared = false;
        if matches!(steps.first(), None | Some(CompositeStep::External(_))) {
            let _ = begin_composite_pass(&mut enc, swapchain_view, &mut cleared);
        }
        let mut idx = 0;
        while idx < steps.len() {
            if let CompositeStep::External(ext) = steps[idx] {
                match ext {
                    ExternalStep::DebugSlot(slot_idx) => {
                        if let Some(debug) = &debug && let Some(blitters) = &self.frame_debug_blitters {
                            debug.blit(blitters, &self.gpu, &mut enc, &paint.viewports[slot_idx], swapchain_view, swapchain_size);
                        }
                    }
                    ExternalStep::Thumbnails(layer) => {
                        self.project_thumbnails.draw_host(&mut enc, swapchain_view, output_index, layer);
                    }
                    ExternalStep::SurfacePreview(floating) => {
                        self.surface_preview.draw(&self.gpu, &mut enc, paint, swapchain_view, swapchain_size, floating);
                    }
                    ExternalStep::FontSpecimen => {
                        if let Some(preview) = &mut self.font_specimen {
                            if let Some(host) = host {
                                let local = dock_outputs::local_text(&preview.quads, host);
                                let original = std::mem::replace(&mut preview.quads, local);
                                preview.draw(&self.gpu, &mut enc, swapchain_view, swapchain_size);
                                preview.quads = original;
                            } else {
                                preview.draw(&self.gpu, &mut enc, swapchain_view, swapchain_size);
                            }
                        }
                    }
                    ExternalStep::ColorWheel => {
                        if let Some(wheel) = &self.color_wheel {
                            wheel.draw(&self.gpu, &mut enc, swapchain_view, swapchain_size, paint);
                        }
                    }
                }
                idx += 1;
                continue;
            }
            let mut pass = begin_composite_pass(&mut enc, swapchain_view, &mut cleared);
            let mut scissor_dirty = false;
            while idx < steps.len() && !matches!(steps[idx], CompositeStep::External(_)) {
                match &steps[idx] {
                    CompositeStep::Sdf(layer, count) => {
                        if scissor_dirty {
                            pass.set_scissor_rect(0, 0, swapchain_size[0], swapchain_size[1]);
                            scissor_dirty = false;
                        }
                        match layer {
                            UiLayer::Base => self.ui_renderer.draw_into_pass(&mut pass, *count),
                            UiLayer::Overlay => self.overlay_ui_renderer.draw_into_pass(&mut pass, *count),
                            UiLayer::Popup => self.popup_ui_renderer.draw_into_pass(&mut pass, *count),
                        }
                    }
                    CompositeStep::Text(layer, bg, count) => {
                        if scissor_dirty {
                            pass.set_scissor_rect(0, 0, swapchain_size[0], swapchain_size[1]);
                            scissor_dirty = false;
                        }
                        match layer {
                            UiLayer::Base => self.text_renderer.draw_into_pass(&mut pass, bg, *count),
                            UiLayer::Overlay => self.overlay_text_renderer.draw_into_pass(&mut pass, bg, *count),
                            UiLayer::Popup => self.popup_text_renderer.draw_into_pass(&mut pass, bg, *count),
                        }
                    }
                    CompositeStep::Blit { blitter, bg, scissor } => {
                        if scissor.is_none() && scissor_dirty {
                            pass.set_scissor_rect(0, 0, swapchain_size[0], swapchain_size[1]);
                            scissor_dirty = false;
                        } else if scissor.is_some() {
                            scissor_dirty = true;
                        }
                        match blitter {
                            BlitterRef::Pool(pos) => self.blitters[*pos].1.draw_into_pass(&mut pass, bg, *scissor),
                            BlitterRef::PixelGame => if let Some(b) = &self.pixel_game_blitter {
                                b.draw_into_pass(&mut pass, bg, *scissor);
                            },
                        }
                    }
                    CompositeStep::External(_) => unreachable!(),
                }
                idx += 1;
            }
        }
        let commands = enc.finish();
        #[cfg(test)]
        drop(ui_probe);
        #[cfg(test)]
        let _probe = project_probe::render_scope(project_probe::RenderStep::UiSubmit);
        me_gpu::submit_render_commands(&self.gpu.queue, Some(commands));
    }
}
