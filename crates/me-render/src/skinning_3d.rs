//! Per-instance 3D skinning inputs and the bounds shared by extraction and GPU submission.

use crate::extract::ExtractedScene;
use glam::{DMat4, DVec3, DVec4};
use me_anim::SkinMatrixGpu;
pub use me_asset::gltf_skin::MAX_SKIN_JOINTS;
use me_asset::{CookedMesh, gltf_skin::SkinVertexData};
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{Component, Entity};
use me_gpu::{wgpu, GpuDevice};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

pub const MAX_SKIN_MATRICES: usize = 65_536;
const INITIAL_SKIN_MATRICES: usize = 4096;
const MATRIX_BYTES: usize = std::mem::size_of::<SkinMatrixGpu>();
const _: () = assert!(MATRIX_BYTES == 64);

/// One bind-space box per joint, shared by all instances and Inspector snapshots.
#[derive(Clone, Debug)]
pub struct SkinBounds(Arc<[(Vec3, Vec3)]>);

impl PartialEq for SkinBounds {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.as_ref() == other.0.as_ref()
    }
}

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

    /// Bounds the normalized world coordinates of vertices submitted by the shadow shader.
    pub(crate) fn shadow_bounds(&self, model: Mat4, palette: &[SkinMatrixGpu]) -> Option<(Vec3, Vec3)> {
        if model.row(3) != glam::Vec4::W || !model.is_finite() || !(self.0.len()..=MAX_SKIN_JOINTS).contains(&palette.len()) { return None; }

        // The validated weights sum to nearly one. Allow up to 2 for overflow checks.
        // The error budget covers the shader's three sums of up to four products,
        // normalization by the resulting w, and the f64 box calculation.
        const ROUNDING: f64 = 32.0 * f32::EPSILON as f64;
        const UNDERFLOW: f64 = 64.0 * f32::MIN_POSITIVE as f64;
        const LIMIT: f64 = 0.25 * f32::MAX as f64;
        let abs = |m: DMat4| DMat4::from_cols(m.x_axis.abs(), m.y_axis.abs(), m.z_axis.abs(), m.w_axis.abs());
        let model = model.as_dmat4();
        let abs_model = abs(model);
        let underflow_model = abs_model * DVec4::ONE + DVec4::ONE;
        let (mut min, mut max) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
        let mut weight_underflow = DVec3::ZERO;
        for (&(lo, hi), joint) in self.0.iter().zip(palette) {
            if lo.x > hi.x { continue; }
            let joint = Mat4::from_cols_array_2d(&joint.cols);
            if joint.row(3) != glam::Vec4::W || !joint.is_finite() { return None; }
            let joint = joint.as_dmat4();
            let abs_joint = abs(joint);
            let (lo, hi) = (lo.as_dvec3(), hi.as_dvec3());
            let point = lo.abs().max(hi.abs()).extend(1.0);
            // Use at least 1 per input component here so zero vertex coordinates cannot hide matrix overflow.
            let intermediate = abs_joint * point.max(DVec4::ONE);
            if intermediate.max_element().max((abs_model * intermediate).max_element()) >= LIMIT { return None; }

            let matrix = model * joint;
            let center = matrix.transform_point3((lo + hi) * 0.5);
            let half = (hi - lo) * 0.5;
            let extent = (abs(matrix) * half.extend(0.0)).truncate();
            let joint_point = abs_joint * point;
            let magnitude = abs_model * joint_point;
            // Account for subnormal inputs and results flushed in the matrix and vertex products.
            let underflow = underflow_model * (point.element_sum() + 1.0)
                + DVec4::splat(joint_point.element_sum())
                + abs_model * (abs_joint * DVec4::new(1.0, 1.0, 1.0, 0.0));
            let extent = extent + (magnitude * ROUNDING + underflow * UNDERFLOW).truncate();
            // Rounding bounds blend with the same positive weights as the exact transformed boxes.
            min = min.min(center - extent);
            max = max.max(center + extent);
            // A flushed weight itself can lose its whole contribution, independent of its normalized weight.
            weight_underflow = weight_underflow.max(magnitude.truncate());
        }

        let center = ((min + max) * 0.5).as_vec3();
        let center64 = center.as_dvec3();
        let extent = ((center64 - min).max(max - center64) + weight_underflow * UNDERFLOW).as_vec3();
        let extent = Vec3::from_array(extent.to_array().map(f32::next_up));
        (center.is_finite() && extent.is_finite()).then_some((center, extent))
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

    /// Read the palette range returned by append for the current view.
    pub(crate) fn resolved_matrices(&self, info: [u32; 4]) -> Option<&[SkinMatrixGpu]> {
        let [start, count, _, _] = info;
        if start == 0 || count == 0 { return None; }
        self.matrices.get(start as usize..)?.get(..count as usize)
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
    fn skin_bounds_compare_joint_boxes_across_allocations() {
        let boxes = [(Vec3::ZERO, Vec3::ONE), (Vec3::X, Vec3::ONE)];
        let bounds = SkinBounds(boxes.to_vec().into());
        let same = SkinBounds(boxes.to_vec().into());
        let different = SkinBounds(vec![boxes[0], (Vec3::X, Vec3::ONE * 2.0)].into());
        assert_eq!(bounds, bounds.clone());
        assert!(!Arc::ptr_eq(&bounds.0, &same.0));
        assert_eq!(bounds, same);
        assert_ne!(bounds, different);
    }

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
    fn shadow_bounds_enclose_tolerant_gpu_weights_and_ignore_unused_joints() {
        let mesh = crate::primitives::create_quad_mesh(0.5);
        let weights = [0.25, 0.745, 0.0, 0.0];
        let vertices = [SkinVertexData { joints: [0, 1, 255, 0], weights }; 4];
        let bounds = SkinBounds::from_stream(&mesh, bytemuck::cast_slice(&vertices), 3).unwrap();
        let model = Mat4::from_scale(Vec3::new(-2.0, 3.0, 1.0)) * Mat4::from_rotation_y(0.7);
        let tip = Mat4::from_translation(Vec3::new(4.0, -2.0, 1.0)) * Mat4::from_rotation_z(0.83);
        let mut unused = SkinMatrixGpu::IDENTITY;
        unused.cols[0][0] = f32::NAN;
        let palette = [SkinMatrixGpu::IDENTITY, SkinMatrixGpu::from_mat4(tip), unused];
        let (center, extent) = bounds.shadow_bounds(model, &palette).unwrap();
        let world = model * (Mat4::IDENTITY * weights[0] + tip * weights[1]);
        for vertex in &mesh.vertices {
            let p = world * Vec3::from_array(vertex.position).extend(1.0);
            let normalized = p.truncate().as_dvec3() / f64::from(p.w);
            assert!((normalized - center.as_dvec3()).abs().cmple(extent.as_dvec3()).all());
        }
        assert!(bounds.shadow_bounds(model, &palette[..2]).is_none());
    }

    #[test]
    fn shadow_bounds_cover_rounding_before_large_translations_cancel() {
        let shift = 123_456_784.0_f32;
        let palette = [SkinMatrixGpu::from_mat4(Mat4::from_translation(Vec3::X * shift)); 2];
        let model = Mat4::from_translation(Vec3::X * -shift);
        let mut mesh = crate::primitives::create_quad_mesh(0.5);
        for vertex in &mut mesh.vertices { vertex.position[0] -= 8.0; }
        let weights = [0.03, 0.97, 0.0, 0.0];
        let vertices = [SkinVertexData { joints: [0, 1, 0, 0], weights }; 4];
        let bounds = SkinBounds::from_stream(&mesh, bytemuck::cast_slice(&vertices), 2).unwrap();
        let (center, extent) = bounds.shadow_bounds(model, &palette).unwrap();
        // Keep both products rounded before adding, as in an unfused shader execution.
        let rounded = std::hint::black_box(shift * weights[0]) + std::hint::black_box(shift * weights[1]);
        assert_eq!(rounded - shift, 8.0);
        for vertex in &mesh.vertices {
            let p = Vec3::from_array(vertex.position) + Vec3::X * (rounded - shift);
            assert!((p - center).abs().cmple(extent).all());
        }
    }

    #[test]
    fn shadow_bounds_keep_rounding_local_to_each_joint() {
        let bounds = SkinBounds(vec![(Vec3::splat(-0.5), Vec3::splat(0.5)); 2].into());
        let remote = SkinMatrixGpu::from_mat4(Mat4::from_translation(Vec3::X * 1_000_000.0));
        let (center, extent) = bounds.shadow_bounds(Mat4::IDENTITY, &[SkinMatrixGpu::IDENTITY, remote]).unwrap();
        let lower = f64::from(center.x) - f64::from(extent.x);
        assert!((-0.6..=-0.5).contains(&lower), "{lower}");
    }

    #[test]
    fn shadow_bounds_fall_back_when_projection_or_overflow_is_unbounded() {
        let bounds = SkinBounds(vec![(Vec3::ZERO, Vec3::ONE)].into());
        let mut projective = Mat4::IDENTITY;
        projective.x_axis.w = 0.25;
        assert!(bounds.shadow_bounds(projective, &[SkinMatrixGpu::IDENTITY]).is_none());
        assert!(bounds.shadow_bounds(Mat4::IDENTITY, &[SkinMatrixGpu::from_mat4(projective)]).is_none());
        let mut invalid = SkinMatrixGpu::IDENTITY;
        invalid.cols[0][0] = f32::NAN;
        assert!(bounds.shadow_bounds(Mat4::IDENTITY, &[invalid]).is_none());
        let extreme = Mat4::from_scale(Vec3::splat(f32::MAX));
        let joint = SkinMatrixGpu::from_mat4(Mat4::from_scale(Vec3::splat(2.0)));
        assert!(bounds.shadow_bounds(extreme, &[joint]).is_none());
        let empty = SkinBounds(vec![(Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY))].into());
        assert!(empty.shadow_bounds(Mat4::IDENTITY, &[SkinMatrixGpu::IDENTITY]).is_none());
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
