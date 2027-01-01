//! Zero-leak runtime `DynamicMesh3D` rendering (e.g. Cloth3D & SoftBody3D deformed meshes)
//! reusing the existing PBR forward and shadow pipelines with no new WGSL shaders and no
//! `MegaBuffer` allocations.

use crate::pbr_resources::{ForwardMode, GpuDrawObject, SharedPipelines};
use me_base::{CookedVertex, Mat4};
use me_ecs::bevy_ecs::system::SystemState;
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{Entity, Query, SceneHierarchy, World, WorldTransform};
use me_gpu::{GpuDevice, wgpu};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// Runtime-only per-frame deformed mesh component (NOT serialized).
///
/// Reuses the standard PBR forward and shadow pipelines via per-entity GPU vertex/index
/// buffers that grow geometrically and are freed immediately when the entity despawns.
#[derive(me_ecs::Component, Clone, Debug)]
pub struct DynamicMesh3D {
    pub revision: u64,
    pub vertices: Vec<CookedVertex>,
    pub indices: Vec<u32>,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub double_sided: bool,
    pub cast_shadows: bool,
    pub receive_shadows: bool,
    pub use_world_space: bool,
    pub visible: bool,
}

impl Default for DynamicMesh3D {
    fn default() -> Self {
        Self {
            revision: 0,
            vertices: Vec::new(),
            indices: Vec::new(),
            base_color: [1.0; 4],
            metallic: 0.0,
            roughness: 0.6,
            double_sided: false,
            cast_shadows: true,
            receive_shadows: true,
            use_world_space: false,
            visible: true,
        }
    }
}

/// Extracted snapshot of an active, visible, non-empty `DynamicMesh3D`.
#[derive(Clone, Debug)]
pub struct ExtractedDynamicMesh3D {
    pub entity: Entity,
    pub model: Mat4,
    pub revision: u64,
    pub vertices: Arc<[CookedVertex]>,
    pub indices: Arc<[u32]>,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub double_sided: bool,
    pub cast_shadows: bool,
    pub receive_shadows: bool,
}

fn build_extracted(
    entity: Entity,
    model: Mat4,
    dm: &DynamicMesh3D,
    vertices: Arc<[CookedVertex]>,
    indices: Arc<[u32]>,
) -> ExtractedDynamicMesh3D {
    ExtractedDynamicMesh3D {
        entity,
        model: if dm.use_world_space { Mat4::IDENTITY } else { model },
        revision: dm.revision,
        vertices,
        indices,
        base_color: dm.base_color,
        metallic: dm.metallic,
        roughness: dm.roughness,
        double_sided: dm.double_sided,
        cast_shadows: dm.cast_shadows,
        receive_shadows: dm.receive_shadows,
    }
}

/// Extract active, visible, non-empty `DynamicMesh3D` entities from an ECS `World`.
/// Matches `extract_terrains` hierarchy visibility semantics via `SceneHierarchy::is_active`.
#[allow(dead_code)]
pub(crate) fn extract_dynamic_meshes(world: &mut World) -> Vec<ExtractedDynamicMesh3D> {
    let mut state: SystemState<(
        Query<'_, '_, (Entity, &'static WorldTransform, &'static DynamicMesh3D)>,
        SceneHierarchy<'_, '_>,
    )> = SystemState::new(world);
    let (query, hierarchy) = state.get(world).expect("valid dynamic mesh query state");
    let mut out = Vec::new();
    for (entity, wt, dm) in query.iter() {
        if !dm.visible || dm.vertices.is_empty() || dm.indices.is_empty() || !hierarchy.is_active(entity) {
            continue;
        }
        let verts = Arc::from(dm.vertices.as_slice());
        let inds = Arc::from(dm.indices.as_slice());
        out.push(build_extracted(entity, wt.to_mat4(), dm, verts, inds));
    }
    out.sort_by_key(|m| m.entity.to_bits());
    out
}

