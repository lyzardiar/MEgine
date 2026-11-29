//! Zero-copy multi-viewport GPU compositor (Scene View + Game View + Material Preview + `me-ui` SDF UI)
//! sharing ONE `Arc<GpuDevice>` with ZERO CPU pixel readback for display.

use me_gpu::{wgpu, GpuDevice, SdfUiRenderer};
use me_render::{ExtractedScene, SceneRenderer};
use me_ui::PaintOutput;
use std::sync::Arc;

pub struct ViewportRenderTarget {
    pub view_id: u32,
    pub width: u32,
    pub height: u32,
    pub _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

/// Owns GPU-resident multi-viewport textures composited directly on the GPU — 0 bytes CPU readback.
pub struct EditorCompositor {
    gpu: Arc<GpuDevice>,
    pub output_format: wgpu::TextureFormat,
    pub scene_renderer: SceneRenderer,
    pub ui_renderer: SdfUiRenderer,
    viewports: Vec<ViewportRenderTarget>,
}

impl EditorCompositor {
    pub fn new(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat) -> Self {
        let scene_renderer = SceneRenderer::new(Arc::clone(&gpu), output_format);
        let ui_renderer = SdfUiRenderer::new(&gpu, output_format, 4096);
        Self {
            gpu,
            output_format,
            scene_renderer,
            ui_renderer,
            viewports: Vec::new(),
        }
    }

    pub fn ensure_viewport(&mut self, view_id: u32, width: u32, height: u32) -> &ViewportRenderTarget {
        let w = width.max(64);
        let h = height.max(64);
        let existing_idx = self.viewports.iter().position(|v| v.view_id == view_id);
        if let Some(idx) = existing_idx {
            if self.viewports[idx].width == w && self.viewports[idx].height == h {
                return &self.viewports[idx];
            }
            self.viewports[idx] = self.create_target(view_id, w, h);
            return &self.viewports[idx];
        }
        let target = self.create_target(view_id, w, h);
        self.viewports.push(target);
        self.viewports.last().unwrap()
    }

    fn create_target(&self, view_id: u32, width: u32, height: u32) -> ViewportRenderTarget {
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-editor-viewport-rt"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.output_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        ViewportRenderTarget {
            view_id,
            width,
            height,
            _texture: texture,
            view,
        }
    }

    /// Render all active 3D viewports directly into GPU textures + composite `me-ui` SDF panels to Swapchain.
    pub fn render_frame(
        &mut self,
        scenes: &[(u32, &ExtractedScene, u32, u32)],
        paint: &PaintOutput,
        swapchain_view: &wgpu::TextureView,
        swapchain_size: [u32; 2],
    ) {
        me_base::profile_function!();
        for &(view_id, scene, w, h) in scenes {
            let _ = self.ensure_viewport(view_id, w, h);
            if let Some(rt) = self.viewports.iter().find(|v| v.view_id == view_id) {
                self.scene_renderer
                    .render_to_view(scene, &rt.view, rt.width, rt.height, self.output_format);
            }
        }
        let mut enc = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("me-editor-ui-composite"),
        });
        self.ui_renderer.render(
            &self.gpu,
            &mut enc,
            swapchain_view,
            swapchain_size,
            &paint.sdf_rects,
            Some(wgpu::Color { r: 0.05, g: 0.055, b: 0.07, a: 1.0 }),
        );
        self.gpu.queue.submit(Some(enc.finish()));
    }
}
