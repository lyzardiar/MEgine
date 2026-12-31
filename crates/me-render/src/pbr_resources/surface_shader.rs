use super::{ForwardMode, ForwardPipelines, ForwardStateOverride};
use crate::pbr_resources::{DebugPipeline, pbr_forward_with_surface};
use me_asset::surface_shader::{BlendMode, CullMode, Program, RenderState};
use crate::extract::SurfaceShaderAssignments;
use me_ecs::Entity;
use me_gpu::{GpuDevice, wgpu};
use std::{collections::HashMap, sync::{Arc, Mutex, MutexGuard, OnceLock}};

type ShaderKey = [u8; 32];
type Variant = (bool, ForwardMode, bool, bool);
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
    pub(crate) fn render_state(&self, entity: Entity) -> Option<RenderState> {
        self.assignments.get(&entity).map(|program| program.render_state())
    }

    pub(crate) fn packet(&mut self, gpu: &GpuDevice, forward: &ForwardPipelines, entity: Entity, variant: Variant) -> Option<usize> {
        let program = self.assignments.get(&entity)?;
        let key = program.key();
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
    let (msaa, mode, skinned, receiver) = variant;
    let state = state_override(program.render_state());
    let pipeline = forward.create_with_override(gpu, shader, msaa, mode, skinned, receiver, "me-render-custom-surface", state);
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

fn state_override(render_state: RenderState) -> ForwardStateOverride {
    if render_state.is_default() {
        return ForwardStateOverride::default();
    }
    let blend = match render_state.blend {
        BlendMode::Opaque => None,
        BlendMode::AlphaBlend => Some(wgpu::BlendState::ALPHA_BLENDING),
        BlendMode::Additive => Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        }),
        BlendMode::Multiply => Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Dst,
                dst_factor: wgpu::BlendFactor::Zero,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        }),
    };
    let cull = match render_state.cull {
        CullMode::Back => Some(wgpu::Face::Back),
        CullMode::Front => Some(wgpu::Face::Front),
        CullMode::None => None,
    };
    ForwardStateOverride {
        blend: Some(blend),
        cull: Some(cull),
        depth_write: Some(render_state.depth_write),
    }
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
            (key, shader(program, HashMap::from([((false, ForwardMode::Opaque, false, false), attempt)]))),
            (other_key, shader(other, HashMap::new())),
        ])) };

        assert_eq!(surfaces.take_failure(key).as_deref(), Some("pipeline rejected"));
        let shaders = surfaces.shaders.lock().unwrap();
        assert!(!shaders.contains_key(&key));
        assert!(shaders.contains_key(&other_key));
    }

    #[test]
    fn render_state_maps_to_expected_forward_overrides() {
        assert_eq!(state_override(RenderState::default()), ForwardStateOverride::default());

        let alpha = state_override(RenderState { blend: BlendMode::AlphaBlend, depth_write: false, ..Default::default() });
        assert_eq!(alpha.blend, Some(Some(wgpu::BlendState::ALPHA_BLENDING)));
        assert_eq!(alpha.cull, Some(Some(wgpu::Face::Back)));
        assert_eq!(alpha.depth_write, Some(false));

        let additive = state_override(RenderState { blend: BlendMode::Additive, depth_write: false, ..Default::default() });
        let add_blend = additive.blend.unwrap().unwrap();
        assert_eq!(add_blend.color.src_factor, wgpu::BlendFactor::SrcAlpha);
        assert_eq!(add_blend.color.dst_factor, wgpu::BlendFactor::One);
        assert_eq!(add_blend.alpha.src_factor, wgpu::BlendFactor::One);
        assert_eq!(add_blend.alpha.dst_factor, wgpu::BlendFactor::One);

        let multiply = state_override(RenderState { blend: BlendMode::Multiply, depth_write: false, ..Default::default() });
        let mul_blend = multiply.blend.unwrap().unwrap();
        assert_eq!(mul_blend.color.src_factor, wgpu::BlendFactor::Dst);
        assert_eq!(mul_blend.color.dst_factor, wgpu::BlendFactor::Zero);
        assert_eq!(mul_blend.alpha.src_factor, wgpu::BlendFactor::Zero);
        assert_eq!(mul_blend.alpha.dst_factor, wgpu::BlendFactor::One);

        let front = state_override(RenderState { cull: CullMode::Front, ..Default::default() });
        assert_eq!(front.cull, Some(Some(wgpu::Face::Front)));
        let none = state_override(RenderState { cull: CullMode::None, ..Default::default() });
        assert_eq!(none.cull, Some(None));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn render_state_variants_compile_with_distinct_cache_keys() {
        let gpu = GpuDevice::new_headless(Default::default()).expect("headless device");
        let bgl = crate::pbr_resources::create_pbr_bind_group_layout(&gpu);
        let forward = ForwardPipelines::new(&gpu, &bgl);
        let states = [
            RenderState::default(),
            RenderState { blend: BlendMode::AlphaBlend, depth_write: false, ..Default::default() },
            RenderState { blend: BlendMode::Additive, depth_write: false, ..Default::default() },
            RenderState { blend: BlendMode::Multiply, depth_write: false, ..Default::default() },
            RenderState { cull: CullMode::Front, ..Default::default() },
            RenderState { cull: CullMode::None, ..Default::default() },
            RenderState { depth_write: false, ..Default::default() },
            RenderState { alpha_cutoff: 0.5, ..Default::default() },
        ];
        let mut world = me_ecs::World::new();
        let mut assignments = SurfaceShaderAssignments::new();
        let mut keys = std::collections::HashSet::new();
        let mut entries = Vec::new();
        for render_state in states {
            let graph = Graph { render_state, ..Default::default() };
            let program = Arc::new(compile_graph(&graph).unwrap().program);
            assert!(keys.insert(program.key()), "duplicate cache key for {render_state:?}");
            let entity = world.spawn_empty().id();
            assignments.insert(entity, program);
            entries.push((entity, render_state));
        }
        {
            let mut view = forward.surfaces.view(&assignments);
            for (entity, state) in &entries {
                let mode = if state.blend != BlendMode::Opaque {
                    ForwardMode::Transparent
                } else {
                    ForwardMode::opaque(state.cull == CullMode::None, false)
                };
                assert!(view.packet(&gpu, &forward, *entity, (false, mode, false, false)).is_some(), "failed to compile {state:?}");
            }
            assert_eq!(view.into_pipelines().len(), entries.len());
        }
        assert_eq!(forward.surfaces.shaders.lock().unwrap().len(), entries.len());
    }
}
