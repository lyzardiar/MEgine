use crate::pbr_resources::{LOCAL_SHADOW_FACES, MAX_CSM_CASCADES, MAX_LOCAL_SHADOWS};
use me_gpu::{wgpu, GpuDevice};
use std::sync::Mutex;

const MAX_SHADOW_BG_CACHE: usize = MAX_CSM_CASCADES + MAX_LOCAL_SHADOWS * LOCAL_SHADOW_FACES;
const MAX_FORWARD_BG_CACHE: usize = 6;
const MAX_SSAO_BG_CACHE: usize = 6;
const MAX_POST_BG_CACHE: usize = 6;
const MAX_BLOOM_MIP_BG_CACHE: usize = 12;
const MAX_TONEMAP_BG_CACHE: usize = 6;

#[derive(Clone, Copy)]
pub(crate) enum PostTexCacheSlot {
    SsaoBlur,
    BloomMip,
    Resolve,
}

#[derive(PartialEq)]
struct ShadowBgKey {
    vp_buf: wgpu::Buffer,
    objects_buf: wgpu::Buffer,
    albedo: wgpu::TextureView,
    material_sampler: wgpu::Sampler,
    skin_palette: wgpu::Buffer,
    morph_deltas: wgpu::Buffer,
    morph_weights: wgpu::Buffer,
}

#[derive(PartialEq)]
struct ForwardBgKey {
    globals_buf: wgpu::Buffer,
    objects_buf: wgpu::Buffer,
    lights_buf: wgpu::Buffer,
    shadow_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    albedo: wgpu::TextureView,
    normal: wgpu::TextureView,
    material_sampler: wgpu::Sampler,
    orm: wgpu::TextureView,
    emissive: wgpu::TextureView,
    env_hdr: wgpu::TextureView,
    reflection_probe: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
    local_shadow_array_view: wgpu::TextureView,
    skin_palette: wgpu::Buffer,
    cluster_grid_buf: wgpu::Buffer,
    cluster_indices_buf: wgpu::Buffer,
    morph_deltas: wgpu::Buffer,
    morph_weights: wgpu::Buffer,
    lightmap_array: wgpu::TextureView,
}

#[derive(PartialEq)]
struct SsaoBgKey {
    depth_view: wgpu::TextureView,
    ssao_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
}

#[derive(PartialEq)]
struct PostTexBgKey {
    src_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
}

#[derive(PartialEq)]
struct BloomPrefilterBgKey {
    src_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
    env_hdr_view: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
}

#[derive(PartialEq)]
struct TonemapBgKey {
    hdr_view: wgpu::TextureView,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
    env_hdr_view: wgpu::TextureView,
    env_sampler: wgpu::Sampler,
    bloom_view: wgpu::TextureView,
    ssao_view: wgpu::TextureView,
}

mod passes;

/// Single-lock LRU bind group lookup/insert helper.
pub(super) fn lru_get_or_insert<K>(
    entries: &mut Vec<(K, wgpu::BindGroup)>,
    cap: usize,
    matches: impl Fn(&K) -> bool,
    make_key: impl FnOnce() -> K,
    build: impl FnOnce() -> wgpu::BindGroup,
) -> wgpu::BindGroup {
    if let Some(pos) = entries.iter().position(|(k, _)| matches(k)) {
        if pos + 1 != entries.len() {
            let entry = entries.remove(pos);
            entries.push(entry);
        }
        return entries.last().unwrap().1.clone();
    }
    let bg = build();
    if entries.len() >= cap {
        entries.remove(0);
    }
    entries.push((make_key(), bg.clone()));
    bg
}

/// Steady-state LRU bind group cache keyed by exact resource identities.
#[derive(Default)]
pub(crate) struct PbrBindGroupCache {
    shadow: Vec<(ShadowBgKey, wgpu::BindGroup)>,
    forward: Vec<(ForwardBgKey, wgpu::BindGroup)>,
    ssao: Vec<(SsaoBgKey, wgpu::BindGroup)>,
    ssao_blur: Vec<(PostTexBgKey, wgpu::BindGroup)>,
    bloom_prefilter: Vec<(BloomPrefilterBgKey, wgpu::BindGroup)>,
    bloom_mip: Vec<(PostTexBgKey, wgpu::BindGroup)>,
    tonemap: Vec<(TonemapBgKey, wgpu::BindGroup)>,
    resolve: Vec<(PostTexBgKey, wgpu::BindGroup)>,
    depth_resolve: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    passes: passes::PassBindGroupCache,
}

impl PbrBindGroupCache {
    pub(crate) fn clear(&mut self) {
        self.shadow.clear();
        self.forward.clear();
        self.ssao.clear();
        self.ssao_blur.clear();
        self.bloom_prefilter.clear();
        self.bloom_mip.clear();
        self.tonemap.clear();
        self.resolve.clear();
        self.depth_resolve.clear();
        self.passes.clear();
    }

