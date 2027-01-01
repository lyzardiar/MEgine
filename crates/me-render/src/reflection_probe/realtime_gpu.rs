//! GPU-resident staging cubemap, equirectangular prefilter mip chain, and atomic
//! slot commit into `SceneRenderer::reflection_probe`.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use me_gpu::{GpuDevice, wgpu};
use super::{
    MAX_REFLECTION_PROBES, ResidentReflectionProbe,
    realtime::{
        PROBE_PREFILTER_MIPS, ProbeStepPlan, RealtimeProbeScheduler, RealtimeProbeStats,
        resolve_slot_band,
    },
};
use crate::{DebugViewMode, ExtractedCamera, ExtractedScene, FrameTarget, SceneRenderer};

pub(crate) const PROBE_ATLAS_WIDTH: u32 = 512;
pub(crate) const PROBE_ATLAS_BAND_HEIGHT: u32 = 256;
pub(crate) const PROBE_ATLAS_MIPS: u32 = PROBE_PREFILTER_MIPS as u32;
const PROBE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

const PROBE_FACES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Y),
    (Vec3::NEG_X, Vec3::Y),
    (Vec3::Y, Vec3::NEG_Z),
    (Vec3::NEG_Y, Vec3::Z),
    (Vec3::Z, Vec3::Y),
    (Vec3::NEG_Z, Vec3::Y),
];

const PREFILTER_WGSL: &str = include_str!("../shaders/probe_prefilter.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PrefilterUniforms {
    roughness: f32,
    sample_count: u32,
    mip_level: u32,
    _pad: u32,
}

fn mip_roughness(mip: u32) -> f32 {
    if mip == 0 {
        return 0.0;
    }
    if mip >= 6 {
        return 1.0;
    }
    // Inverse of `environment_mips()` in `pbr_forward.wgsl` (matches `env_ibl.rs`).
    ((1.7 - (2.89 - 2.8 * mip as f64 / 6.0).sqrt()) / 1.4).clamp(0.02, 1.0) as f32
}

struct PrefilterPipelines {
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    equirect_pipe: wgpu::RenderPipeline,
    ggx_pipe: wgpu::RenderPipeline,
    irradiance_pipe: wgpu::RenderPipeline,
    param_bufs: [wgpu::Buffer; PROBE_ATLAS_MIPS as usize],
}

impl PrefilterPipelines {
    fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-probe-prefilter"),
            source: wgpu::ShaderSource::Wgsl(PREFILTER_WGSL.into()),
        });
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-probe-prefilter-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-probe-prefilter-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let make_pipe = |label: &str, entry: &str| {
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: PROBE_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-probe-prefilter-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let param_bufs = std::array::from_fn(|mip| {
            let sample_count = if mip == 0 {
                1
            } else if mip <= 6 {
                32
            } else {
                64
            };
            let params = PrefilterUniforms {
                roughness: mip_roughness(mip as u32),
                sample_count,
                mip_level: mip as u32,
                _pad: 0,
            };
            use wgpu::util::DeviceExt;
            gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("me-render-probe-prefilter-params-{mip}")),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        });
        Self {
            bgl,
            sampler,
            equirect_pipe: make_pipe("me-render-probe-equirect-pipe", "fs_equirect_from_cube"),
            ggx_pipe: make_pipe("me-render-probe-ggx-pipe", "fs_prefilter_ggx"),
            irradiance_pipe: make_pipe("me-render-probe-irradiance-pipe", "fs_irradiance"),
            param_bufs,
        }
    }
}

struct StagingCube {
    resolution: u32,
    _texture: wgpu::Texture,
    _cube_view: wgpu::TextureView,
    array_view: wgpu::TextureView,
    face_views: [wgpu::TextureView; 6],
    bind_groups: [wgpu::BindGroup; PROBE_ATLAS_MIPS as usize],
}

impl StagingCube {
    fn new(gpu: &GpuDevice, pipelines: &PrefilterPipelines, resolution: u32) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-probe-staging-cube"),
            size: wgpu::Extent3d { width: resolution, height: resolution, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PROBE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let cube_view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let array_view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let face_views = std::array::from_fn(|face| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: face as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        let bind_groups = std::array::from_fn(|mip| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("me-render-probe-prefilter-bg-{mip}")),
                layout: &pipelines.bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&array_view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&pipelines.sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: pipelines.param_bufs[mip].as_entire_binding() },
                ],
            })
        });
        Self { resolution, _texture: texture, _cube_view: cube_view, array_view, face_views, bind_groups }
    }
}

struct StagingEquirect {
    texture: wgpu::Texture,
    mip_views: [wgpu::TextureView; PROBE_ATLAS_MIPS as usize],
}

