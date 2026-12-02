//! Dependency-aware content-addressed Cooker (`BLAKE3` -> `.mengine/cache/<hash>.mcook`):
//! - `.mcook` layout: `[8B magic][32B blake3][4B hdr_len][rkyv header (zero-copy mmap)][zstd payload]`
//! - Textures: fast ISPC BC7 (sRGB/RGBA) & BC5 (Normal) + box-filter mipmap chain
//! - Meshes: glTF/GLB -> packed `CookedVertex` + indices + AABB + bounding sphere
//! - Cache GC: enforces bounded disk budget by LRU eviction.

use crate::AssetError;
use bytemuck::{Pod, Zeroable};
use memmap2::Mmap;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use std::fs::File;
use std::path::{Path, PathBuf};

pub mod audio;
mod sprite;
pub use sprite::{cook_sprite, import_sprite, import_sprite_readonly};
pub(crate) use sprite::{decode_sprite_rgba8, write_atlas_page};

const MCOOK_MAGIC: &[u8; 8] = b"MECOOK02";
const COOKER_VERSION: u32 = 2;

/// Dependency-aware content hash key for `.mengine/cache/`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct CookKey(pub [u8; 32]);

impl CookKey {
    pub fn compute(primary_bytes: &[u8], dep_hashes: &[[u8; 32]], settings_tag: &[u8]) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&COOKER_VERSION.to_le_bytes());
        hasher.update(settings_tag);
        hasher.update(primary_bytes);
        let mut sorted_deps = dep_hashes.to_vec();
        sorted_deps.sort();
        for dep in &sorted_deps {
            hasher.update(dep);
        }
        Self(*hasher.finalize().as_bytes())
    }

    pub fn hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for b in self.0 {
            use std::fmt::Write;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum CookedTextureFormat {
    Bc7RgbaSrgb,
    Bc7RgbaUnorm,
    Bc5RgUnorm,
    Rgba8Srgb,
    Rgba8Unorm,
}

#[derive(Clone, Copy, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
pub struct MipSlice {
    pub width: u32,
    pub height: u32,
    pub offset: u32,
    pub byte_len: u32,
}

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
struct CookedTextureHeader {
    width: u32,
    height: u32,
    format: CookedTextureFormat,
    mips: Vec<MipSlice>,
}

#[derive(Clone, Debug)]
pub struct CookedTexture {
    pub width: u32,
    pub height: u32,
    pub format: CookedTextureFormat,
    pub mips: Vec<MipSlice>,
    pub data: Vec<u8>,
}

/// Packed 48-byte GPU vertex (`pos`, `normal`, `uv`, `tangent`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct CookedVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub tangent: [f32; 4],
}

const _: () = assert!(size_of::<CookedVertex>() == 48);

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(derive(Debug))]
struct CookedMeshHeader {
    vertex_count: u32,
    index_count: u32,
    aabb_min: [f32; 3],
    aabb_max: [f32; 3],
    sphere_center: [f32; 3],
    sphere_radius: f32,
}

#[derive(Clone, Debug, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct CookedMesh {
    pub vertices: Vec<CookedVertex>,
    pub indices: Vec<u32>,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub sphere_center: [f32; 3],
    pub sphere_radius: f32,
}

/// Content-addressed `.mengine/cache/` disk manager with LRU size GC.
pub struct CookCache {
    root: PathBuf,
    max_bytes: u64,
}

