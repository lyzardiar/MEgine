//! Reuse only the immediately preceding, completed shadow targets. The atlas still belongs
//! to the graph pool, so identical inputs alone do not imply that the pixels survived.
use super::csm::CsmPlan;
use crate::passes::DrawPacket;
use crate::pbr_resources::{GpuDrawObject, MAX_CSM_CASCADES, MAX_LOCAL_SHADOWS};
use crate::pipeline_asset::AnisotropicMode;
use me_base::Mat4;
use me_gpu::{wgpu, CompiledGraph, GraphResourceId, TransientTexturePool};
use std::sync::{Arc, Weak};

#[derive(Default)]
pub(crate) struct ShadowReuse {
    pub sun: Option<wgpu::TextureView>,
    pub locals: u16,
}

struct Lights {
    cascades: usize,
    sun: [[[f32; 4]; 4]; MAX_CSM_CASCADES],
    local: [Option<Mat4>; MAX_LOCAL_SHADOWS],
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
pub(super) struct ShadowCache {
    lights: Option<Lights>,
    casters: Vec<(u16, Caster)>,
    scratch_casters: Vec<(u16, Caster)>,
    sun: Option<wgpu::TextureView>,
}

impl ShadowCache {
    pub(super) fn invalidate(&mut self) {
        self.lights = None;
        self.casters.clear();
        self.scratch_casters.clear();
        self.sun = None;
    }

    fn changed_views(&mut self, draws: &[DrawPacket], objects: &[GpuDrawObject], previous_albedo_count: Option<u32>) -> u16 {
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
                let bit = 1 << affected.trailing_zeros();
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
        local: &[Option<Mat4>; MAX_LOCAL_SHADOWS], layers: &Arc<()>, albedo_count: u32, sampler: AnisotropicMode,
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
            && prev.sun == csm.light_vps && dirty & ((1 << MAX_CSM_CASCADES) - 1) == 0);
        let mut locals = 0;
        for (slot, vp) in local.iter().enumerate() {
            if vp.is_some() && *vp == prev.local[slot] && dirty & (1 << (slot + MAX_CSM_CASCADES)) == 0 {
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
    use bytemuck::Zeroable;
    use me_gpu::MeshAllocation;

    fn packet(obj_idx: u32, slot: usize) -> DrawPacket {
        let mesh = MeshAllocation { vertex_offset_bytes: 0, vertex_count: 3, index_offset_bytes: 0, index_count: 3 };
        DrawPacket {
            obj_idx, entity: me_ecs::Entity::PLACEHOLDER, mesh_id: obj_idx, texture_layers: [0; 4], mesh, wire: mesh,
            skin_mesh: None, skin_info: [0; 4], cast_shadows: 1, shadow_mask: 1 << (MAX_CSM_CASCADES + slot),
            double_sided: false, alpha_cutout: false, transparent: false, instanceable: true, color_visible: true,
            lod_source: None, geometry_source: None,
        }
    }

    fn prepare_locals(cache: &mut ShadowCache, draws: &[DrawPacket], objects: &[GpuDrawObject], layers: &Arc<()>, count: u32) -> u16 {
        let local = std::array::from_fn(|slot| (slot < 2).then_some(Mat4::IDENTITY));
        cache.prepare(draws, objects, &CsmPlan::default(), &local, layers, count, AnisotropicMode::Disabled).locals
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