impl StagingEquirect {
    fn new(gpu: &GpuDevice) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-probe-staging-equirect"),
            size: wgpu::Extent3d {
                width: PROBE_ATLAS_WIDTH,
                height: PROBE_ATLAS_BAND_HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: PROBE_ATLAS_MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PROBE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mip_views = std::array::from_fn(|mip| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: mip as u32,
                mip_level_count: Some(1),
                ..Default::default()
            })
        });
        Self { texture, mip_views }
    }
}

/// Runtime owner of the scheduler plus lazily allocated GPU staging resources.
#[derive(Default)]
pub(crate) struct RealtimeProbeRuntime {
    pub(crate) scheduler: RealtimeProbeScheduler,
    pipelines: Option<PrefilterPipelines>,
    staging_cube: Option<StagingCube>,
    staging_equirect: Option<StagingEquirect>,
}

impl RealtimeProbeRuntime {
    pub(crate) fn probe_boxes(
        &self,
        extracted: &[super::ExtractedReflectionProbe],
        band_for_slot: &[Option<u8>; MAX_REFLECTION_PROBES],
    ) -> ([[f32; 4]; MAX_REFLECTION_PROBES], [[f32; 4]; MAX_REFLECTION_PROBES]) {
        self.scheduler.probe_boxes_for_bands(extracted, band_for_slot)
    }

    pub(crate) fn release_gpu(&mut self) {
        self.staging_cube = None;
        self.staging_equirect = None;
        self.scheduler.abort_active();
    }

    fn ensure_staging(&mut self, gpu: &GpuDevice, resolution: u32) -> (&PrefilterPipelines, &StagingCube, &StagingEquirect) {
        let pipelines = self.pipelines.get_or_insert_with(|| PrefilterPipelines::new(gpu));
        if self.staging_cube.as_ref().is_none_or(|c| c.resolution != resolution) {
            self.staging_cube = Some(StagingCube::new(gpu, pipelines, resolution));
        }
        let equirect = self.staging_equirect.get_or_insert_with(|| StagingEquirect::new(gpu));
        let cube = self.staging_cube.as_ref().expect("initialized staging cube");
        (pipelines, cube, equirect)
    }

    fn face_view(&mut self, gpu: &GpuDevice, resolution: u32, face: usize) -> wgpu::TextureView {
        let (_, cube, _) = self.ensure_staging(gpu, resolution);
        let _ = &cube.array_view;
        cube.face_views[face].clone()
    }

    fn encode_prefilter_and_commit(
        &mut self,
        gpu: &GpuDevice,
        plan: &ProbeStepPlan,
        resident: &mut Option<ResidentReflectionProbe>,
    ) {
        let slot_idx = plan.job.slot;
        let can_reuse = resident.as_ref().is_some_and(|r| {
            let tex = r.view.texture();
            tex.width() == PROBE_ATLAS_WIDTH
                && tex.height() == PROBE_ATLAS_BAND_HEIGHT * r.count
                && tex.mip_level_count() >= PROBE_ATLAS_MIPS
                && tex.usage().contains(wgpu::TextureUsages::COPY_DST)
        });
        let can_copy = can_reuse && resident.as_ref().is_some_and(|r| r.view.texture().usage().contains(wgpu::TextureUsages::COPY_SRC));
        let resolved = resident.as_ref().filter(|_| can_reuse).and_then(|prev| {
            let (band, new_count, grew) = resolve_slot_band(&prev.band_for_slot, prev.count, slot_idx)?;
            if grew && !can_copy { return None; }
            Some((band, new_count, grew, grew))
        });
        let (target_band, new_count, needs_new_atlas, copy_prev) = resolved.unwrap_or((0, 1, true, false));

        let (pipelines, cube, equirect) = self.ensure_staging(gpu, plan.job.resolution);
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("me-render-probe-prefilter-encoder"),
        });

        for mip in plan.prefilter_mips.clone() {
            let idx = mip as usize;
            let pipe = if mip == 0 {
                &pipelines.equirect_pipe
            } else if mip <= 6 {
                &pipelines.ggx_pipe
            } else {
                &pipelines.irradiance_pipe
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("me-render-probe-prefilter-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &equirect.mip_views[idx],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &cube.bind_groups[idx], &[]);
            pass.draw(0..3, 0..1);
        }

        if plan.commit {
            if needs_new_atlas {
                let new_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("me-render-realtime-reflection-probes"),
                    size: wgpu::Extent3d {
                        width: PROBE_ATLAS_WIDTH,
                        height: PROBE_ATLAS_BAND_HEIGHT * new_count,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: PROBE_ATLAS_MIPS,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: PROBE_FORMAT,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_DST
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let mut bounds = [[0.0; 4]; MAX_REFLECTION_PROBES];
                let mut band_for_slot = [None; MAX_REFLECTION_PROBES];
                if copy_prev && let Some(prev) = resident.as_ref() {
                    bounds = prev.bounds;
                    band_for_slot = prev.band_for_slot;
                    let old_tex = prev.view.texture();
                    for mip in 0..PROBE_ATLAS_MIPS {
                        let w = (PROBE_ATLAS_WIDTH >> mip).max(1);
                        let h = ((PROBE_ATLAS_BAND_HEIGHT * prev.count) >> mip).max(1);
                        encoder.copy_texture_to_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: old_tex,
                                mip_level: mip,
                                origin: wgpu::Origin3d::ZERO,
                                aspect: wgpu::TextureAspect::All,
                            },
                            wgpu::TexelCopyTextureInfo {
                                texture: &new_tex,
                                mip_level: mip,
                                origin: wgpu::Origin3d::ZERO,
                                aspect: wgpu::TextureAspect::All,
                            },
                            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                        );
                    }
                }
                *resident = Some(ResidentReflectionProbe {
                    bounds,
                    band_for_slot,
                    count: new_count,
                    view: new_tex.create_view(&Default::default()),
                });
            }

            if let Some(atlas) = resident.as_mut() {
                let dst_tex = atlas.view.texture();
                for mip in 0..PROBE_ATLAS_MIPS {
                    let w = (PROBE_ATLAS_WIDTH >> mip).max(1);
                    let h = (PROBE_ATLAS_BAND_HEIGHT >> mip).max(1);
                    encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &equirect.texture,
                            mip_level: mip,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: dst_tex,
                            mip_level: mip,
                            origin: wgpu::Origin3d { x: 0, y: target_band * h, z: 0 },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    );
                }
                let [x, y, z] = plan.job.position;
                atlas.band_for_slot[slot_idx] = Some(target_band as u8);
                atlas.bounds[target_band as usize] = [x, y, z, plan.job.radius];
            }
        }

        gpu.queue.submit(std::iter::once(encoder.finish()));
    }
}