impl CookCache {
    pub fn new(root: impl Into<PathBuf>, max_bytes: u64) -> Result<Self, AssetError> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        Ok(Self { root, max_bytes })
    }

    pub fn path_for(&self, key: CookKey) -> PathBuf {
        let hex = key.hex();
        self.root.join(&hex[..2]).join(format!("{hex}.mcook"))
    }

    pub fn contains(&self, key: CookKey) -> bool {
        self.path_for(key).is_file()
    }

    pub fn write_mcook(&self, key: CookKey, header_bytes: &[u8], payload: &[u8]) -> Result<PathBuf, AssetError> {
        let target = self.path_for(key);
        let file_bytes = encode_mcook(header_bytes, payload)?;
        if let Some(parent) = target.parent() { std::fs::create_dir_all(parent)?; }
        let tmp = target.with_extension(format!("mcook.{}.tmp", crate::file::unique_name()));
        if let Err(err) = std::fs::write(&tmp, &file_bytes).and_then(|()| std::fs::rename(&tmp, &target)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }
        Ok(target)
    }

    /// Evict least-recently-modified `.mcook` files when disk cache exceeds `max_bytes`.
    pub fn run_gc(&self) -> Result<u64, AssetError> {
        let mut entries: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
        let mut total_bytes = 0u64;
        if let Ok(shards) = std::fs::read_dir(&self.root) {
            for shard in shards.flatten() {
                if !shard.path().is_dir() {
                    continue;
                }
                if let Ok(files) = std::fs::read_dir(shard.path()) {
                    for f in files.flatten() {
                        let p = f.path();
                        if p.extension().and_then(|e| e.to_str()) != Some("mcook") {
                            continue;
                        }
                        if let Ok(meta) = f.metadata() {
                            let len = meta.len();
                            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                            total_bytes += len;
                            entries.push((p, len, mtime));
                        }
                    }
                }
            }
        }
        if total_bytes <= self.max_bytes {
            return Ok(0);
        }
        entries.sort_by_key(|(_, _, mtime)| *mtime);
        let mut freed = 0u64;
        for (path, len, _) in entries {
            if total_bytes.saturating_sub(freed) <= self.max_bytes {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                freed += len;
            }
        }
        Ok(freed)
    }
}

fn write_mcook(target: &Path, header_bytes: &[u8], payload: &[u8]) -> Result<(), AssetError> {
    crate::file::atomic_write(target, &encode_mcook(header_bytes, payload)?)
}

fn encode_mcook(header_bytes: &[u8], payload: &[u8]) -> Result<Vec<u8>, AssetError> {
    let compressed = zstd::stream::encode_all(payload, 3)?;
    let mut body = Vec::with_capacity(4 + header_bytes.len() + compressed.len());
    body.extend_from_slice(&(header_bytes.len() as u32).to_le_bytes());
    body.extend_from_slice(header_bytes);
    body.extend_from_slice(&compressed);

    let checksum = blake3::hash(&body);
    let mut file_bytes = Vec::with_capacity(8 + 32 + body.len());
    file_bytes.extend_from_slice(MCOOK_MAGIC);
    file_bytes.extend_from_slice(checksum.as_bytes());
    file_bytes.extend_from_slice(&body);
    Ok(file_bytes)
}

pub(crate) fn read_mcook_parts(path: &Path) -> Result<(Vec<u8>, Vec<u8>), AssetError> {
    let file = File::open(path)?;
    // SAFETY: `.mcook` artifacts are written atomically via rename and immutable once published.
    let mmap = unsafe { Mmap::map(&file)? };
    if mmap.len() < 44 || &mmap[..8] != MCOOK_MAGIC {
        return Err(AssetError::CorruptCooked("invalid magic or header length".into()));
    }
    let stored_hash = &mmap[8..40];
    let body = &mmap[40..];
    let actual_hash = blake3::hash(body);
    if actual_hash.as_bytes() != stored_hash {
        return Err(AssetError::CorruptCooked("BLAKE3 checksum mismatch".into()));
    }
    let hdr_len = u32::from_le_bytes(body[0..4].try_into().unwrap()) as usize;
    if 4 + hdr_len > body.len() {
        return Err(AssetError::CorruptCooked("truncated rkyv header".into()));
    }
    let header = body[4..4 + hdr_len].to_vec();
    let payload = zstd::stream::decode_all(&body[4 + hdr_len..])?;
    Ok((header, payload))
}