/// Query-based extraction matching `extract_terrains` inside `extract_scene_system`.
/// Reuses `Arc<[CookedVertex]>` / `Arc<[u32]>` from the prior frame when `revision` is unchanged.
pub(crate) fn extract_dynamic_meshes_query(
    out: &mut crate::ExtractedScene,
    mut authority: Option<&mut crate::ExtractedScene>,
    query: &Query<'_, '_, (Entity, &'static WorldTransform, &'static DynamicMesh3D)>,
    hierarchy: &SceneHierarchy<'_, '_>,
    display: Option<&RuntimeDisplayTransforms>,
) {
    let prev: HashMap<u64, (u64, Arc<[CookedVertex]>, Arc<[u32]>)> = out
        .dynamic_meshes
        .drain(..)
        .map(|m| (m.entity.to_bits(), (m.revision, m.vertices, m.indices)))
        .collect();
    if let Some(scene) = authority.as_mut() {
        scene.dynamic_meshes.clear();
    }
    for (entity, wt, dm) in query.iter() {
        if !dm.visible || dm.vertices.is_empty() || dm.indices.is_empty() || !hierarchy.is_active(entity) {
            continue;
        }
        let key = entity.to_bits();
        let (verts, inds) = match prev.get(&key) {
            Some((rev, v, i)) if *rev == dm.revision && v.len() == dm.vertices.len() && i.len() == dm.indices.len() => {
                (Arc::clone(v), Arc::clone(i))
            }
            _ => (Arc::from(dm.vertices.as_slice()), Arc::from(dm.indices.as_slice())),
        };
        let disp_mat = crate::display_transform(display, entity, wt).to_mat4();
        if let Some(scene) = authority.as_mut() {
            scene.dynamic_meshes.push(build_extracted(entity, wt.to_mat4(), dm, Arc::clone(&verts), Arc::clone(&inds)));
        }
        out.dynamic_meshes.push(build_extracted(entity, disp_mat, dm, verts, inds));
    }
    out.dynamic_meshes.sort_by_key(|m| m.entity.to_bits());
    if let Some(scene) = authority.as_mut() {
        scene.dynamic_meshes.sort_by_key(|m| m.entity.to_bits());
    }
}

/// Pack an `ExtractedDynamicMesh3D` into a standard untextured PBR `GpuDrawObject`.
/// Layer `0` is the built-in untextured fallback in `MaterialTextureBank` (solid white / flat normal / unit ORM).
pub(crate) fn pack_dynamic_mesh_draw_object(
    dm: &ExtractedDynamicMesh3D,
    receiver_layer: u32,
) -> GpuDrawObject {
    GpuDrawObject {
        model: dm.model.to_cols_array_2d(),
        base_color: dm.base_color,
        mr_model: [dm.metallic.clamp(0.0, 1.0), dm.roughness.clamp(0.04, 1.0), 0.0, 0.0],
        emissive: [0.0; 4],
        uv_st: [1.0, 1.0, 0.0, 0.0],
        flags: [
            if dm.receive_shadows { 1.0 } else { 0.0 },
            1.0,
            if dm.cast_shadows { 1.0 } else { 0.0 },
            0.0,
        ],
        tex_extra: [0.0, 0.0, 0.0, if dm.double_sided { 1.0 } else { 0.0 }],
        skin_info: [0, 0, 0, receiver_layer],
        lod_fade: [0.0; 4],
        wind_sway: [0.0; 4],
        clearcoat_aniso: [0.0; 4],
        subsurface_color: [0.0; 4],
        subsurface_params: [0.0; 4],
        morph_info: [0; 4],
        lightmap_uv_st: [1.0, 1.0, 0.0, 0.0],
        lightmap_params: [0.0; 4],
        custom_params: [[0.0; 4]; 4],
    }
}

struct DynamicMeshGpuCache {
    revision: u64,
    vb: wgpu::Buffer,
    vb_cap: usize,
    ib: wgpu::Buffer,
    ib_cap: usize,
    index_count: u32,
    obj_idx: u32,
    double_sided: bool,
    cast_shadows: bool,
    receiver_layer: u32,
    last_model: [[f32; 4]; 4],
}

