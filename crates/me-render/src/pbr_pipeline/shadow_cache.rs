//! Reuse completed shadow targets while their physical storage still holds their depth.
use super::csm::CsmPlan;
use crate::passes::DrawPacket;
use crate::pbr_resources::{GpuDrawObject, LocalShadowMatrices, LOCAL_SHADOW_FACES, MAX_CSM_CASCADES};
use crate::pipeline_asset::AnisotropicMode;
use me_gpu::{wgpu, CompiledGraph, GraphResourceId, TransientTexturePool};
use std::collections::HashMap;
use std::sync::{Arc, Weak};

#[derive(Default)]
pub(crate) struct ShadowReuse {
    pub sun: Option<wgpu::TextureView>,
    pub locals: u16,
}

struct Lights {
    cascades: usize,
    sun: [[[f32; 4]; 4]; MAX_CSM_CASCADES],
    local: LocalShadowMatrices,
    layers: Weak<()>,
    albedo_count: u32,
    sampler: AnisotropicMode,
}

// All inputs used by shadow.wgsl. A mesh ID is immutable until clear_custom_assets
// replaces the material layer generation. Skinned casters always dirty their views.
#[derive(PartialEq)]
struct Caster {
    mesh: u32,
    model: [[f32; 4]; 4],
    two_sided: bool,
    skinned: bool,
    cutout: Option<([f32; 4], f32, f32, f32)>,
}

impl Caster {
    fn needs_redraw(&self, previous_albedo_count: Option<u32>) -> bool {
        self.skinned || previous_albedo_count.zip(self.cutout).is_some_and(|(count, (_, layer, _, _))| {
            // Match the shader's layer conversion and keep unresolved layers conservative during uploads.
            let layer = (layer + 0.5).trunc();
            !(0.0..count as f32).contains(&layer)
        })
    }
}

#[derive(Default)]
pub(super) struct ShadowCaches {
    main: ShadowCache,
    sun_only: ShadowCache,
}

impl ShadowCaches {
    pub(super) fn invalidate(&mut self) {
        self.main.invalidate();
        self.sun_only.invalidate();
    }

    pub(super) fn history(&mut self, sun_only: bool) -> &mut ShadowCache {
        if sun_only { &mut self.sun_only } else { &mut self.main }
    }

    pub(super) fn release_retired_sun_views(&mut self, pool: &TransientTexturePool) {
        for history in [&mut self.main, &mut self.sun_only] {
            if history.sun.as_ref().is_some_and(|view| !pool.retains_unused_view(view, 0)) {
                history.sun = None;
            }
        }
    }

    pub(super) fn finish(&mut self, sun_only: bool, graph: &CompiledGraph, pool: &TransientTexturePool,
        id: GraphResourceId, external: &HashMap<GraphResourceId, &wgpu::TextureView>,
    ) {
        let (current, other) = if sun_only { (&mut self.sun_only, &mut self.main) } else { (&mut self.main, &mut self.sun_only) };
        // A retained view must stay owned by the pool and outside every active attachment.
        if other.sun.as_ref().is_some_and(|sun| !pool.retains_unused_view(sun, graph.physical_slot_count)
            || external.values().any(|view| view.texture() == sun.texture()))
        {
            other.sun = None;
        }
        current.finish(graph, pool, id);
    }
}

#[derive(Default)]
pub(super) struct ShadowCache {
    lights: Option<Lights>,
    casters: Vec<(u64, Caster)>,
    scratch_casters: Vec<(u64, Caster)>,
    sun: Option<wgpu::TextureView>,
}

impl ShadowCache {
    pub(super) fn invalidate(&mut self) {
        self.lights = None;
        self.casters.clear();
        self.scratch_casters.clear();
        self.sun = None;
    }