impl SceneRenderer {
    /// Advance realtime reflection probe scheduling, capture any scheduled cubemap faces,
    /// run GPU prefilter passes, and atomically commit finished bands into the resident atlas.
    pub fn step_realtime_reflection_probes(&mut self, source: &ExtractedScene) {
        let (plan, cleared_slots) = self.realtime_probes.scheduler.step_with_cleared(&source.reflection_probes);
        if !cleared_slots.is_empty()
            && let Some(resident) = self.reflection_probe.as_mut()
        {
            for slot in cleared_slots {
                if let Some(band) = resident.band_for_slot[slot].map(usize::from)
                    && band < MAX_REFLECTION_PROBES
                {
                    resident.bounds[band] = [0.0; 4];
                }
            }
        }
        let Some(plan) = plan else {
            return;
        };
        if !plan.faces.is_empty() {
            let mut face_scene = source.clone();
            face_scene.active_camera = None;
            face_scene.aspect = 1.0;
            face_scene.debug_mode = DebugViewMode::Lit;
            face_scene.env.background_enabled = true;
            face_scene.env.background_intensity = Some(1.0);
            face_scene.env.bloom_enabled = false;
            face_scene.env.ssao_enabled = false;
            face_scene.env.fog_enabled = false;
            for face_idx in plan.faces.clone() {
                let (forward, up) = PROBE_FACES[face_idx as usize];
                face_scene.camera = ExtractedCamera::from_pose_perspective(
                    plan.job.position.into(),
                    forward,
                    up,
                    90.0,
                    1.0,
                    plan.job.near,
                    plan.job.far,
                );
                let target_view = self.realtime_probes.face_view(&self.gpu, plan.job.resolution, face_idx as usize);
                let frame = FrameTarget {
                    color: &target_view,
                    depth: None,
                    size: [plan.job.resolution; 2],
                    format: PROBE_FORMAT,
                };
                self.render_urp_probe_face(&face_scene, frame);
            }
        }
        if !plan.prefilter_mips.is_empty() || plan.commit {
            self.realtime_probes.encode_prefilter_and_commit(&self.gpu, &plan, &mut self.reflection_probe);
        }
    }

    /// Request a manual refresh for the realtime reflection probe attached to `entity`.
    pub fn request_reflection_probe_render(&mut self, entity: me_ecs::Entity) {
        self.realtime_probes.scheduler.request_entity(entity);
    }

    /// Request a manual refresh for the realtime reflection probe assigned to `slot`.
    pub fn request_reflection_probe_slot_render(&mut self, slot: usize) {
        self.realtime_probes.scheduler.request_slot(slot);
    }

    /// Return current realtime reflection probe scheduling telemetry.
    pub fn realtime_probe_stats(&self) -> RealtimeProbeStats {
        self.realtime_probes.scheduler.stats()
    }
}
