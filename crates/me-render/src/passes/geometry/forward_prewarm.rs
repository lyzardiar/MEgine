use super::{DrawPacket, ForwardMode, ForwardPbrPassNode, FrameDebug3d, PassContext, RenderNode, SharedPipelines};
use crate::{DebugViewMode, render_cpu_profile};
use me_gpu::GpuDevice;
use std::{sync::{Arc, Mutex}, thread::{Builder, JoinHandle}, time::{Duration, Instant}};

type Variant = (ForwardMode, bool);

fn requested_variants(draws: &[DrawPacket], msaa: bool, debug: DebugViewMode) -> Vec<Variant> {
    let mut variants = Vec::new();
    if debug == DebugViewMode::Overdraw { return variants; }
    let mut add = |packet: &DrawPacket, mode| {
        let key = (mode, packet.skin_mesh.is_some());
        if !variants.contains(&key) { variants.push(key); }
    };
    if debug != DebugViewMode::Wireframe {
        for packet in draws {
            if let Some((mode, None)) = packet.opaque_forward(msaa) { add(packet, mode); }
        }
        if debug != DebugViewMode::Depth {
            for packet in draws.iter().filter(|packet| packet.draws_transparent() && packet.surface_pipeline.is_none()) {
                add(packet, ForwardMode::Transparent);
            }
        }
    }
    if matches!(debug, DebugViewMode::Wireframe | DebugViewMode::ShadedWireframe) {
        for packet in draws.iter().filter(|packet| packet.draws_wire()) { add(packet, ForwardMode::Wire); }
    }
    variants
}

/// Compiles the missing built-in variants while the same view finishes preparing its graph.
pub(crate) struct ForwardPrewarm(Option<JoinHandle<(u32, Duration)>>);

impl ForwardPrewarm {
    pub(crate) fn start(gpu: &Arc<GpuDevice>, pipelines: &Arc<SharedPipelines>, draws: &[DrawPacket], msaa: bool, debug: DebugViewMode) -> Option<Self> {
        let mut variants = requested_variants(draws, msaa, debug);
        variants.retain(|&(mode, skinned)| pipelines.forward.needs_variant(msaa, mode, skinned));
        if variants.is_empty() { return None; }
        let (gpu, pipelines) = (Arc::clone(gpu), Arc::clone(pipelines));
        match Builder::new().name("mengine-forward-pso".into()).spawn(move || {
            let (_, timings) = render_cpu_profile::capture(|| {
                for (mode, skinned) in variants { pipelines.forward.get(&gpu, msaa, mode, skinned); }
            });
            (timings.urp_forward_pso_creations, timings.forward_pso_create_time())
        }) {
            Ok(worker) => Some(Self(Some(worker))),
            Err(_) => {
                render_cpu_profile::record_forward_prewarm_failure();
                None
            }
        }
    }

    pub(crate) fn join(mut self) {
        let start = Instant::now();
        let handle = self.0.take().expect("active Forward PSO worker");
        let (creations, compile_time) = match handle.join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        };
        render_cpu_profile::record_forward_prewarm(creations, compile_time, start.elapsed());
    }

    pub(crate) fn defer(self) -> DeferredPrewarm { DeferredPrewarm(Arc::new(Mutex::new(Some(self)))) }
}

impl Drop for ForwardPrewarm {
    fn drop(&mut self) {
        if let Some(worker) = self.0.take() { let _ = worker.join(); }
    }
}

#[derive(Clone)]
pub(crate) struct DeferredPrewarm(Arc<Mutex<Option<ForwardPrewarm>>>);

impl DeferredPrewarm {
    pub(crate) fn join(&self) {
        let worker = self.0.lock().unwrap().take();
        if let Some(worker) = worker { worker.join(); }
    }

    pub(crate) fn wrap(&self, node: ForwardPbrPassNode) -> impl for<'a> RenderNode<Option<&'a mut dyn FrameDebug3d>> + 'static {
        ForwardAfterPrewarm { node, prewarm: self.clone() }
    }
}

struct ForwardAfterPrewarm {
    node: ForwardPbrPassNode,
    prewarm: DeferredPrewarm,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for ForwardAfterPrewarm {
    fn name(&self) -> &str { self.node.name() }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        self.prewarm.join();
        self.node.execute(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_gpu::{MeshAllocation, resources::SkinMeshAllocation};

    #[test]
    fn deferred_forward_prewarm_joins_once_across_node_and_fallback() {
        let worker = Builder::new().spawn(|| (3, Duration::from_millis(2))).unwrap();
        let fallback = ForwardPrewarm(Some(worker)).defer();
        let node = fallback.clone();
        let (_, timings) = render_cpu_profile::capture(|| {
            node.join();
            fallback.join();
        });
        assert_eq!(timings.forward_prewarm_workers, 1);
        assert_eq!(timings.forward_prewarm_creations, 3);
        assert_eq!(timings.forward_prewarm_compile_time, Duration::from_millis(2));
    }

    #[test]
    fn deferred_forward_prewarm_propagates_worker_panic() {
        let worker = Builder::new().spawn(|| std::panic::panic_any("forward prewarm test panic")).unwrap();
        let fallback = ForwardPrewarm(Some(worker)).defer();
        let node = fallback.clone();
        let panic = std::panic::catch_unwind(|| node.join()).unwrap_err();
        assert_eq!(panic.downcast_ref::<&str>(), Some(&"forward prewarm test panic"));
        fallback.join();
    }

    #[test]
    fn selects_visible_builtin_forward_variants() {
        use ForwardMode::*;
        let mesh = MeshAllocation { vertex_offset_bytes: 0, vertex_count: 3, index_offset_bytes: 0, index_count: 3 };
        let packet = DrawPacket {
            obj_idx: 0, entity: me_ecs::World::new().spawn_empty().id(), mesh_id: 0, surface_pipeline: None,
            texture_layers: [0; 4], mesh, wire: mesh, skin_mesh: None, uv2_mesh: None, skin_info: [0; 4], morphed: false, cast_shadows: 0,
            shadow_mask: 0, double_sided: false, alpha_cutout: false, dither_fade: false, transparent: false, instanceable: false,
            color_visible: true, lod_source: None, hiz_arg_index: None, sort_depth: 0.0, #[cfg(feature = "editor-gizmos")] geometry_source: None,
        };
        let draws = [packet, packet,
            DrawPacket { cast_shadows: 3, double_sided: true, ..packet },
            DrawPacket { color_visible: false, double_sided: true, ..packet },
            DrawPacket { surface_pipeline: Some(0), double_sided: true, ..packet },
            DrawPacket { alpha_cutout: true, double_sided: true, skin_mesh: Some(SkinMeshAllocation { vertex_offset_bytes: 0, vertex_count: 3 }),
                wire: MeshAllocation { index_count: 0, ..mesh }, ..packet },
            DrawPacket { transparent: true, ..packet },
        ];
        assert_eq!(requested_variants(&draws, true, DebugViewMode::Lit), [(Opaque, false), (CutoutDouble, true), (Transparent, false)]);
        assert_eq!(requested_variants(&draws, false, DebugViewMode::Depth), [(Opaque, false), (OpaqueDouble, true)]);
        assert_eq!(requested_variants(&draws, false, DebugViewMode::Wireframe), [(Wire, false)]);
        assert_eq!(requested_variants(&draws, false, DebugViewMode::ShadedWireframe), [(Opaque, false), (OpaqueDouble, true), (Transparent, false), (Wire, false)]);
        assert!(requested_variants(&draws, false, DebugViewMode::Overdraw).is_empty());
    }
}
