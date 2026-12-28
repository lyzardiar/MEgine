//! `wasm-bindgen` WebGPU entry point for the pure rendering core.

use std::sync::Arc;

use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_render::{CanvasDraw, FrameTarget, SceneRenderer, primitives::create_sphere_mesh};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

use crate::core::{CoreScene, TextureRole, decode_cooked_mesh, validate_rgba8};

struct GpuState {
    gpu: Arc<GpuDevice>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    render_format: wgpu::TextureFormat,
    renderer: SceneRenderer,
    size: [u32; 2],
}

#[wasm_bindgen]
pub struct WebRenderCore {
    canvas: HtmlCanvasElement,
    gpu: Option<GpuState>,
    scene: CoreScene,
}

#[wasm_bindgen]
impl WebRenderCore {
    pub async fn create(canvas: HtmlCanvasElement) -> Result<WebRenderCore, JsValue> {
        let (gpu, surface) = GpuDevice::new_for_surface_async(
            GpuDeviceConfig::default(),
            wgpu::SurfaceTarget::Canvas(canvas.clone()),
        )
        .await
        .map_err(|err| JsValue::from_str(&err.to_string()))?;

        let width = canvas.width().max(canvas.client_width().max(1) as u32);
        let height = canvas.height().max(canvas.client_height().max(1) as u32);
        let default_cfg = surface
            .get_default_config(&gpu.adapter, width, height)
            .ok_or_else(|| JsValue::from_str("no supported WebGPU canvas surface configuration"))?;
        let base_format = default_cfg.format.remove_srgb_suffix();
        if !matches!(base_format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm) {
            return Err(JsValue::from_str(&format!("unsupported canvas surface format {base_format:?}")));
        }
        let render_format = base_format.add_srgb_suffix();
        let config = wgpu::SurfaceConfiguration {
            format: base_format,
            view_formats: vec![render_format],
            width,
            height,
            ..default_cfg
        };
        canvas.set_width(width);
        canvas.set_height(height);
        surface.configure(&gpu.device, &config);

        let renderer = SceneRenderer::with_web_startup(Arc::clone(&gpu), render_format, None, None)
            .map_err(|err| JsValue::from_str(&err))?;

        Ok(Self {
            canvas,
            gpu: Some(GpuState {
                gpu,
                surface,
                config,
                render_format,
                renderer,
                size: [width, height],
            }),
            scene: CoreScene::new(),
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let Some(state) = self.gpu.as_mut() else { return };
        let max_dim = state.gpu.device.limits().max_texture_dimension_2d.max(1);
        let w = width.clamp(1, max_dim);
        let h = height.clamp(1, max_dim);
        if state.size == [w, h] {
            return;
        }
        state.size = [w, h];
        state.config.width = w;
        state.config.height = h;
        self.canvas.set_width(w);
        self.canvas.set_height(h);
        state.surface.configure(&state.gpu.device, &state.config);
    }

    pub fn set_camera(
        &mut self,
        pos: &[f32],
        target: &[f32],
        fov_deg: f32,
        near: f32,
        far: f32,
        clear_rgba: &[f32],
    ) {
        self.scene.set_camera(pos, target, fov_deg, near, far, clear_rgba);
    }

    pub fn set_directional_light(
        &mut self,
        dir: &[f32],
        color: &[f32],
        intensity: f32,
        cast_shadows: bool,
    ) {
        self.scene.set_directional_light(dir, color, intensity, cast_shadows);
    }

    pub fn add_point_light(&mut self, pos: &[f32], color: &[f32], intensity: f32, range: f32) -> u32 {
        self.scene.add_point_light(pos, color, intensity, range)
    }

    pub fn clear_lights(&mut self) {
        self.scene.clear_lights();
    }

    pub fn set_environment(&mut self, ambient: f32, ibl: f32, exposure: f32) {
        self.scene.set_environment(ambient, ibl, exposure);
    }

    pub fn create_box_mesh(&mut self) -> Result<u32, JsValue> {
        self.state_mut()?;
        Ok(0)
    }

    pub fn create_plane_mesh(&mut self) -> Result<u32, JsValue> {
        self.state_mut()?;
        Ok(2)
    }

    pub fn create_sphere_mesh(&mut self, segments: u32, rings: u32) -> Result<u32, JsValue> {
        let state = self.state_mut()?;
        let mesh = create_sphere_mesh(0.5, rings.clamp(3, 256), segments.clamp(3, 256));
        state
            .renderer
            .upload_mesh(&mesh)
            .ok_or_else(|| JsValue::from_str("failed to upload sphere mesh to MegaBuffer"))
    }

    pub fn upload_mesh(&mut self, vertices_48b: &[u8], indices: &[u32]) -> Result<u32, JsValue> {
        let mesh = decode_cooked_mesh(vertices_48b, indices)
            .map_err(|err| JsValue::from_str(&err))?;
        let state = self.state_mut()?;
        state
            .renderer
            .upload_mesh(&mesh)
            .ok_or_else(|| JsValue::from_str("failed to upload mesh to MegaBuffer"))
    }

    pub fn upload_texture_rgba8(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        role: u32,
    ) -> Result<u32, JsValue> {
        let role = TextureRole::from_u32(role).map_err(|err| JsValue::from_str(&err))?;
        validate_rgba8(width, height, rgba).map_err(|err| JsValue::from_str(&err))?;
        let state = self.state_mut()?;
        let layer = match role {
            TextureRole::Albedo => state.renderer.upload_albedo_rgba(width, height, rgba),
            TextureRole::Normal => state.renderer.upload_normal_rgba(width, height, rgba),
            TextureRole::Orm => state.renderer.upload_orm_rgba(width, height, rgba),
            TextureRole::Emissive => state.renderer.upload_emissive_rgba(width, height, rgba),
        };
        if layer == 0 {
            return Err(JsValue::from_str("material texture array is full or texture upload failed"));
        }
        Ok(layer)
    }

    pub fn spawn_mesh(
        &mut self,
        mesh_id: u32,
        base_color: &[f32],
        metallic: f32,
        roughness: f32,
        albedo_tex: u32,
    ) -> u32 {
        self.scene.spawn_mesh(mesh_id, base_color, metallic, roughness, albedo_tex)
    }

    pub fn set_transform(
        &mut self,
        entity_id: u32,
        pos: &[f32],
        rot_quat: &[f32],
        scale: &[f32],
    ) -> bool {
        self.scene.set_transform(entity_id, pos, rot_quat, scale)
    }

    pub fn remove_entity(&mut self, entity_id: u32) -> bool {
        self.scene.remove_entity(entity_id)
    }

    pub fn render_frame(&mut self) -> Result<(), JsValue> {
        let state = self.gpu.as_mut().ok_or_else(|| JsValue::from_str("WebRenderCore has been destroyed"))?;
        let [width, height] = state.size;
        let extracted = self.scene.extract(width, height);
        let texture = match state.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
            err => return Err(JsValue::from_str(&format!("failed to acquire canvas surface texture: {err:?}"))),
        };
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(state.render_format),
            ..Default::default()
        });
        state.renderer.render_frame_with_draws(
            extracted,
            FrameTarget {
                color: &view,
                depth: None,
                size: [width, height],
                format: state.render_format,
            },
            CanvasDraw::default(),
        );
        state.gpu.queue.present(texture);
        Ok(())
    }

    pub async fn capture_rgba8(&mut self) -> Result<js_sys::Uint8Array, JsValue> {
        let (gpu, target) = {
            let state = self.gpu.as_mut().ok_or_else(|| JsValue::from_str("WebRenderCore has been destroyed"))?;
            let [width, height] = state.size;
            let extracted = self.scene.extract(width, height);
            let target = OffscreenCaptureTarget::try_new(&state.gpu, width, height)
                .map_err(|err| JsValue::from_str(&err.to_string()))?;
            state.renderer.render_frame_with_draws(
                extracted,
                FrameTarget {
                    color: &target.view,
                    depth: None,
                    size: [width, height],
                    format: target.format,
                },
                CanvasDraw::default(),
            );
            (Arc::clone(&state.gpu), target)
        };
        let bytes = target
            .readback_rgba8_async(&gpu)
            .await
            .map_err(|err| JsValue::from_str(&err.to_string()))?;
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }

    pub fn destroy(&mut self) {
        self.gpu.take();
    }
}

impl WebRenderCore {
    fn state_mut(&mut self) -> Result<&mut GpuState, JsValue> {
        self.gpu
            .as_mut()
            .ok_or_else(|| JsValue::from_str("WebRenderCore has been destroyed"))
    }
}
