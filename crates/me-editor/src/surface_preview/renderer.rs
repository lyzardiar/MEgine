//! GPU preview pipelines, session execution, and compositor renderer for Surface Preview.
use super::{
    EDGE, GRID_ID, RECHECK, VIEW_ID, grid,
    inspector_ui::InspectorPreviewMode,
    is_subgraph_path, read,
};
use crate::{project_panel::thumbnails::occlusion, state::EditorState};
use me_asset::surface_shader::{Program, validate};
use me_gpu::{BlitParams, GpuDevice, OffscreenCaptureTarget, ViewportBlitRenderer, wgpu};
use me_render::{FrameTarget, SceneRenderer};
use me_ui::{PaintOutput, UiRect, UiTree, WidgetKind};
use std::{
    path::PathBuf,
    sync::Arc,
    time::Instant,
};

const VERTEX: &str = "
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(2) uv: vec2<f32>,
};
@vertex fn vs_preview(@builtin(vertex_index) i: u32) -> VertexOut {
    let p = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return VertexOut(vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}
";

pub(super) fn bake(gpu: &GpuDevice, text: &str) -> Result<OffscreenCaptureTarget, String> {
    validate(text)?;
    bake_compiled(gpu, text)
}

/// Draw a pre-validated UV fragment shader without paying a second Naga parse/validate pass.
pub(crate) fn bake_compiled(gpu: &GpuDevice, text: &str) -> Result<OffscreenCaptureTarget, String> {
    with_gpu_errors(gpu, || {
        let output = OffscreenCaptureTarget::try_new(gpu, EDGE, EDGE).map_err(|error| error.to_string())?;
        UvPipeline::new(gpu, text, output.format, false).draw(gpu, &output, 0.0);
        Ok(output)
    })
}

pub(super) struct UvPipeline {
    pipeline: wgpu::RenderPipeline,
    clock: Option<(wgpu::Buffer, wgpu::BindGroup)>,
}

impl UvPipeline {
    pub(super) fn new(gpu: &GpuDevice, text: &str, format: wgpu::TextureFormat, timed: bool) -> Self {
        let device = &gpu.device;
        let shader = |source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Surface preview"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Surface preview"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader(VERTEX),
                entry_point: Some("vs_preview"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader(text),
                entry_point: Some("fs_custom"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let clock = timed.then(|| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Graph preview time"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Graph preview time"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            });
            (buffer, group)
        });
        Self { pipeline, clock }
    }

    pub(super) fn draw(&self, gpu: &GpuDevice, output: &OffscreenCaptureTarget, seconds: f32) {
        self.draw_params(gpu, output, [seconds, 0.0, 0.0, 0.0]);
    }

    pub(super) fn draw_params(&self, gpu: &GpuDevice, output: &OffscreenCaptureTarget, params: [f32; 4]) {
        if let Some((clock, _)) = &self.clock {
            gpu.queue.write_buffer(clock, 0, bytemuck::bytes_of(&params));
        }
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Surface preview"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Surface preview"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            if let Some((_, group)) = &self.clock {
                pass.set_bind_group(0, group, &[]);
            }
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
    }
}

pub(super) fn with_gpu_errors<T>(gpu: &GpuDevice, draw: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let device = &gpu.device;
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let result = draw();
    let mut error = None;
    for scope in [internal.pop(), oom.pop(), validation.pop()] {
        if let Some(found) = pollster::block_on(scope) {
            error.get_or_insert_with(|| found.to_string());
        }
    }
    error.map_or(result, |error| Err(format!("GPU preview: {error}")))
}

pub(super) struct Session {
    pub(super) path: PathBuf,
    pub(super) project: PathBuf,
    pub(super) mount: PathBuf,
    pub(super) live: bool,
    pub(super) requested: bool,
    pub(super) recheck: Option<Instant>,
    pub(super) attempted: Option<Result<String, String>>,
    pub(super) successful: bool,
    pub(super) error: Option<String>,
}

