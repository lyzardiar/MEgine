//! QA, headless capture, LOD draw evidence, and Frame Debugger methods for `Presentation`.

use super::{
    App, CanvasDraw, ExtractedScene, FrameCaptureInput, FrameDebugTarget, FrameTarget,
    FrozenFrameSession, GpuDevice, HEADLESS_FORMAT, Path, Presentation, PreviewOptions,
    SpriteReference, SpriteSample, TilemapChunkStats, wgpu,
};

impl Presentation {
    /// Frame evidence reads the same evaluated mesh and Sprite binding as the world pass.
    pub fn sprite_skin_evaluation(
        &self,
        app: &App,
        entity: me_ecs::Entity,
    ) -> Option<me_render::sprite_skin::SpriteSkinEvaluation2D> {
        self.renderer
            .evaluate_sprite_skin(app.world.resource::<ExtractedScene>(), entity)
    }

    pub(crate) fn set_replay_atlas_draw_filter(
        &mut self,
        reference: &SpriteReference,
        filter: me_asset::SpriteFilterMode,
    ) -> Result<me_gpu::QuadFilter, String> {
        let assets = self
            .assets
            .as_mut()
            .ok_or("Player Canvas Sprite assets are unpublished")?
            .as_mut()
            .map_err(|error| error.clone())?;
        assets.set_atlas_draw_filter(reference, filter)?;
        let (sprite, atlas) = assets.resolve_with_binding(&mut self.renderer, reference)?;
        if atlas.is_none() {
            return Err("Player Canvas draw binding did not use the atlas".into());
        }
        self.renderer.bind_sprite_asset(sprite);
        self.sprites
            .entry((reference.guid, reference.slice_id))
            .or_default()
            .insert(reference.path.clone(), SpriteSample { sprite, atlas });
        Ok(sprite.texture.filter)
    }

    pub(crate) fn glyph_upload_count(&self) -> u64 {
        self.text.upload_count()
    }

    pub(crate) fn tilemap_chunk_stats(&self) -> &[TilemapChunkStats] {
        self.renderer.tilemap_chunk_stats()
    }

    pub fn render_with_stats(
        &mut self,
        app: &mut App,
        gpu: &GpuDevice,
        target: FrameTarget<'_>,
    ) -> Result<me_render::Frame2dStats, String> {
        self.prepare_frame(app, gpu)?;
        self.render_prepared(app, target)
    }

    pub(crate) fn flush_occlusion_stats(&mut self) -> me_render::OcclusionFrameStats {
        self.renderer.flush_occlusion_stats()
    }

