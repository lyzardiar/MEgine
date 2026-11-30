use super::SceneRenderer;
use crate::extract::ExtractedMeshDraw;
use crate::skinning_3d::{SkinInstanceTelemetry, SkinMeshKey, SkinPaletteStatus, MAX_SKIN_JOINTS};
use me_asset::CookedMesh;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_gpu::resources::{SkinMeshAllocation, SKIN_VERTEX_STRIDE};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct ResidentSkinMesh {
    allocation: SkinMeshAllocation,
    joint_count: u16,
}

#[derive(Default)]
pub(super) struct SkinMeshes {
    keys: HashMap<SkinMeshKey, u32>,
    allocations: HashMap<u32, ResidentSkinMesh>,
    telemetry: HashMap<Entity, SkinInstanceTelemetry>,
    preview_telemetry: Option<SkinInstanceTelemetry>,
    reported: HashMap<(Entity, Option<AssetGuid>, u32), SkinPaletteStatus>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkinVertex {
    joints: [u16; 4],
    weights: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<SkinVertex>() == SKIN_VERTEX_STRIDE as usize);

impl SceneRenderer {
    /// Upload a cooked mesh and its matching Slot 1 byte stream once per asset/skin key.
    /// Pass `bytemuck::cast_slice(&cooked_skin.vertices)` and `cooked_skin.skeleton.joints.len()`.
    pub fn upload_skinned_mesh(
        &mut self, key: SkinMeshKey, name: impl Into<String>, source_path: Option<String>,
        mesh: &CookedMesh, skin_vertices: &[u8], joint_count: usize,
    ) -> Option<u32> {
        if let Some(id) = self.skinned_mesh_id(&key) {
            return Some(id);
        }
        if !(1..=MAX_SKIN_JOINTS).contains(&joint_count) || mesh.indices.is_empty()
            || skin_vertices.len() as u64 != mesh.vertices.len() as u64 * SKIN_VERTEX_STRIDE
            || mesh.indices.iter().any(|&index| index as usize >= mesh.vertices.len())
            || !skin_vertices.as_chunks::<{ SKIN_VERTEX_STRIDE as usize }>().0.iter().all(|bytes| {
                let vertex: SkinVertex = bytemuck::pod_read_unaligned(bytes);
                vertex.joints.iter().zip(vertex.weights).all(|(&joint, weight)| weight.is_finite() && weight >= 0.0 && (weight == 0.0 || usize::from(joint) < joint_count))
                    && (vertex.weights.iter().sum::<f32>() - 1.0).abs() <= 0.01
            })
        {
            return None;
        }
        let (id, allocation) = self.upload_mesh_streams(name, source_path, mesh, Some(skin_vertices))?;
        self.skin_meshes.allocations.insert(id, ResidentSkinMesh { allocation: allocation.expect("skin stream was allocated"), joint_count: joint_count as u16 });
        self.skin_meshes.keys.insert(key, id);
        Some(id)
    }

    pub fn skinned_mesh_id(&self, key: &SkinMeshKey) -> Option<u32> {
        self.skin_meshes.keys.get(key).copied()
    }

    /// Reimport may replace the lookup. Existing draws keep their allocation until scene clear.
    pub fn forget_skinned_mesh(&mut self, key: &SkinMeshKey) {
        self.skin_meshes.keys.remove(key);
    }

    pub fn mesh_skin_joint_count(&self, mesh_id: u32) -> Option<u16> {
        self.skin_meshes.allocations.get(&mesh_id).map(|mesh| mesh.joint_count)
    }

    pub fn skin_vertex_bytes_used(&self) -> u64 {
        self.mega_buffer.skin_vertex_bytes_used()
    }

    /// Current storage capacity and the maximum capacity supported by this device.
    pub fn skin_palette_capacity(&self) -> (usize, usize) {
        (self.skin_palette.capacity, self.skin_palette.limit)
    }

    /// The most recent scene submission's packet values. The standalone preview uses PLACEHOLDER.
    pub fn skin_instance_telemetry(&self, entity: Entity) -> Option<SkinInstanceTelemetry> {
        if entity == Entity::PLACEHOLDER {
            self.skin_meshes.preview_telemetry
        } else {
            self.skin_meshes.telemetry.get(&entity).copied()
        }
    }
}

impl SkinMeshes {
    pub(super) fn begin_view(&mut self, draws: &[ExtractedMeshDraw]) {
        if matches!(draws, [preview] if preview.entity == Entity::PLACEHOLDER) {
            self.preview_telemetry = None;
        } else {
            self.telemetry.clear();
        }
    }

    pub(super) fn resolve(&mut self, draw: &ExtractedMeshDraw, uploaded_count: usize) -> ([u32; 4], Option<SkinMeshAllocation>) {
        let Some(skin) = draw.skin else { return ([0; 4], None) };
        let resident = self.allocations.get(&draw.mesh_id);
        let joint_count = resident.map_or(0, |mesh| mesh.joint_count);
        let [offset, count, _, _] = skin.skin_info;
        let status = match skin.status {
            SkinPaletteStatus::Disabled => SkinPaletteStatus::Disabled,
            _ if resident.is_none() => SkinPaletteStatus::NoSkinStream,
            SkinPaletteStatus::Skinned if offset == 0 || count < u32::from(joint_count) => SkinPaletteStatus::MissingSkinPalette,
            SkinPaletteStatus::Skinned if offset as usize + count as usize > uploaded_count => SkinPaletteStatus::PaletteOverflow,
            status => status,
        };
        let (skin_info, allocation) = if status == SkinPaletteStatus::Skinned {
            (skin.skin_info, resident.map(|mesh| mesh.allocation))
        } else {
            ([0; 4], None)
        };
        let path_mesh_id = if skin.model_guid.is_none() { draw.mesh_id } else { 0 };
        let key = (draw.entity, skin.model_guid, path_mesh_id);
        if status.is_runtime_fault() {
            if self.reported.insert(key, status) != Some(status) {
                tracing::warn!(entity = draw.entity.to_bits(), asset_guid = ?skin.model_guid, mesh_id = draw.mesh_id, ?status, "3D skinning fell back to the bind pose");
            }
        } else {
            self.reported.remove(&key);
        }
        let telemetry = SkinInstanceTelemetry {
            mesh_id: draw.mesh_id, joint_count, skin_info, skin_stream_offset_bytes: allocation.map(|stream| stream.vertex_offset_bytes), status,
        };
        if draw.entity == Entity::PLACEHOLDER {
            self.preview_telemetry = Some(telemetry);
        } else {
            self.telemetry.insert(draw.entity, telemetry);
        }
        (skin_info, allocation)
    }
}
