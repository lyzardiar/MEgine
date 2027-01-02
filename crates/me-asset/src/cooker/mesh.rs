use super::{ArchivedCookedMeshHeader, CookKey, CookedMesh, CookedMeshHeader, CookedVertex, envelope, mesh_compress};
#[cfg(feature = "gltf-import")]
use super::CookCache;
use crate::AssetError;
use crate::meta::{MeshCompression, MeshImportSettings};
use bytemuck::Zeroable;
use std::path::Path;

#[cfg(feature = "gltf-import")]
pub(crate) use tangents::{compute_smooth_normals, compute_uv_tangents, compute_uv_tangents_vertices};
#[cfg(feature = "gltf-import")]
mod tangents;

#[cfg(feature = "gltf-import")]
pub(crate) fn compute_mesh_bounds(vertices: &[CookedVertex]) -> ([f32; 3], [f32; 3], [f32; 3], f32) {
    if vertices.is_empty() {
        return ([0.0; 3], [0.0; 3], [0.0; 3], 0.0);
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for v in vertices {
        for axis in 0..3 {
            min[axis] = min[axis].min(v.position[axis]);
            max[axis] = max[axis].max(v.position[axis]);
        }
    }
    let center = [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5, (min[2] + max[2]) * 0.5];
    let mut radius_sq = 0.0f32;
    for v in vertices {
        let dx = v.position[0] - center[0];
        let dy = v.position[1] - center[1];
        let dz = v.position[2] - center[2];
        radius_sq = radius_sq.max(dx * dx + dy * dy + dz * dz);
    }
    (min, max, center, radius_sq.sqrt())
}

#[cfg(feature = "gltf-import")]
pub(crate) fn is_obj_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("obj"))
}

#[cfg(feature = "gltf-import")]
pub(crate) fn is_fbx_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("fbx"))
}

/// Cook a glTF/GLB file into a flat indexed `CookedMesh` with AABB & bounding sphere.
#[cfg(feature = "gltf-import")]
pub fn cook_gltf_mesh(
    cache: &CookCache,
    key: CookKey,
    gltf_path: &Path,
) -> Result<CookedMesh, AssetError> {
    let target = cache.path_for(key);
    if target.is_file() {
        return load_cooked_mesh(&target);
    }

    let cooked = cook_gltf_mesh_uncached(gltf_path)?;
    let (hdr_bytes, payload) = encode_parts(&cooked)?;
    cache.write_mcook_at(&target, &hdr_bytes, &payload)?;

    Ok(cooked)
}

/// Cook a glTF/GLB/OBJ/FBX file directly into a `CookedMesh` with smooth welded OpenGL-Y UV tangents.
#[cfg(feature = "gltf-import")]
pub fn cook_gltf_mesh_uncached(gltf_path: &Path) -> Result<CookedMesh, AssetError> {
    if is_obj_path(gltf_path) {
        return crate::obj_import::cook_obj_model(gltf_path).map(|m| m.mesh);
    }
    if is_fbx_path(gltf_path) {
        return crate::fbx_import::cook_fbx_model(gltf_path).map(|m| m.mesh);
    }
    let (doc, buffers, _) =
        gltf::import(gltf_path).map_err(|e| AssetError::Gltf(e.to_string()))?;
    Ok(cook_gltf_geometry(doc.meshes(), &buffers, |_, _| {}))
}

/// Cook triangle geometry from one self-contained GLB without decoding images or opening external files.
#[cfg(feature = "gltf-import")]
pub fn cook_glb_mesh(bytes: &[u8]) -> Result<CookedMesh, AssetError> {
    cook_glb_static(bytes, false).map(|(mesh, _)| mesh)
}

/// Cook a self-contained GLB with its original encoded base map when usable.
#[cfg(feature = "gltf-import")]
pub fn cook_glb_mesh_with_albedo(bytes: &[u8]) -> Result<(CookedMesh, Option<Vec<u8>>), AssetError> {
    cook_glb_static(bytes, true)
}

#[cfg(feature = "gltf-import")]
fn cook_glb_static(bytes: &[u8], include_albedo: bool) -> Result<(CookedMesh, Option<Vec<u8>>), AssetError> {
    let (document, buffers, vertex_count, index_count) = read_static_glb(bytes)?;
    let mesh = cook_gltf_geometry(document.meshes(), &buffers, |_, _| {});
    validate_static_geometry(&mesh, vertex_count, index_count)?;
    let albedo = include_albedo.then(|| crate::gltf_skin::static_albedo(document, buffers)).flatten();
    Ok((mesh, albedo))
}

