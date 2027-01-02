use super::{ForwardMode, ForwardPipelines, ForwardStateOverride};
use crate::extract::SurfaceShaderAssignments;
use crate::pbr_resources::{DebugPipeline, pbr_forward_with_surface};
use me_asset::surface_shader::{BlendMode, CullMode, DepthCompare, Program, RenderState};
use me_ecs::Entity;
use me_gpu::{GpuDevice, wgpu};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

type ShaderKey = [u8; 32];
type Variant = (bool, ForwardMode, bool, bool);
type SlotEntry = (ShaderKey, Variant, Option<usize>);

const MAX_CACHED_SHADERS: usize = 256;
const EVICT_IDLE_FRAMES: u64 = 300;

#[derive(Default)]
struct Attempt {
    result: OnceLock<Result<Arc<DebugPipeline>, String>>,
    #[cfg(target_arch = "wasm32")]
    started: std::sync::atomic::AtomicBool,
}

impl Attempt {
    fn get_or_compile(
        self: &Arc<Self>,
        gpu: &GpuDevice,
        forward: &ForwardPipelines,
        key: ShaderKey,
        entry: &ShaderEntry,
        variant: Variant,
    ) -> Option<&Result<Arc<DebugPipeline>, String>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Some(self.result.get_or_init(|| compile_sync(gpu, forward, key, &entry.program, &entry.module, variant)))
        }
        #[cfg(target_arch = "wasm32")]
        {
            if !self.started.swap(true, Ordering::AcqRel) {
                compile_wasm(gpu, forward, key, &entry.program, &entry.module, variant, Arc::clone(self));
            }
            self.result.get()
        }
    }
}

struct ShaderEntry {
    program: Arc<Program>,
    module: OnceLock<wgpu::ShaderModule>,
    variants: Mutex<HashMap<Variant, Arc<Attempt>>>,
    last_used_frame: AtomicU64,
}

#[derive(Default)]
pub(crate) struct SurfacePipelines {
    shaders: Mutex<HashMap<ShaderKey, Arc<ShaderEntry>>>,
    scratch_slots: Mutex<Vec<SlotEntry>>,
    frame_counter: AtomicU64,
}

impl SurfacePipelines {
    pub(crate) fn view<'a>(&'a self, assignments: &'a SurfaceShaderAssignments) -> SurfaceView<'a> {
        let frame = self.frame_counter.fetch_add(1, Ordering::Relaxed) + 1;
        {
            let mut shaders = self.shaders.lock().unwrap();
            if shaders.len() > MAX_CACHED_SHADERS {
                shaders.retain(|_, entry| {
                    frame.saturating_sub(entry.last_used_frame.load(Ordering::Relaxed)) <= EVICT_IDLE_FRAMES
                });
                if shaders.len() > MAX_CACHED_SHADERS {
                    let excess = shaders.len() - MAX_CACHED_SHADERS;
                    let mut candidates: Vec<(u64, ShaderKey)> = shaders
                        .iter()
                        .filter_map(|(&key, entry)| {
                            let last_used = entry.last_used_frame.load(Ordering::Relaxed);
                            (last_used < frame).then_some((last_used, key))
                        })
                        .collect();
                    candidates.sort_unstable_by_key(|&(last_used, key)| (last_used, key));
                    for (_, key) in candidates.into_iter().take(excess) {
                        shaders.remove(&key);
                    }
                }
            }
        }
        let mut slots = std::mem::take(&mut *self.scratch_slots.lock().unwrap());
        slots.clear();
        SurfaceView { assignments, cache: self, frame, slots, pipelines: Vec::new() }
    }

    /// Consumes a recorded compilation failure matching either `pipeline_key()` or `key()`.
    pub(crate) fn take_failure(&self, key: ShaderKey) -> Option<String> {
        let mut shaders = self.shaders.lock().unwrap();
        let entry_key = if shaders.contains_key(&key) {
            key
        } else {
            *shaders.iter().find(|(_, entry)| entry.program.key() == key)?.0
        };
        let error = {
            let variants = shaders.get(&entry_key)?.variants.lock().unwrap();
            variants.values().find_map(|attempt| attempt.result.get()?.as_ref().err()).cloned()?
        };
        shaders.remove(&entry_key);
        Some(error)
    }
}

