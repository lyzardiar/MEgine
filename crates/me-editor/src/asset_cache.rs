//! Fast metadata-keyed binary caches for cooked meshes (`fast_v4`), pre-resized/pre-mipmapped
//! PBR textures, pre-convolved `Rgba16Float` HDRIs, and in-memory same-sample GPU reuse.
//!
//! Eliminates redundant GLB re-hashing, zstd decompression, JPEG/PNG re-decoding, and
//! single-threaded CPU mipmap generation so ORCA Sun Temple & Bistro load in ~1s warm and switch
//! Day <-> Night in milliseconds.

use me_asset::{cook_gltf_mesh_uncached, CookedMesh, CookedVertex};
use me_render::{
    prepare_environment_hdr_f16, prepare_texture_mips_rgba, prepared_env_hdr_byte_len,
    prepared_mip_chain_byte_len,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

const MESH_MAGIC: &[u8; 8] = b"MEMSH004";
const TEX_MAGIC: &[u8; 8] = b"METEX005";
const HDR_MAGIC: &[u8; 8] = b"MEHDR005";

#[derive(Clone)]
pub struct GpuSampleReuse {
    pub sample_rel: String,
    pub expected_mesh_count: usize,
    pub first_mesh_source: Option<String>,
    pub mesh_ids: HashMap<String, u32>,
    pub mesh_tris: HashMap<String, usize>,
    pub albedo_layers: HashMap<String, u32>,
    pub normal_layers: HashMap<String, u32>,
    pub orm_layers: HashMap<String, u32>,
    pub emissive_layers: HashMap<String, u32>,
}

fn gpu_reuse_slot() -> &'static Mutex<Option<GpuSampleReuse>> {
    static SLOT: OnceLock<Mutex<Option<GpuSampleReuse>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub fn get_gpu_sample_reuse(
    sample_rel: &str,
    renderer_mesh_count: usize,
    first_custom_source: Option<&str>,
) -> Option<GpuSampleReuse> {
    let guard = gpu_reuse_slot().lock().ok()?;
    let cached = guard.as_ref()?;
    if cached.sample_rel == sample_rel
        && cached.expected_mesh_count == renderer_mesh_count
        && cached.first_mesh_source.as_deref() == first_custom_source
    {
        Some(cached.clone())
    } else {
        None
    }
}

pub fn set_gpu_sample_reuse(entry: GpuSampleReuse) {
    if let Ok(mut guard) = gpu_reuse_slot().lock() {
        *guard = Some(entry);
    }
}

fn fast_meta_hash(path: &Path, tag: &str) -> String {
    let mut h = blake3::Hasher::new();
    h.update(tag.as_bytes());
    h.update(path.to_string_lossy().as_bytes());
    if let Ok(meta) = std::fs::metadata(path) {
        h.update(&meta.len().to_le_bytes());
        let (secs, nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| (d.as_secs(), d.subsec_nanos()))
            .unwrap_or((0, 0));
        h.update(&secs.to_le_bytes());
        h.update(&nanos.to_le_bytes());
    }
    let hex = h.finalize().to_hex();
    hex.as_str()[..24].to_owned()
}

fn write_atomic(target: &Path, bytes: &[u8]) {
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = target.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, target);
    }
}

/// Load a cooked mesh from the fast uncompressed binary cache, or cook & cache it on miss.
pub fn load_or_cook_mesh_fast(cache_root: &Path, glb_path: &Path) -> Option<CookedMesh> {
    let key = fast_meta_hash(glb_path, "mesh_v4_welded_ogl");
    let cache_path = cache_root.join("fast_v4").join(format!("m_{key}.bin"));
    if let Some(mesh) = read_fast_mesh(&cache_path) {
        return Some(mesh);
    }
    let mesh = cook_gltf_mesh_uncached(glb_path).ok()?;
    write_fast_mesh(&cache_path, &mesh);
    Some(mesh)
}

fn read_fast_mesh(path: &Path) -> Option<CookedMesh> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 56 || &bytes[0..8] != MESH_MAGIC {
        return None;
    }
    let vcount = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    let icount = u32::from_le_bytes(bytes[12..16].try_into().ok()?) as usize;
    let rf = |off: usize| f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
    let aabb_min = [rf(16), rf(20), rf(24)];
    let aabb_max = [rf(28), rf(32), rf(36)];
    let sphere_center = [rf(40), rf(44), rf(48)];
    let sphere_radius = rf(52);
    let vbytes = vcount * std::mem::size_of::<CookedVertex>();
    let ibytes = icount * std::mem::size_of::<u32>();
    if bytes.len() != 56 + vbytes + ibytes {
        return None;
    }
    let vertices: Vec<CookedVertex> = bytemuck::cast_slice(&bytes[56..56 + vbytes]).to_vec();
    let indices: Vec<u32> = bytemuck::cast_slice(&bytes[56 + vbytes..]).to_vec();
    Some(CookedMesh {
        vertices,
        indices,
        aabb_min,
        aabb_max,
        sphere_center,
        sphere_radius,
    })
}

