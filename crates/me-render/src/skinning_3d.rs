//! Per-instance 3D skinning inputs and the bounds shared by extraction and GPU submission.

use crate::extract::ExtractedScene;
use me_anim::SkinMatrixGpu;
pub use me_asset::gltf_skin::MAX_SKIN_JOINTS;
use me_asset::{CookedMesh, gltf_skin::SkinVertexData};
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{Component, Entity};
use me_gpu::{wgpu, GpuDevice};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

pub const MAX_SKIN_MATRICES: usize = 65_536;
const INITIAL_SKIN_MATRICES: usize = 4096;
const MATRIX_BYTES: usize = std::mem::size_of::<SkinMatrixGpu>();
const _: () = assert!(MATRIX_BYTES == 64);

/// One bind-space box per joint, shared by all instances and Inspector snapshots.
#[derive(Clone, Debug)]
pub struct SkinBounds(std::sync::Arc<[(Vec3, Vec3)]>);

impl SkinBounds {
    pub(crate) fn from_stream(mesh: &CookedMesh, stream: &[u8], joint_count: usize) -> Option<Self> {
        let (records, tail) = stream.as_chunks::<{ size_of::<SkinVertexData>() }>();
        if !(1..=MAX_SKIN_JOINTS).contains(&joint_count) || records.is_empty() || !tail.is_empty() || records.len() != mesh.vertices.len() { return None; }
        let mut boxes = vec![(Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)); joint_count];
        for (bytes, vertex) in records.iter().zip(&mesh.vertices) {
            let skin: SkinVertexData = bytemuck::pod_read_unaligned(bytes);
            let point = Vec3::from_array(vertex.position);
            if !point.is_finite() || (skin.weights.iter().sum::<f32>() - 1.0).abs() > 0.01 { return None; }
            for (index, weight) in skin.joints.into_iter().zip(skin.weights) {
                if weight == 0.0 { continue; }
                if !weight.is_finite() || weight < 0.0 { return None; }
                let (min, max) = boxes.get_mut(usize::from(index))?;
                *min = min.min(point);
                *max = max.max(point);
            }
        }
        Some(Self(boxes.into()))
    }

    /// Conservative center and full size. Each blended vertex lies inside the union's enclosing AABB.
    pub fn transformed(&self, model: Mat4, palette: &[SkinMatrixGpu]) -> Option<(Vec3, Vec3)> {
        if palette.len() < self.0.len() || palette.len() > MAX_SKIN_JOINTS || palette[self.0.len()..].iter().any(|m| !Mat4::from_cols_array_2d(&m.cols).is_finite()) { return None; }
        let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (&(lo, hi), joint) in self.0.iter().zip(palette) {
            let matrix = model * Mat4::from_cols_array_2d(&joint.cols);
            if !matrix.is_finite() { return None; }
            if lo.x > hi.x { continue; }
            let center = matrix.transform_point3((lo + hi) * 0.5);
            let half = (hi - lo) * 0.5;
            let extent = (matrix.x_axis.abs() * half.x + matrix.y_axis.abs() * half.y + matrix.z_axis.abs() * half.z).truncate();
            min = min.min(center - extent);
            max = max.max(center + extent);
        }
        let (center, size) = ((min + max) * 0.5, max - min);
        (center.is_finite() && size.is_finite()).then_some((center, size))
    }
}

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

/// Values resolved against the resident geometry and actual device limit before draw encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinInstanceTelemetry {
    pub mesh_id: u32,
    pub joint_count: u16,
    pub skin_info: [u32; 4],
    pub skin_stream_offset_bytes: Option<u64>,
    pub status: SkinPaletteStatus,
}

