//! Conservative previous-frame Hi-Z pyramid (R32Float, max-reduce) and GPU occlusion culling.
//!
//! Writes `instance_count = 0` into `DrawIndexedIndirectArgs` for occluded opaque/cutout instances
//! and accumulates culled counts via a non-blocking staging readback ring.

mod gpu;
#[cfg(test)]
mod tests;

pub(crate) use gpu::{HiZBuildPassNode, PreparedHiZBuild, PreparedHiZCull};
use gpu::{CullBuffers, HiZPipelines, Pyramid, ReadbackSlot};

use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec3};
use me_gpu::{GpuDevice, GraphResourceId, wgpu};
use std::sync::{
    Arc, Weak,
    atomic::Ordering,
};

pub(crate) const HIZ_DEPTH_BIAS: f32 = 1e-4;
const CAMERA_CUT_DISTANCE: f32 = 1.5;
const CAMERA_CUT_COS_ANGLE: f32 = 0.978_147_6; // cos(12 deg)
const PROJ_CUT_EPS: f32 = 1e-3;
const INITIAL_CANDIDATE_CAPACITY: usize = 256;
const READBACK_SLOTS: usize = 3;
const INDIRECT_ARGS_STRIDE: usize = size_of::<wgpu::util::DrawIndexedIndirectArgs>();
const _: () = assert!(INDIRECT_ARGS_STRIDE == 20);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OcclusionBackend {
    #[default]
    Disabled,
    GpuHiZ,
    CpuCoarse,
}