fn write_fast_mesh(path: &Path, mesh: &CookedMesh) {
    let vb = bytemuck::cast_slice(&mesh.vertices);
    let ib = bytemuck::cast_slice(&mesh.indices);
    let mut out = Vec::with_capacity(56 + vb.len() + ib.len());
    out.extend_from_slice(MESH_MAGIC);
    out.extend_from_slice(&(mesh.vertices.len() as u32).to_le_bytes());
    out.extend_from_slice(&(mesh.indices.len() as u32).to_le_bytes());
    for f in mesh.aabb_min {
        out.extend_from_slice(&f.to_le_bytes());
    }
    for f in mesh.aabb_max {
        out.extend_from_slice(&f.to_le_bytes());
    }
    for f in mesh.sphere_center {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out.extend_from_slice(&mesh.sphere_radius.to_le_bytes());
    out.extend_from_slice(vb);
    out.extend_from_slice(ib);
    write_atomic(path, &out);
}

/// Load a pre-resized & pre-mipmapped RGBA8 texture blob from fast disk cache, or decode,
/// resize, renormalize, generate full mip chain, and cache it in parallel on miss.
pub fn load_or_prepare_tex_mips(
    cache_root: &Path,
    tex_path: &Path,
    target_size: u32,
    srgb: bool,
    is_normal: bool,
) -> Option<Vec<u8>> {
    let expected = prepared_mip_chain_byte_len(target_size);
    let tag = format!("tex_v5_{target_size}_{}_{}", u8::from(srgb), u8::from(is_normal));
    let key = fast_meta_hash(tex_path, &tag);
    let cache_path = cache_root.join("fast_v4").join(format!("t_{key}.bin"));
    if let Ok(bytes) = std::fs::read(&cache_path)
        && bytes.len() == 16 + expected
        && &bytes[0..8] == TEX_MAGIC
        && bytes[8..12] == target_size.to_le_bytes()
        && bytes[12..16] == (expected as u32).to_le_bytes()
    {
        return Some(bytes[16..].to_vec());
    }

    let img = image::open(tex_path).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mip_blob = prepare_texture_mips_rgba(w, h, rgba.as_raw(), target_size, srgb, is_normal);
    if mip_blob.len() == expected {
        let mut file_buf = Vec::with_capacity(16 + expected);
        file_buf.extend_from_slice(TEX_MAGIC);
        file_buf.extend_from_slice(&target_size.to_le_bytes());
        file_buf.extend_from_slice(&(expected as u32).to_le_bytes());
        file_buf.extend_from_slice(&mip_blob);
        write_atomic(&cache_path, &file_buf);
    }
    Some(mip_blob)
}

/// Load a pre-convolved 9-mip `Rgba16Float` equirectangular HDRI pyramid from disk cache, or
/// decode, run `transform` calibration, GGX-convolve, and cache it on miss.
pub fn load_or_prepare_hdr_f16<F>(
    cache_root: &Path,
    hdr_path: &Path,
    mode_tag: &str,
    transform: F,
) -> Option<Vec<u8>>
where
    F: FnOnce(u32, u32, &mut [f32]),
{
    let expected = prepared_env_hdr_byte_len();
    let key = fast_meta_hash(hdr_path, &format!("{mode_tag}_2k_v6"));
    let cache_path: PathBuf = cache_root.join("fast_v4").join(format!("h_{key}.bin"));
    if let Ok(bytes) = std::fs::read(&cache_path)
        && bytes.len() == 12 + expected
        && &bytes[0..8] == HDR_MAGIC
    {
        return Some(bytes[12..].to_vec());
    }

    let raw = std::fs::read(hdr_path).ok()?;
    let (w, h, mut rgba32f) = match me_render::decode_radiance_hdr_rgba32f(&raw) {
        Ok(decoded) => decoded,
        Err(err) => {
            tracing::warn!(path = %hdr_path.display(), %err, "Failed to decode HDR environment");
            return None;
        }
    };
    transform(w, h, &mut rgba32f);
    let blob = prepare_environment_hdr_f16(w, h, &rgba32f)?;
    if blob.len() == expected {
        let mut file_buf = Vec::with_capacity(12 + expected);
        file_buf.extend_from_slice(HDR_MAGIC);
        file_buf.extend_from_slice(&(expected as u32).to_le_bytes());
        file_buf.extend_from_slice(&blob);
        write_atomic(&cache_path, &file_buf);
    }
    Some(blob)
}
