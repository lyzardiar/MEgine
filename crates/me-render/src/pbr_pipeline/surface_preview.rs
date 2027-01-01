use super::{urp::UrpOutput, *};
use crate::extract::{MeshRenderer, SurfaceShaderAssignments};
use crate::passes::DrawPacket;
use crate::pbr_resources::MAX_LOCAL_SHADOWS;
use me_asset::surface_shader::Program;

const SPHERE_MESH: u32 = 1;

#[derive(Default)]
pub(super) struct SurfacePreview {
    program: Option<Arc<Program>>,
}

impl SceneRenderer {
    /// Create an isolated renderer for single-sample, color-only surface previews.
    pub fn for_surface_preview(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat) -> Result<Self, String> {
        let builtins: Vec<_> = Self::prepare_builtin_meshes().collect();
        let capacities = builtin_capacities(&builtins);
        let limits = gpu.device.limits();
        if capacities.0.max(capacities.1) > limits.max_buffer_size || limits.max_texture_array_layers < MAX_LOCAL_SHADOWS as u32 {
            return Err("Device cannot allocate the surface preview resources".into());
        }
        let mut renderer = checked_gpu(&gpu, || Self::with_builtin_meshes(
            Arc::clone(&gpu), output_format, MaterialTextureBank::for_surface_preview, false, capacities, builtins,
        ))?;
        renderer.surface_preview = Some(SurfacePreview::default());
        Ok(renderer)
    }

    /// Draw one white PBR sphere with the supplied program and return its submitted key.
    /// Recreate the renderer before retrying after a GPU resource or submission error.
    pub fn render_surface_preview(&mut self, program: Arc<Program>, target: FrameTarget<'_>) -> Result<[u8; 32], String> {
        self.render_surface_preview_at(program, target, 0.0)
    }

    /// Time is supplied by the editor, so scrubbing never invalidates the program or pipeline.
    pub fn render_surface_preview_at(&mut self, program: Arc<Program>, target: FrameTarget<'_>, seconds: f32) -> Result<[u8; 32], String> {
        let key = program.key();
        let texture = target.color.texture();
        if target.size.contains(&0) || target.size != [texture.width(), texture.height()]
            || target.format != self.pipeline_format || target.depth.is_some() || texture.sample_count() != 1
            || !texture.usage().contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        {
            return Err("Surface preview requires a matching single-sample color target".into());
        }
        let preview = self.surface_preview.as_mut().ok_or("Expected a dedicated surface preview renderer")?;
        let program = if let Some(current) = preview.program.as_ref().filter(|current| current.key() == key) {
            Arc::clone(current)
        } else {
            let same_pipeline = preview.program.as_ref().is_some_and(|current| current.pipeline_key() == program.pipeline_key());
            if !same_pipeline {
                // The caller may keep old Program Arcs alive. Reset only when the PSO key changes.
                if let Some(pipelines) = &mut self.pipelines {
                    let shared = Arc::get_mut(pipelines).ok_or("Surface preview pipelines are still in use")?;
                    shared.forward.surfaces = Default::default();
                }
            }
            preview.program = Some(Arc::clone(&program));
            program
        };
        let mut scene = preview_scene(target.size);
        scene.surface_time = seconds;
        let assignments = SurfaceShaderAssignments::from([(scene.draws[0].entity, program)]);
        scene.surface_shaders = Some(Arc::new(assignments));
        self.render_surface_scene(&scene, target, key)
    }

    fn render_surface_scene(&mut self, scene: &ExtractedScene, target: FrameTarget<'_>, key: [u8; 32]) -> Result<[u8; 32], String> {
        let gpu = Arc::clone(&self.gpu);
        let output = UrpOutput { required_surface: Some(key), ..Default::default() };
        let stats = checked_gpu(&gpu, || self.encode_urp(scene, target, None, None, output, None))?;
        if stats.is_some_and(|stats| stats.mesh_draws == 1 && stats.mesh_instances == 1) { return Ok(key); }
        if let Some(error) = self.pipelines.as_ref().and_then(|pipelines| pipelines.forward.surfaces.take_failure(key)) {
            return Err(format!("Surface preview shader pipeline failed: {error}"));
        }
        Err("Surface preview did not submit a forward draw with the requested program".into())
    }
}