/// Cook a standalone static GLB with the primitive material sections used by Player.
#[cfg(feature = "gltf-import")]
pub fn cook_glb_static_model(bytes: &[u8]) -> Result<crate::gltf_skin::CookedGltfModel, AssetError> {
    let (document, buffers, vertex_count, index_count) = read_static_glb(bytes)?;
    let model = crate::gltf_skin::cook_static_model(document, buffers)?;
    validate_static_geometry(&model.mesh, vertex_count, index_count)?;
    Ok(model)
}

#[cfg(feature = "gltf-import")]
fn read_static_glb(bytes: &[u8]) -> Result<(gltf::Document, Vec<gltf::buffer::Data>, u32, u32), AssetError> {
    use gltf::{accessor::{DataType, Dimensions}, mesh::{Mode, Semantic}};

    let invalid = |message: &str| AssetError::Gltf(message.into());
    let gltf_error = |error: gltf::Error| AssetError::Gltf(error.to_string());
    if !bytes.starts_with(b"glTF") { return Err(invalid("expected a standalone GLB")); }
    let gltf::Gltf { document, blob } = gltf::Gltf::from_slice(bytes).map_err(gltf_error)?;
    for buffer in document.buffers() {
        if let gltf::buffer::Source::Uri(uri) = buffer.source() && !uri.starts_with("data:") {
            return Err(invalid("external buffer URI is unsupported in a standalone GLB"));
        }
    }
    for image in document.images() {
        if let gltf::image::Source::Uri { uri, .. } = image.source() && !uri.starts_with("data:") {
            return Err(invalid("external image URI is unsupported in a standalone GLB"));
        }
    }
    if document.skins().next().is_some() { return Err(invalid("GLB requires skinning")); }
    let buffers = gltf::import_buffers(&document, None, blob).map_err(gltf_error)?;
    for view in document.views() {
        if view.offset().checked_add(view.length()).is_none_or(|end| end > view.buffer().length()) {
            return Err(invalid("GLB buffer view exceeds its buffer"));
        }
    }

    let mut vertex_count = 0u32;
    let mut index_count = 0u32;
    for primitive in document.meshes().flat_map(|mesh| mesh.primitives()) {
        if primitive.mode() != Mode::Triangles { return Err(invalid("GLB mesh must use triangle primitives")); }
        let positions = primitive.get(&Semantic::Positions).ok_or_else(|| invalid("GLB primitive has no positions"))?;
        let count = u32::try_from(positions.count()).map_err(|_| invalid("too many GLB vertices"))?;
        vertex_count = vertex_count.checked_add(count).ok_or_else(|| invalid("too many GLB vertices"))?;
        for (semantic, dimensions, types) in [
            (Semantic::Positions, Dimensions::Vec3, &[DataType::F32][..]),
            (Semantic::Normals, Dimensions::Vec3, &[DataType::F32][..]),
            (Semantic::Tangents, Dimensions::Vec4, &[DataType::F32][..]),
            (Semantic::TexCoords(0), Dimensions::Vec2, &[DataType::F32, DataType::U8, DataType::U16][..]),
        ] {
            if let Some(accessor) = primitive.get(&semantic)
                && (accessor.count() != count as usize || accessor.dimensions() != dimensions || !types.contains(&accessor.data_type()) || !valid_glb_accessor(&accessor))
            {
                return Err(invalid("invalid GLB vertex accessor"));
            }
        }
        let triangles = if let Some(accessor) = primitive.indices() {
            if accessor.dimensions() != Dimensions::Scalar || !matches!(accessor.data_type(), DataType::U8 | DataType::U16 | DataType::U32) || !valid_glb_accessor(&accessor) {
                return Err(invalid("invalid GLB index accessor"));
            }
            let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| data.0.as_slice()));
            let indices = reader.read_indices().ok_or_else(|| invalid("unreadable GLB indices"))?.into_u32();
            if indices.into_iter().any(|index| index >= count) { return Err(invalid("GLB primitive index exceeds its vertex array")); }
            u32::try_from(accessor.count()).map_err(|_| invalid("too many GLB indices"))?
        } else { count };
        if triangles == 0 || triangles % 3 != 0 { return Err(invalid("invalid GLB triangle index count")); }
        index_count = index_count.checked_add(triangles).ok_or_else(|| invalid("too many GLB indices"))?;
    }
    if index_count == 0 { return Err(invalid("GLB has no triangle geometry")); }

    Ok((document, buffers, vertex_count, index_count))
}