fn should_draw_dynamic_shadow(cast_shadows: bool, index_count: u32, receiver_layer: u32, light_layer_mask: u32) -> bool {
    cast_shadows && index_count > 0 && (receiver_layer & light_layer_mask) != 0
}

/// Per-renderer GPU buffer cache for `DynamicMesh3D` entities.
///
/// Lock order invariant: always lock `caches` before `draw_order`.
pub(crate) struct DynamicMeshPipelines {
    caches: Mutex<HashMap<u64, DynamicMeshGpuCache>>,
    draw_order: Mutex<Vec<u64>>,
}

impl DynamicMeshPipelines {
    pub(crate) fn new() -> Self {
        Self {
            caches: Mutex::new(HashMap::new()),
            draw_order: Mutex::new(Vec::new()),
        }
    }

    fn alloc_buffer(gpu: &GpuDevice, label: &str, bytes: usize, usage: wgpu::BufferUsages) -> (wgpu::Buffer, usize) {
        let cap = bytes.next_power_of_two().max(64);
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: cap as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        (buf, cap)
    }

    /// Synchronize per-entity GPU vertex/index buffers with this frame's extracted meshes.
    /// Drops buffers for any entity no longer present. Returns `true` when shadow maps must invalidate.
    pub(crate) fn prepare_dynamic_meshes(
        &self,
        gpu: &GpuDevice,
        meshes: &[ExtractedDynamicMesh3D],
        obj_indices: &[Option<u32>],
        receiver_layers: &HashMap<Entity, me_ecs::SceneLayer>,
    ) -> bool {
        let mut caches = self.caches.lock().unwrap();
        let mut draw_order = self.draw_order.lock().unwrap();
        let before_count = caches.len();
        let mut any_dirty = false;
        let mut alive = HashSet::with_capacity(meshes.len());
        draw_order.clear();
        draw_order.reserve(meshes.len());

        for (mesh, opt_obj_idx) in meshes.iter().zip(obj_indices.iter()) {
            let Some(obj_idx) = *opt_obj_idx else { continue; };
            if mesh.vertices.is_empty() || mesh.indices.is_empty() { continue; }
            let key = mesh.entity.to_bits();
            let receiver_layer = receiver_layers.get(&mesh.entity).copied().unwrap_or_default().mask();
            let vb_bytes = std::mem::size_of_val(mesh.vertices.as_ref());
            let ib_bytes = std::mem::size_of_val(mesh.indices.as_ref());
            let model_cols = mesh.model.to_cols_array_2d();

            let mut need_upload = false;
            if let Some(cache) = caches.get_mut(&key) {
                if vb_bytes > cache.vb_cap {
                    let (vb, cap) = Self::alloc_buffer(gpu, "me-render-dynmesh-vb", vb_bytes, wgpu::BufferUsages::VERTEX);
                    cache.vb = vb;
                    cache.vb_cap = cap;
                    need_upload = true;
                }
                if ib_bytes > cache.ib_cap {
                    let (ib, cap) = Self::alloc_buffer(gpu, "me-render-dynmesh-ib", ib_bytes, wgpu::BufferUsages::INDEX);
                    cache.ib = ib;
                    cache.ib_cap = cap;
                    need_upload = true;
                }
                if cache.revision != mesh.revision {
                    need_upload = true;
                    any_dirty = true;
                }
                if cache.last_model != model_cols
                    || cache.cast_shadows != mesh.cast_shadows
                    || cache.double_sided != mesh.double_sided
                    || cache.receiver_layer != receiver_layer
                {
                    any_dirty = true;
                }
                if need_upload {
                    gpu.queue.write_buffer(&cache.vb, 0, bytemuck::cast_slice(&mesh.vertices));
                    gpu.queue.write_buffer(&cache.ib, 0, bytemuck::cast_slice(&mesh.indices));
                    cache.revision = mesh.revision;
                    any_dirty = true;
                }
                cache.index_count = mesh.indices.len() as u32;
                cache.obj_idx = obj_idx;
                cache.double_sided = mesh.double_sided;
                cache.cast_shadows = mesh.cast_shadows;
                cache.receiver_layer = receiver_layer;
                cache.last_model = model_cols;
            } else {
                let (vb, vb_cap) = Self::alloc_buffer(gpu, "me-render-dynmesh-vb", vb_bytes, wgpu::BufferUsages::VERTEX);
                let (ib, ib_cap) = Self::alloc_buffer(gpu, "me-render-dynmesh-ib", ib_bytes, wgpu::BufferUsages::INDEX);
                gpu.queue.write_buffer(&vb, 0, bytemuck::cast_slice(&mesh.vertices));
                gpu.queue.write_buffer(&ib, 0, bytemuck::cast_slice(&mesh.indices));
                caches.insert(
                    key,
                    DynamicMeshGpuCache {
                        revision: mesh.revision,
                        vb,
                        vb_cap,
                        ib,
                        ib_cap,
                        index_count: mesh.indices.len() as u32,
                        obj_idx,
                        double_sided: mesh.double_sided,
                        cast_shadows: mesh.cast_shadows,
                        receiver_layer,
                        last_model: model_cols,
                    },
                );
                any_dirty = true;
            }
            alive.insert(key);
            draw_order.push(key);
        }

        caches.retain(|k, _| alive.contains(k));
        if caches.len() != before_count {
            any_dirty = true;
        }
        any_dirty
    }