pub(crate) struct SurfaceView<'a> {
    assignments: &'a SurfaceShaderAssignments,
    cache: &'a SurfacePipelines,
    frame: u64,
    slots: Vec<SlotEntry>,
    pipelines: Vec<Arc<DebugPipeline>>,
}

impl Drop for SurfaceView<'_> {
    fn drop(&mut self) {
        self.slots.clear();
        let mut scratch = self.cache.scratch_slots.lock().unwrap();
        if scratch.capacity() < self.slots.capacity() {
            *scratch = std::mem::take(&mut self.slots);
        }
    }
}

impl SurfaceView<'_> {
    pub(crate) fn program(&self, entity: Entity) -> Option<&Arc<Program>> {
        self.assignments.get(&entity)
    }

    pub(crate) fn packet(&mut self, gpu: &GpuDevice, forward: &ForwardPipelines, entity: Entity, variant: Variant) -> Option<usize> {
        let program = self.assignments.get(&entity)?;
        let key = program.pipeline_key();
        if let Some(&(_, _, cached)) = self.slots.iter().find(|&&(k, v, _)| k == key && v == variant) {
            return cached;
        }
        let entry = {
            let mut shaders = self.cache.shaders.lock().unwrap();
            let entry = shaders.entry(key).or_insert_with(|| {
                Arc::new(ShaderEntry {
                    program: Arc::clone(program),
                    module: OnceLock::new(),
                    variants: Mutex::new(HashMap::new()),
                    last_used_frame: AtomicU64::new(self.frame),
                })
            });
            entry.last_used_frame.store(self.frame, Ordering::Relaxed);
            Arc::clone(entry)
        };
        // Release both map locks before compiling the WGSL module and PSO.
        let attempt = {
            let mut variants = entry.variants.lock().unwrap();
            Arc::clone(variants.entry(variant).or_insert_with(|| Arc::new(Attempt::default())))
        };
        let slot = attempt
            .get_or_compile(gpu, forward, key, &entry, variant)
            .and_then(|res| res.as_ref().ok())
            .map(|pipeline| {
                let index = self.pipelines.len();
                self.pipelines.push(Arc::clone(pipeline));
                index
            });
        self.slots.push((key, variant, slot));
        slot
    }

    pub(crate) fn into_pipelines(mut self) -> Vec<Arc<DebugPipeline>> {
        std::mem::take(&mut self.pipelines)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn compile_sync(
    gpu: &GpuDevice,
    forward: &ForwardPipelines,
    key: ShaderKey,
    program: &Program,
    module: &OnceLock<wgpu::ShaderModule>,
    variant: Variant,
) -> Result<Arc<DebugPipeline>, String> {
    let device = &gpu.device;
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let shader = module.get_or_init(|| {
        device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-custom-surface"),
            source: wgpu::ShaderSource::Wgsl(pbr_forward_with_surface(gpu.caps.backend, program, forward.preview).into()),
        })
    });
    let (msaa, mode, skinned, receiver) = variant;
    let state = state_override(program.render_state());
    let pipeline = forward.create_with_override(gpu, shader, msaa, mode, skinned, receiver, "me-render-custom-surface", state);
    let (internal, oom, validation) = (internal.pop(), oom.pop(), validation.pop());
    pollster::block_on(async move {
        let errors = [internal.await, oom.await, validation.await];
        if let Some(error) = errors.into_iter().flatten().next() {
            tracing::warn!(shader = ?key, ?variant, %error, "Surface shader pipeline creation failed");
            Err(error.to_string())
        } else {
            Ok(Arc::new(pipeline))
        }
    })
}