#[cfg(feature = "gltf-import")]
fn validate_static_geometry(mesh: &CookedMesh, vertex_count: u32, index_count: u32) -> Result<(), AssetError> {
    let finite_vertices = mesh.vertices.iter().all(|v| v.position.into_iter().chain(v.normal).chain(v.uv).chain(v.tangent).all(f32::is_finite));
    let finite_bounds = [mesh.aabb_min, mesh.aabb_max, mesh.sphere_center].into_iter().flatten().all(f32::is_finite) && mesh.sphere_radius.is_finite();
    if mesh.vertices.len() != vertex_count as usize || mesh.indices.len() != index_count as usize || !finite_vertices || !finite_bounds {
        return Err(AssetError::Gltf("GLB contains unreadable or non-finite geometry".into()));
    }
    Ok(())
}

#[cfg(feature = "gltf-import")]
fn valid_glb_accessor(accessor: &gltf::Accessor<'_>) -> bool {
    let count = accessor.count();
    let size = accessor.size();
    let fits = |view: gltf::buffer::View<'_>, offset: usize, count: usize, size: usize| {
        let stride = view.stride().unwrap_or(size);
        stride >= size && count.checked_sub(1).and_then(|n| n.checked_mul(stride))
            .and_then(|len| len.checked_add(size)).and_then(|len| len.checked_add(offset)).is_some_and(|end| end <= view.length())
    };
    if count == 0 || accessor.view().is_some_and(|view| !fits(view, accessor.offset(), count, size)) { return false; }
    if let Some(sparse) = accessor.sparse() {
        let indices = sparse.indices();
        let values = sparse.values();
        sparse.count() <= count && fits(indices.view(), indices.offset(), sparse.count(), indices.index_type().size())
            && fits(values.view(), values.offset(), sparse.count(), size)
    } else { accessor.view().is_some() }
}

#[cfg(feature = "gltf-import")]
pub(crate) fn cook_gltf_geometry<'a>(
    meshes: impl Iterator<Item = gltf::Mesh<'a>>,
    buffers: &[gltf::buffer::Data],
    mut record_primitive: impl FnMut(std::ops::Range<usize>, std::ops::Range<usize>),
) -> CookedMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];

    for mesh in meshes {
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| Some(&buffers[b.index()]));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let base = vertices.len() as u32;
            let pos_vec: Vec<[f32; 3]> = positions.collect();
            let norm_vec: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; pos_vec.len()]);
            let uv_vec: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; pos_vec.len()]);
            let has_tangents = reader.read_tangents().is_some();
            let mut tan_vec: Vec<[f32; 4]> = reader
                .read_tangents()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 0.0, 0.0, 1.0]; pos_vec.len()]);
            let prim_indices: Vec<u32> = if let Some(read_idx) = reader.read_indices() {
                read_idx.into_u32().collect()
            } else {
                (0..pos_vec.len() as u32).collect()
            };
            record_primitive(vertices.len()..vertices.len() + pos_vec.len(), indices.len()..indices.len() + prim_indices.len());
            if !has_tangents {
                compute_uv_tangents(&pos_vec, &norm_vec, &uv_vec, &prim_indices, &mut tan_vec);
            }

            for (i, &p) in pos_vec.iter().enumerate() {
                for axis in 0..3 {
                    min[axis] = min[axis].min(p[axis]);
                    max[axis] = max[axis].max(p[axis]);
                }
                vertices.push(CookedVertex {
                    position: p,
                    normal: *norm_vec.get(i).unwrap_or(&[0.0, 1.0, 0.0]),
                    uv: *uv_vec.get(i).unwrap_or(&[0.0, 0.0]),
                    tangent: *tan_vec.get(i).unwrap_or(&[1.0, 0.0, 0.0, 1.0]),
                });
            }
            for idx in prim_indices {
                indices.push(base + idx);
            }
        }
    }

    if vertices.is_empty() {
        min = [0.0; 3];
        max = [0.0; 3];
    }
    let center = [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ];
    let mut radius_sq = 0.0f32;
    for v in &vertices {
        let dx = v.position[0] - center[0];
        let dy = v.position[1] - center[1];
        let dz = v.position[2] - center[2];
        radius_sq = radius_sq.max(dx * dx + dy * dy + dz * dz);
    }

    CookedMesh {
        vertices,
        indices,
        aabb_min: min,
        aabb_max: max,
        sphere_center: center,
        sphere_radius: radius_sq.sqrt(),
    }
}