fn builtin_capacities(builtins: &[(&str, CookedMesh, Vec<u32>)]) -> (u64, u64) {
    builtins.iter().fold((0, 0), |(vb, ib), (_, mesh, wire)| {
        let vertices = (mesh.vertices.len() * std::mem::size_of::<CookedVertex>()) as u64;
        let indices = ((mesh.indices.len() + wire.len()) * std::mem::size_of::<u32>()) as u64;
        (vb + vertices.next_multiple_of(16), ib + indices)
    })
}

fn preview_scene([width, height]: [u32; 2]) -> ExtractedScene {
    let material = MeshRenderer { mesh_id: SPHERE_MESH, base_color: [1.0; 4], metallic: 0.0, receive_shadows: false, dynamic_occlusion: false, ..Default::default() };
    let mut scene = ExtractedScene::material_preview(Some(material), width as f32 / height as f32);
    scene.env.ibl_intensity = 0.85;
    scene.env.ssao_enabled = false;
    scene.pipeline.additional_light_shadows = false;
    if let Some(light) = &mut scene.dir_light { light.cast_shadows = false; }
    scene
}

pub(super) fn uses_requested_surface(scene: &ExtractedScene, packets: &[DrawPacket], pipeline_count: usize, key: [u8; 32]) -> bool {
    let ([draw], [packet]) = (scene.draws.as_slice(), packets) else { return false };
    if draw.mesh_id != SPHERE_MESH || packet.mesh_id != SPHERE_MESH || packet.entity != draw.entity
        || !packet.color_visible || packet.cast_shadows == 3 || packet.mesh.index_count < 3
    {
        return false;
    }
    let program = scene.surface_shaders.as_ref().and_then(|assignments| assignments.get(&draw.entity));
    matches_selection(key, program.map(|program| program.key()), packet.surface_pipeline, pipeline_count)
}

fn matches_selection(key: [u8; 32], assigned_key: Option<[u8; 32]>, slot: Option<usize>, pipeline_count: usize) -> bool {
    assigned_key == Some(key) && slot.is_some_and(|index| index < pipeline_count)
}

#[cfg(not(target_arch = "wasm32"))]
fn checked_gpu<T>(gpu: &GpuDevice, operation: impl FnOnce() -> T) -> Result<T, String> {
    let validation = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let oom = gpu.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = gpu.device.push_error_scope(wgpu::ErrorFilter::Internal);
    let result = operation();
    let (internal, oom, validation) = (internal.pop(), oom.pop(), validation.pop());
    let errors = pollster::block_on(async { [internal.await, oom.await, validation.await] });
    if let Some(error) = errors.into_iter().flatten().next() {
        return Err(format!("Surface preview GPU error: {error}"));
    }
    Ok(result)
}

