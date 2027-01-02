use super::{PbrBindGroupCache, lru_get_or_insert};
use me_gpu::{wgpu, GpuDevice};
use std::sync::Mutex;

const MAX_CLUSTER_BG_CACHE: usize = 2;
const MAX_PASS_BG_CACHE: usize = 6;
const MAX_TAA_BG_CACHE: usize = 8;
const MAX_PAIR_BG_CACHE: usize = 12;

#[derive(PartialEq)]
pub(super) struct ClusterCullBgKey {
    uniform_buf: wgpu::Buffer,
    lights_buf: wgpu::Buffer,
    grid_buf: wgpu::Buffer,
    indices_buf: wgpu::Buffer,
}

#[derive(PartialEq)]
pub(super) struct DecalBgKey {
    msaa: bool,
    globals_buf: wgpu::Buffer,
    decals_buf: wgpu::Buffer,
    depth_view: wgpu::TextureView,
    albedo: wgpu::TextureView,
    material_sampler: wgpu::Sampler,
    receiver_view: wgpu::TextureView,
    normal: wgpu::TextureView,
    orm: wgpu::TextureView,
    env_hdr: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
}

#[derive(PartialEq)]
pub(super) struct DofCocBgKey {
    depth_view: wgpu::TextureView,
    globals_buf: wgpu::Buffer,
}

#[derive(PartialEq)]
pub(super) struct DofGatherBgKey {
    globals_buf: wgpu::Buffer,
    hdr_view: wgpu::TextureView,
    coc_dilated_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
}

#[derive(PartialEq)]
pub(super) struct DofCompBgKey {
    globals_buf: wgpu::Buffer,
    hdr_view: wgpu::TextureView,
    coc_dilated_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    gather_view: wgpu::TextureView,
}

#[derive(PartialEq)]
pub(super) struct SsrBgKey {
    opaque_copy_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    receiver_view: wgpu::TextureView,
    trace_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
}

#[derive(PartialEq)]
pub(super) struct MotionBlurBgKey {
    depth_view: wgpu::TextureView,
    globals_buf: wgpu::Buffer,
    hdr_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
}

#[derive(PartialEq)]
pub(super) struct TaaBgKey {
    hdr_view: wgpu::TextureView,
    prev_history_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
}

#[derive(PartialEq)]
pub(super) struct VolFogBgKey {
    hdr_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    shadow_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    fog_view: wgpu::TextureView,
    lights_buf: wgpu::Buffer,
    globals_buf: wgpu::Buffer,
}

#[derive(PartialEq)]
pub(super) struct WaterBgKey {
    globals_buf: wgpu::Buffer,
    uniform_buf: wgpu::Buffer,
    copy_view: wgpu::TextureView,
    depth_view: Option<wgpu::TextureView>,
    env_hdr_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    env_sampler: wgpu::Sampler,
}

#[derive(PartialEq)]
pub(super) struct WboitCompBgKey {
    accum_view: wgpu::TextureView,
    reveal_view: wgpu::TextureView,
}

#[derive(PartialEq)]
pub(super) struct TerrainFwdBgKey {
    globals_buf: wgpu::Buffer,
    shadow_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    albedo: wgpu::TextureView,
    normal: wgpu::TextureView,
    material_sampler: wgpu::Sampler,
    env_hdr: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
}

#[derive(Default)]
pub(super) struct PassBindGroupCache {
    pub(super) cluster_cull: Vec<(ClusterCullBgKey, wgpu::BindGroup)>,
    pub(super) decal: Vec<(DecalBgKey, wgpu::BindGroup)>,
    pub(super) dof_coc: Vec<(DofCocBgKey, wgpu::BindGroup)>,
    pub(super) dof_dilate: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    pub(super) dof_gather: Vec<(DofGatherBgKey, wgpu::BindGroup)>,
    pub(super) dof_comp: Vec<(DofCompBgKey, wgpu::BindGroup)>,
    pub(super) ssr_resolve: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    pub(super) ssr: Vec<(SsrBgKey, wgpu::BindGroup)>,
    pub(super) motion_blur: Vec<(MotionBlurBgKey, wgpu::BindGroup)>,
    pub(super) taa: Vec<(TaaBgKey, wgpu::BindGroup)>,
    pub(super) vol_fog: Vec<(VolFogBgKey, wgpu::BindGroup)>,
    pub(super) water: Vec<(WaterBgKey, wgpu::BindGroup)>,
    pub(super) wboit_comp: Vec<(WboitCompBgKey, wgpu::BindGroup)>,
    pub(super) terrain_fwd: Vec<(TerrainFwdBgKey, wgpu::BindGroup)>,
}

