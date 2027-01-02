use super::{EditorCompositor, ViewportOverlayConfig};
use crate::lod_viewport::{self, LodHudContext, LodViewportPlans};
use crate::state::EditorState;
use crate::tool_state::frame_debugger_actions::{Attachment, Channel, PREVIEW_VIEW_ID, Status, Target};
use crate::tool_state::frame_debugger_pixel_history::{PixelPickGeometry, PresentedPixelPreview};
use me_base::Mat4;
use me_gpu::{BlitParams, GpuDevice, SdfRectInstance, SdfUiRenderer, ViewportBlitRenderer, viewport_blit::BlitPreviewOptions, wgpu};
use me_render::{CanvasDraw, ExtractedScene, Frame2dStats, GizmoMode, LodReferenceOverlay, LodViewPlan};
use me_render::frame_debugger::{FrameCaptureInput, FrameDebugCaptureInput, FrameDebugOverlay, FrameDebugTarget};
use me_ui::{PaintOutput, UiRect, ViewportSlotRect};

#[derive(Clone)]
pub(super) struct DebugBlit<'a> {
    pub(super) target: u32,
    pub(super) view: &'a wgpu::TextureView,
    size: [u32; 2],
    native_pixels: bool,
    pan: [f32; 2],
    checker: Option<bool>,
    panel_clip: Option<UiRect>,
    marker: Option<([SdfRectInstance; 2], usize)>,
    pub(super) lod_plan: Option<&'a LodViewPlan>,
    pub(super) lod_hud: Option<LodHudContext>,
}

pub(super) struct DebugBlitters {
    target: ViewportBlitRenderer,
    panel: ViewportBlitRenderer,
    marker: SdfUiRenderer,
}

impl DebugBlitters {
    fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        Self { target: ViewportBlitRenderer::new_nearest(gpu, format), panel: ViewportBlitRenderer::new_nearest(gpu, format), marker: SdfUiRenderer::new(gpu, format, 2) }
    }
}

impl DebugBlit<'_> {
    pub(super) fn for_host(&self, host: UiRect) -> Self {
        let mut local = self.clone();
        local.panel_clip = self.panel_clip.map(|r| super::dock_outputs::shifted(r, host));
        if let Some((rects, _)) = &mut local.marker {
            for marker in rects {
                marker.bounds[0] -= host.x;
                marker.bounds[1] -= host.y;
                marker.clip_rect[0] -= host.x;
                marker.clip_rect[1] -= host.y;
            }
        }
        local
    }

    pub(super) fn target_rect(&self, slot: UiRect) -> [f32; 4] { image_rect(slot, self.size, false, [0.0; 2]) }

    pub(super) fn blit(&self, blitters: &DebugBlitters, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, slot: &ViewportSlotRect,
        output: &wgpu::TextureView, output_size: [u32; 2]) {
        let panel = slot.view_id == PREVIEW_VIEW_ID;
        let clip = if panel { self.panel_clip.unwrap_or(slot.rect) } else { slot.rect };
        let Some(scissor) = scissor(clip, output_size) else { return };
        let rect_px = image_rect(slot.rect, self.size, panel && self.native_pixels, if panel { self.pan } else { [0.0; 2] });
        let blitter = if panel { &blitters.panel } else { &blitters.target };
        blitter.blit_preview(gpu, encoder, self.view, output, BlitParams { dst_size: output_size, rect_px, corner_radius: 0.0 }, BlitPreviewOptions { scissor, checker: self.checker });
        if panel && let Some((marker, count)) = &self.marker { blitters.marker.render(gpu, encoder, output, output_size, &marker[..*count], None); }
    }
}

pub(crate) fn scissor(rect: UiRect, size: [u32; 2]) -> Option<[u32; 4]> {
    let left = (rect.x.ceil() as u32).min(size[0]);
    let top = (rect.y.ceil() as u32).min(size[1]);
    let right = ((rect.x + rect.width).floor() as u32).min(size[0]);
    let bottom = ((rect.y + rect.height).floor() as u32).min(size[1]);
    (right > left && bottom > top).then(|| [left, top, right - left, bottom - top])
}