/// Cook raw RGBA8 image into BC7 (ultra-fast ISPC SIMD profile) with full mipmap chain.
pub fn cook_texture_bc7(
    cache: &CookCache,
    key: CookKey,
    width: u32,
    height: u32,
    rgba: &[u8],
    srgb: bool,
    generate_mips: bool,
) -> Result<CookedTexture, AssetError> {
    if cache.contains(key) {
        return load_cooked_texture(&cache.path_for(key));
    }

    let format = if srgb {
        CookedTextureFormat::Bc7RgbaSrgb
    } else {
        CookedTextureFormat::Bc7RgbaUnorm
    };
    let (mips, data) = encode_bc7_mip_chain(width, height, rgba, generate_mips);
    let header = CookedTextureHeader {
        width,
        height,
        format,
        mips: mips.clone(),
    };
    let hdr_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    cache.write_mcook(key, &hdr_bytes, &data)?;

    Ok(CookedTexture {
        width,
        height,
        format,
        mips,
        data,
    })
}

/// Cook tangent-space normal map RGBA8 into BC5 (RG two-channel high-precision normal compression).
pub fn cook_texture_bc5_normal(
    cache: &CookCache,
    key: CookKey,
    width: u32,
    height: u32,
    rgba: &[u8],
    generate_mips: bool,
) -> Result<CookedTexture, AssetError> {
    if cache.contains(key) {
        return load_cooked_texture(&cache.path_for(key));
    }

    let mut cur_w = width.max(4).next_multiple_of(4);
    let mut cur_h = height.max(4).next_multiple_of(4);
    let mut cur_rgba = pad_to_multiple_of_4(width, height, rgba);
    let mut data = Vec::new();
    let mut mips = Vec::new();

    loop {
        let mut rg = Vec::with_capacity((cur_w * cur_h * 2) as usize);
        for px in cur_rgba.as_chunks::<4>().0 {
            rg.push(px[0]);
            rg.push(px[1]);
        }
        let surface = intel_tex_2::RgSurface {
            data: &rg,
            width: cur_w,
            height: cur_h,
            stride: cur_w * 2,
        };
        let block_bytes = intel_tex_2::bc5::compress_blocks(&surface);
        let offset = data.len() as u32;
        let byte_len = block_bytes.len() as u32;
        data.extend_from_slice(&block_bytes);
        mips.push(MipSlice {
            width: cur_w,
            height: cur_h,
            offset,
            byte_len,
        });
        if !generate_mips || (cur_w <= 4 && cur_h <= 4) {
            break;
        }
        let next_w = (cur_w / 2).max(4);
        let next_h = (cur_h / 2).max(4);
        cur_rgba = downsample_box_2x2(cur_w, cur_h, &cur_rgba, next_w, next_h);
        cur_w = next_w;
        cur_h = next_h;
    }

    let header = CookedTextureHeader {
        width: mips[0].width,
        height: mips[0].height,
        format: CookedTextureFormat::Bc5RgUnorm,
        mips: mips.clone(),
    };
    let hdr_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    cache.write_mcook(key, &hdr_bytes, &data)?;

    Ok(CookedTexture {
        width: header.width,
        height: header.height,
        format: header.format,
        mips,
        data,
    })
}

pub fn load_cooked_texture(path: &Path) -> Result<CookedTexture, AssetError> {
    let (hdr_bytes, data) = read_mcook_parts(path)?;
    // Full `rkyv::bytecheck` validation protects against malformed cache artifacts.
    let archived = rkyv::access::<ArchivedCookedTextureHeader, rkyv::rancor::Error>(&hdr_bytes)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    let header: CookedTextureHeader =
        rkyv::deserialize::<CookedTextureHeader, rkyv::rancor::Error>(archived)
            .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    Ok(CookedTexture {
        width: header.width,
        height: header.height,
        format: header.format,
        mips: header.mips,
        data,
    })
}

