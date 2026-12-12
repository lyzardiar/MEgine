use super::SceneRenderer;
use crate::extract::ExtractedMeshDraw;
use crate::skinning_3d::{SkinAssetIdentity, SkinInstanceTelemetry, SkinMeshKey, SkinPaletteBuffer, SkinPaletteStatus};
use me_anim::SkinMatrixGpu;
use me_asset::{CookedMesh, gltf_skin::{CookedSkin, SkinVertexData, MAX_SKIN_JOINTS}};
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
    static_keys: HashMap<SkinMeshKey, (u32, [u8; 32])>,
    allocations: HashMap<u32, ResidentSkinMesh>,
    telemetry: HashMap<Entity, SkinInstanceTelemetry>,
    preview_telemetry: Option<SkinInstanceTelemetry>,
    reported: HashMap<Entity, (SkinAssetIdentity, SkinPaletteStatus)>,
}

const _: () = assert!(std::mem::size_of::<SkinVertexData>() == SKIN_VERTEX_STRIDE as usize);

impl SceneRenderer {
    /// Upload matching cooked Slot 0/1 streams for skin zero of a path-keyed asset.
    /// Invalidate that path key with `forget_skinned_mesh` before uploading a reimport.
    pub fn upload_named_skin_mesh(
        &mut self, name: impl Into<String>, source_path: Option<String>, mesh: &CookedMesh, skin: &CookedSkin,
    ) -> Option<u32> {
        let key = source_path.as_deref().filter(|path| !path.is_empty()).map(|path| SkinMeshKey::new(None, path, 0));
        self.upload_skin_stream(key, name, source_path, mesh, bytemuck::cast_slice(&skin.vertices), skin.joints.len())
    }

    pub fn upload_cooked_skin_mesh(&mut self, key: SkinMeshKey, name: impl Into<String>, source_path: String, mesh: &CookedMesh, skin: &CookedSkin) -> Option<u32> {
        self.upload_skinned_mesh(key, name, Some(source_path), mesh, bytemuck::cast_slice(&skin.vertices), skin.joints.len())
    }

    /// Upload and share geometry with an explicit GUID or path key supplied by the asset resolver.
    pub fn upload_skinned_mesh(
        &mut self, key: SkinMeshKey, name: impl Into<String>, source_path: Option<String>,
        mesh: &CookedMesh, skin_vertices: &[u8], joint_count: usize,
    ) -> Option<u32> {
        self.upload_skin_stream(Some(key), name, source_path, mesh, skin_vertices, joint_count)
    }

