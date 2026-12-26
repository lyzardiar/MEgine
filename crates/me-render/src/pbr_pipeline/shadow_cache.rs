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

#[derive(Default)]
pub(super) struct ShadowCache {
    lights: Option<Lights>,
    casters: Vec<(u16, Caster)>,
    sun: Option<wgpu::TextureView>,
}

impl ShadowCache {
    pub(super) fn invalidate(&mut self) {
        self.lights = None;
        self.casters.clear();
        self.sun = None;
    }

    fn changed_views(&mut self, draws: &[DrawPacket], objects: &[GpuDrawObject]) -> u16 {
        let mut dirty = 0;
        let mut n = 0;
        for p in draws.iter().filter(|p| p.shadow_mask != 0) {
            let obj = &objects[p.obj_idx as usize];
            let mask = p.shadow_mask;
            let caster = Caster {
                mesh: p.mesh_id, model: obj.model, two_sided: p.cast_shadows == 2 || p.double_sided,
                skinned: !p.instanceable,
                cutout: p.alpha_cutout.then_some((obj.uv_st, obj.mr_model[3], obj.base_color[3], obj.tex_extra[2])),
            };
            if !p.instanceable { dirty |= mask; }
            if let Some((previous, key)) = self.casters.get_mut(n) {
                if *key != caster {
                    dirty |= *previous | mask;
                    *key = caster;
                } else {
                    dirty |= *previous ^ mask;
                }
                *previous = mask;
            } else {
                dirty |= mask;
                self.casters.push((mask, caster));
            }
            n += 1;
        }
        for &(mask, _) in &self.casters[n..] { dirty |= mask; }
        self.casters.truncate(n);
        dirty
    }

    pub(super) fn prepare(&mut self, draws: &[DrawPacket], objects: &[GpuDrawObject], csm: &CsmPlan,
        local: &[Option<Mat4>; MAX_LOCAL_SHADOWS], layers: &Arc<()>, albedo_count: u32, sampler: AnisotropicMode,
    ) -> ShadowReuse {
        let dirty = self.changed_views(draws, objects);
        let old_sun = self.sun.take();
        let layers = Arc::downgrade(layers);
        let Some(prev) = self.lights.replace(Lights {
            cascades: csm.cascade_count, sun: csm.light_vps, local: *local,
            layers: layers.clone(), albedo_count, sampler,
        }) else { return ShadowReuse::default() };
        if !Weak::ptr_eq(&prev.layers, &layers) || prev.albedo_count != albedo_count || prev.sampler != sampler {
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