    pub fn capture(
        &mut self,
        app: &mut App,
        gpu: &GpuDevice,
        width: u32,
        height: u32,
    ) -> Result<(Vec<u8>, me_render::CaptureStats), String> {
        self.prepare_frame(app, gpu)?;
        let scene = app.world.resource::<ExtractedScene>();
        let canvas = CanvasDraw {
            primitives: &self.primitives,
            glyph_atlas: Some(&self.text),
        };
        if let Some(screen) = &self.screen {
            if screen.plan.target().size != [width, height] {
                return Err("Canvas screen plan size changed before capture".into());
            }
            return screen.with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| {
                self.renderer.render_headless_camera_stack_2d(input)
            });
        }
        self.renderer
            .render_headless_capture_with_draws(scene, width, height, canvas)
            .map_err(|err| format!("capture {width}x{height}: {err}"))
    }

    pub(crate) fn prepared_extracted_scene(&self, app: &App) -> ExtractedScene {
        let mut scene = app.world.resource::<ExtractedScene>().clone();
        if let Some(member) = self.screen.as_ref().and_then(|screen| screen.plan.members().first()) {
            scene.active_camera = member.entity();
            scene.camera = member.extracted_camera();
        }
        scene
    }

    pub(crate) fn capture_lod_draws(
        &mut self,
        app: &mut App,
        gpu: &GpuDevice,
        size: [u32; 2],
        viewport: FrameDebugTarget,
    ) -> Result<(Vec<u8>, me_render::lod_draw_evidence::LodFrameDrawEvidence), String> {
        self.prepare_frame(app, gpu)?;
        let [width, height] = size;
        let output = me_gpu::OffscreenCaptureTarget::try_new(gpu, width, height)
            .map_err(|error| error.to_string())?;
        let scene = app.world.resource::<ExtractedScene>();
        let canvas = CanvasDraw {
            primitives: &self.primitives,
            glyph_atlas: Some(&self.text),
        };
        let evidence = if viewport == FrameDebugTarget::GameView
            && let Some(screen) = &self.screen
        {
            if screen.plan.target().size != size {
                return Err("Canvas screen plan size changed before LOD capture".into());
            }
            let depth = screen.plan.target().has_depth.then(|| {
                gpu.device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("LOD Player capture depth"),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Depth32Float,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            });
            let target = FrameTarget {
                color: &output.view,
                depth: depth.as_ref(),
                size,
                format: output.format,
            };
            let (_, evidence) = screen
                .with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| {
                    self.renderer.render_camera_stack_2d_with_draw_evidence(input, target, None)
                })
                .map_err(|error| error.to_string())?;
            evidence
        } else {
            let target = FrameTarget {
                color: &output.view,
                depth: None,
                size,
                format: output.format,
            };
            let preview = if viewport == FrameDebugTarget::SceneView {
                me_render::Lighting2DPreview::Scene { enabled: true }
            } else {
                me_render::Lighting2DPreview::Enabled
            };
            self.renderer
                .render_frame_with_draw_evidence(scene, target, canvas, viewport, preview, None)
                .1
        };
        let rgba = output.readback_rgba8(gpu).map_err(|error| error.to_string())?;
        Ok((rgba, evidence))
    }

    pub fn capture_frame_debug(
        &mut self,
        app: &mut App,
        gpu: &GpuDevice,
        size: [u32; 2],
        requested: Option<u32>,
        dir: &Path,
    ) -> Result<(), String> {
        let mut session = self.freeze_frame(app, gpu, size)?;
        let (rgba, size, step, last) = self.replay_frame_debug(gpu, &mut session, requested)?;
        crate::frame_debug_capture::write(dir, session.report(), &rgba, size)?;
        let [width, height] = size;
        println!(
            "me-player Frame Debugger capture OK -> {} ({width}x{height}, step={step}/{last})",
            dir.display()
        );
        Ok(())
    }

    pub(crate) fn replay_frame_debug(
        &mut self,
        gpu: &GpuDevice,
        session: &mut FrozenFrameSession,
        requested: Option<u32>,
    ) -> Result<(Vec<u8>, [u32; 2], u32, u32), String> {
        let last = session
            .report()
            .events
            .len()
            .checked_sub(1)
            .ok_or("Frame Debugger capture contains no events")? as u32;
        let step = requested.unwrap_or(last);
        if step > last {
            return Err(format!("--replay-step {step} is out of range (valid steps 0..={last})"));
        }
        let view = session
            .replay(gpu, &mut self.renderer, None, step as usize, PreviewOptions::default())
            .map_err(|err| format!("replay frame debugger step {step}: {err}"))?;
        let size = [view.texture().width(), view.texture().height()];
        let rgba = session
            .preview()
            .read_rgba8(gpu)
            .map_err(|err| format!("read frame debugger preview: {err}"))?;
        Ok((rgba, size, step, last))
    }

    pub fn freeze_frame(
        &mut self,
        app: &mut App,
        gpu: &GpuDevice,
        size: [u32; 2],
    ) -> Result<FrozenFrameSession, String> {
        self.freeze_frame_for(app, gpu, size, FrameDebugTarget::GameView)
    }

    pub(crate) fn freeze_frame_for(
        &mut self,
        app: &mut App,
        gpu: &GpuDevice,
        size: [u32; 2],
        target: FrameDebugTarget,
    ) -> Result<FrozenFrameSession, String> {
        if size.contains(&0) {
            return Err(format!(
                "Frame Debugger requires a nonzero render target ({}x{})",
                size[0], size[1]
            ));
        }
        self.prepare_frame(app, gpu)?;
        let scene = app.world.resource::<ExtractedScene>();
        let canvas = CanvasDraw {
            primitives: &self.primitives,
            glyph_atlas: Some(&self.text),
        };
        if target == FrameDebugTarget::GameView
            && let Some(screen) = &self.screen
        {
            if screen.plan.target().size != size {
                return Err("Canvas screen plan size changed before frame debug capture".into());
            }
            return screen
                .with_draws(scene, canvas.primitives, &self.spans, canvas.glyph_atlas, |input| {
                    self.renderer.capture_camera_stack_2d(input, HEADLESS_FORMAT)
                })
                .map_err(|err| format!("capture frame debugger: {err}"));
        }
        FrozenFrameSession::capture(FrameCaptureInput {
            gpu,
            renderer: &mut self.renderer,
            overlay_renderer: None,
            overlay: None,
            scene,
            canvas,
            target,
            size,
            format: HEADLESS_FORMAT,
        })
        .map_err(|err| format!("capture frame debugger: {err}"))
    }
}
