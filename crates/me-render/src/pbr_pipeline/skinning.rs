use super::SceneRenderer;
use crate::extract::ExtractedMeshDraw;
use crate::skinning_3d::{SkinAssetIdentity, SkinBounds, SkinInstanceTelemetry, SkinMeshKey, SkinPaletteBuffer, SkinPaletteStatus};
use me_anim::SkinMatrixGpu;
use me_asset::{CookedMesh, gltf_skin::{CookedGltfModel, CookedSkin, SkinVertexData, MAX_SKIN_JOINTS}};
use me_ecs::Entity;
use me_gpu::resources::{SkinMeshAllocation, SKIN_VERTEX_STRIDE};
use std::{collections::HashMap, sync::Arc};

// Scene assets share the existing cooked weights. Raw upload callers only lend their streams.
enum PickWeights {
    Model(Arc<CookedGltfModel>),
    Stream(Box<[SkinVertexData]>),
}

struct ResidentSkinMesh {
    allocation: SkinMeshAllocation,
    joint_count: u16,
    weights: PickWeights,
}

fn geometry_digest(mesh: &CookedMesh, skin: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update((mesh.vertices.len() as u64).to_le_bytes());
    hash.update(bytemuck::cast_slice::<_, u8>(&mesh.vertices));
    hash.update((mesh.indices.len() as u64).to_le_bytes());
    hash.update(bytemuck::cast_slice::<_, u8>(&mesh.indices));
    hash.update(skin);
    hash.finalize().into()
}

