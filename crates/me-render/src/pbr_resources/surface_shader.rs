use super::{ForwardMode, ForwardPipelines};
use crate::pbr_resources::{DebugPipeline, pbr_forward_with_surface};
use me_asset::surface_shader::Program;
use crate::extract::SurfaceShaderAssignments;
use me_ecs::Entity;
use me_gpu::{GpuDevice, wgpu};
use std::{collections::HashMap, sync::{Arc, Mutex, MutexGuard, OnceLock}};

type ShaderKey = [u8; 32];
type Variant = (bool, ForwardMode, bool);
type Attempt = Arc<OnceLock<Result<Arc<DebugPipeline>, String>>>;

struct Shader {
    program: Arc<Program>,
    module: Option<wgpu::ShaderModule>,
    variants: HashMap<Variant, Attempt>,
}

#[derive(Default)]
pub(crate) struct SurfacePipelines {
    shaders: Mutex<HashMap<ShaderKey, Shader>>,
}

impl SurfacePipelines {
    pub(crate) fn view<'a>(&'a self, assignments: &'a SurfaceShaderAssignments) -> SurfaceView<'a> {
        let mut shaders = self.shaders.lock().unwrap();
        shaders.retain(|_, shader| Arc::strong_count(&shader.program) > 1);
        SurfaceView { assignments, shaders, slots: HashMap::new(), pipelines: Vec::new() }
    }

    pub(crate) fn take_failure(&self, key: ShaderKey) -> Option<String> {
        let mut shaders = self.shaders.lock().unwrap();
        let error = shaders.get(&key)?.variants.values().find_map(|attempt| attempt.get()?.as_ref().err()).cloned()?;
        shaders.remove(&key);
        Some(error)
    }
}

pub(crate) struct SurfaceView<'a> {
    assignments: &'a SurfaceShaderAssignments,
    shaders: MutexGuard<'a, HashMap<ShaderKey, Shader>>,
    slots: HashMap<(ShaderKey, Variant), Option<usize>>,
    pipelines: Vec<Arc<DebugPipeline>>,
}

impl SurfaceView<'_> {
    pub(crate) fn packet(&mut self, gpu: &GpuDevice, forward: &ForwardPipelines, entity: Entity, msaa: bool, mode: ForwardMode, skinned: bool) -> Option<usize> {
        let program = self.assignments.get(&entity)?;
        let key = program.key();
        let variant = (msaa, mode, skinned);
        *self.slots.entry((key, variant)).or_insert_with(|| {
            let shader = self.shaders.entry(key).or_insert_with(|| Shader { program: Arc::clone(program), module: None, variants: HashMap::new() });
            let attempt = shader.variants.entry(variant).or_insert_with(|| {
                let attempt = Attempt::default();
                compile(gpu, forward, key, &shader.program, &mut shader.module, variant, Arc::clone(&attempt));
                attempt
            });
            let pipeline = attempt.get()?.as_ref().ok()?;
            let index = self.pipelines.len();
            self.pipelines.push(Arc::clone(pipeline));
            Some(index)
        })
    }

    pub(crate) fn into_pipelines(self) -> Vec<Arc<DebugPipeline>> { self.pipelines }
}

fn compile(gpu: &GpuDevice, forward: &ForwardPipelines, key: ShaderKey, program: &Program, module: &mut Option<wgpu::ShaderModule>, variant: Variant, result: Attempt) {
    let device = &gpu.device;
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let shader = module.get_or_insert_with(|| device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("me-render-custom-surface"),
        source: wgpu::ShaderSource::Wgsl(pbr_forward_with_surface(gpu.caps.backend, program, forward.preview).into()),
    }));
    let (msaa, mode, skinned) = variant;
    let pipeline = forward.create(gpu, shader, msaa, mode, skinned, "me-render-custom-surface");
    let (internal, oom, validation) = (internal.pop(), oom.pop(), validation.pop());
    let publish = async move {
        let errors = [internal.await, oom.await, validation.await];
        let pipeline = if let Some(error) = errors.into_iter().flatten().next() {
            tracing::warn!(shader = ?key, ?variant, %error, "Surface shader pipeline creation failed");
            Err(error.to_string())
        } else {
            Ok(Arc::new(pipeline))
        };
        let _ = result.set(pipeline);
    };
    #[cfg(not(target_arch = "wasm32"))]
    pollster::block_on(publish);
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(publish);
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::surface_shader::graph::{Graph, Kind, compile_graph};

    #[test]
    fn surface_preview_consumes_a_failed_shader_and_can_retry_its_key() {
        let mut graph = Graph::default();
        let program = Arc::new(compile_graph(&graph).unwrap().program);
        graph.nodes[0].kind = Kind::Color([1.0, 0.0, 0.0]);
        let other = Arc::new(compile_graph(&graph).unwrap().program);
        let key = program.key();
        let other_key = other.key();
        let attempt = Attempt::default();
        assert!(attempt.set(Err("pipeline rejected".into())).is_ok());
        let shader = |program, variants| Shader { program, module: None, variants };
        let surfaces = SurfacePipelines { shaders: Mutex::new(HashMap::from([
            (key, shader(program, HashMap::from([((false, ForwardMode::Opaque, false), attempt)]))),
            (other_key, shader(other, HashMap::new())),
        ])) };

        assert_eq!(surfaces.take_failure(key).as_deref(), Some("pipeline rejected"));
        let shaders = surfaces.shaders.lock().unwrap();
        assert!(!shaders.contains_key(&key));
        assert!(shaders.contains_key(&other_key));
    }
}