    pub(crate) fn invalidate_bloom(&mut self) {
        self.bloom_prefilter.clear();
        self.bloom_mip.clear();
        self.tonemap.clear();
    }

    pub(crate) fn invalidate_environment(&mut self) {
        self.forward.clear();
        self.bloom_prefilter.clear();
        self.tonemap.clear();
        self.passes.invalidate_environment();
    }

    pub(crate) fn invalidate_terrain(&mut self) {
        self.passes.invalidate_terrain();
    }

    fn post_slot(&mut self, slot: PostTexCacheSlot) -> (&mut Vec<(PostTexBgKey, wgpu::BindGroup)>, usize) {
        match slot {
            PostTexCacheSlot::SsaoBlur => (&mut self.ssao_blur, MAX_POST_BG_CACHE),
            PostTexCacheSlot::BloomMip => (&mut self.bloom_mip, MAX_BLOOM_MIP_BG_CACHE),
            PostTexCacheSlot::Resolve => (&mut self.resolve, MAX_POST_BG_CACHE),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shadow(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        vp_buf: &wgpu::Buffer,
        objects_buf: &wgpu::Buffer,
        albedo: &wgpu::TextureView,
        material_sampler: &wgpu::Sampler,
        skin_palette: &wgpu::Buffer,
        morph_deltas: &wgpu::Buffer,
        morph_weights: &wgpu::Buffer,
        label: &str,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().shadow,
            MAX_SHADOW_BG_CACHE,
            |k| {
                &k.vp_buf == vp_buf
                    && &k.objects_buf == objects_buf
                    && &k.albedo == albedo
                    && &k.material_sampler == material_sampler
                    && &k.skin_palette == skin_palette
                    && &k.morph_deltas == morph_deltas
                    && &k.morph_weights == morph_weights
            },
            || ShadowBgKey {
                vp_buf: vp_buf.clone(),
                objects_buf: objects_buf.clone(),
                albedo: albedo.clone(),
                material_sampler: material_sampler.clone(),
                skin_palette: skin_palette.clone(),
                morph_deltas: morph_deltas.clone(),
                morph_weights: morph_weights.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: vp_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: objects_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(albedo) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(material_sampler) },
                        wgpu::BindGroupEntry { binding: 4, resource: skin_palette.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 5, resource: morph_deltas.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 6, resource: morph_weights.as_entire_binding() },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn forward(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        globals_buf: &wgpu::Buffer,
        objects_buf: &wgpu::Buffer,
        lights_buf: &wgpu::Buffer,
        shadow_view: &wgpu::TextureView,
        shadow_sampler: &wgpu::Sampler,
        albedo: &wgpu::TextureView,
        normal: &wgpu::TextureView,
        material_sampler: &wgpu::Sampler,
        orm: &wgpu::TextureView,
        emissive: &wgpu::TextureView,
        env_hdr: &wgpu::TextureView,
        reflection_probe: &wgpu::TextureView,
        env_sampler: &wgpu::Sampler,
        local_shadow_array_view: &wgpu::TextureView,
        skin_palette: &wgpu::Buffer,
        cluster_grid_buf: &wgpu::Buffer,
        cluster_indices_buf: &wgpu::Buffer,
        morph_deltas: &wgpu::Buffer,
        morph_weights: &wgpu::Buffer,
        lightmap_array: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().forward,
            MAX_FORWARD_BG_CACHE,
            |k| {
                &k.globals_buf == globals_buf
                    && &k.objects_buf == objects_buf
                    && &k.lights_buf == lights_buf
                    && &k.shadow_view == shadow_view
                    && &k.shadow_sampler == shadow_sampler
                    && &k.albedo == albedo
                    && &k.normal == normal
                    && &k.material_sampler == material_sampler
                    && &k.orm == orm
                    && &k.emissive == emissive
                    && &k.env_hdr == env_hdr
                    && &k.reflection_probe == reflection_probe
                    && &k.env_sampler == env_sampler
                    && &k.local_shadow_array_view == local_shadow_array_view
                    && &k.skin_palette == skin_palette
                    && &k.cluster_grid_buf == cluster_grid_buf
                    && &k.cluster_indices_buf == cluster_indices_buf
                    && &k.morph_deltas == morph_deltas
                    && &k.morph_weights == morph_weights
                    && &k.lightmap_array == lightmap_array
            },
            || ForwardBgKey {
                globals_buf: globals_buf.clone(),
                objects_buf: objects_buf.clone(),
                lights_buf: lights_buf.clone(),
                shadow_view: shadow_view.clone(),
                shadow_sampler: shadow_sampler.clone(),
                albedo: albedo.clone(),
                normal: normal.clone(),
                material_sampler: material_sampler.clone(),
                orm: orm.clone(),
                emissive: emissive.clone(),
                env_hdr: env_hdr.clone(),
                reflection_probe: reflection_probe.clone(),
                env_sampler: env_sampler.clone(),
                local_shadow_array_view: local_shadow_array_view.clone(),
                skin_palette: skin_palette.clone(),
                cluster_grid_buf: cluster_grid_buf.clone(),
                cluster_indices_buf: cluster_indices_buf.clone(),
                morph_deltas: morph_deltas.clone(),
                morph_weights: morph_weights.clone(),
                lightmap_array: lightmap_array.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-pbr-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: objects_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: lights_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(shadow_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(shadow_sampler) },
                        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(albedo) },
                        wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(normal) },
                        wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(material_sampler) },
                        wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(orm) },
                        wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(emissive) },
                        wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(env_hdr) },
                        wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(env_sampler) },
                        wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(local_shadow_array_view) },
                        wgpu::BindGroupEntry { binding: 13, resource: skin_palette.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(reflection_probe) },
                        wgpu::BindGroupEntry { binding: 15, resource: cluster_grid_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 16, resource: cluster_indices_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 17, resource: morph_deltas.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 18, resource: morph_weights.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 19, resource: wgpu::BindingResource::TextureView(lightmap_array) },
                    ],
                })
            },
        )
    }

    pub(crate) fn ssao(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        depth_view: &wgpu::TextureView,
        ssao_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().ssao,
            MAX_SSAO_BG_CACHE,
            |k| &k.depth_view == depth_view && &k.ssao_sampler == ssao_sampler && &k.globals_buf == globals_buf,
            || SsaoBgKey {
                depth_view: depth_view.clone(),
                ssao_sampler: ssao_sampler.clone(),
                globals_buf: globals_buf.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-ssao-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(ssao_sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: globals_buf.as_entire_binding() },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn post_tex(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        slot: PostTexCacheSlot,
        layout: &wgpu::BindGroupLayout,
        src_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
        label: &str,
    ) -> wgpu::BindGroup {
        let mut guard = cache.lock().unwrap();
        let (entries, cap) = guard.post_slot(slot);
        lru_get_or_insert(
            entries,
            cap,
            |k| &k.src_view == src_view && &k.linear_sampler == linear_sampler && &k.globals_buf == globals_buf,
            || PostTexBgKey {
                src_view: src_view.clone(),
                linear_sampler: linear_sampler.clone(),
                globals_buf: globals_buf.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: globals_buf.as_entire_binding() },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bloom_prefilter(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        src_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
        env_hdr_view: &wgpu::TextureView,
        env_sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().bloom_prefilter,
            MAX_POST_BG_CACHE,
            |k| {
                &k.src_view == src_view
                    && &k.linear_sampler == linear_sampler
                    && &k.globals_buf == globals_buf
                    && &k.env_hdr_view == env_hdr_view
                    && &k.env_sampler == env_sampler
            },
            || BloomPrefilterBgKey {
                src_view: src_view.clone(),
                linear_sampler: linear_sampler.clone(),
                globals_buf: globals_buf.clone(),
                env_hdr_view: env_hdr_view.clone(),
                env_sampler: env_sampler.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("bloom_prefilter"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(env_hdr_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(env_sampler) },
                    ],
                })
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tonemap(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        hdr_view: &wgpu::TextureView,
        linear_sampler: &wgpu::Sampler,
        globals_buf: &wgpu::Buffer,
        env_hdr_view: &wgpu::TextureView,
        env_sampler: &wgpu::Sampler,
        bloom_view: &wgpu::TextureView,
        ssao_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().tonemap,
            MAX_TONEMAP_BG_CACHE,
            |k| {
                &k.hdr_view == hdr_view
                    && &k.linear_sampler == linear_sampler
                    && &k.globals_buf == globals_buf
                    && &k.env_hdr_view == env_hdr_view
                    && &k.env_sampler == env_sampler
                    && &k.bloom_view == bloom_view
                    && &k.ssao_view == ssao_view
            },
            || TonemapBgKey {
                hdr_view: hdr_view.clone(),
                linear_sampler: linear_sampler.clone(),
                globals_buf: globals_buf.clone(),
                env_hdr_view: env_hdr_view.clone(),
                env_sampler: env_sampler.clone(),
                bloom_view: bloom_view.clone(),
                ssao_view: ssao_view.clone(),
            },
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-tm-bg"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: globals_buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(env_hdr_view) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(env_sampler) },
                        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(bloom_view) },
                        wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(ssao_view) },
                    ],
                })
            },
        )
    }

    pub(crate) fn depth_resolve(
        cache: &Mutex<Self>,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        depth_ms_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        lru_get_or_insert(
            &mut cache.lock().unwrap().depth_resolve,
            MAX_POST_BG_CACHE,
            |k| k == depth_ms_view,
            || depth_ms_view.clone(),
            || {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-depth-resolve-bg"),
                    layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(depth_ms_view),
                    }],
                })
            },
        )
    }
}
