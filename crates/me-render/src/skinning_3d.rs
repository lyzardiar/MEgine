//! Per-instance 3D skinning inputs and the bounds shared by extraction and GPU submission.

use me_anim::SkinMatrixGpu;
use me_base::AssetGuid;
use me_ecs::Component;
use me_gpu::{wgpu, GpuDevice};

pub const MAX_SKIN_JOINTS: usize = 256;
pub const MAX_SKIN_MATRICES: usize = 65_536;
const INITIAL_SKIN_MATRICES: usize = 4096;
const MATRIX_BYTES: usize = std::mem::size_of::<SkinMatrixGpu>();
const _: () = assert!(MATRIX_BYTES == 64);

#[derive(Component, Clone, Debug, PartialEq)]
pub struct SkinnedMesh3D {
    pub enabled: bool,
    pub model_guid: Option<AssetGuid>,
    pub model_path: String,
    pub skin_index: u32,
    pub clip_name: String,
    pub playing: bool,
    pub looping: bool,
    pub speed: f32,
    pub initial_time: f32,
}

impl Default for SkinnedMesh3D {
    fn default() -> Self {
        Self { enabled: true, model_guid: None, model_path: String::new(), skin_index: 0, clip_name: String::new(), playing: true, looping: true, speed: 1.0, initial_time: 0.0 }
    }
}

/// Use the GUID when available, otherwise the resolved project-relative model path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SkinMeshKey {
    Guid(AssetGuid, u32),
    Path(String, u32),
}

impl SkinMeshKey {
    pub fn new(guid: Option<AssetGuid>, resolved_path: &str, skin_index: u32) -> Self {
        match guid {
            Some(guid) => Self::Guid(guid, skin_index),
            None => Self::Path(resolved_path.replace('\\', "/"), skin_index),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinPaletteStatus {
    Skinned,
    Disabled,
    NoSkinStream,
    MissingSkinPalette,
    InvalidSkinPalette,
    PaletteOverflow,
}

impl SkinPaletteStatus {
    pub(crate) fn is_runtime_fault(self) -> bool {
        matches!(self, Self::MissingSkinPalette | Self::InvalidSkinPalette | Self::PaletteOverflow)
    }
}

/// Values resolved against the resident geometry and actual device limit before draw encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinInstanceTelemetry {
    pub mesh_id: u32,
    pub joint_count: u16,
    pub skin_info: [u32; 4],
    pub skin_stream_offset_bytes: Option<u64>,
    pub status: SkinPaletteStatus,
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedSkin {
    pub(crate) model_guid: Option<AssetGuid>,
    pub(crate) skin_info: [u32; 4],
    pub(crate) status: SkinPaletteStatus,
}

impl ExtractedSkin {
    pub fn skin_info(self) -> [u32; 4] {
        self.skin_info
    }

    pub fn status(self) -> SkinPaletteStatus {
        self.status
    }
}

pub(crate) fn extract_skin(
    target: &mut Vec<SkinMatrixGpu>, model_guid: Option<AssetGuid>, enabled: bool, palette: &[SkinMatrixGpu], required_joints: Option<usize>,
) -> ExtractedSkin {
    let mut skin_info = [0; 4];
    let status = if !enabled {
        SkinPaletteStatus::Disabled
    } else if palette.is_empty() || required_joints.is_some_and(|count| palette.len() < count) {
        SkinPaletteStatus::MissingSkinPalette
    } else if palette.len() > MAX_SKIN_JOINTS || !palette.iter().flat_map(|matrix| matrix.cols.iter().flatten()).all(|value| value.is_finite()) {
        SkinPaletteStatus::InvalidSkinPalette
    } else if target.len() + palette.len() > MAX_SKIN_MATRICES {
        SkinPaletteStatus::PaletteOverflow
    } else {
        skin_info = [target.len() as u32, palette.len() as u32, 0, 0];
        target.extend_from_slice(palette);
        SkinPaletteStatus::Skinned
    };
    ExtractedSkin { model_guid, skin_info, status }
}

pub(crate) struct SkinPaletteBuffer {
    pub(crate) buffer: wgpu::Buffer,
    pub(crate) capacity: usize,
    pub(crate) limit: usize,
}

impl SkinPaletteBuffer {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let limits = gpu.device.limits();
        let limit = MAX_SKIN_MATRICES.min(limits.max_storage_buffer_binding_size as usize / MATRIX_BYTES).min((limits.max_buffer_size / MATRIX_BYTES as u64) as usize);
        let capacity = INITIAL_SKIN_MATRICES.min(limit);
        Self { buffer: Self::create(gpu, capacity), capacity, limit }
    }

    fn create(gpu: &GpuDevice, capacity: usize) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-skin-matrices"),
            size: (capacity * MATRIX_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub(crate) fn upload(&mut self, gpu: &GpuDevice, palette: &[SkinMatrixGpu]) -> usize {
        let palette = if palette.is_empty() { &[SkinMatrixGpu::IDENTITY] } else { palette };
        let count = palette.len().min(self.limit);
        if count > self.capacity {
            self.capacity = count.next_power_of_two().min(self.limit);
            self.buffer = Self::create(gpu, self.capacity);
        }
        gpu.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&palette[..count]));
        count
    }
}