impl PassBindGroupCache {
    pub(super) fn clear(&mut self) {
        self.cluster_cull.clear();
        self.decal.clear();
        self.dof_coc.clear();
        self.dof_dilate.clear();
        self.dof_gather.clear();
        self.dof_comp.clear();
        self.ssr_resolve.clear();
        self.ssr.clear();
        self.motion_blur.clear();
        self.taa.clear();
        self.vol_fog.clear();
        self.water.clear();
        self.wboit_comp.clear();
        self.terrain_fwd.clear();
    }

    pub(super) fn invalidate_environment(&mut self) {
        self.decal.clear();
        self.water.clear();
        self.terrain_fwd.clear();
    }

    pub(super) fn invalidate_terrain(&mut self) {
        self.terrain_fwd.clear();
    }
}

impl PbrBindGroupCache {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cluster_cull(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        uniform_buf: &wgpu::Buffer,
        lights_buf: &wgpu::Buffer,
        grid_buf: &wgpu::Buffer,
        indices_buf: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.cluster_cull,
            MAX_CLUSTER_BG_CACHE,
            |k| &k.uniform_buf == uniform_buf && &k.lights_buf == lights_buf && &k.grid_buf == grid_buf && &k.indices_buf == indices_buf,
            || ClusterCullBgKey {
                uniform_buf: uniform_buf.clone(),
                lights_buf: lights_buf.clone(),
                grid_buf: grid_buf.clone(),
                indices_buf: indices_buf.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-cluster-lights-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: lights_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: grid_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: indices_buf.as_entire_binding() },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn decal(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        msaa: bool,
        globals_buf: &wgpu::Buffer,
        decals_buf: &wgpu::Buffer,
        depth_view: &wgpu::TextureView,
        albedo: &wgpu::TextureView,
        material_sampler: &wgpu::Sampler,
        receiver_view: &wgpu::TextureView,
        normal: &wgpu::TextureView,
        orm: &wgpu::TextureView,
        env_hdr: &wgpu::TextureView,
        env_sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.decal,
            MAX_PASS_BG_CACHE,
            |k| {
                k.msaa == msaa
                    && &k.globals_buf == globals_buf
                    && &k.decals_buf == decals_buf
                    && &k.depth_view == depth_view
                    && &k.albedo == albedo
                    && &k.material_sampler == material_sampler
                    && &k.receiver_view == receiver_view
                    && &k.normal == normal
                    && &k.orm == orm
                    && &k.env_hdr == env_hdr
                    && &k.env_sampler == env_sampler
            },
            || DecalBgKey {
                msaa,
                globals_buf: globals_buf.clone(),
                decals_buf: decals_buf.clone(),
                depth_view: depth_view.clone(),
                albedo: albedo.clone(),
                material_sampler: material_sampler.clone(),
                receiver_view: receiver_view.clone(),
                normal: normal.clone(),
                orm: orm.clone(),
                env_hdr: env_hdr.clone(),
                env_sampler: env_sampler.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-decal-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: decals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: if msaa { 6 } else { 2 }, resource: wgpu::BindingResource::TextureView(depth_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(albedo) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(material_sampler) },
                        wgpu::BindGroupEntry { binding: if msaa { 7 } else { 5 }, resource: wgpu::BindingResource::TextureView(receiver_view) },
                        wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(normal) },
                        wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(orm) },
                        wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(env_hdr) },
                        wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(env_sampler) },
                    ],
                })
            },
        )
    }

    pub(crate) fn dof_coc(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        depth_view: &wgpu::TextureView,
        globals_buf: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.dof_coc,
            MAX_PASS_BG_CACHE,
            |k| &k.depth_view == depth_view && &k.globals_buf == globals_buf,
            || DofCocBgKey { depth_view: depth_view.clone(), globals_buf: globals_buf.clone() },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-dof-coc-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: globals_buf.as_entire_binding() },
                    ],
                })
            },
        )
    }

    pub(crate) fn dof_dilate(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        coc_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.dof_dilate,
            MAX_PASS_BG_CACHE,
            |k| k == coc_view,
            || coc_view.clone(),
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-dof-dilate-bg"),
                    layout,
                    entries: &[wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(coc_view) }],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dof_gather(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        globals_buf: &wgpu::Buffer,
        hdr_view: &wgpu::TextureView,
        coc_dilated_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.dof_gather,
            MAX_PASS_BG_CACHE,
            |k| &k.globals_buf == globals_buf && &k.hdr_view == hdr_view && &k.coc_dilated_view == coc_dilated_view && &k.linear_sampler == linear_sampler,
            || DofGatherBgKey {
                globals_buf: globals_buf.clone(),
                hdr_view: hdr_view.clone(),
                coc_dilated_view: coc_dilated_view.clone(),
                linear_sampler: linear_sampler.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-dof-gather-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 1, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(hdr_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(coc_dilated_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dof_comp(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        globals_buf: &wgpu::Buffer,
        hdr_view: &wgpu::TextureView,
        coc_dilated_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        gather_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.dof_comp,
            MAX_PASS_BG_CACHE,
            |k| &k.globals_buf == globals_buf && &k.hdr_view == hdr_view && &k.coc_dilated_view == coc_dilated_view && &k.linear_sampler == linear_sampler && &k.gather_view == gather_view,
            || DofCompBgKey {
                globals_buf: globals_buf.clone(),
                hdr_view: hdr_view.clone(),
                coc_dilated_view: coc_dilated_view.clone(),
                linear_sampler: linear_sampler.clone(),
                gather_view: gather_view.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-dof-comp-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 1, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(hdr_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(coc_dilated_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(gather_view) },
                    ],
                })
            },
        )
    }

    pub(crate) fn ssr_resolve(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        msaa_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.ssr_resolve,
            MAX_PASS_BG_CACHE,
            |k| k == msaa_view,
            || msaa_view.clone(),
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-ssr-receiver-resolve-bg"),
                    layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(msaa_view) }],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ssr(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        opaque_copy_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        receiver_view: &wgpu::TextureView,
        trace_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
        label: &str,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.ssr,
            MAX_PAIR_BG_CACHE,
            |k| &k.opaque_copy_view == opaque_copy_view && &k.depth_view == depth_view && &k.receiver_view == receiver_view && &k.trace_view == trace_view && &k.linear_sampler == linear_sampler && &k.globals_buf == globals_buf,
            || SsrBgKey {
                opaque_copy_view: opaque_copy_view.clone(),
                depth_view: depth_view.clone(),
                receiver_view: receiver_view.clone(),
                trace_view: trace_view.clone(),
                linear_sampler: linear_sampler.clone(),
                globals_buf: globals_buf.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(opaque_copy_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth_view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(receiver_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(trace_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                        wgpu::BindGroupEntry { binding: 5, resource: globals_buf.as_entire_binding() },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn motion_blur(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        depth_view: &wgpu::TextureView,
        globals_buf: &wgpu::Buffer,
        hdr_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.motion_blur,
            MAX_PASS_BG_CACHE,
            |k| &k.depth_view == depth_view && &k.globals_buf == globals_buf && &k.hdr_view == hdr_view && &k.linear_sampler == linear_sampler,
            || MotionBlurBgKey {
                depth_view: depth_view.clone(),
                globals_buf: globals_buf.clone(),
                hdr_view: hdr_view.clone(),
                linear_sampler: linear_sampler.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-motion-blur-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(hdr_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn taa(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        hdr_view: &wgpu::TextureView,
        prev_history_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.taa,
            MAX_TAA_BG_CACHE,
            |k| &k.hdr_view == hdr_view && &k.prev_history_view == prev_history_view && &k.depth_view == depth_view && &k.linear_sampler == linear_sampler && &k.globals_buf == globals_buf,
            || TaaBgKey {
                hdr_view: hdr_view.clone(),
                prev_history_view: prev_history_view.clone(),
                depth_view: depth_view.clone(),
                linear_sampler: linear_sampler.clone(),
                globals_buf: globals_buf.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-taa-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(prev_history_view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(depth_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                        wgpu::BindGroupEntry { binding: 4, resource: globals_buf.as_entire_binding() },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn vol_fog(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        hdr_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        shadow_view: &wgpu::TextureView,
        shadow_sampler: &wgpu::Sampler,
        fog_view: &wgpu::TextureView,
        lights_buf: &wgpu::Buffer,
        globals_buf: &wgpu::Buffer,
        label: &str,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.vol_fog,
            MAX_PAIR_BG_CACHE,
            |k| &k.hdr_view == hdr_view && &k.depth_view == depth_view && &k.shadow_view == shadow_view && &k.shadow_sampler == shadow_sampler && &k.fog_view == fog_view && &k.lights_buf == lights_buf && &k.globals_buf == globals_buf,
            || VolFogBgKey {
                hdr_view: hdr_view.clone(),
                depth_view: depth_view.clone(),
                shadow_view: shadow_view.clone(),
                shadow_sampler: shadow_sampler.clone(),
                fog_view: fog_view.clone(),
                lights_buf: lights_buf.clone(),
                globals_buf: globals_buf.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth_view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(shadow_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(shadow_sampler) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(fog_view) },
                        wgpu::BindGroupEntry { binding: 5, resource: lights_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 6, resource: globals_buf.as_entire_binding() },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn water(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        globals_buf: &wgpu::Buffer,
        uniform_buf: &wgpu::Buffer,
        copy_view: &wgpu::TextureView,
        depth_view: Option<&wgpu::TextureView>,
        env_hdr_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        env_sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.water,
            MAX_PASS_BG_CACHE,
            |k| &k.globals_buf == globals_buf && &k.uniform_buf == uniform_buf && &k.copy_view == copy_view && k.depth_view.as_ref() == depth_view && &k.env_hdr_view == env_hdr_view && &k.linear_sampler == linear_sampler && &k.env_sampler == env_sampler,
            || WaterBgKey {
                globals_buf: globals_buf.clone(),
                uniform_buf: uniform_buf.clone(),
                copy_view: copy_view.clone(),
                depth_view: depth_view.cloned(),
                env_hdr_view: env_hdr_view.clone(),
                linear_sampler: linear_sampler.clone(),
                env_sampler: env_sampler.clone(),
            },
            || {
                let (entries_full, entries_gl);
                let entries: &[wgpu::BindGroupEntry<'_>] = if let Some(dv) = depth_view {
                    entries_full = [
                        wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: uniform_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(copy_view) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(dv) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(env_hdr_view) },
                        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                        wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(env_sampler) },
                    ];
                    &entries_full
                } else {
                    entries_gl = [
                        wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: uniform_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(copy_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(env_hdr_view) },
                        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                        wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(env_sampler) },
                    ];
                    &entries_gl
                };
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-water-bg"),
                    layout,
                    entries,
                })
            },
        )
    }

    pub(crate) fn wboit_comp(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        accum_view: &wgpu::TextureView,
        reveal_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.wboit_comp,
            MAX_PASS_BG_CACHE,
            |k| &k.accum_view == accum_view && &k.reveal_view == reveal_view,
            || WboitCompBgKey { accum_view: accum_view.clone(), reveal_view: reveal_view.clone() },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-wboit-comp-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(accum_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(reveal_view) },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn terrain_fwd(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        globals_buf: &wgpu::Buffer,
        shadow_view: &wgpu::TextureView,
        shadow_sampler: &wgpu::Sampler,
        albedo: &wgpu::TextureView,
        normal: &wgpu::TextureView,
        material_sampler: &wgpu::Sampler,
        env_hdr: &wgpu::TextureView,
        env_sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().passes.terrain_fwd,
            MAX_PASS_BG_CACHE,
            |k| &k.globals_buf == globals_buf && &k.shadow_view == shadow_view && &k.shadow_sampler == shadow_sampler && &k.albedo == albedo && &k.normal == normal && &k.material_sampler == material_sampler && &k.env_hdr == env_hdr && &k.env_sampler == env_sampler,
            || TerrainFwdBgKey {
                globals_buf: globals_buf.clone(),
                shadow_view: shadow_view.clone(),
                shadow_sampler: shadow_sampler.clone(),
                albedo: albedo.clone(),
                normal: normal.clone(),
                material_sampler: material_sampler.clone(),
                env_hdr: env_hdr.clone(),
                env_sampler: env_sampler.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-terrain-fwd-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(shadow_view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(shadow_sampler) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(albedo) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(normal) },
                        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(material_sampler) },
                        wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(env_hdr) },
                        wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(env_sampler) },
                    ],
                })
            },
        )
    }
}
