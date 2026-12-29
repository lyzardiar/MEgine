use super::{DrawPacket, ForwardMode, SharedPipelines};
use crate::{DebugViewMode, render_cpu_profile};
use me_gpu::GpuDevice;
use std::{sync::Arc, thread::{Builder, JoinHandle}, time::{Duration, Instant}};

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
}

impl Drop for ForwardPrewarm {
    fn drop(&mut self) {
        if let Some(worker) = self.0.take() { let _ = worker.join(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_gpu::{MeshAllocation, resources::SkinMeshAllocation};

    #[test]
    fn selects_visible_builtin_forward_variants() {
        use ForwardMode::*;
        let mesh = MeshAllocation { vertex_offset_bytes: 0, vertex_count: 3, index_offset_bytes: 0, index_count: 3 };
        let packet = DrawPacket {
            obj_idx: 0, entity: me_ecs::World::new().spawn_empty().id(), mesh_id: 0, surface_pipeline: None,
            texture_layers: [0; 4], mesh, wire: mesh, skin_mesh: None, skin_info: [0; 4], cast_shadows: 0,
            shadow_mask: 0, double_sided: false, alpha_cutout: false, transparent: false, instanceable: false,
            color_visible: true, lod_source: None, #[cfg(feature = "editor-gizmos")] geometry_source: None,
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