fn encode_parts(mesh: &CookedMesh) -> Result<(rkyv::util::AlignedVec, Vec<u8>), AssetError> {
    let header = CookedMeshHeader {
        vertex_count: mesh.vertices.len().try_into().map_err(|_| envelope::corrupt("too many mesh vertices"))?,
        index_count: mesh.indices.len().try_into().map_err(|_| envelope::corrupt("too many mesh indices"))?,
        aabb_min: mesh.aabb_min, aabb_max: mesh.aabb_max, sphere_center: mesh.sphere_center, sphere_radius: mesh.sphere_radius,
    };
    let header = rkyv::to_bytes::<rkyv::rancor::Error>(&header).map_err(envelope::corrupt)?;
    let vertices: &[u8] = bytemuck::cast_slice(&mesh.vertices);
    let indices: &[u8] = bytemuck::cast_slice(&mesh.indices);
    let mut payload = Vec::with_capacity(vertices.len() + indices.len());
    payload.extend_from_slice(vertices);
    payload.extend_from_slice(indices);
    Ok((header, payload))
}

/// Compute the content-addressed cook key for a mesh and compression tier.
pub fn mesh_cook_key(raw_bytes: &[u8], compression: MeshCompression) -> CookKey {
    if compression == MeshCompression::Off {
        return CookKey::compute(raw_bytes, &[], b"gltf_mesh_v3");
    }
    let tag = MeshImportSettings::compression_tag(compression);
    let mut settings = Vec::with_capacity(b"gltf_mesh_v3:".len() + tag.len());
    settings.extend_from_slice(b"gltf_mesh_v3:");
    settings.extend_from_slice(tag);
    CookKey::compute(raw_bytes, &[], &settings)
}

/// Cook raw glTF/GLB bytes into the disk cache using the requested compression tier.
#[cfg(feature = "gltf-import")]
pub fn cook_gltf_mesh_with_compression(
    cache_dir: &Path,
    key: &CookKey,
    raw_bytes: &[u8],
    compression: MeshCompression,
) -> Result<CookedMesh, AssetError> {
    let cache = CookCache::new(cache_dir, u64::MAX)?;
    let target = cache.path_for(*key);
    if target.is_file() {
        return load_cooked_mesh(&target);
    }
    let cooked = cook_gltf_slice_uncached(raw_bytes)?;
    let (hdr_bytes, payload) = match compression {
        MeshCompression::Off => {
            let (h, p) = encode_parts(&cooked)?;
            (h.into_vec(), p)
        }
        level => mesh_compress::encode_quantized_parts(&cooked, level)?,
    };
    cache.write_mcook_at(&target, &hdr_bytes, &payload)?;
    Ok(cooked)
}

/// Cook already-read glTF/GLB/OBJ/FBX bytes into the disk cache without re-reading the source file.
#[cfg(feature = "gltf-import")]
pub fn cook_gltf_mesh_bytes_at(
    cache: &CookCache,
    key: CookKey,
    gltf_path: &Path,
    raw_bytes: &[u8],
    compression: MeshCompression,
) -> Result<CookedMesh, AssetError> {
    let target = cache.path_for(key);
    if target.is_file() {
        return load_cooked_mesh(&target);
    }
    let cooked = if is_obj_path(gltf_path) {
        crate::obj_import::cook_obj_bytes(raw_bytes, gltf_path.parent()).map(|m| m.mesh)?
    } else if is_fbx_path(gltf_path) {
        crate::fbx_import::cook_fbx_bytes(raw_bytes).map(|m| m.mesh)?
    } else {
        crate::gltf_skin::cook_gltf_mesh_bytes_at(raw_bytes, gltf_path.parent())?
    };
    let (hdr_bytes, payload) = match compression {
        MeshCompression::Off => {
            let (h, p) = encode_parts(&cooked)?;
            (h.into_vec(), p)
        }
        level => mesh_compress::encode_quantized_parts(&cooked, level)?,
    };
    cache.write_mcook_at(&target, &hdr_bytes, &payload)?;
    Ok(cooked)
}

/// Cook a glTF/GLB file from disk into the disk cache using the requested compression tier,
/// resolving external buffer URIs (such as `.bin` files) relative to `gltf_path`.
#[cfg(feature = "gltf-import")]
pub fn cook_gltf_mesh_path_with_compression(
    cache_dir: &Path,
    key: &CookKey,
    gltf_path: &Path,
    compression: MeshCompression,
) -> Result<CookedMesh, AssetError> {
    let cache = CookCache::new(cache_dir, u64::MAX)?;
    let target = cache.path_for(*key);
    if target.is_file() {
        return load_cooked_mesh(&target);
    }
    let cooked = cook_gltf_mesh_uncached(gltf_path)?;
    let (hdr_bytes, payload) = match compression {
        MeshCompression::Off => {
            let (h, p) = encode_parts(&cooked)?;
            (h.into_vec(), p)
        }
        level => mesh_compress::encode_quantized_parts(&cooked, level)?,
    };
    cache.write_mcook_at(&target, &hdr_bytes, &payload)?;
    Ok(cooked)
}