impl OcclusionBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::GpuHiZ => "hiz_gpu",
            Self::CpuCoarse => "cpu_coarse",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OcclusionFrameStats {
    pub mode: String,
    pub occluded_meshes: usize,
    pub tested_meshes: usize,
    pub camera_cut: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<String>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DownsampleParams {
    src_size: [u32; 2],
    dst_size: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CullParams {
    prev_view_proj: [[f32; 4]; 4],
    depth_size: [u32; 2],
    hiz_size: [u32; 2],
    candidate_count: u32,
    mip_count: u32,
    depth_bias: f32,
    pad: u32,
}
const _: () = assert!(size_of::<CullParams>() == 96);

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct CullCandidate {
    pub(super) aabb_min: [f32; 3],
    pub(super) arg_index: u32,
    pub(super) aabb_max: [f32; 3],
    pub(super) instance_count: u32,
}
const _: () = assert!(size_of::<CullCandidate>() == 32);

pub(crate) fn select_backend(
    enabled: bool,
    backend: wgpu::Backend,
    is_software: bool,
    flags: wgpu::DownlevelFlags,
    features: wgpu::Features,
    limits: &wgpu::Limits,
    r32f_storage: bool,
) -> (OcclusionBackend, Option<&'static str>) {
    if !enabled {
        return (OcclusionBackend::Disabled, Some("disabled by RenderPipelineAsset"));
    }
    if is_software {
        return (OcclusionBackend::CpuCoarse, Some("software adapter"));
    }
    if backend == wgpu::Backend::Gl {
        return (OcclusionBackend::CpuCoarse, Some("GLES backend"));
    }
    if !flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
        return (OcclusionBackend::CpuCoarse, Some("COMPUTE_SHADERS unsupported"));
    }
    if !flags.contains(wgpu::DownlevelFlags::INDIRECT_EXECUTION) {
        return (OcclusionBackend::CpuCoarse, Some("INDIRECT_EXECUTION unsupported"));
    }
    if !features.contains(wgpu::Features::INDIRECT_FIRST_INSTANCE) {
        return (OcclusionBackend::CpuCoarse, Some("INDIRECT_FIRST_INSTANCE unsupported"));
    }
    if !r32f_storage {
        return (OcclusionBackend::CpuCoarse, Some("R32Float STORAGE_BINDING unsupported"));
    }
    if limits.max_compute_workgroup_size_x < 64
        || limits.max_compute_workgroup_size_y < 8
        || limits.max_compute_invocations_per_workgroup < 64
        || limits.max_storage_textures_per_shader_stage < 1
        || limits.max_storage_buffers_per_shader_stage < 3
        || limits.max_sampled_textures_per_shader_stage < 1
        || limits.max_storage_buffer_binding_size < (INITIAL_CANDIDATE_CAPACITY * size_of::<CullCandidate>()) as u64
    {
        return (OcclusionBackend::CpuCoarse, Some("device compute/storage limits insufficient"));
    }
    (OcclusionBackend::GpuHiZ, None)
}

fn env_override() -> Option<OcclusionBackend> {
    let val = std::env::var_os("MENGINE_OCCLUSION_CULLING")?;
    match val.to_str()? {
        "0" | "off" | "false" => Some(OcclusionBackend::Disabled),
        "cpu" => Some(OcclusionBackend::CpuCoarse),
        "gpu" => Some(OcclusionBackend::GpuHiZ),
        _ => None,
    }
}

pub(crate) fn mip_count_for(width: u32, height: u32) -> u32 {
    let m = width.max(height).max(1);
    u32::BITS - m.leading_zeros()
}

pub(crate) fn hiz_base_size(depth_size: [u32; 2]) -> [u32; 2] {
    [(depth_size[0] / 2).max(1), (depth_size[1] / 2).max(1)]
}

#[derive(Clone, Copy, Debug)]
struct CameraSnapshot {
    view_proj: Mat4,
    proj: Mat4,
    pos: Vec3,
    forward: Vec3,
    up: Vec3,
}

impl CameraSnapshot {
    fn from_matrices(view: Mat4, proj: Mat4, view_proj: Mat4) -> Self {
        let pos = view.inverse().w_axis.truncate();
        let forward = (-view.row(2).truncate()).normalize_or_zero();
        let up = view.row(1).truncate().normalize_or_zero();
        Self { view_proj, proj, pos, forward, up }
    }
}

struct HiZHistory {
    cam: CameraSnapshot,
    depth_size: [u32; 2],
    resources: Weak<()>,
    mesh_slots: usize,
    valid: bool,
}

fn is_camera_cut(prev: Option<&HiZHistory>, cur: &CameraSnapshot, depth_size: [u32; 2], same_resources: bool, mesh_slots: usize) -> bool {
    let Some(prev) = prev.filter(|h| h.valid) else { return true; };
    if prev.depth_size != depth_size || !same_resources || mesh_slots < prev.mesh_slots {
        return true;
    }
    if !prev.cam.view_proj.is_finite() || !cur.view_proj.is_finite()
        || !prev.cam.pos.is_finite() || !cur.pos.is_finite()
    {
        return true;
    }
    let proj_diff = prev.cam.proj.to_cols_array().iter().zip(cur.proj.to_cols_array())
        .map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    if proj_diff > PROJ_CUT_EPS || (cur.pos - prev.cam.pos).length() > CAMERA_CUT_DISTANCE {
        return true;
    }
    prev.cam.forward.dot(cur.forward) < CAMERA_CUT_COS_ANGLE
        || prev.cam.up.dot(cur.up) < CAMERA_CUT_COS_ANGLE
}

pub(crate) struct HiZOcclusion {
    pipelines: Option<Arc<HiZPipelines>>,
    pyramid: Option<Arc<Pyramid>>,
    buffers: Option<CullBuffers>,
    readback: Vec<ReadbackSlot>,
    next_slot: usize,
    pending_slot: Option<usize>,
    generation: u64,
    history: Option<HiZHistory>,
    last_gpu_culled: usize,
    last_gpu_tested: usize,
    last_stats: OcclusionFrameStats,
    scratch_candidates: Vec<CullCandidate>,
    scratch_args: Vec<wgpu::util::DrawIndexedIndirectArgs>,
    r32f_storage: Option<bool>,
}

impl Default for HiZOcclusion {
    fn default() -> Self {
        Self {
            pipelines: None,
            pyramid: None,
            buffers: None,
            readback: Vec::new(),
            next_slot: 0,
            pending_slot: None,
            generation: 0,
            history: None,
            last_gpu_culled: 0,
            last_gpu_tested: 0,
            last_stats: OcclusionFrameStats { mode: "disabled".into(), ..Default::default() },
            scratch_candidates: Vec::new(),
            scratch_args: Vec::new(),
            r32f_storage: None,
        }
    }
}

impl HiZOcclusion {
    pub(super) fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.history = None;
        self.pyramid = None;
        if let Some(buffers) = &mut self.buffers { buffers.bind_group = None; }
        self.last_gpu_culled = 0;
        self.last_gpu_tested = 0;
    }

    pub(super) fn last_stats(&self) -> OcclusionFrameStats { self.last_stats.clone() }
    pub(super) fn last_occluded(&self) -> usize { self.last_gpu_culled }

    pub(super) fn backend_for(&mut self, gpu: &GpuDevice, enabled: bool) -> (OcclusionBackend, Option<&'static str>) {
        if let Some(forced) = env_override() {
            if forced == OcclusionBackend::Disabled {
                return (OcclusionBackend::Disabled, Some("disabled by MENGINE_OCCLUSION_CULLING"));
            }
            if forced == OcclusionBackend::CpuCoarse {
                return (OcclusionBackend::CpuCoarse, Some("forced by MENGINE_OCCLUSION_CULLING"));
            }
        }
        let r32f_storage = *self.r32f_storage.get_or_insert_with(|| {
            gpu.adapter.get_texture_format_features(wgpu::TextureFormat::R32Float).allowed_usages
                .contains(wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING)
        });
        select_backend(
            enabled, gpu.caps.backend, gpu.caps.is_software,
            gpu.adapter.get_downlevel_capabilities().flags,
            gpu.device.features(), &gpu.device.limits(), r32f_storage,
        )
    }

    pub(super) fn poll_readback(&mut self, gpu: &GpuDevice) {
        if self.readback.is_empty() { return; }
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        self.drain_ready_slots();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn flush_readback(&mut self, gpu: &GpuDevice) -> OcclusionFrameStats {
        if !self.readback.is_empty() {
            let _ = gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
            self.drain_ready_slots();
        }
        self.last_stats.occluded_meshes = self.last_gpu_culled;
        self.last_stats.tested_meshes = self.last_gpu_tested;
        self.last_stats.clone()
    }

    fn drain_ready_slots(&mut self) {
        let cur_gen = self.generation;
        for slot in &mut self.readback {
            let state = slot.state.load(Ordering::Acquire);
            if state == 2 {
                let slice = slot.buffer.slice(..8);
                if let Ok(data) = slice.get_mapped_range() {
                    let counts: [u32; 2] = *bytemuck::from_bytes(&data);
                    drop(data);
                    slot.buffer.unmap();
                    slot.state.store(0, Ordering::Release);
                    if slot.generation == cur_gen {
                        self.last_gpu_culled = counts[0] as usize;
                        self.last_gpu_tested = counts[1] as usize;
                        self.last_stats.occluded_meshes = self.last_gpu_culled;
                        self.last_stats.tested_meshes = self.last_gpu_tested;
                    }
                } else {
                    slot.buffer.unmap();
                    slot.state.store(0, Ordering::Release);
                }
            } else if state == 3 {
                slot.state.store(0, Ordering::Release);
            }
        }
    }

    pub(super) fn record_non_gpu(&mut self, backend: OcclusionBackend, fallback: Option<&'static str>, occluded: usize, tested: usize) {
        self.generation = self.generation.wrapping_add(1);
        self.history = None;
        self.last_gpu_culled = occluded;
        self.last_gpu_tested = tested;
        self.last_stats = OcclusionFrameStats {
            mode: backend.as_str().into(),
            occluded_meshes: occluded,
            tested_meshes: tested,
            camera_cut: false,
            fallback_reason: fallback.map(str::to_owned),
        };
    }

    pub(super) fn begin_gpu_frame(
        &mut self, gpu: &GpuDevice, view: Mat4, proj: Mat4, view_proj: Mat4,
        depth_size: [u32; 2], resources: &Arc<()>, mesh_slots: usize,
    ) -> (bool, Mat4, bool) {
        self.poll_readback(gpu);
        let cur = CameraSnapshot::from_matrices(view, proj, view_proj);
        let same_resources = self.history.as_ref().is_some_and(|h| h.resources.upgrade().is_some_and(|prev| Arc::ptr_eq(&prev, resources)));
        let camera_cut = is_camera_cut(self.history.as_ref(), &cur, depth_size, same_resources, mesh_slots);
        let prev_vp = self.history.as_ref().map_or(Mat4::IDENTITY, |h| h.cam.view_proj);
        let can_cull = !camera_cut && self.pyramid.as_ref().is_some_and(|p| p.depth_size == depth_size);
        if !can_cull {
            self.generation = self.generation.wrapping_add(1);
            self.last_gpu_culled = 0;
            self.last_gpu_tested = 0;
        }
        self.scratch_candidates.clear();
        self.scratch_args.clear();
        self.last_stats = OcclusionFrameStats {
            mode: OcclusionBackend::GpuHiZ.as_str().into(),
            occluded_meshes: self.last_gpu_culled,
            tested_meshes: self.last_gpu_tested,
            camera_cut,
            fallback_reason: None,
        };
        (can_cull, prev_vp, camera_cut)
    }

    pub(super) fn push_candidate(
        &mut self, aabb_min: [f32; 3], aabb_max: [f32; 3], args: wgpu::util::DrawIndexedIndirectArgs,
    ) -> u32 {
        let idx = self.scratch_args.len() as u32;
        self.scratch_args.push(args);
        self.scratch_candidates.push(CullCandidate { aabb_min, arg_index: idx, aabb_max, instance_count: args.instance_count });
        idx
    }

    pub(super) fn prepare_cull(&mut self, gpu: &GpuDevice, prev_vp: Mat4, depth_size: [u32; 2]) -> Option<PreparedHiZCull> {
        let count = self.scratch_candidates.len();
        if count == 0 {
            self.last_gpu_culled = 0;
            self.last_gpu_tested = 0;
            self.last_stats.occluded_meshes = 0;
            self.last_stats.tested_meshes = 0;
            return None;
        }
        let pyramid = self.pyramid.as_ref()?.clone();
        let pipelines = self.pipelines.get_or_insert_with(|| Arc::new(HiZPipelines::new(gpu))).clone();
        let needed_cap = count.next_power_of_two().max(INITIAL_CANDIDATE_CAPACITY);
        if self.buffers.as_ref().is_none_or(|b| b.capacity < count) {
            self.buffers = Some(CullBuffers::new(gpu, needed_cap));
        }
        let buffers = self.buffers.as_mut().unwrap();
        let params = CullParams {
            prev_view_proj: prev_vp.to_cols_array_2d(), depth_size, hiz_size: pyramid.hiz_size,
            candidate_count: count as u32, mip_count: pyramid.mip_count, depth_bias: HIZ_DEPTH_BIAS, pad: 0,
        };
        gpu.queue.write_buffer(&pipelines.cull_params_buf, 0, bytemuck::bytes_of(&params));
        gpu.queue.write_buffer(&buffers.candidates, 0, bytemuck::cast_slice(&self.scratch_candidates));
        gpu.queue.write_buffer(&buffers.indirect_args, 0, bytemuck::cast_slice(&self.scratch_args));

        let bind_group = buffers.ensure_bind_group(gpu, &pipelines, &pyramid.full_view);
        if self.readback.is_empty() {
            self.readback = (0..READBACK_SLOTS).map(|_| ReadbackSlot::new(gpu)).collect();
        }
        self.pending_slot = None;
        let mut stats_dest = None;
        for offset in 0..self.readback.len() {
            let idx = (self.next_slot + offset) % self.readback.len();
            if self.readback[idx].state.load(Ordering::Acquire) == 0 {
                self.readback[idx].generation = self.generation;
                stats_dest = Some(self.readback[idx].buffer.clone());
                self.pending_slot = Some(idx);
                self.next_slot = (idx + 1) % self.readback.len();
                break;
            }
        }
        Some(PreparedHiZCull {
            pipelines, bind_group, stats_dest, candidate_count: count as u32, indirect_args: buffers.indirect_args.clone(),
        })
    }

    pub(super) fn prepare_build(&mut self, gpu: &GpuDevice, depth_size: [u32; 2]) -> PreparedHiZBuild {
        let pipelines = self.pipelines.get_or_insert_with(|| Arc::new(HiZPipelines::new(gpu))).clone();
        if self.pyramid.as_ref().is_none_or(|p| p.depth_size != depth_size) {
            self.pyramid = Some(Arc::new(Pyramid::new(gpu, &pipelines, depth_size)));
            if let Some(buffers) = &mut self.buffers { buffers.bind_group = None; }
        }
        let pyramid = self.pyramid.as_ref().unwrap().clone();
        let mip0_view = pyramid.mip0_view.clone();
        PreparedHiZBuild { node: HiZBuildPassNode { pipelines, depth_id: GraphResourceId(0), pyramid }, mip0_view }
    }

    pub(super) fn finish_frame(
        &mut self, view: Mat4, proj: Mat4, view_proj: Mat4, depth_size: [u32; 2],
        resources: &Arc<()>, mesh_slots: usize, built_hiz: bool,
    ) {
        if let Some(idx) = self.pending_slot.take() {
            let slot = &self.readback[idx];
            slot.state.store(1, Ordering::Release);
            let flag = Arc::clone(&slot.state);
            slot.buffer.slice(..8).map_async(wgpu::MapMode::Read, move |res| {
                flag.store(if res.is_ok() { 2 } else { 3 }, Ordering::Release);
            });
        }
        if built_hiz {
            self.history = Some(HiZHistory {
                cam: CameraSnapshot::from_matrices(view, proj, view_proj),
                depth_size, resources: Arc::downgrade(resources), mesh_slots, valid: true,
            });
        }
    }
}