#[cfg(target_arch = "wasm32")]
fn checked_gpu<T>(_: &GpuDevice, _: impl FnOnce() -> T) -> Result<T, String> {
    Err("Synchronous surface preview GPU validation is unavailable on Web".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_preview_rejects_missing_or_wrong_surface_selection() {
        let key = [1; 32];
        assert!(matches_selection(key, Some(key), Some(0), 1));
        assert!(!matches_selection(key, Some(key), None, 1));
        assert!(!matches_selection(key, Some([2; 32]), Some(0), 1));
        assert!(!matches_selection(key, None, Some(0), 1));
        assert!(!matches_selection(key, Some(key), Some(1), 1));
    }

    #[test]
    fn surface_preview_geometry_fits_the_builtin_budget() {
        let builtins: Vec<_> = SceneRenderer::prepare_builtin_meshes().collect();
        assert_eq!(builtins[SPHERE_MESH as usize].0, "Sphere");
        let (vb, ib) = builtin_capacities(&builtins);
        assert!(vb > 0 && vb < 1 << 20);
        assert!(ib > 0 && ib < 1 << 20);
        let scene = preview_scene([80, 80]);
        assert_eq!(scene.draws[0].base_color, [1.0; 4]);
        assert!(!scene.pipeline.additional_light_shadows);
        assert!(scene.dir_light.is_some_and(|light| !light.cast_shadows));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires a headless graphics adapter"]
    fn surface_preview_submits_each_tint_and_rejects_builtin_fallback() {
        use me_asset::surface_shader::graph::{Graph, Kind, compile_graph};

        let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()).expect("headless device");
        let size = [80, 80];
        let output = me_gpu::OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
        let mut renderer = SceneRenderer::for_surface_preview(Arc::clone(&gpu), output.format).unwrap();
        let frame = || FrameTarget { color: &output.view, depth: None, size, format: output.format };
        let mut scene = preview_scene(size);
        let plan = renderer.build_lod_view_plan(&scene, size, None);
        assert!(renderer.render_urp_with_hud(&scene, frame(), None, None, None).is_err());
        assert!(!renderer.render_urp_with_lod_plan(&scene, frame(), &plan, None));
        assert!(renderer.encode_urp(&scene, frame(), None, None, UrpOutput::default(), None).is_none());
        assert!(renderer.pipelines.is_none());
        assert_eq!(renderer.textures.albedo_max_layers, 1);
        assert_eq!(renderer.textures.normal_max_layers, 1);
        assert_eq!(renderer.textures.orm_max_layers, 1);
        assert_eq!(renderer.textures.emissive_max_layers, 1);
        let program = |rgb| {
            let mut graph = Graph::default();
            graph.nodes[0].kind = Kind::Color(rgb);
            Arc::new(compile_graph(&graph).unwrap().program)
        };
        let red = program([1.0, 0.0, 0.0]);
        let green = program([0.0, 1.0, 0.0]);
        assert_eq!(renderer.render_surface_preview(Arc::clone(&red), frame()).unwrap(), red.key());
        let shadow_size = renderer.pipelines.as_ref().unwrap()._local_shadow_tex.size();
        assert_eq!([shadow_size.width, shadow_size.height, shadow_size.depth_or_array_layers], [1, 1, MAX_LOCAL_SHADOWS as u32]);
        let red_pixels = output.readback_rgba8(&gpu).unwrap();
        assert_eq!(renderer.render_surface_preview(Arc::clone(&green), frame()).unwrap(), green.key());
        let green_pixels = output.readback_rgba8(&gpu).unwrap();
        for (x, y) in [(36, 38), (40, 40), (43, 42)] {
            let pixel = (y * size[0] as usize + x) * 4;
            assert!(red_pixels[pixel] > red_pixels[pixel + 1].saturating_add(32));
            assert!(green_pixels[pixel + 1] > green_pixels[pixel].saturating_add(32));
        }

        scene.surface_shaders = Some(Arc::new(SurfaceShaderAssignments::from([(scene.draws[0].entity, green.clone())])));
        scene.debug_mode = crate::DebugViewMode::Wireframe;
        assert!(renderer.render_surface_scene(&scene, frame(), green.key()).is_err());
        assert_eq!(output.readback_rgba8(&gpu).unwrap(), green_pixels);

        // A valid HDR attachment paired with an sRGB pipeline fails wgpu pass validation.
        let incompatible = me_gpu::OffscreenCaptureTarget::try_new_hdr(&gpu, size[0], size[1]).unwrap();
        let invalid_frame = FrameTarget { color: &incompatible.view, ..frame() };
        let error = renderer.render_surface_preview(Arc::clone(&green), invalid_frame).unwrap_err();
        assert!(error.starts_with("Surface preview GPU error:") && error.contains("Validation Error"), "{error}");
        assert_eq!(output.readback_rgba8(&gpu).unwrap(), green_pixels);

        drop(renderer);
        let mut renderer = SceneRenderer::for_surface_preview(Arc::clone(&gpu), output.format).unwrap();
        assert_eq!(renderer.render_surface_preview(Arc::clone(&green), frame()).unwrap(), green.key());
        assert_eq!(output.readback_rgba8(&gpu).unwrap(), green_pixels);
    }
}