fn encode_bc7_mip_chain(
    width: u32,
    height: u32,
    rgba: &[u8],
    generate_mips: bool,
) -> (Vec<MipSlice>, Vec<u8>) {
    let mut cur_w = width.max(4).next_multiple_of(4);
    let mut cur_h = height.max(4).next_multiple_of(4);
    let mut cur_rgba = pad_to_multiple_of_4(width, height, rgba);
    let mut data = Vec::new();
    let mut mips = Vec::new();
    let settings = intel_tex_2::bc7::alpha_ultra_fast_settings();

    loop {
        let surface = intel_tex_2::RgbaSurface {
            data: &cur_rgba,
            width: cur_w,
            height: cur_h,
            stride: cur_w * 4,
        };
        let block_bytes = intel_tex_2::bc7::compress_blocks(&settings, &surface);
        let offset = data.len() as u32;
        let byte_len = block_bytes.len() as u32;
        data.extend_from_slice(&block_bytes);
        mips.push(MipSlice {
            width: cur_w,
            height: cur_h,
            offset,
            byte_len,
        });
        if !generate_mips || (cur_w <= 4 && cur_h <= 4) {
            break;
        }
        let next_w = (cur_w / 2).max(4).next_multiple_of(4);
        let next_h = (cur_h / 2).max(4).next_multiple_of(4);
        cur_rgba = downsample_box_2x2(cur_w, cur_h, &cur_rgba, next_w, next_h);
        cur_w = next_w;
        cur_h = next_h;
    }
    (mips, data)
}

fn pad_to_multiple_of_4(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let tw = width.max(4).next_multiple_of(4);
    let th = height.max(4).next_multiple_of(4);
    if tw == width && th == height && rgba.len() == (width * height * 4) as usize {
        return rgba.to_vec();
    }
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th {
        let sy = y.min(height.saturating_sub(1));
        for x in 0..tw {
            let sx = x.min(width.saturating_sub(1));
            let src = ((sy * width + sx) * 4) as usize;
            let dst = ((y * tw + x) * 4) as usize;
            if src + 4 <= rgba.len() {
                out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
    }
    out
}

fn downsample_box_2x2(sw: u32, sh: u32, src: &[u8], dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        let sy0 = (y * 2).min(sh - 1);
        let sy1 = (sy0 + 1).min(sh - 1);
        for x in 0..dw {
            let sx0 = (x * 2).min(sw - 1);
            let sx1 = (sx0 + 1).min(sw - 1);
            let mut acc = [0u32; 4];
            for (px, py) in [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)] {
                let idx = ((py * sw + px) * 4) as usize;
                for c in 0..4 {
                    acc[c] += src[idx + c] as u32;
                }
            }
            let dst = ((y * dw + x) * 4) as usize;
            for c in 0..4 {
                out[dst + c] = (acc[c] >> 2) as u8;
            }
        }
    }
    out
}

/// Cook a glTF/GLB file into a flat indexed `CookedMesh` with AABB & bounding sphere.
pub fn cook_gltf_mesh(
    cache: &CookCache,
    key: CookKey,
    gltf_path: &Path,
) -> Result<CookedMesh, AssetError> {
    if cache.contains(key) {
        return load_cooked_mesh(&cache.path_for(key));
    }

    let cooked = cook_gltf_mesh_uncached(gltf_path)?;
    let header = CookedMeshHeader {
        vertex_count: cooked.vertices.len() as u32,
        index_count: cooked.indices.len() as u32,
        aabb_min: cooked.aabb_min,
        aabb_max: cooked.aabb_max,
        sphere_center: cooked.sphere_center,
        sphere_radius: cooked.sphere_radius,
    };
    let hdr_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&header)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;

    let v_bytes = bytemuck::cast_slice(&cooked.vertices);
    let i_bytes = bytemuck::cast_slice(&cooked.indices);
    let mut payload = Vec::with_capacity(v_bytes.len() + i_bytes.len());
    payload.extend_from_slice(v_bytes);
    payload.extend_from_slice(i_bytes);
    cache.write_mcook(key, &hdr_bytes, &payload)?;

    Ok(cooked)
}