impl crate::MeshMetadata {
    /// Match the pose used for display, including renderer fallbacks such as palette overflow.
    pub fn instance_palette<'a>(&self, world: &'a me_ecs::World, entity: Entity, telemetry: Option<&SkinInstanceTelemetry>) -> Option<&'a [SkinMatrixGpu]> {
        if self.skin_vertex_stride == 0 || !world.get::<SkinnedMesh3D>(entity)?.enabled { return None; }
        if telemetry.is_some_and(|draw| draw.mesh_id == self.mesh_id && draw.status != SkinPaletteStatus::Skinned) { return None; }
        let palette = &world.get::<me_anim::SkinMatrices>(entity)?.palette;
        if world.get::<me_anim::Skeleton>(entity).is_some_and(|rig| rig.joints.len() > palette.len()) { return None; }
        Some(palette)
    }
}

impl SkinInstanceTelemetry {
    pub fn palette_range(self) -> Range<u32> {
        self.skin_info[0]..self.skin_info[0] + self.skin_info[1]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SkinAssetIdentity {
    pub(crate) guid: Option<AssetGuid>,
    path_hash: u64,
}

impl SkinAssetIdentity {
    pub(crate) fn new(guid: Option<AssetGuid>, path: &str) -> Self {
        let mut hash = DefaultHasher::new();
        if guid.is_none() {
            path.hash(&mut hash);
        }
        Self { guid, path_hash: hash.finish() }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractedSkin {
    pub(crate) asset: SkinAssetIdentity,
    pub(crate) skin_info: [u32; 4],
    pub(crate) status: SkinPaletteStatus,
}

impl ExtractedSkin {
    pub(crate) fn draw_palette<'a>(self, source: &'a [SkinMatrixGpu], joint_count: Option<u16>) -> Result<&'a [SkinMatrixGpu], SkinPaletteStatus> {
        if self.status == SkinPaletteStatus::Disabled { return Err(self.status); }
        let joints = joint_count.ok_or(SkinPaletteStatus::NoSkinStream)?;
        if self.status != SkinPaletteStatus::Skinned { return Err(self.status); }
        let [offset, count, _, _] = self.skin_info;
        if offset == 0 || count < u32::from(joints) { return Err(SkinPaletteStatus::MissingSkinPalette); }
        let tail = source.get(offset as usize..).ok_or(SkinPaletteStatus::MissingSkinPalette)?;
        tail.get(..count as usize).ok_or(SkinPaletteStatus::MissingSkinPalette)
    }

    pub fn skin_info(self) -> [u32; 4] {
        self.skin_info
    }

    pub fn status(self) -> SkinPaletteStatus {
        self.status
    }
}

pub(crate) fn extract_skin(
    target: &mut Vec<SkinMatrixGpu>, asset: SkinAssetIdentity, enabled: bool, palette: &[SkinMatrixGpu], required_joints: Option<usize>,
) -> ExtractedSkin {
    let mut skin_info = [0; 4];
    let status = if !enabled {
        SkinPaletteStatus::Disabled
    } else if palette.is_empty() || required_joints.is_some_and(|count| palette.len() < count) {
        SkinPaletteStatus::MissingSkinPalette
    } else if palette.len() > MAX_SKIN_JOINTS || !palette.iter().flat_map(|matrix| matrix.cols.iter().flatten()).all(|value| value.is_finite()) {
        SkinPaletteStatus::InvalidSkinPalette
    } else {
        skin_info = [target.len() as u32, palette.len() as u32, 0, 0];
        target.extend_from_slice(palette);
        SkinPaletteStatus::Skinned
    };
    ExtractedSkin { asset, skin_info, status }
}

pub(crate) struct SkinPaletteBuffer {
    pub(crate) buffer: wgpu::Buffer,
    pub(crate) capacity: usize,
    pub(crate) limit: usize,
    matrices: Vec<SkinMatrixGpu>,
    uploaded_identity: bool,
}

impl SkinPaletteBuffer {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let limits = gpu.device.limits();
        let limit = MAX_SKIN_MATRICES.min(limits.max_storage_buffer_binding_size as usize / MATRIX_BYTES).min((limits.max_buffer_size / MATRIX_BYTES as u64) as usize);
        let capacity = INITIAL_SKIN_MATRICES.min(limit);
        Self { buffer: Self::create(gpu, capacity), capacity, limit, matrices: Vec::new(), uploaded_identity: false }
    }

    fn create(gpu: &GpuDevice, capacity: usize) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-skin-matrices"),
            size: (capacity * MATRIX_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub(crate) fn begin_view(&mut self) {
        self.matrices.clear();
        self.matrices.push(SkinMatrixGpu::IDENTITY);
    }

    pub(crate) fn append(&mut self, palette: &[SkinMatrixGpu]) -> Option<[u32; 4]> {
        let start = self.matrices.len();
        if start + palette.len() > self.limit {
            return None;
        }
        self.matrices.extend_from_slice(palette);
        Some([start as u32, palette.len() as u32, 0, 0])
    }

    pub(crate) fn upload(&mut self, gpu: &GpuDevice) {
        let count = self.matrices.len();
        if count == 1 && self.uploaded_identity {
            return;
        }
        if count > self.capacity {
            self.capacity = count.next_power_of_two().min(self.limit);
            self.buffer = Self::create(gpu, self.capacity);
            self.uploaded_identity = false;
        }
        gpu.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.matrices));
        self.uploaded_identity = true;
    }
}