impl Session {
    pub(super) fn new(path: PathBuf, project: PathBuf, mount: PathBuf) -> Self {
        Self {
            path,
            project,
            mount,
            live: false,
            requested: false,
            recheck: None,
            attempted: None,
            successful: false,
            error: None,
        }
    }

    fn update(
        &mut self,
        gpu: &Arc<GpuDevice>,
        mode: InspectorPreviewMode,
        lit_renderer: &mut Option<Box<SceneRenderer>>,
        current: &mut Option<OffscreenCaptureTarget>,
        source: Result<String, String>,
    ) {
        let result = match (&source, mode) {
            (Ok(text), InspectorPreviewMode::Uv) => bake(gpu, text),
            (Ok(text), InspectorPreviewMode::LitSphere) => match Program::compile_cached(text) {
                Ok(program) => {
                    let target_res = with_gpu_errors(gpu, || {
                        OffscreenCaptureTarget::try_new(gpu, EDGE, EDGE).map_err(|e| e.to_string())
                    });
                    target_res.and_then(|image| {
                        let renderer = match lit_renderer {
                            Some(r) => r,
                            None => lit_renderer.insert(Box::new(SceneRenderer::for_surface_preview(
                                Arc::clone(gpu),
                                image.format,
                            )?)),
                        };
                        let frame = FrameTarget {
                            color: &image.view,
                            depth: None,
                            size: [EDGE, EDGE],
                            format: image.format,
                        };
                        renderer.render_surface_preview_at(program, frame, 0.0)?;
                        Ok(image)
                    })
                }
                Err(err) => Err(err),
            },
            (Err(error), _) => Err(error.clone()),
        };
        self.attempted = Some(source);
        match result {
            Ok(image) => {
                *current = Some(image);
                self.successful = true;
                self.error = None;
            }
            Err(error) => {
                if mode == InspectorPreviewMode::LitSphere {
                    *lit_renderer = None;
                }
                self.error = Some(error);
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Renderer {
    pub(super) loaded: Option<PathBuf>,
    pub(super) graph: Option<Box<super::graph::Preview>>,
    inspector_lit: Option<Box<SceneRenderer>>,
    pub(super) current: Option<OffscreenCaptureTarget>,
    blitter: Option<ViewportBlitRenderer>,
    covers: Vec<UiRect>,
    pub(super) panel_path: Option<PathBuf>,
    pub(super) grid: grid::Tile,
}

impl Renderer {
    pub(super) fn clear_inactive_subgraph_session(&mut self, state: &mut EditorState) {
        if state.surface_preview.session.as_ref().is_some_and(|session| {
            Some(&session.path) != state.selected_asset.as_ref()
                || session.project != state.project_root
                || session.mount != state.assets_root
        }) {
            state.surface_preview.session = None;
        }
        self.loaded = None;
        self.current = None;
    }

    pub(crate) fn collect(&mut self, tree: &UiTree, paint: &PaintOutput) {
        self.covers.clear();
        let panel = tree.iter().find(|(_, node)| {
            matches!(node.kind, WidgetKind::ViewportSlot { view_id: VIEW_ID, .. })
        });
        self.panel_path = panel.and_then(|(_, node)| match &node.kind {
            WidgetKind::ViewportSlot { title, .. } => Some(PathBuf::from(title)),
            _ => None,
        });
        self.grid.collect(tree, paint);
        if paint.floating_viewports.contains(&VIEW_ID)
            && let Some((id, _)) = panel
        {
            occlusion::windows_above(tree, id, &mut self.covers);
        }
    }

    pub(crate) fn prepare(
        &mut self,
        gpu: &Arc<GpuDevice>,
        state: &mut EditorState,
        format: wgpu::TextureFormat,
    ) {
        if self.prepare_graph(gpu, state, format) {
            return;
        }
        if state.surface_preview.grid.as_ref().is_some_and(|grid| !grid.current(state)) {
            state.surface_preview.grid = None;
        }
        self.grid.prepare(&state.surface_preview.grid, gpu, format, &mut self.blitter);
        if state.selected_asset.as_deref().is_some_and(is_subgraph_path) {
            self.clear_inactive_subgraph_session(state);
            return;
        }
        if self.panel_path.is_none()
            || self.panel_path != state.selected_asset
            || state.surface_preview.session.as_ref().is_none_or(|session| {
                Some(&session.path) != state.selected_asset.as_ref()
                    || session.project != state.project_root
                    || session.mount != state.assets_root
            })
        {
            state.surface_preview.session = None;
            self.loaded = None;
            self.current = None;
            return;
        }
        let Some(session) = state.surface_preview.session.as_ref() else {
            return;
        };
        if !session.successful {
            self.current = None;
        }
        if !session.requested
            && (!session.live || session.recheck.is_some_and(|at| at.elapsed() < RECHECK))
        {
            return;
        }
        let path = session.path.clone();
        let (source, file) = match read(state, &path) {
            Ok((text, file)) => (Ok(text), Some(file)),
            Err(error) => (Err(error), None),
        };
        let force = session.requested;
        if !force && session.attempted.as_ref() == Some(&source) {
            state.surface_preview.session.as_mut().unwrap().recheck = Some(Instant::now());
            return;
        }
        if force || state.surface_preview.grid.as_ref().is_some_and(|grid| grid.path == path) {
            state.surface_preview.grid = None;
            self.grid.view = None;
        }
        let mode = state.surface_preview.inspector_mode;
        let session = state.surface_preview.session.as_mut().unwrap();
        if self.loaded.as_ref() != Some(&path) {
            self.current = None;
            self.loaded = Some(path.clone());
        }
        session.requested = false;
        session.recheck = Some(Instant::now());
        session.update(gpu, mode, &mut self.inspector_lit, &mut self.current, source);
        if self.current.is_some() {
            self.blitter.get_or_insert_with(|| ViewportBlitRenderer::new(gpu, format));
        }
        if force
            && session.error.is_none()
            && mode == InspectorPreviewMode::Uv
            && let (Some(file), Some(Ok(text)), Some(image)) = (file, &session.attempted, &self.current)
        {
            state.surface_preview.grid =
                grid::Compiled::new(path, file, text.clone(), image.view.clone(), state);
        }
    }

    pub(crate) fn draw(
        &self,
        gpu: &GpuDevice,
        encoder: &mut wgpu::CommandEncoder,
        paint: &PaintOutput,
        target: &wgpu::TextureView,
        size: [u32; 2],
        floating: bool,
    ) {
        for (id, view, blitter, covers) in [
            (
                VIEW_ID,
                self.graph.as_ref().and_then(|g| g.view()).or_else(|| self.current.as_ref().map(|i| &i.view)),
                self.graph.as_ref().map_or(self.blitter.as_ref(), |g| g.blitter.as_ref()),
                &self.covers,
            ),
            (GRID_ID, self.grid.view.as_ref(), self.grid.blitter.as_ref(), &self.grid.covers),
        ] {
            let (Some(view), Some(blitter)) = (view, blitter) else {
                continue;
            };
            if paint.floating_viewports.contains(&id) != floating {
                continue;
            }
            let Some(slot) = paint.viewports.iter().find(|slot| slot.view_id == id) else {
                continue;
            };
            let rect = slot.rect;
            let clip = paint
                .viewport_clips
                .iter()
                .find(|(clip_id, _)| *clip_id == id)
                .map_or(rect, |(_, clip)| *clip);
            let Some(scissor) = crate::compositor::scissor(clip, size) else {
                continue;
            };
            let mut fragments = occlusion::Fragments::default();
            for &scissor in fragments.uncovered(scissor, covers, size) {
                blitter.blit_preview(
                    gpu,
                    encoder,
                    view,
                    target,
                    BlitParams {
                        dst_size: size,
                        rect_px: [rect.x, rect.y, rect.width, rect.height],
                        corner_radius: 0.0,
                    },
                    me_gpu::viewport_blit::BlitPreviewOptions {
                        scissor,
                        checker: (id == GRID_ID).then_some(true),
                    },
                );
            }
        }
    }
}