/// Cook a glTF/GLB file directly into a `CookedMesh` with smooth welded OpenGL-Y UV tangents.
pub fn cook_gltf_mesh_uncached(gltf_path: &Path) -> Result<CookedMesh, AssetError> {
    let (doc, buffers, _) =
        gltf::import(gltf_path).map_err(|e| AssetError::Gltf(e.to_string()))?;
    Ok(cook_gltf_geometry(doc.meshes(), &buffers, |_, _| {}))
}

pub(crate) fn cook_gltf_geometry<'a>(
    meshes: impl Iterator<Item = gltf::Mesh<'a>>,
    buffers: &[gltf::buffer::Data],
    mut record_vertices: impl FnMut(usize, usize),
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
            record_vertices(vertices.len(), pos_vec.len());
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

fn compute_uv_tangents(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
    out_tangents: &mut [[f32; 4]],
) {
    use std::collections::HashMap;
    let n_verts = positions.len();
    // Weld tangent accumulation across unwelded duplicate vertices sharing the same (pos, normal,
    // UV-handedness) so smooth curved metals (e.g., Winged Victory) have zero polygonal seams.
    let mut vert_group: Vec<u32> = vec![u32::MAX; n_verts];
    let mut group_map: HashMap<([i32; 3], [i16; 3], i8), u32> = HashMap::with_capacity(n_verts / 2 + 1);
    let mut tan1: Vec<[f32; 3]> = Vec::with_capacity(n_verts / 2 + 1);
    let mut tan2: Vec<[f32; 3]> = Vec::with_capacity(n_verts / 2 + 1);

    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= n_verts || i1 >= n_verts || i2 >= n_verts {
            continue;
        }
        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        let uv0 = uvs.get(i0).copied().unwrap_or([0.0, 0.0]);
        let uv1 = uvs.get(i1).copied().unwrap_or([0.0, 0.0]);
        let uv2 = uvs.get(i2).copied().unwrap_or([0.0, 0.0]);
        let (x1, y1, z1) = (p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]);
        let (x2, y2, z2) = (p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]);
        let (s1, t1) = (uv1[0] - uv0[0], uv1[1] - uv0[1]);
        let (s2, t2) = (uv2[0] - uv0[0], uv2[1] - uv0[1]);
        let denom = s1 * t2 - s2 * t1;
        if denom.abs() < 1e-10 {
            continue;
        }
        let sign = if denom < 0.0 { -1.0f32 } else { 1.0f32 };
        let handed: i8 = if denom < 0.0 { -1 } else { 1 };
        // Area-weighted tangent (+u) and OpenGL +Y bitangent (-v, pointing UP in image space)
        let sdir = [
            (t2 * x1 - t1 * x2) * sign,
            (t2 * y1 - t1 * y2) * sign,
            (t2 * z1 - t1 * z2) * sign,
        ];
        let tdir = [
            (s2 * x1 - s1 * x2) * sign,
            (s2 * y1 - s1 * y2) * sign,
            (s2 * z1 - s1 * z2) * sign,
        ];
        for idx in [i0, i1, i2] {
            let p = positions[idx];
            let n = normals.get(idx).copied().unwrap_or([0.0, 1.0, 0.0]);
            let key = (
                [
                    (p[0] * 10_000.0).round() as i32,
                    (p[1] * 10_000.0).round() as i32,
                    (p[2] * 10_000.0).round() as i32,
                ],
                [
                    (n[0] * 256.0).round() as i16,
                    (n[1] * 256.0).round() as i16,
                    (n[2] * 256.0).round() as i16,
                ],
                handed,
            );
            let gid = *group_map.entry(key).or_insert_with(|| {
                let id = tan1.len() as u32;
                tan1.push([0.0; 3]);
                tan2.push([0.0; 3]);
                id
            });
            vert_group[idx] = gid;
            let g = gid as usize;
            tan1[g][0] += sdir[0];
            tan1[g][1] += sdir[1];
            tan1[g][2] += sdir[2];
            tan2[g][0] += tdir[0];
            tan2[g][1] += tdir[1];
            tan2[g][2] += tdir[2];
        }
    }

    for i in 0..n_verts {
        let n = normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
        let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        let (nx, ny, nz) = (n[0] / n_len, n[1] / n_len, n[2] / n_len);
        let gid = vert_group[i];
        let (t, b) = if gid != u32::MAX {
            (tan1[gid as usize], tan2[gid as usize])
        } else {
            ([0.0; 3], [0.0; 3])
        };
        let dot = nx * t[0] + ny * t[1] + nz * t[2];
        let (mut tx, mut ty, mut tz) = (t[0] - nx * dot, t[1] - ny * dot, t[2] - nz * dot);
        let t_len = (tx * tx + ty * ty + tz * tz).sqrt();
        if t_len > 1e-6 {
            tx /= t_len;
            ty /= t_len;
            tz /= t_len;
            let cx = ny * tz - nz * ty;
            let cy = nz * tx - nx * tz;
            let cz = nx * ty - ny * tx;
            let w = if cx * b[0] + cy * b[1] + cz * b[2] < 0.0 { -1.0 } else { 1.0 };
            out_tangents[i] = [tx, ty, tz, w];
        } else {
            let (ux, uy, uz) = if ny.abs() < 0.9 { (0.0, 1.0, 0.0) } else { (1.0, 0.0, 0.0) };
            let mut fx = uy * nz - uz * ny;
            let mut fy = uz * nx - ux * nz;
            let mut fz = ux * ny - uy * nx;
            let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-6);
            fx /= fl;
            fy /= fl;
            fz /= fl;
            out_tangents[i] = [fx, fy, fz, 1.0];
        }
    }
}