    /// Issue forward PBR draws for all active dynamic meshes. Caller must have Group 0 bound.
    pub(crate) fn draw_forward(
        &self,
        gpu: &GpuDevice,
        pipelines: &SharedPipelines,
        pass: &mut wgpu::RenderPass<'_>,
        msaa: bool,
        has_receiver: bool,
    ) -> u32 {
        let caches = self.caches.lock().unwrap();
        let draw_order = self.draw_order.lock().unwrap();
        let mut drawn = 0u32;
        for key in draw_order.iter() {
            let Some(entry) = caches.get(key) else { continue; };
            if entry.index_count == 0 { continue; }
            let pipe = pipelines.forward.get_with_receiver(
                gpu,
                msaa,
                ForwardMode::opaque(entry.double_sided, false),
                false,
                has_receiver,
            );
            pass.set_pipeline(&pipe.raw);
            pass.set_vertex_buffer(0, entry.vb.slice(..));
            pass.set_index_buffer(entry.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..entry.index_count, 0, entry.obj_idx..(entry.obj_idx + 1));
            drawn += 1;
        }
        drawn
    }

    /// Issue shadow draws for all shadow-casting dynamic meshes matching `light_layer_mask`.
    /// Caller must have Group 0 bound.
    pub(crate) fn draw_shadow(
        &self,
        gpu: &GpuDevice,
        pipelines: &SharedPipelines,
        pass: &mut wgpu::RenderPass<'_>,
        point: bool,
        light_layer_mask: u32,
    ) -> u32 {
        let caches = self.caches.lock().unwrap();
        let draw_order = self.draw_order.lock().unwrap();
        let mut drawn = 0u32;
        for key in draw_order.iter() {
            let Some(entry) = caches.get(key) else { continue; };
            if !should_draw_dynamic_shadow(entry.cast_shadows, entry.index_count, entry.receiver_layer, light_layer_mask) {
                continue;
            }
            let pipe = if point {
                pipelines.point_shadow_pipeline(gpu, entry.double_sided, false)
            } else {
                pipelines.shadow_pipeline(gpu, entry.double_sided, false)
            };
            pass.set_pipeline(&pipe.raw);
            pass.set_vertex_buffer(0, entry.vb.slice(..));
            pass.set_index_buffer(entry.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..entry.index_count, 0, entry.obj_idx..(entry.obj_idx + 1));
            drawn += 1;
        }
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Vec3;
    use me_ecs::SceneActive;

    fn sample_tri() -> (Vec<CookedVertex>, Vec<u32>) {
        let v = |p: [f32; 3]| CookedVertex {
            position: p,
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            tangent: [1.0, 0.0, 0.0, 1.0],
        };
        (
            vec![v([0.0, 0.0, 0.0]), v([1.0, 0.0, 0.0]), v([0.0, 0.0, 1.0])],
            vec![0, 1, 2],
        )
    }

    #[test]
    fn extract_respects_world_space_visibility_and_empty_meshes() {
        let mut world = World::new();
        let (verts, idx) = sample_tri();
        let xf = WorldTransform::from_affine(glam::Affine3A::from_translation(Vec3::new(3.0, 4.0, 5.0)));

        let local_e = world.spawn((
            xf,
            DynamicMesh3D {
                revision: 7,
                vertices: verts.clone(),
                indices: idx.clone(),
                use_world_space: false,
                base_color: [0.2, 0.4, 0.6, 1.0],
                ..Default::default()
            },
        )).id();

        let world_e = world.spawn((
            xf,
            DynamicMesh3D {
                revision: 9,
                vertices: verts.clone(),
                indices: idx.clone(),
                use_world_space: true,
                ..Default::default()
            },
        )).id();

        // Invisible, inactive, empty vertices, and empty indices must all be skipped.
        world.spawn((xf, DynamicMesh3D { visible: false, vertices: verts.clone(), indices: idx.clone(), ..Default::default() }));
        world.spawn((xf, SceneActive(false), DynamicMesh3D { vertices: verts.clone(), indices: idx.clone(), ..Default::default() }));
        world.spawn((xf, DynamicMesh3D { vertices: Vec::new(), indices: idx, ..Default::default() }));
        world.spawn((xf, DynamicMesh3D { vertices: verts, indices: Vec::new(), ..Default::default() }));

        let extracted = extract_dynamic_meshes(&mut world);
        assert_eq!(extracted.len(), 2);

        let local = extracted.iter().find(|m| m.entity == local_e).expect("local entity extracted");
        assert_eq!(local.revision, 7);
        assert_eq!(local.model, xf.to_mat4());
        assert_eq!(local.base_color, [0.2, 0.4, 0.6, 1.0]);

        let ws = extracted.iter().find(|m| m.entity == world_e).expect("world-space entity extracted");
        assert_eq!(ws.revision, 9);
        assert_eq!(ws.model, Mat4::IDENTITY);
    }

    #[test]
    fn pack_draw_object_uses_untextured_pbr_defaults_and_clamps_roughness() {
        let (verts, idx) = sample_tri();
        let model = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let dm = ExtractedDynamicMesh3D {
            entity: Entity::PLACEHOLDER,
            model,
            revision: 3,
            vertices: Arc::from(verts),
            indices: Arc::from(idx),
            base_color: [0.8, 0.3, 0.1, 1.0],
            metallic: 1.5,
            roughness: 0.0,
            double_sided: true,
            cast_shadows: true,
            receive_shadows: false,
        };
        let obj = pack_dynamic_mesh_draw_object(&dm, 1 << 4);
        assert_eq!(obj.model, model.to_cols_array_2d());
        assert_eq!(obj.base_color, [0.8, 0.3, 0.1, 1.0]);
        assert_eq!(obj.mr_model, [1.0, 0.04, 0.0, 0.0]);
        assert_eq!(obj.emissive, [0.0; 4]);
        assert_eq!(obj.uv_st, [1.0, 1.0, 0.0, 0.0]);
        assert_eq!(obj.flags, [0.0, 1.0, 1.0, 0.0]);
        assert_eq!(obj.tex_extra, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(obj.skin_info, [0, 0, 0, 1 << 4]);
        assert_eq!(obj.morph_info, [0; 4]);
    }

    #[test]
    fn shadow_filter_respects_light_layer_mask() {
        assert!(should_draw_dynamic_shadow(true, 3, 1, 1));
        assert!(should_draw_dynamic_shadow(true, 3, 1 << 2, 0b101));
        assert!(!should_draw_dynamic_shadow(true, 3, 1 << 2, 0b011));
        assert!(!should_draw_dynamic_shadow(false, 3, 1, u32::MAX));
        assert!(!should_draw_dynamic_shadow(true, 0, 1, u32::MAX));
    }
}