#[derive(Default)]
pub(super) struct SkinMeshes {
    keys: HashMap<SkinMeshKey, u32>,
    static_keys: HashMap<SkinMeshKey, u32>,
    // One entry per resident version, cleared with its mesh buffer. Previews may
    // stage a new version without moving the scene's current key to that version.
    versions: HashMap<(SkinMeshKey, [u8; 32], usize), u32>,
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
        self.upload_skin_stream(key, name, source_path, mesh, bytemuck::cast_slice(&skin.vertices), skin.joints.len(), None)
    }

    pub fn upload_cooked_skin_mesh(&mut self, key: SkinMeshKey, name: impl Into<String>, source_path: String, mesh: &CookedMesh, skin: &CookedSkin) -> Option<u32> {
        self.upload_skinned_mesh(key, name, Some(source_path), mesh, bytemuck::cast_slice(&skin.vertices), skin.joints.len())
    }

    pub fn upload_shared_skin_model(&mut self, key: SkinMeshKey, name: impl Into<String>, path: String, model: &Arc<CookedGltfModel>) -> Option<u32> {
        let skin = model.skin.as_ref()?.as_ref().ok()?;
        let id = self.upload_skin_stream(Some(key), name, Some(path), &model.mesh, bytemuck::cast_slice(&skin.vertices), skin.joints.len(), Some(model))?;
        self.register_cooked_morphs(id, model);
        Some(id)
    }

    fn register_cooked_morphs(&mut self, mesh_id: u32, model: &CookedGltfModel) {
        if model.morph_targets.is_empty() || self.morph.entry(mesh_id).is_some() {
            return;
        }
        let targets: Vec<(&[[f32; 3]], &[[f32; 3]])> = model
            .morph_targets
            .iter()
            .map(|t| (t.position_deltas.as_slice(), t.normal_deltas.as_slice()))
            .collect();
        self.morph.register_deltas(&self.gpu, mesh_id, model.mesh.vertices.len() as u32, &targets);
    }

    /// Upload and share geometry with an explicit GUID or path key supplied by the asset resolver.
    pub fn upload_skinned_mesh(
        &mut self, key: SkinMeshKey, name: impl Into<String>, source_path: Option<String>,
        mesh: &CookedMesh, skin_vertices: &[u8], joint_count: usize,
    ) -> Option<u32> {
        self.upload_skin_stream(Some(key), name, source_path, mesh, skin_vertices, joint_count, None)
    }

    fn upload_skin_stream(
        &mut self, key: Option<SkinMeshKey>, name: impl Into<String>, source_path: Option<String>,
        mesh: &CookedMesh, skin_vertices: &[u8], joint_count: usize, model: Option<&Arc<CookedGltfModel>>,
    ) -> Option<u32> {
        if let Some(id) = key.as_ref().and_then(|key| self.skinned_mesh_id(key)) {
            return Some(id);
        }
        let id = self.stage_skin_stream(key.as_ref(), name, source_path, mesh, skin_vertices, joint_count, model)?;
        if let Some(key) = key {
            self.skin_meshes.keys.insert(key, id);
        }
        Some(id)
    }

    fn stage_skin_stream(
        &mut self, key: Option<&SkinMeshKey>, name: impl Into<String>, source_path: Option<String>,
        mesh: &CookedMesh, skin_vertices: &[u8], joint_count: usize, model: Option<&Arc<CookedGltfModel>>,
    ) -> Option<u32> {
        if !(1..=MAX_SKIN_JOINTS).contains(&joint_count) { return None; }
        let version = key.map(|key| (key.clone(), geometry_digest(mesh, skin_vertices), joint_count));
        if let Some(id) = version.as_ref().and_then(|version| self.skin_meshes.versions.get(version)) { return Some(*id); }
        if mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3)
            || mesh.indices.iter().any(|&index| index as usize >= mesh.vertices.len())
        {
            return None;
        }
        let bounds = SkinBounds::from_stream(mesh, skin_vertices, joint_count)?;
        let (id, allocation) = self.upload_mesh_streams(name, source_path, mesh, Some(skin_vertices))?;
        self.mesh_meta[id as usize].skin_bounds = Some(bounds);
        let weights = match model {
            Some(model) => PickWeights::Model(model.clone()),
            None => PickWeights::Stream(skin_vertices.chunks_exact(size_of::<SkinVertexData>()).map(bytemuck::pod_read_unaligned).collect()),
        };
        self.skin_meshes.allocations.insert(id, ResidentSkinMesh {
            allocation: allocation.expect("skin stream was allocated"), joint_count: joint_count as u16, weights,
        });
        if let Some(version) = version { self.skin_meshes.versions.insert(version, id); }
        Some(id)
    }

    pub(crate) fn pick_skin<'a>(&'a self, world: &'a me_ecs::World, entity: Entity, id: u32) -> Option<crate::gizmo::PickSkin<'a>> {
        let meta = self.mesh_metadata(id)?;
        let bounds = meta.skin_bounds.as_ref()?;
        let palette = meta.instance_palette(world, entity, self.skin_meshes.telemetry.get(&entity))?;
        let vertices = match &self.skin_meshes.allocations.get(&id)?.weights {
            PickWeights::Model(model) => model.skin.as_ref()?.as_ref().ok()?.vertices.as_slice(),
            PickWeights::Stream(stream) => stream,
        };
        Some(crate::gizmo::PickSkin { bounds, palette, vertices })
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
        let id = self.stage_static_model(&key, name, path, mesh)?;
        self.skin_meshes.static_keys.insert(key, id);
        Some(id)
    }

    fn stage_static_model(&mut self, key: &SkinMeshKey, name: impl Into<String>, path: String, mesh: &CookedMesh) -> Option<u32> {
        let version = (key.clone(), geometry_digest(mesh, &[]), 0);
        if let Some(id) = self.skin_meshes.versions.get(&version) { return Some(*id); }
        let id = self.upload_named_mesh(name, Some(path), mesh)?;
        self.skin_meshes.versions.insert(version, id);
        Some(id)
    }

    /// Resolve the cooked bytes without changing the scene's published geometry or material.
    /// Call once per source revision. A valid rig must never silently fall back on upload failure.
    pub fn stage_model_geometry(&mut self, key: &SkinMeshKey, model: &CookedGltfModel, name: &str, path: &str) -> Option<u32> {
        let id = match &model.skin {
            Some(Ok(skin)) => self.stage_skin_stream(Some(key), name, Some(path.to_owned()), &model.mesh,
                bytemuck::cast_slice(&skin.vertices), skin.joints.len(), None),
            Some(Err(_)) | None => self.stage_static_model(key, name, path.to_owned(), &model.mesh),
        }?;
        self.register_cooked_morphs(id, model);
        Some(id)
    }

    /// Replace an asset's geometry only after every requested skin or static stream is resident.
    pub fn reimport_model_geometry(&mut self, models: &[(SkinMeshKey, Arc<CookedGltfModel>)], name: &str, path: &str) -> Result<Vec<u32>, String> {
        let mega = Arc::get_mut(&mut self.mega_buffer).ok_or("GPU mesh buffers are in use. Retry model reimport.")?;
        let cursors = mega.cursors();
        let skin_cursor = mega.skin_vertex_bytes_used();
        let first_new = self.meshes.len();
        let staged: Result<Vec<_>, String> = models.iter().map(|(key, model)| {
            self.stage_model_geometry(key, model, name, path)
                .ok_or_else(|| format!("Could not upload GPU geometry for '{path}'"))
        }).collect();
        let staged = match staged {
            Ok(staged) => staged,
            Err(error) => {
                Arc::get_mut(&mut self.mega_buffer).expect("mesh batch holds no extra references")
                    .rewind_mesh_allocations(cursors, skin_cursor);
                self.meshes.truncate(first_new);
                self.wire_meshes.truncate(first_new);
                self.uv2_meshes.truncate(first_new);
                self.mesh_meta.truncate(first_new);
                self.mesh_index_fingerprints.truncate(first_new);
                self.pick_meshes.truncate(first_new);
                self.lod_mesh_identities.truncate(first_new);
                self.skin_meshes.allocations.retain(|&id, _| (id as usize) < first_new);
                self.skin_meshes.versions.retain(|_, id| (*id as usize) < first_new);
                return Err(error);
            }
        };
        for ((key, model), &id) in models.iter().zip(&staged) {
            if !matches!(model.skin, Some(Ok(_))) {
                self.skin_meshes.keys.remove(key);
                self.skin_meshes.static_keys.insert(key.clone(), id);
            } else {
                self.skin_meshes.static_keys.remove(key);
                self.skin_meshes.keys.insert(key.clone(), id);
            }
            // The scene will bind the new source image during assembly, even for
            // texture-only edits that keep the same mesh ID.
            self.model_materials.unbind(id);
            self.mesh_meta[id as usize].submesh_count = 1;
        }
        Ok(staged)
    }

    pub fn static_model_id(&self, key: &SkinMeshKey) -> Option<u32> {
        self.skin_meshes.static_keys.get(key).copied()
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

#[cfg(test)]
mod reimport_tests {
    use super::*;
    use me_asset::gltf_skin::{CookedJoint, CookedJointPose, GltfMaterialSection};
    use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};

    fn model(extent: f32, valid_stream: bool) -> Arc<CookedGltfModel> {
        let mesh = crate::primitives::create_quad_mesh(extent);
        let count = if valid_stream { mesh.vertices.len() } else { 0 };
        let skin = CookedSkin {
            vertices: vec![SkinVertexData { joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }; count],
            joints: vec![CookedJoint {
                name: "Root".into(),
                parent: None,
                inverse_bind_matrix: me_base::Mat4::IDENTITY.to_cols_array_2d(),
                rest_pose: CookedJointPose {
                    translation: [0.0; 3],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [1.0; 3],
                },
            }],
            clips: Vec::new(),
        };
        Arc::new(CookedGltfModel {
            mesh, skin: Some(Ok(skin)), material: Default::default(), materials: vec![Default::default(); 2],
            sections: vec![GltfMaterialSection { first_index: 0, index_count: 3, material_slot: 0 },
                           GltfMaterialSection { first_index: 3, index_count: 3, material_slot: 1 }],
            warnings: Vec::new(),
            morph_targets: Vec::new(),
            morph_default_weights: Vec::new(),
        })
    }

    #[test]
    fn model_reimport_reuses_unchanged_geometry_but_detects_skin_only_edits() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let path = "assets/Arm.gltf";
        let key = SkinMeshKey::new(None, path, 0);
        let mut source = model(0.5, true);
        let upload = |renderer: &mut SceneRenderer, source: &Arc<CookedGltfModel>| {
            renderer.reimport_model_geometry(&[(key.clone(), Arc::clone(source))], "Arm", path).unwrap()[0]
        };
        let first = upload(&mut renderer, &source);
        let snapshot = |renderer: &SceneRenderer| (renderer.mega_buffer.cursors(),
            renderer.skin_vertex_bytes_used(), renderer.all_meshes().len());
        let original = snapshot(&renderer);
        renderer.bind_model_sections(first, &source).unwrap();
        assert_eq!(renderer.mesh_metadata(first).unwrap().submesh_count, 2);
        assert_eq!(upload(&mut renderer, &source), first);
        assert_eq!(renderer.mesh_metadata(first).unwrap().submesh_count, 1);
        assert!(!renderer.model_materials.sections.contains_key(&first));
        for _ in 0..32 {
            assert_eq!(upload(&mut renderer, &model(0.5, true)), first);
        }
        assert_eq!(snapshot(&renderer), original);
        let skin = Arc::get_mut(&mut source).unwrap().skin.as_mut().unwrap().as_mut().unwrap();
        skin.vertices[0].weights = [0.75, 0.25, 0.0, 0.0];
        let updated = upload(&mut renderer, &source);
        assert_ne!(updated, first);
        assert_eq!(upload(&mut renderer, &source), updated);
        assert_eq!(renderer.skinned_mesh_id(&key), Some(updated));
        assert_eq!(renderer.all_meshes().len(), original.2 + 1);
    }

    #[test]
    fn model_reimport_failed_gpu_upload_keeps_every_resident_skin_and_rewinds_the_batch() {
        use image::{ImageEncoder, codecs::png::PngEncoder};
        use me_asset::gltf_skin::ModelAlbedo;
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let path = "assets/Arm.gltf";
        let keys = [SkinMeshKey::new(None, path, 0), SkinMeshKey::new(None, path, 1)];
        let resident = keys.clone().map(|key| (key, model(0.5, true)));
        let original = renderer.reimport_model_geometry(&resident, "Arm", path).unwrap();
        let cursors = renderer.mega_buffer.cursors();
        let skin_bytes = renderer.skin_vertex_bytes_used();
        let slots = renderer.all_meshes().len();
        // Even the reused ID of a texture-only edit must keep its binding if a
        // later skin in this batch cannot be staged.
        let mut png = Vec::new();
        PngEncoder::new(&mut png).write_image(&[200, 90, 40, 255], 1, 1, image::ExtendedColorType::Rgba8).unwrap();
        let image = ModelAlbedo::from_encoded(png).unwrap();
        renderer.bind_model_albedo(original[0], Some(&image)).unwrap();
        renderer.bind_model_sections(original[0], &resident[0].1).unwrap();
        assert_eq!(renderer.mesh_metadata(original[0]).unwrap().submesh_count, 2);
        let marked = crate::pbr_pipeline::MODEL_SOURCE_ALBEDO as f32;
        let layer = renderer.model_materials.resolve(original[0], marked);
        assert!(layer > 0.0);
        let reused = [(keys[0].clone(), model(0.5, true)), (keys[1].clone(), model(0.8, false))];
        assert!(renderer.reimport_model_geometry(&reused, "Arm", path).is_err());
        assert_eq!(renderer.model_materials.resolve(original[0], marked), layer);
        assert_eq!(renderer.mesh_metadata(original[0]).unwrap().submesh_count, 2);
        assert!(renderer.model_materials.sections.contains_key(&original[0]));
        let changed = [(keys[0].clone(), model(0.7, true)), (keys[1].clone(), model(0.8, false))];
        let error = renderer.reimport_model_geometry(&changed, "Arm", path).unwrap_err();
        assert!(error.contains("Could not upload GPU geometry"), "{error}");
        assert_eq!(renderer.mesh_metadata(original[0]).unwrap().submesh_count, 2);
        assert_eq!(keys.each_ref().map(|key| renderer.skinned_mesh_id(key)), [Some(original[0]), Some(original[1])]);
        assert_eq!(renderer.all_meshes().len(), slots);
        assert_eq!(renderer.mega_buffer.cursors(), cursors);
        assert_eq!(renderer.skin_vertex_bytes_used(), skin_bytes);

        let repaired = [(keys[0].clone(), model(0.7, true)), (keys[1].clone(), model(0.8, true))];
        let updated = renderer.reimport_model_geometry(&repaired, "Arm", path).unwrap();
        assert_eq!(updated, [slots as u32, slots as u32 + 1]);
        assert_eq!(keys.each_ref().map(|key| renderer.skinned_mesh_id(key)), [Some(updated[0]), Some(updated[1])]);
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
        let mut skin_info = [0; 4];
        let status = match skin.draw_palette(source, resident.map(|mesh| mesh.joint_count)) {
            Ok(palette) => match target.append(palette) {
                Some(info) => { skin_info = info; SkinPaletteStatus::Skinned }
                None => SkinPaletteStatus::PaletteOverflow,
            },
            Err(status) => status,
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