pub fn load_cooked_mesh(path: &Path) -> Result<CookedMesh, AssetError> {
    let (hdr_bytes, payload) = read_mcook_parts(path)?;
    let archived = rkyv::access::<ArchivedCookedMeshHeader, rkyv::rancor::Error>(&hdr_bytes)
        .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;
    let header: CookedMeshHeader =
        rkyv::deserialize::<CookedMeshHeader, rkyv::rancor::Error>(archived)
            .map_err(|e| AssetError::CorruptCooked(e.to_string()))?;

    let v_bytes_len = header.vertex_count as usize * std::mem::size_of::<CookedVertex>();
    let i_bytes_len = header.index_count as usize * std::mem::size_of::<u32>();
    if payload.len() != v_bytes_len + i_bytes_len {
        return Err(AssetError::CorruptCooked("mesh payload byte count mismatch".into()));
    }
    let vertices: Vec<CookedVertex> = bytemuck::cast_slice(&payload[..v_bytes_len]).to_vec();
    let indices: Vec<u32> = bytemuck::cast_slice(&payload[v_bytes_len..]).to_vec();

    Ok(CookedMesh {
        vertices,
        indices,
        aabb_min: header.aabb_min,
        aabb_max: header.aabb_max,
        sphere_center: header.sphere_center,
        sphere_radius: header.sphere_radius,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bc7_cook_and_warm_rkyv_mmap_roundtrip() {
        let tmp = std::env::temp_dir().join("me_asset_bc7_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let cache = CookCache::new(&tmp, 64 * 1024 * 1024).unwrap();

        let rgba = vec![180u8; 64 * 64 * 4];
        let key = CookKey::compute(&rgba, &[], b"bc7_srgb_mips");
        let cooked = cook_texture_bc7(&cache, key, 64, 64, &rgba, true, true).unwrap();
        assert_eq!(cooked.format, CookedTextureFormat::Bc7RgbaSrgb);
        assert_eq!(cooked.mips.len(), 5); // 64 -> 32 -> 16 -> 8 -> 4

        let warm = load_cooked_texture(&cache.path_for(key)).unwrap();
        assert_eq!(warm.data, cooked.data);
        assert_eq!(warm.mips.len(), cooked.mips.len());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