impl ExtractedScene {
    /// Apply a sampled pose to the standalone Inspector preview without changing any ECS instance.
    pub fn set_preview_skin_palette(&mut self, palette: &[SkinMatrixGpu]) {
        if let Some(draw) = self.draws.first_mut().filter(|draw| draw.entity == Entity::PLACEHOLDER) {
            self.skin_matrices.clear();
            self.skin_matrices.push(SkinMatrixGpu::IDENTITY);
            draw.skin = Some(extract_skin(&mut self.skin_matrices, SkinAssetIdentity::new(None, ""), true, palette, None));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_bounds_enclose_blended_vertices_under_mirrored_nonuniform_scale() {
        let mesh = crate::primitives::create_quad_mesh(0.5);
        let vertices = [SkinVertexData { joints: [0, 1, 255, 0], weights: [0.25, 0.75, 0.0, 0.0] }; 4];
        let bounds = SkinBounds::from_stream(&mesh, bytemuck::cast_slice(&vertices), 3).unwrap();
        let model = Mat4::from_scale(Vec3::new(-2.0, 3.0, 1.0)) * Mat4::from_rotation_y(0.7);
        let tip = Mat4::from_translation(Vec3::new(4.0, -2.0, 1.0)) * Mat4::from_rotation_z(0.83);
        let mut palette = [SkinMatrixGpu::IDENTITY, SkinMatrixGpu::from_mat4(tip), SkinMatrixGpu::IDENTITY];
        let (center, size) = bounds.transformed(model, &palette).unwrap();
        for vertex in &mesh.vertices {
            let p = Vec3::from_array(vertex.position);
            let blended = model.transform_point3(p.lerp(tip.transform_point3(p), 0.75));
            assert!((blended - center).abs().cmple(size * 0.5 + Vec3::splat(1e-5)).all());
        }
        palette[1].cols[2][0] = f32::NAN;
        assert!(bounds.transformed(model, &palette).is_none());
    }

    #[test]
    fn skin_bounds_validate_whole_stream_before_gpu_allocation() {
        let mesh = crate::primitives::create_quad_mesh(0.5);
        let mut vertices = [SkinVertexData { joints: [0, 1, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] }; 4];
        let bytes: &[u8] = bytemuck::cast_slice(&vertices);
        assert!(SkinBounds::from_stream(&mesh, bytes, 1).is_some());
        assert!(SkinBounds::from_stream(&mesh, &bytes[1..], 1).is_none());
        assert!(SkinBounds::from_stream(&mesh, bytes, 0).is_none());
        assert!(SkinBounds::from_stream(&mesh, bytes, MAX_SKIN_JOINTS + 1).is_none());
        for weights in [[f32::NAN, 0.0], [-0.1, 1.1], [0.5, 0.5], [0.0, 0.0]] {
            vertices[3].weights[..2].copy_from_slice(&weights);
            assert!(SkinBounds::from_stream(&mesh, bytemuck::cast_slice(&vertices), 1).is_none());
        }
    }
}