    fn changed_views(&mut self, draws: &[DrawPacket], objects: &[GpuDrawObject], previous_albedo_count: Option<u32>) -> u64 {
        let mut incoming = draws.iter().filter(|p| p.shadow_mask != 0).map(|p| {
            let obj = &objects[p.obj_idx as usize];
            let caster = Caster {
                mesh: p.mesh_id, model: obj.model, two_sided: p.cast_shadows == 2 || p.double_sided,
                skinned: !p.instanceable,
                cutout: p.alpha_cutout.then_some((obj.uv_st, obj.mr_model[3], obj.base_color[3], obj.tex_extra[2])),
            };
            (p.shadow_mask, caster)
        });
        let mut dirty = 0;
        let mut prefix = 0;
        for (mask, caster) in incoming.by_ref() {
            if caster.needs_redraw(previous_albedo_count) { dirty |= mask; }
            match self.casters.get_mut(prefix) {
                Some((previous, key)) if *previous == mask => {
                    if *key != caster {
                        dirty |= mask;
                        *key = caster;
                    }
                }
                Some(_) => {
                    self.scratch_casters.push((mask, caster));
                    break;
                }
                None => {
                    dirty |= mask;
                    self.casters.push((mask, caster));
                }
            }
            prefix += 1;
        }

        // A mask mismatch can shift later casters without changing their views.
        // Compare only the suffix that can have different per-view ordering.
        for (mask, caster) in incoming {
            if caster.needs_redraw(previous_albedo_count) { dirty |= mask; }
            self.scratch_casters.push((mask, caster));
        }
        let previous = &self.casters[prefix..];
        let incoming = &self.scratch_casters;
        let mut affected = previous.iter().chain(incoming).fold(0, |mask, (view_mask, _)| mask | *view_mask);
        if previous.is_empty() || incoming.is_empty() {
            dirty |= affected;
        } else {
            affected &= !dirty;
            while affected != 0 {
                let bit = 1u64 << affected.trailing_zeros();
                affected &= !bit;
                let previous = previous.iter().filter(|(mask, _)| *mask & bit != 0).map(|(_, caster)| caster);
                let incoming = incoming.iter().filter(|(mask, _)| *mask & bit != 0).map(|(_, caster)| caster);
                if !previous.eq(incoming) { dirty |= bit; }
            }
        }
        self.casters.truncate(prefix);
        self.casters.append(&mut self.scratch_casters);
        dirty
    }

    pub(super) fn prepare(&mut self, draws: &[DrawPacket], objects: &[GpuDrawObject], csm: &CsmPlan,
        local: &LocalShadowMatrices, layers: &Arc<()>, albedo_count: u32, sampler: AnisotropicMode,
    ) -> ShadowReuse {
        let old_sun = self.sun.take();
        let layers = Arc::downgrade(layers);
        let previous = self.lights.replace(Lights {
            cascades: csm.cascade_count, sun: csm.light_vps, local: *local,
            layers: layers.clone(), albedo_count, sampler,
        });
        let previous_albedo_count = previous.as_ref().and_then(|prev| (prev.albedo_count < albedo_count).then_some(prev.albedo_count));
        let dirty = self.changed_views(draws, objects, previous_albedo_count);
        let Some(prev) = previous else { return ShadowReuse::default() };
        if !Weak::ptr_eq(&prev.layers, &layers) || prev.albedo_count > albedo_count || prev.sampler != sampler {
            return ShadowReuse::default();
        }

        let sun = old_sun.filter(|_| csm.cascade_count > 0 && prev.cascades == csm.cascade_count
            && prev.sun == csm.light_vps && dirty & ((1u64 << MAX_CSM_CASCADES) - 1) == 0);
        let mut locals = 0;
        for (slot, faces) in local.iter().enumerate() {
            let mask = ((1u64 << LOCAL_SHADOW_FACES) - 1) << (MAX_CSM_CASCADES + slot * LOCAL_SHADOW_FACES);
            if dirty & mask == 0 && *faces == prev.local[slot] && faces.iter().any(Option::is_some) {
                locals |= 1 << slot;
            }
        }
        ShadowReuse { sun, locals }
    }