fn image_rect(rect: UiRect, [w, h]: [u32; 2], native: bool, pan: [f32; 2]) -> [f32; 4] {
    let [w, h] = [w.max(1) as f32, h.max(1) as f32];
    let scale = if native { 1.0 } else { (rect.width / w).min(rect.height / h) };
    let dims = [(w * scale).round().min(rect.width.max(w)), (h * scale).round().min(rect.height.max(h))];
    let max_pan = [((dims[0] - rect.width) * 0.5).max(0.0), ((dims[1] - rect.height) * 0.5).max(0.0)];
    [(rect.x + (rect.width - dims[0]) * 0.5 + pan[0].clamp(-max_pan[0], max_pan[0])).round(),
     (rect.y + (rect.height - dims[1]) * 0.5 + pan[1].clamp(-max_pan[1], max_pan[1])).round(), dims[0], dims[1]]
}

fn pixel_marker(geometry: PixelPickGeometry, pixel: [u32; 2], picking: bool) -> ([SdfRectInstance; 2], usize) {
    let [x, y, w, h] = geometry.texel_rect(pixel);
    let [ix, iy, iw, ih] = geometry.image;
    let [cx, cy, cw, ch] = geometry.clip;
    let [l, t, r, b] = [ix.max(cx), iy.max(cy), (ix + iw).min(cx + cw), (iy + ih).min(cy + ch)];
    let color = if picking { crate::theme_ext::pk::HI } else { crate::theme_ext::pk::PINK };
    let outline = SdfRectInstance { bounds: [x, y, w, h], corner_radii: [0.0; 4], fill_color: [0.0; 4],
        border_color: color, clip_rect: [l, t, r - l, b - t], border_width: 1.0, shadow_blur: 0.0, shadow_offset_x: 0.0, shadow_offset_y: 0.0, ..Default::default() };
    if w >= 5.0 && h >= 5.0 { return ([outline; 2], 1); }
    let [x, y] = [(x + w * 0.5).floor(), (y + h * 0.5).floor()];
    let stroke = |bounds| SdfRectInstance { bounds, fill_color: color, border_width: 0.0, ..outline };
    ([stroke([x - 3.0, y, 7.0, 1.0]), stroke([x, y - 3.0, 1.0, 7.0])], 2)
}

pub(crate) fn viewport_overlay(id: u32, scene: &ExtractedScene, size: [u32; 2], texture_limit: u32,
    mut overlay: ViewportOverlayConfig, game_gizmos: bool, lod: Option<&LodViewPlan>, hud: Option<LodHudContext>) -> Option<(ViewportOverlayConfig, Mat4, bool)> {
    if id != 0 {
        overlay.spot_light_gizmo = None;
        overlay.show_light_guides = true;
        overlay.gizmo_origin = None;
        overlay.navmesh_gizmo = None;
        overlay.nav_agent_gizmo = None;
        overlay.camera_frame = None;
        overlay.script_lines = Default::default();
        overlay.camera_frustum = None;
    }
    if id == 0 && let Some(plan) = lod && let Some(camera) = plan.frame_camera() {
        overlay.lod_reference = hud.and_then(|hud| plan.selection(hud.group)?.world_sphere).map(|sphere| LodReferenceOverlay { sphere, camera });
    }
    if id == 0 && !(overlay.show_grid || overlay.show_gizmos || overlay.gizmo_origin.is_some() || overlay.navmesh_gizmo.is_some() || overlay.nav_agent_gizmo.is_some()
        || !overlay.physics_outlines.is_empty() || overlay.lod_reference.is_some() || overlay.camera_frame.is_some() || overlay.camera_frustum.is_some())
        || id == 2 && !(game_gizmos && scene.active_camera.is_some()) || !matches!(id, 0 | 2) {
        return None;
    }
    overlay.camera_pos = scene.camera.position;
    if id == 2 {
        overlay.lod_reference = None;
        overlay.selection_model = None;
        overlay.selection_aabb = None;
        overlay.other_selections = Default::default();
        overlay.physics_outlines = Default::default();
        overlay.show_grid = false;
        overlay.show_gizmos = true;
        overlay.gizmo_mode = GizmoMode::View;
        if let Ok(Some(layout)) = scene.pixel_perfect_layout(size, texture_limit) {
            let (projection, clip) = layout.editor_overlay(&scene.camera);
            overlay.clip_pixels = Some(clip);
            return Some((overlay, projection, false));
        }
    }
    let projection = lod.and_then(LodViewPlan::frame_camera).map_or_else(|| {
        if id == 0 && scene.camera.projection == me_render::CameraProjection::Orthographic
            && let Some(camera) = scene.frame_camera(size, texture_limit) {
            return camera.target_view_proj();
        }
        scene.camera.proj * scene.camera.view
    }, |camera| {
        overlay.clip_pixels = Some(camera.visible_rect);
        camera.target_view_proj()
    });
    Some((overlay, projection, true))
}