#[cfg(feature = "gltf-import")]
fn cook_gltf_slice_uncached(raw_bytes: &[u8]) -> Result<CookedMesh, AssetError> {
    if raw_bytes.starts_with(b"glTF") {
        return cook_glb_mesh(raw_bytes);
    }
    if crate::fbx_import::looks_like_fbx(raw_bytes) {
        return crate::fbx_import::cook_fbx_bytes(raw_bytes).map(|m| m.mesh);
    }
    let trimmed = raw_bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw_bytes);
    if !trimmed.iter().find(|b| !b.is_ascii_whitespace()).is_some_and(|&b| b == b'{') {
        return crate::obj_import::cook_obj_bytes(raw_bytes, None).map(|m| m.mesh);
    }
    let gltf::Gltf { document, blob } =
        gltf::Gltf::from_slice(raw_bytes).map_err(|e| AssetError::Gltf(e.to_string()))?;
    let buffers = gltf::import_buffers(&document, None, blob)
        .map_err(|e| AssetError::Gltf(e.to_string()))?;
    Ok(cook_gltf_geometry(document.meshes(), &buffers, |_, _| {}))
}

/// Encode an uncompressed Web mesh using the same archive as its desktop cook.
pub fn encode_cooked_mesh_bytes(mesh: &CookedMesh) -> Result<Vec<u8>, AssetError> {
    let (header, payload) = encode_parts(mesh)?;
    envelope::encode_raw(&header, &payload)
}

/// Encode a cooked mesh inside a `MECOOK2R` raw envelope (pure Rust, no zstd required).
pub fn encode_cooked_mesh_bytes_with_compression(
    mesh: &CookedMesh,
    compression: MeshCompression,
) -> Result<Vec<u8>, AssetError> {
    if compression == MeshCompression::Off {
        return encode_cooked_mesh_bytes(mesh);
    }
    let (header, payload) = mesh_compress::encode_quantized_parts(mesh, compression)?;
    envelope::encode_raw(&header, &payload)
}

pub fn load_cooked_mesh(path: &Path) -> Result<CookedMesh, AssetError> {
    envelope::read_file(path, decode_cooked_mesh_bytes)
}

pub fn decode_cooked_mesh_bytes(bytes: &[u8]) -> Result<CookedMesh, AssetError> {
    let parts = envelope::decode(bytes)?;
    if mesh_compress::is_quantized_header(parts.header) {
        return mesh_compress::decode_quantized_parts(parts.header, &parts.payload);
    }
    let aligned = envelope::aligned_header(parts.header);
    let archived = rkyv::access::<ArchivedCookedMeshHeader, rkyv::rancor::Error>(&aligned).map_err(envelope::corrupt)?;
    let header = rkyv::deserialize::<CookedMeshHeader, rkyv::rancor::Error>(archived).map_err(envelope::corrupt)?;
    let vertex_bytes = (header.vertex_count as usize).checked_mul(size_of::<CookedVertex>());
    let index_bytes = (header.index_count as usize).checked_mul(size_of::<u32>());
    let (Some(vertex_bytes), Some(index_bytes)) = (vertex_bytes, index_bytes) else { return Err(envelope::corrupt("mesh payload size overflow")); };
    if vertex_bytes.checked_add(index_bytes) != Some(parts.payload.len()) {
        return Err(envelope::corrupt("mesh payload byte count mismatch"));
    }

    // Serialized payload bytes may start on an unaligned address.
    let mut vertices = vec![CookedVertex::zeroed(); header.vertex_count as usize];
    let mut indices = vec![0; header.index_count as usize];
    bytemuck::cast_slice_mut(&mut vertices).copy_from_slice(&parts.payload[..vertex_bytes]);
    bytemuck::cast_slice_mut(&mut indices).copy_from_slice(&parts.payload[vertex_bytes..]);
    if parts.raw && indices.iter().any(|&index| index >= header.vertex_count) {
        return Err(envelope::corrupt("mesh index is outside the vertex array"));
    }
    Ok(CookedMesh { vertices, indices, aabb_min: header.aabb_min, aabb_max: header.aabb_max, sphere_center: header.sphere_center, sphere_radius: header.sphere_radius })
}