    fn upload_skin_stream(
        &mut self, key: Option<SkinMeshKey>, name: impl Into<String>, source_path: Option<String>,
        mesh: &CookedMesh, skin_vertices: &[u8], joint_count: usize,
    ) -> Option<u32> {
        if let Some(id) = key.as_ref().and_then(|key| self.skinned_mesh_id(key)) {
            return Some(id);
        }
        if !(1..=MAX_SKIN_JOINTS).contains(&joint_count) || mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3)
            || skin_vertices.len() as u64 != mesh.vertices.len() as u64 * SKIN_VERTEX_STRIDE
            || mesh.indices.iter().any(|&index| index as usize >= mesh.vertices.len())
            || !skin_vertices.as_chunks::<{ SKIN_VERTEX_STRIDE as usize }>().0.iter().all(|bytes| {
                let vertex: SkinVertexData = bytemuck::pod_read_unaligned(bytes);
                vertex.joints.iter().zip(vertex.weights).all(|(&joint, weight)| weight.is_finite() && weight >= 0.0 && (weight == 0.0 || usize::from(joint) < joint_count))
                    && (vertex.weights.iter().sum::<f32>() - 1.0).abs() <= 0.01
            })
        {
            return None;
        }
        let (id, allocation) = self.upload_mesh_streams(name, source_path, mesh, Some(skin_vertices))?;
        self.skin_meshes.allocations.insert(id, ResidentSkinMesh { allocation: allocation.expect("skin stream was allocated"), joint_count: joint_count as u16 });
        if let Some(key) = key {
            self.skin_meshes.keys.insert(key, id);
        }
        Some(id)
    }

    /// Static glTF geometry is shared by Project previews and scene instances. A separate
    /// lookup prevents a static draw from inheriting a skin stream when a source changes.
    pub fn upload_static_model(&mut self, key: SkinMeshKey, name: impl Into<String>, path: String, mesh: &CookedMesh) -> Option<u32> {
        if let Some(id) = self.static_model_id(&key) { return Some(id); }
        self.upload_checked_static_model(key, name, path, mesh)
    }

    /// Revalidate the geometry of an explicitly selected source even when its GUID or path
    /// already has a preview slot. Publish a changed slot only after its allocation succeeds.
    pub fn upload_checked_static_model(&mut self, key: SkinMeshKey, name: impl Into<String>, path: String, mesh: &CookedMesh) -> Option<u32> {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        hash.update((mesh.vertices.len() as u64).to_le_bytes());
        hash.update(bytemuck::cast_slice::<_, u8>(&mesh.vertices));
        hash.update(bytemuck::cast_slice::<_, u8>(&mesh.indices));
        let digest: [u8; 32] = hash.finalize().into();
        if let Some(&(id, previous)) = self.skin_meshes.static_keys.get(&key) && previous == digest {
            return Some(id);
        }
        let id = self.upload_named_mesh(name, Some(path), mesh)?;
        self.skin_meshes.static_keys.insert(key, (id, digest));
        Some(id)
    }

    pub fn static_model_id(&self, key: &SkinMeshKey) -> Option<u32> {
        self.skin_meshes.static_keys.get(key).map(|entry| entry.0)
    }

    pub fn skinned_mesh_id(&self, key: &SkinMeshKey) -> Option<u32> {
        self.skin_meshes.keys.get(key).copied()
    }

    /// Reimport may replace the lookup. Existing draws keep their allocation until scene clear.
    pub fn forget_skinned_mesh(&mut self, key: &SkinMeshKey) {
        self.skin_meshes.keys.remove(key);
        self.skin_meshes.static_keys.remove(key);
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
    pub(super) fn begin_view(&mut self, draws: &[ExtractedMeshDraw]) -> bool {
        let preview = matches!(draws, [draw] if draw.entity == Entity::PLACEHOLDER);
        if preview {
            self.preview_telemetry = None;
        } else {
            self.telemetry.clear();
        }
        preview
    }

    pub(super) fn finish_view(&mut self, preview: bool) {
        if !preview {
            self.reported.retain(|entity, _| *entity == Entity::PLACEHOLDER || self.telemetry.contains_key(entity));
        }
    }

    pub(super) fn resolve(
        &mut self, draw: &ExtractedMeshDraw, source: &[SkinMatrixGpu], target: &mut SkinPaletteBuffer,
    ) -> ([u32; 4], Option<SkinMeshAllocation>) {
        let Some(skin) = draw.skin else { return ([0; 4], None) };
        let resident = self.allocations.get(&draw.mesh_id);
        let joint_count = resident.map_or(0, |mesh| mesh.joint_count);
        let [offset, count, _, _] = skin.skin_info;
        let mut skin_info = [0; 4];
        let status = match skin.status {
            SkinPaletteStatus::Disabled => SkinPaletteStatus::Disabled,
            _ if resident.is_none() => SkinPaletteStatus::NoSkinStream,
            SkinPaletteStatus::Skinned if offset > 0 && count >= u32::from(joint_count) => {
                match source.get(offset as usize..offset as usize + count as usize) {
                    Some(palette) => match target.append(palette) {
                        Some(info) => {
                            skin_info = info;
                            SkinPaletteStatus::Skinned
                        }
                        None => SkinPaletteStatus::PaletteOverflow,
                    },
                    None => SkinPaletteStatus::MissingSkinPalette,
                }
            }
            SkinPaletteStatus::Skinned => SkinPaletteStatus::MissingSkinPalette,
            status => status,
        };
        let allocation = resident.filter(|_| status == SkinPaletteStatus::Skinned).map(|mesh| mesh.allocation);
        let fault = (skin.asset, status);
        match status {
            SkinPaletteStatus::Skinned | SkinPaletteStatus::Disabled | SkinPaletteStatus::NoSkinStream => {
                self.reported.remove(&draw.entity);
            }
            _ => {
                if self.reported.insert(draw.entity, fault) != Some(fault) {
                    tracing::warn!(entity = draw.entity.to_bits(), asset_guid = ?skin.asset.guid, mesh_id = draw.mesh_id, ?status, "3D skinning fell back to the bind pose");
                }
            }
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