    pub(super) fn finish(&mut self, graph: &CompiledGraph, pool: &TransientTexturePool, id: GraphResourceId) {
        if self.lights.as_ref().is_none_or(|lights| lights.cascades == 0) { return; }
        let Some(&(slot, _)) = graph.resource_to_slot.get(&id) else { return };
        // Aliasing can overwrite the depth after forward sampling, even if the handle survives.
        if !graph.resource_to_slot.iter().any(|(&other, &(index, _))| other != id && index == slot) {
            self.sun = Some(pool.view(slot).clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pbr_resources::MAX_LOCAL_SHADOWS;
    use bytemuck::Zeroable;
    use me_base::{Mat4, Vec3};
    use me_gpu::MeshAllocation;

    fn packet(obj_idx: u32, slot: usize) -> DrawPacket {
        let mesh = MeshAllocation { vertex_offset_bytes: 0, vertex_count: 3, index_offset_bytes: 0, index_count: 3 };
        DrawPacket {
            obj_idx, entity: me_ecs::Entity::PLACEHOLDER, mesh_id: obj_idx, texture_layers: [0; 4], mesh, wire: mesh,
            skin_mesh: None, skin_info: [0; 4], cast_shadows: 1, shadow_mask: 1 << (MAX_CSM_CASCADES + slot * LOCAL_SHADOW_FACES),
            double_sided: false, alpha_cutout: false, transparent: false, instanceable: true, color_visible: true,
            lod_source: None, geometry_source: None,
        }
    }

    fn prepare_locals(cache: &mut ShadowCache, draws: &[DrawPacket], objects: &[GpuDrawObject], layers: &Arc<()>, count: u32) -> u16 {
        let local = std::array::from_fn(|slot| std::array::from_fn(|face| (slot < 2 && face == 0).then_some(Mat4::IDENTITY)));
        cache.prepare(draws, objects, &CsmPlan::default(), &local, layers, count, AnisotropicMode::Disabled).locals
    }

    #[test]
    fn inactive_sun_history_drops_evicted_and_cleared_pool_views() {
        let gpu = me_gpu::GpuDevice::new_headless(Default::default()).expect("headless device");
        let desc = |size| me_gpu::ResourceDesc { width: size, height: size, format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, sample_count: 1 };
        let id = GraphResourceId(0);
        let graph = CompiledGraph {
            pass_order: Vec::new(), resource_to_slot: HashMap::from([(id, (0, desc(8)))]),
            physical_slot_count: 1, culled_pass_count: 0,
        };
        let mut pool = TransientTexturePool::new();
        let mut caches = ShadowCaches::default();
        pool.set_idle_byte_budget(1 << 10);
        pool.ensure_slot(&gpu, 0, desc(4));
        caches.main.sun = Some(pool.view(0).clone());
        pool.ensure_slot(&gpu, 0, desc(8));
        caches.finish(true, &graph, &pool, id, &HashMap::new());
        assert!(caches.main.sun.is_some(), "the idle pool still owns the unused texture");
        pool.set_idle_byte_budget(0);
        caches.finish(true, &graph, &pool, id, &HashMap::new());
        assert!(caches.main.sun.is_none(), "evicting the idle texture drops the cache reference");

        pool.set_idle_byte_budget(1 << 10);
        pool.ensure_slot(&gpu, 0, desc(4));
        caches.main.sun = Some(pool.view(0).clone());
        let alias = pool.view(0).texture().create_view(&Default::default());
        pool.ensure_slot(&gpu, 0, desc(8));
        caches.finish(true, &graph, &pool, id, &HashMap::from([(GraphResourceId(1), &alias)]));
        assert!(caches.main.sun.is_none(), "an external view of the same texture also invalidates the depth");

        pool.ensure_slot(&gpu, 1, desc(4));
        caches.main.sun = Some(pool.view(0).clone());
        caches.sun_only.sun = Some(pool.view(1).clone());
        pool.clear();
        caches.release_retired_sun_views(&pool);
        assert!(caches.main.sun.is_none() && caches.sun_only.sun.is_none());
    }

    #[test]
    fn caster_removal_and_insertion_preserve_disjoint_shadow_views() {
        let mut cache = ShadowCache::default();
        let layers = Arc::new(());
        let objects = [GpuDrawObject::zeroed(); 2];
        let mut draws = [packet(0, 0), packet(1, 1)];
        let local_zero = draws[0].shadow_mask;
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 1), 0);
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 1), 0b11);