impl EditorCompositor {
    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn render_frame_with_debugger(&mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], overlay: ViewportOverlayConfig,
        state: &mut EditorState, paint: &PaintOutput, swapchain_view: &wgpu::TextureView, swapchain_size: [u32; 2]) -> Option<Frame2dStats> {
        let lod = self.plan_lod_views(scenes, state);
        self.render_frame_with_view_plans(scenes, overlay, state, paint, swapchain_view, swapchain_size, &lod)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn render_frame_with_view_plans(&mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], overlay: ViewportOverlayConfig,
        state: &mut EditorState, paint: &PaintOutput, swapchain_view: &wgpu::TextureView, swapchain_size: [u32; 2], lod: &LodViewportPlans) -> Option<Frame2dStats> {
        self.render_planned(scenes, overlay, state, paint, swapchain_view, swapchain_size, lod, None)
    }

    /// Opt in only from native presentation. Captures and generic submissions
    /// always redraw, even when given a previously prepared interactive scene.
    pub(crate) fn render_live_frame_with_view_plans(&mut self, app: &me_app::App, scenes: &[(u32, &ExtractedScene, u32, u32)],
        overlay: ViewportOverlayConfig, state: &mut EditorState, paint: &PaintOutput, swapchain_view: &wgpu::TextureView,
        swapchain_size: [u32; 2], lod: &LodViewportPlans) -> Option<Frame2dStats> {
        let inspector = self.inspector_preview_key(app, state, scenes, paint);
        self.render_planned(scenes, overlay, state, paint, swapchain_view, swapchain_size, lod, inspector)
    }

    fn render_planned(&mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], mut overlay: ViewportOverlayConfig,
        state: &mut EditorState, paint: &PaintOutput, swapchain_view: &wgpu::TextureView, swapchain_size: [u32; 2],
        lod: &LodViewportPlans, inspector: Option<super::inspector_preview::Key>) -> Option<Frame2dStats> {
        let game_gizmos = state.game_show_gizmos;
        let hud = state.selected.map(|group| LodHudContext { group, read_only: state.is_playing || state.is_paused });
        overlay.show_gizmos &= !self.canvas.tile_brush_active;
        if self.canvas.tile_brush_active { overlay.gizmo_origin = None; }
        let workspace_size = self.virtual_extent(swapchain_size);
        let visible = self.diagnostic_slots(paint, swapchain_size);
        let diagnostic_paint = visible.as_ref().unwrap_or(paint);
        let capture = self.update_debugger(scenes, overlay.clone(), state, diagnostic_paint, workspace_size, lod, hud);
        state.publish_lod_views(lod);
        let replay = state.tools.frame_dbg.preview.as_ref().map(|_| state.tools.frame_dbg.target.id());
        let gpu = std::sync::Arc::clone(&self.gpu);
        let profile = crate::gpu_profiler_host::prepare(state, self.gpu_generation, scenes, diagnostic_paint, workspace_size, capture, replay);
        let timing = crate::gpu_profiler_host::begin(&mut state.tools.live_gpu_profiler, &gpu, self.gpu_generation, profile);
        let fd = &mut state.tools.frame_dbg;
        let panel_clip = diagnostic_paint.viewport_clips.iter().find(|(id, _)| *id == PREVIEW_VIEW_ID).map(|&(_, rect)| rect);
        let panel_slot = diagnostic_paint.viewports.iter().find(|slot| slot.view_id == PREVIEW_VIEW_ID);
        if panel_slot.is_none() && fd.pixel_history.presented.is_some() { fd.pixel_history.cancel_pick(); }
        fd.pixel_history.presented = fd.pixel_readiness().ok().and_then(|(capture_id, target)| {
            let slot = panel_slot?;
            let image = image_rect(slot.rect, target.size, fd.zoom_pixel, fd.pan);
            let clip = scissor(panel_clip.unwrap_or(slot.rect), workspace_size)?.map(|v| v as f32);
            let geometry = PixelPickGeometry::new(image, clip, target.size)?;
            Some(PresentedPixelPreview { capture_id, step: fd.selected, target_id: target.id, geometry })
        });
        let marker = fd.pixel_geometry().and_then(|geometry| {
            Some(pixel_marker(geometry, fd.picked_preview_pixel(geometry)?, fd.pixel_history.picking))
        });
        let session = fd.session.as_ref();
        let debug = fd.preview.as_ref().map(|view| DebugBlit {
            target: fd.target.id(), view, size: fd.attachment(fd.options.attachment).map_or_else(
                || [view.texture().width(), view.texture().height()], |a| a.size),
            native_pixels: fd.zoom_pixel, pan: fd.pan,
            checker: (fd.options.attachment == Attachment::Color && fd.options.channel == Channel::Rgba).then_some(fd.options.checker),
            panel_clip, marker,
            lod_plan: session.and_then(|session| session.lod_plan()),
            lod_hud: session.and_then(|session| session.lod_hud()),
        });
        if debug.is_some() { self.frame_debug_blitters.get_or_insert_with(|| DebugBlitters::new(&self.gpu, self.output_format)); }
        else { self.frame_debug_blitters = None; }
        let stats = self.render_composite(scenes, overlay, game_gizmos, paint, swapchain_view, swapchain_size, debug, lod, hud, timing, inspector);
        self.particle_gpu_preview.publish(state);
        crate::gpu_profiler_host::sync(&mut state.tools, &gpu);
        state.lighting_stats = self.lighting_stats;
        std::mem::swap(&mut state.skin_ui.telemetry, &mut self.skin_telemetry);
        stats
    }

    fn update_debugger(&mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], overlay: ViewportOverlayConfig,
        state: &mut EditorState, paint: &PaintOutput, output_size: [u32; 2], lod: &LodViewportPlans, hud: Option<LodHudContext>) -> Option<u32> {
        let mut capture = None;
        let texture_limit = self.gpu.device.limits().max_texture_dimension_2d;
        let game_gizmos = state.game_show_gizmos;
        let visible = |id: u32| {
            if output_size.contains(&0) || !paint.viewports.iter().any(|slot| slot.view_id == id && scissor(slot.rect, output_size).is_some()) { return None; }
            let &(_, scene, w, h) = scenes.iter().find(|(view, _, w, h)| *view == id && *w > 0 && *h > 0)?;
            Some((scene, self.viewport_target_size(id, scene, [w, h])))
        };
        let game = visible(2);
        let scene = visible(0);
        let fd = &mut state.tools.frame_dbg;
        fd.update_pixel_history(&self.gpu, &mut self.scene_renderer, &self.overlay_renderer);
        fd.target_size = [game.map_or([0; 2], |(_, size)| size), scene.map_or([0; 2], |(_, size)| size)];
        if fd.status == Status::Armed {
            let target = fd.target;
            let active = if target == Target::Game { game } else { scene };
            let Some((scene, size)) = active else { state.frame_debug_missed(); return None };
            capture = Some(target.id());
            let plan = lod_viewport::view_index(target.id()).and_then(|index| lod[index].as_ref());
            let overlay = viewport_overlay(target.id(), scene, size, texture_limit, overlay, game_gizmos, plan, hud)
                .map(|(desc, projection, depth)| FrameDebugOverlay { desc, projection, depth });
            let captured = if target == Target::Game && let Some(result) = self.freeze_game_stack(scene, plan) {
                result.map(|session| super::frame_debugger_capture::from_view_session(session, &self.scene_renderer, hud))
            } else {
                let primitives = self.canvas.primitives(target.id());
                let atlas = if target.id() == 0 { self.canvas.scene_glyph_atlas().unwrap_or(&self.canvas_atlas) }
                    else { &self.canvas_atlas };
                let canvas = CanvasDraw { primitives, glyph_atlas: (!primitives.is_empty()).then_some(atlas) };
                let target = if target == Target::Game { FrameDebugTarget::GameView } else { FrameDebugTarget::SceneView };
                if let Some(plan) = plan {
                    let preview = if target == FrameDebugTarget::SceneView { self.scene_lighting_preview } else { me_render::Lighting2DPreview::Enabled };
                    let renderer = overlay.as_ref().map(|_| &self.overlay_renderer);
                    self.scene_renderer.capture_frame_debug_with_lod_plan(FrameDebugCaptureInput { target, size, format: self.output_format, scene, canvas, overlay },
                        renderer, preview, plan.clone()).map_err(|error| error.to_string())
                        .map(|session| super::frame_debugger_capture::from_view_session(session, &self.scene_renderer, hud))
                } else {
                    (self.frame_debug_capture)(FrameCaptureInput { gpu: &self.gpu, renderer: &mut self.scene_renderer,
                        overlay_renderer: overlay.as_ref().map(|_| &mut self.overlay_renderer), target, size, format: self.output_format, scene, overlay, canvas })
                }
            };
            match captured.and_then(|session| fd.accept(session)) {
                Ok(()) => {}
                Err(err) => { state.frame_debug_unavailable(Some(err)); return capture; }
            }
        }
        if fd.status == Status::Frozen && fd.preview_dirty && let Some(session) = &mut fd.session {
            match session.replay(&self.gpu, &mut self.scene_renderer, &mut self.overlay_renderer, fd.selected, fd.options) {
                Ok(view) => { fd.preview = Some(view); fd.preview_dirty = false; }
                Err(err) => state.frame_debug_unavailable(Some(err)),
            }
        }
        capture
    }

    fn freeze_game_stack(&mut self, scene: &ExtractedScene, plan: Option<&LodViewPlan>) -> Option<Result<me_render::frame_debugger::FrozenFrameSession, String>> {
        let screen = self.canvas.game_screen.as_ref()?;
        Some(screen.with_draws(scene, self.canvas.primitives(2), &self.canvas.game_spans, Some(&self.canvas_atlas), |input| {
            self.scene_renderer.capture_camera_stack_2d_with_lod_plan(input, self.output_format, plan.cloned()).map_err(|error| error.to_string())
        }))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn freeze_game_capture(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, slot: me_ui::UiRect)
        -> Result<me_render::frame_debugger::FrozenFrameSession, String>
    {
        use me_render::frame_debugger::FrozenFrameSession;
        let (scene, width, height) = self.prepare_game_capture(app, state, slot).ok_or("Game viewport unavailable")?;
        let [_, plan] = self.plan_lod_views(&[(2, &scene, width, height)], state);
        if let Some(result) = self.freeze_game_stack(&scene, plan.as_ref()) { return result; }
        if let Some(plan) = plan {
            return self.scene_renderer.capture_frame_debug_with_lod_plan(FrameDebugCaptureInput {
                target: FrameDebugTarget::GameView, size: plan.target_size(), format: self.output_format, scene: &scene, overlay: None,
                canvas: CanvasDraw { primitives: self.canvas.primitives(2), glyph_atlas: Some(&self.canvas_atlas) },
            }, None, me_render::Lighting2DPreview::Enabled, plan).map_err(|error| error.to_string());
        }
        FrozenFrameSession::capture(FrameCaptureInput {
            gpu: &self.gpu, renderer: &mut self.scene_renderer, overlay_renderer: None, overlay: None, target: FrameDebugTarget::GameView,
            size: [width, height], format: self.output_format, scene: &scene,
            canvas: CanvasDraw { primitives: self.canvas.primitives(2), glyph_atlas: Some(&self.canvas_atlas) },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_gizmo_filters_leave_game_overlay_and_preserve_transform_only_scene() {
        let scene = ExtractedScene { active_camera: Some(me_ecs::Entity::PLACEHOLDER), ..Default::default() };
        let desc = ViewportOverlayConfig {
            show_grid: false, show_gizmos: false, show_light_guides: false,
            gizmo_origin: Some(me_base::Vec3::ZERO), point_light_gizmo: Some((me_base::Vec3::ZERO, 2.0)),
            ..Default::default()
        };
        let overlay = |id| viewport_overlay(id, &scene, [64, 64], 4096, desc.clone(), true, None, None).unwrap().0;
        let scene_overlay = overlay(0);
        assert!(!scene_overlay.show_gizmos && !scene_overlay.show_light_guides);
        assert!(scene_overlay.gizmo_origin.is_some());
        let game_overlay = overlay(2);
        assert!(game_overlay.show_gizmos && game_overlay.show_light_guides && game_overlay.point_light_gizmo.is_some());
        assert!(game_overlay.gizmo_origin.is_none());
    }

    #[test]
    fn physics_3d_outlines_stay_in_scene_overlay() {
        let scene = ExtractedScene { active_camera: Some(me_ecs::Entity::PLACEHOLDER), ..Default::default() };
        let desc = ViewportOverlayConfig {
            show_grid: false, show_gizmos: false,
            selection_model: Some(Mat4::IDENTITY),
            other_selections: std::sync::Arc::new([me_render::overlay::SelectionBox { model: Mat4::IDENTITY, min: [-1.0; 3], max: [1.0; 3] }]),
            physics_outlines: std::sync::Arc::new([me_render::ColliderOutline3D {
                shape: me_render::ColliderOutlineShape3D::Sphere(0.5), center: me_base::Vec3::ZERO,
                rotation: me_base::Quat::IDENTITY, sensor: true, selected: true,
            }]),
            ..Default::default()
        };
        let viewport = |id| viewport_overlay(id, &scene, [64, 64], 4096, desc.clone(), true, None, None);
        assert_eq!(viewport(0).unwrap().0.physics_outlines.len(), 1);
        let game = viewport(2).unwrap().0;
        assert!(game.physics_outlines.is_empty() && game.other_selections.is_empty() && game.selection_model.is_none());
        assert_eq!(viewport(0).unwrap().0.other_selections.len(), 1);
        assert!(viewport(1).is_none());
    }

    #[test]
    fn scene_grid_uses_target_projection_at_fractional_render_scale() {
        let panel = [301.25, 173.5];
        let mut state = EditorState::default();
        state.scene_is_iso = true;
        let scene = ExtractedScene { camera: state.build_scene_camera(panel[0] / panel[1]), ..Default::default() };
        let size = crate::game_input::viewport_dimensions(&me_ecs::World::new(), panel);
        assert_eq!(size, [376, 218]);
        let desc = ViewportOverlayConfig { show_grid: true, show_gizmos: false, ..Default::default() };
        let (overlay, projection, depth) = viewport_overlay(0, &scene, size, 4096, desc, false, None, None).unwrap();
        assert!(overlay.show_grid && depth);
        assert_ne!(projection, scene.camera.proj * scene.camera.view);
        assert_eq!(projection, scene.frame_camera(size, 4096).unwrap().target_view_proj());
    }

    #[test]
    fn debugger_blit_fits_and_clips_physical_pixel_preview() {
        let area = UiRect { x: 10.0, y: 30.0, width: 100.0, height: 100.0 };
        assert_eq!(image_rect(area, [200, 100], false, [42.0, 0.0]), [10.0, 55.0, 100.0, 50.0]);
        assert_eq!(image_rect(area, [200, 100], true, [100.0, 100.0]), [10.0, 30.0, 200.0, 100.0]);
        assert_eq!(scissor(area, [90, 80]), Some([10, 30, 80, 50]));
        assert_eq!(scissor(area, [0, 0]), None);
    }

    #[test]
    fn frame_debugger_constructor_recaptures_after_gpu_resource_invalidation() {
        use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
        use winit::keyboard::{KeyCode, ModifiersState};

        let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }) else {
            eprintln!("Frame Debugger compositor test skipped: headless adapter unavailable");
            return;
        };
        let output = me_gpu::OffscreenCaptureTarget::new(&gpu, 128, 64);
        let mut compositor = EditorCompositor::new(gpu, output.format);
        let mut state = EditorState::default();
        let mut app = crate::build_editor_shell_app(true);
        let mut input = EditorInputController::default();
        let mut tap = |state: &mut EditorState, code, mods| {
            input.modifiers = mods;
            for pressed in [true, false] {
                input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, state, &mut app, None);
            }
        };
        tap(&mut state, KeyCode::Digit8, ModifiersState::CONTROL);
        assert!(state.dock.is_tab_active("frame_debugger"));
        let mut scene = ExtractedScene::default();
        scene.camera.projection = me_render::CameraProjection::Orthographic;
        scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
        let viewport = ViewportSlotRect { view_id: 2, rect: UiRect { x: 0.0, y: 0.0, width: 64.0, height: 64.0 } };
        let paint = PaintOutput { viewports: vec![viewport], ..Default::default() };
        let frame = |compositor: &mut EditorCompositor, state: &mut EditorState| {
            compositor.render_frame_with_debugger(&[(2, &scene, 64, 64)], ViewportOverlayConfig::default(), state, &paint, &output.view, [128, 64])
        };

        tap(&mut state, KeyCode::F5, ModifiersState::empty());
        assert!(state.tools.frame_dbg.status == Status::Armed);
        assert!(frame(&mut compositor, &mut state).is_none());
        let fd = &state.tools.frame_dbg;
        assert!(fd.frozen(2) && fd.preview.is_some() && !fd.preview_dirty);
        let report = fd.session.as_ref().unwrap().shared_report().unwrap();
        assert_eq!(report.target_viewport, FrameDebugTarget::GameView);
        assert_eq!(report.passes[0].event_range, (0, 1));
        assert_eq!(report.events[0].kind, me_render::frame_debugger::FrameEventKind::ClearPass);

        compositor.scene_renderer.clear_custom_assets();
        assert!(frame(&mut compositor, &mut state).is_some());
        let fd = &state.tools.frame_dbg;
        assert!(fd.status == Status::Disabled && fd.session.is_none() && fd.preview.is_none());
        assert_eq!(fd.notice.as_deref(), Some("Render resources changed"));

        tap(&mut state, KeyCode::F5, ModifiersState::empty());
        assert!(state.tools.frame_dbg.status == Status::Armed);
        let hidden = PaintOutput::default();
        for expected in [Status::Armed, Status::Armed, Status::Unavailable] {
            compositor.render_frame_with_debugger(
                &[(2, &scene, 64, 64)], ViewportOverlayConfig::default(), &mut state, &hidden, &output.view, [128, 64],
            );
            assert!(state.tools.frame_dbg.status == expected);
        }
        assert!(state.tools.frame_dbg.session.is_none() && state.tools.frame_dbg.preview.is_none());

        tap(&mut state, KeyCode::F5, ModifiersState::empty());
        assert!(state.tools.frame_dbg.status == Status::Armed);
        assert!(frame(&mut compositor, &mut state).is_none());
        assert!(state.tools.frame_dbg.frozen(2));
    }

    #[test]
    fn frame_debugger_dual_blit_uses_one_preview_view_on_gpu() {
        let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, ..Default::default() }) else {
            eprintln!("Frame Debugger GPU transport skipped: headless adapter unavailable");
            return;
        };
        let output = me_gpu::OffscreenCaptureTarget::new(&gpu, 320, 120);
        let src = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("frame-debugger-blit-test"), size: wgpu::Extent3d { width: 128, height: 64, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: output.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        let view = src.create_view(&Default::default());
        let rect = UiRect { x: 0.0, y: 0.0, width: 160.0, height: 120.0 };
        let debug = DebugBlit { target: 2, view: &view, size: [128, 64], native_pixels: false, pan: [0.0; 2], checker: Some(true), lod_plan: None, lod_hud: None, marker: None, panel_clip: None };
        let blitters = DebugBlitters::new(&gpu, output.format);
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        let clear = |enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, color: wgpu::Color| {
            let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(color), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
        };
        clear(&mut enc, &view, wgpu::Color { r: 0.5, g: 0.0, b: 0.0, a: 0.5 });
        clear(&mut enc, &output.view, wgpu::Color::BLACK);
        debug.blit(&blitters, &gpu, &mut enc, &ViewportSlotRect { view_id: 2, rect }, &output.view, [320, 120]);
        debug.blit(&blitters, &gpu, &mut enc, &ViewportSlotRect { view_id: PREVIEW_VIEW_ID, rect: UiRect { x: 160.0, ..rect } }, &output.view, [320, 120]);
        gpu.queue.submit(Some(enc.finish()));
        let pixels = output.readback_rgba8(&gpu).unwrap();
        let pixel = |x: usize, y: usize| &pixels[(320 * y + x)*4..(320 * y + x)*4 + 4];
        assert_eq!(pixel(8, 40), pixel(168, 40));
        assert_eq!(pixel(16, 40), pixel(176, 40));
        assert!(pixel(8, 40)[0] > 0 && pixel(8, 40) != pixel(16, 40));
        assert_eq!(pixel(8, 5), [0, 0, 0, 255]);

        let render = |preview| {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            clear(&mut enc, &output.view, wgpu::Color::BLACK);
            let params = BlitParams { dst_size: [320, 120], rect_px: [0.0, 0.0, 160.0, 120.0], corner_radius: 0.0 };
            if let Some(options) = preview {
                blitters.target.blit_preview(&gpu, &mut enc, &view, &output.view, params, options);
            } else {
                blitters.target.blit(&gpu, &mut enc, &view, &output.view, params);
            }
            gpu.queue.submit(Some(enc.finish()));
            let pixels = output.readback_rgba8(&gpu).unwrap();
            [8, 24, 32].map(|x| -> [u8; 4] { pixels[(320 * 40 + x)*4..][..4].try_into().unwrap() })
        };
        let preview = |checker| Some(BlitPreviewOptions { scissor: [16, 0, 144, 120], checker });
        let normal = render(None);
        let direct = render(preview(None));
        let black = render(preview(Some(false)));
        let checkerboard = render(preview(Some(true)));
        assert_eq!(normal, [normal[0]; 3]);
        assert!(normal[0][0] > 0);
        assert_eq!(direct, [[0, 0, 0, 255], normal[1], normal[2]]);
        assert_eq!(black[0], direct[0]);
        assert!(black[1][0] < direct[1][0] && black[1] == black[2]);
        assert_eq!(checkerboard[0], direct[0]);
        assert!(checkerboard[1][1] > black[1][1] && checkerboard[1] != checkerboard[2]);
    }
}