#[cfg(target_arch = "wasm32")]
fn compile_wasm(
    gpu: &GpuDevice,
    forward: &ForwardPipelines,
    key: ShaderKey,
    program: &Program,
    module: &OnceLock<wgpu::ShaderModule>,
    variant: Variant,
    attempt: Arc<Attempt>,
) {
    let device = &gpu.device;
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let shader = module.get_or_init(|| {
        device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-custom-surface"),
            source: wgpu::ShaderSource::Wgsl(pbr_forward_with_surface(gpu.caps.backend, program, forward.preview).into()),
        })
    });
    let (msaa, mode, skinned, receiver) = variant;
    let state = state_override(program.render_state());
    let pipeline = forward.create_with_override(gpu, shader, msaa, mode, skinned, receiver, "me-render-custom-surface", state);
    let (internal, oom, validation) = (internal.pop(), oom.pop(), validation.pop());
    wasm_bindgen_futures::spawn_local(async move {
        let errors = [internal.await, oom.await, validation.await];
        let result = if let Some(error) = errors.into_iter().flatten().next() {
            tracing::warn!(shader = ?key, ?variant, %error, "Surface shader pipeline creation failed");
            Err(error.to_string())
        } else {
            Ok(Arc::new(pipeline))
        };
        let _ = attempt.result.set(result);
    });
}

fn map_depth_compare(cmp: DepthCompare) -> wgpu::CompareFunction {
    match cmp {
        DepthCompare::Less => wgpu::CompareFunction::Less,
        DepthCompare::LessEqual => wgpu::CompareFunction::LessEqual,
        DepthCompare::Equal => wgpu::CompareFunction::Equal,
        DepthCompare::Greater => wgpu::CompareFunction::Greater,
        DepthCompare::GreaterEqual => wgpu::CompareFunction::GreaterEqual,
        DepthCompare::NotEqual => wgpu::CompareFunction::NotEqual,
        DepthCompare::Always => wgpu::CompareFunction::Always,
        DepthCompare::Never => wgpu::CompareFunction::Never,
    }
}

fn map_color_write_mask(mask: u8) -> wgpu::ColorWrites {
    let mut writes = wgpu::ColorWrites::empty();
    if mask & 0x1 != 0 { writes |= wgpu::ColorWrites::RED; }
    if mask & 0x2 != 0 { writes |= wgpu::ColorWrites::GREEN; }
    if mask & 0x4 != 0 { writes |= wgpu::ColorWrites::BLUE; }
    if mask & 0x8 != 0 { writes |= wgpu::ColorWrites::ALPHA; }
    writes
}