        draws[0].shadow_mask = 0;
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 1), 0b10);
        draws[0].shadow_mask = local_zero;
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 1), 0b10);
        draws[0].shadow_mask = draws[1].shadow_mask;
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 1), 0);
    }

    #[test]
    fn last_cube_face_invalidates_only_its_slot() {
        let mut cache = ShadowCache::default();
        let layers = Arc::new(());
        let slot = MAX_LOCAL_SHADOWS - 1;
        let face = LOCAL_SHADOW_FACES - 1;
        let mut objects = [GpuDrawObject::zeroed(); 2];
        let mut draws = [packet(0, slot), packet(1, 0)];
        draws[0].shadow_mask <<= face;
        let last_face = draws[0].shadow_mask;
        let mut local = [[None; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
        local[0][0] = Some(Mat4::IDENTITY);
        local[slot] = [Some(Mat4::IDENTITY); LOCAL_SHADOW_FACES];
        let csm = CsmPlan::default();
        let mut prepare = |draws: &[DrawPacket], objects: &[GpuDrawObject], local: &LocalShadowMatrices| {
            cache.prepare(draws, objects, &csm, local, &layers, 1, AnisotropicMode::Disabled).locals
        };
        let reuse_both = 1 | (1 << slot);
        assert_eq!(prepare(&draws, &objects, &local), 0);
        assert_eq!(prepare(&draws, &objects, &local), reuse_both);

        objects[0].model[3][0] = 1.0;
        assert_eq!(prepare(&draws, &objects, &local), 1);
        draws[0].shadow_mask = 0;
        assert_eq!(prepare(&draws, &objects, &local), 1);
        draws[0].shadow_mask = last_face;
        assert_eq!(prepare(&draws, &objects, &local), 1);
        assert_eq!(prepare(&draws, &objects, &local), reuse_both);

        local[slot][face] = Some(Mat4::from_scale(Vec3::splat(2.0)));
        assert_eq!(prepare(&draws, &objects, &local), 1);
        draws[0].shadow_mask = 0;
        local[slot][1..].fill(None);
        assert_eq!(prepare(&draws, &objects, &local), 1);
        assert_eq!(prepare(&draws, &objects, &local), reuse_both);
        local[slot][0] = None;
        assert_eq!(prepare(&draws, &objects, &local), 1);
        local[slot][0] = Some(Mat4::IDENTITY);
        assert_eq!(prepare(&draws, &objects, &local), 1);
        local[slot] = [Some(Mat4::IDENTITY); LOCAL_SHADOW_FACES];
        assert_eq!(prepare(&draws, &objects, &local), 1);
        assert_eq!(prepare(&draws, &objects, &local), reuse_both);
    }

    #[test]
    fn albedo_append_preserves_views_without_unresolved_cutout_layers() {
        let mut cache = ShadowCache::default();
        let layers = Arc::new(());
        let mut objects = [GpuDrawObject::zeroed(); 2];
        let mut draws = [packet(0, 0), packet(1, 1)];
        draws[0].alpha_cutout = true;
        objects[0].base_color[3] = 1.0;
        objects[0].mr_model[3] = 1.49;
        objects[0].tex_extra[2] = 0.5;
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 2), 0);
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 3), 0b11);

        objects[0].mr_model[3] = 4.51;
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 3), 0b10);
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 4), 0b10);
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 6), 0b10);
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &layers, 7), 0b11);

        let new_bank = Arc::new(());
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &new_bank, 7), 0);
        assert_eq!(prepare_locals(&mut cache, &draws, &objects, &new_bank, 6), 0);
    }
}