fn state_override(render_state: RenderState) -> ForwardStateOverride {
    if render_state.is_default_pipeline_state() {
        return ForwardStateOverride::default();
    }
    let blend = match render_state.blend {
        BlendMode::Opaque => None,
        BlendMode::AlphaBlend => Some(wgpu::BlendState::ALPHA_BLENDING),
        BlendMode::Premultiplied => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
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
        depth_compare: Some(map_depth_compare(render_state.depth_compare)),
        color_write_mask: Some(map_color_write_mask(render_state.color_write_mask)),
        depth_bias: Some(wgpu::DepthBiasState {
            constant: render_state.depth_bias,
            slope_scale: render_state.slope_scale_bias,
            clamp: 0.0,
        }),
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
        let key = program.pipeline_key();
        let other_key = other.pipeline_key();
        let attempt = Arc::new(Attempt::default());
        assert!(attempt.result.set(Err("pipeline rejected".into())).is_ok());
        let entry = |program, variants| Arc::new(ShaderEntry {
            program,
            module: OnceLock::new(),
            variants: Mutex::new(variants),
            last_used_frame: AtomicU64::new(0),
        });
        let surfaces = SurfacePipelines {
            shaders: Mutex::new(HashMap::from([
                (key, entry(Arc::clone(&program), HashMap::from([((false, ForwardMode::Opaque, false, false), attempt)]))),
                (other_key, entry(other, HashMap::new())),
            ])),
            scratch_slots: Mutex::new(Vec::new()),
            frame_counter: AtomicU64::new(0),
        };

        assert_eq!(surfaces.take_failure(program.key()).as_deref(), Some("pipeline rejected"));
        let shaders = surfaces.shaders.lock().unwrap();
        assert!(!shaders.contains_key(&key));
        assert!(shaders.contains_key(&other_key));
    }

    #[test]
    fn render_state_maps_to_expected_forward_overrides() {
        assert_eq!(state_override(RenderState::default()), ForwardStateOverride::default());
        assert_eq!(
            state_override(RenderState { alpha_cutoff: 0.5, render_queue: 2500, keywords: vec!["K".into()], ..Default::default() }),
            ForwardStateOverride::default(),
            "non-PSO render state fields must share default ForwardStateOverride"
        );

        let alpha = state_override(RenderState { blend: BlendMode::AlphaBlend, depth_write: false, ..Default::default() });
        assert_eq!(alpha.blend, Some(Some(wgpu::BlendState::ALPHA_BLENDING)));
        assert_eq!(alpha.cull, Some(Some(wgpu::Face::Back)));
        assert_eq!(alpha.depth_write, Some(false));
        assert_eq!(alpha.depth_compare, Some(wgpu::CompareFunction::Less));
        assert_eq!(alpha.color_write_mask, Some(wgpu::ColorWrites::ALL));

        let premul = state_override(RenderState { blend: BlendMode::Premultiplied, ..Default::default() });
        assert_eq!(premul.blend, Some(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)));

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

        let custom = state_override(RenderState {
            cull: CullMode::Front,
            depth_compare: DepthCompare::GreaterEqual,
            color_write_mask: 0x5,
            depth_bias: -2,
            slope_scale_bias: 1.5,
            ..Default::default()
        });
        assert_eq!(custom.cull, Some(Some(wgpu::Face::Front)));
        assert_eq!(custom.depth_compare, Some(wgpu::CompareFunction::GreaterEqual));
        assert_eq!(custom.color_write_mask, Some(wgpu::ColorWrites::RED | wgpu::ColorWrites::BLUE));
        assert_eq!(custom.depth_bias, Some(wgpu::DepthBiasState { constant: -2, slope_scale: 1.5, clamp: 0.0 }));
        let none = state_override(RenderState { cull: CullMode::None, ..Default::default() });
        assert_eq!(none.cull, Some(None));
    }

    #[test]
    fn surface_cache_evicts_idle_entries_by_lru_frame_not_strong_count() {
        let surfaces = SurfacePipelines::default();
        let mut world = me_ecs::World::new();
        let assignments = SurfaceShaderAssignments::new();
        let program = Arc::new(compile_graph(&Graph::default()).unwrap().program);
        let mut keep_key = [0u8; 32];
        for i in 0..(MAX_CACHED_SHADERS + 5) {
            let mut key = [0u8; 32];
            key[..8].copy_from_slice(&(i as u64).to_le_bytes());
            let last_used = if i == 0 { EVICT_IDLE_FRAMES + 10 } else { 0 };
            if i == 0 { keep_key = key; }
            surfaces.shaders.lock().unwrap().insert(key, Arc::new(ShaderEntry {
                program: Arc::clone(&program),
                module: OnceLock::new(),
                variants: Mutex::new(HashMap::new()),
                last_used_frame: AtomicU64::new(last_used),
            }));
        }
        surfaces.frame_counter.store(EVICT_IDLE_FRAMES + 20, Ordering::Relaxed);
        let _view = surfaces.view(&assignments);
        let shaders = surfaces.shaders.lock().unwrap();
        assert_eq!(shaders.len(), 1);
        assert!(shaders.contains_key(&keep_key));
        let _ = world.spawn_empty();
    }

    #[test]
    fn surface_cache_hard_cap_evicts_oldest_and_reuses_scratch_slots_capacity() {
        let surfaces = SurfacePipelines::default();
        let assignments = SurfaceShaderAssignments::new();
        let program = Arc::new(compile_graph(&Graph::default()).unwrap().program);
        let current_frame = 50u64;
        surfaces.frame_counter.store(current_frame - 1, Ordering::Relaxed);
        let mut protected_key = [0u8; 32];
        let mut oldest_key = [0u8; 32];
        for i in 0..(MAX_CACHED_SHADERS + 10) {
            let mut key = [0u8; 32];
            key[..8].copy_from_slice(&(i as u64).to_le_bytes());
            let last_used = if i == 0 {
                protected_key = key;
                current_frame
            } else if i == 1 {
                oldest_key = key;
                1
            } else {
                2 + (i as u64 % 20)
            };
            surfaces.shaders.lock().unwrap().insert(key, Arc::new(ShaderEntry {
                program: Arc::clone(&program),
                module: OnceLock::new(),
                variants: Mutex::new(HashMap::new()),
                last_used_frame: AtomicU64::new(last_used),
            }));
        }
        *surfaces.scratch_slots.lock().unwrap() = Vec::with_capacity(64);
        {
            let view = surfaces.view(&assignments);
            assert!(view.slots.capacity() >= 64, "scratch_slots capacity must be reused");
        }
        assert!(surfaces.scratch_slots.lock().unwrap().capacity() >= 64);
        let shaders = surfaces.shaders.lock().unwrap();
        assert_eq!(shaders.len(), MAX_CACHED_SHADERS);
        assert!(shaders.contains_key(&protected_key), "current frame entry must be protected");
        assert!(!shaders.contains_key(&oldest_key), "oldest active entry must be evicted first");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn render_state_variants_compile_with_distinct_cache_keys() {
        let gpu = GpuDevice::new_headless(Default::default()).expect("headless device");
        let bgl = crate::pbr_resources::create_pbr_bind_group_layout(&gpu);
        let forward = ForwardPipelines::new(&gpu, &bgl, None);
        let states = [
            RenderState::default(),
            RenderState { blend: BlendMode::AlphaBlend, depth_write: false, ..Default::default() },
            RenderState { blend: BlendMode::Premultiplied, depth_write: false, ..Default::default() },
            RenderState { blend: BlendMode::Additive, depth_write: false, ..Default::default() },
            RenderState { blend: BlendMode::Multiply, depth_write: false, ..Default::default() },
            RenderState { cull: CullMode::Front, ..Default::default() },
            RenderState { cull: CullMode::None, ..Default::default() },
            RenderState { depth_write: false, ..Default::default() },
            RenderState { depth_compare: DepthCompare::GreaterEqual, ..Default::default() },
            RenderState { color_write_mask: 0x7, ..Default::default() },
            RenderState { depth_bias: -2, slope_scale_bias: 1.5, ..Default::default() },
            RenderState { alpha_cutoff: 0.5, ..Default::default() },
        ];
        let mut world = me_ecs::World::new();
        let mut assignments = SurfaceShaderAssignments::new();
        let mut program_keys = std::collections::HashSet::new();
        let mut pipeline_keys = std::collections::HashSet::new();
        let mut entries = Vec::new();
        for render_state in states {
            let graph = Graph { render_state: render_state.clone(), ..Default::default() };
            let program = Arc::new(compile_graph(&graph).unwrap().program);
            assert!(program_keys.insert(program.key()), "duplicate program key for {render_state:?}");
            pipeline_keys.insert(program.pipeline_key());
            let entity = world.spawn_empty().id();
            assignments.insert(entity, program);
            entries.push((entity, render_state));
        }
        assert_eq!(pipeline_keys.len(), entries.len() - 1, "alpha_cutoff must share PSO with default state");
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
            assert_eq!(view.into_pipelines().len(), entries.len() - 1);
        }
        assert_eq!(forward.surfaces.shaders.lock().unwrap().len(), entries.len() - 1);
    }
}
