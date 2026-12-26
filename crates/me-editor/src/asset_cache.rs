//! Fast disk caches for cooked meshes and mipmapped PBR textures keyed by file metadata,
//! content-keyed pre-convolved HDRIs, and in-memory same-sample GPU reuse.
//!
//! Eliminates redundant GLB re-hashing, zstd decompression, JPEG/PNG re-decoding, and
//! single-threaded CPU mipmap generation so ORCA Sun Temple & Bistro load in ~1s warm and switch
//! Day <-> Night in milliseconds.

use me_asset::{cook_gltf_mesh_uncached, CookedMesh, CookedVertex};
use me_render::{
    prepare_environment_hdr_f16_with_sun_exclusion, prepare_texture_mips_rgba, prepared_env_hdr_byte_len,
    prepared_mip_chain_byte_len,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

mod cache_write;

const MESH_MAGIC: &[u8; 8] = b"MEMSH004";
const TEX_MAGIC: &[u8; 8] = b"METEX005";
const HDR_MAGIC: &[u8; 8] = b"MEHDR005";

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct GpuSampleSource {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

pub(crate) type GpuSampleSources = [HashMap<String, GpuSampleSource>; 5];

#[derive(Clone)]
pub(crate) struct GpuSampleReuse {
    pub project_root: PathBuf,
    pub asset_root: PathBuf,
    pub mesh_count: usize,
    pub layer_lifetime: Weak<()>,
    pub sources: Arc<GpuSampleSources>,
    pub mesh_ids: HashMap<String, u32>,
    pub mesh_tris: HashMap<String, usize>,
    pub albedo_layers: HashMap<String, u32>,
    pub normal_layers: HashMap<String, u32>,
    pub orm_layers: HashMap<String, u32>,
    pub emissive_layers: HashMap<String, u32>,
}

impl GpuSampleReuse {
    fn matches(&self, project_root: &Path, asset_root: &Path, mesh_count: usize, layer_lifetime: &Weak<()>, sources: &GpuSampleSources) -> bool {
        self.project_root.as_path() == project_root
            && self.asset_root.as_path() == asset_root
            && self.mesh_count == mesh_count
            && layer_lifetime.strong_count() != 0
            && Weak::ptr_eq(&self.layer_lifetime, layer_lifetime)
            && self.sources.as_ref() == sources
    }
}

fn gpu_reuse_slot() -> &'static Mutex<Option<GpuSampleReuse>> {
    static SLOT: OnceLock<Mutex<Option<GpuSampleReuse>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub(crate) fn get_gpu_sample_reuse(project_root: &Path, asset_root: &Path, mesh_count: usize, layer_lifetime: &Weak<()>, sources: &GpuSampleSources) -> Option<GpuSampleReuse> {
    let guard = gpu_reuse_slot().lock().ok()?;
    let cached = guard.as_ref()?;
    cached.matches(project_root, asset_root, mesh_count, layer_lifetime, sources).then(|| cached.clone())
}

pub(crate) fn set_gpu_sample_reuse(entry: GpuSampleReuse) {
    if let Ok(mut guard) = gpu_reuse_slot().lock() {
        *guard = Some(entry);
    }
}

#[cfg(test)]
mod gpu_sample_reuse_tests {
    use super::*;

    #[test]
    fn gpu_sample_requires_the_current_context_layer_lifetime_and_exact_sources() {
        let bank = Arc::new(());
        let lifetime = Arc::downgrade(&bank);
        let project_root = Path::new("workspace/project");
        let asset_root = Path::new("workspace/project/pack");
        let mesh_count = 8;
        let mut sources = GpuSampleSources::default();
        sources[0].insert("model".into(), GpuSampleSource { path: asset_root.join("mesh.glb"), size: 256, modified: UNIX_EPOCH });
        sources[1].insert("color".into(), GpuSampleSource { path: asset_root.join("color.jpg"), size: 128, modified: UNIX_EPOCH });
        let cached = GpuSampleReuse {
            project_root: project_root.into(), asset_root: asset_root.into(), mesh_count, layer_lifetime: lifetime.clone(), sources: Arc::new(sources.clone()),
            mesh_ids: Default::default(), mesh_tris: Default::default(), albedo_layers: Default::default(),
            normal_layers: Default::default(), orm_layers: Default::default(), emissive_layers: Default::default(),
        };

        assert!(cached.matches(project_root, asset_root, mesh_count, &lifetime, &sources));
        assert!(!cached.matches(project_root, asset_root, mesh_count + 1, &lifetime, &sources));
        assert!(!cached.matches(Path::new("workspace"), asset_root, mesh_count, &lifetime, &sources));
        assert!(!cached.matches(project_root, Path::new("another-pack"), mesh_count, &lifetime, &sources));
        let replacement_bank = Arc::new(());
        assert!(!cached.matches(project_root, asset_root, mesh_count, &Arc::downgrade(&replacement_bank), &sources));

        let mut changed = sources.clone();
        changed[0].get_mut("model").unwrap().size = 257;
        assert!(!cached.matches(project_root, asset_root, mesh_count, &lifetime, &changed));
        changed[0] = sources[0].clone();
        changed[1].get_mut("color").unwrap().modified += std::time::Duration::from_secs(1);
        assert!(!cached.matches(project_root, asset_root, mesh_count, &lifetime, &changed));
        changed[1].get_mut("color").unwrap().modified = UNIX_EPOCH;
        changed[1].get_mut("color").unwrap().path = asset_root.join("other-color.jpg");
        assert!(!cached.matches(project_root, asset_root, mesh_count, &lifetime, &changed));
        let color = changed[1].remove("color").unwrap();
        assert!(!cached.matches(project_root, asset_root, mesh_count, &lifetime, &changed));
        changed[2].insert("color".into(), GpuSampleSource { path: asset_root.join("color.jpg"), ..color });
        assert!(!cached.matches(project_root, asset_root, mesh_count, &lifetime, &changed));

        drop(bank);
        assert!(!cached.matches(project_root, asset_root, mesh_count, &lifetime, &sources));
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

/// Load a cooked mesh from the fast uncompressed binary cache, or cook & cache it on miss.
pub fn load_or_cook_mesh_fast(cache_root: &Path, glb_path: &Path) -> Option<CookedMesh> {
    let key = fast_meta_hash(glb_path, "mesh_v5_welded_ogl");
    let cache_path = cache_root.join("fast_v4").join(format!("m_{key}.bin"));
    if let Some(mesh) = read_fast_mesh(&cache_path) {
        return Some(mesh);
    }
    let mesh = cook_gltf_mesh_uncached(glb_path).ok()?;
    let _ = write_fast_mesh(&cache_path, &mesh);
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

fn write_fast_mesh(path: &Path, mesh: &CookedMesh) -> Option<()> {
    let mut header = [0u8; 56];
    header[..8].copy_from_slice(MESH_MAGIC);
    header[8..12].copy_from_slice(&u32::try_from(mesh.vertices.len()).ok()?.to_le_bytes());
    header[12..16].copy_from_slice(&u32::try_from(mesh.indices.len()).ok()?.to_le_bytes());
    let bounds = mesh.aabb_min.into_iter().chain(mesh.aabb_max).chain(mesh.sphere_center).chain([mesh.sphere_radius]);
    for (out, value) in header[16..].chunks_exact_mut(4).zip(bounds) { out.copy_from_slice(&value.to_le_bytes()); }
    cache_write::write(path, &[&header, bytemuck::cast_slice(&mesh.vertices), bytemuck::cast_slice(&mesh.indices)])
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
    let version = if srgb && !is_normal { 6 } else { 5 };
    let tag = format!("tex_v{version}_{target_size}_{}_{}", u8::from(srgb), u8::from(is_normal));
    let key = fast_meta_hash(tex_path, &tag);
    let cache_path = cache_root.join("fast_v4").join(format!("t_{key}.bin"));
    if let Some(bytes) = read_fast_texture(&cache_path, target_size, expected) { return Some(bytes); }

    let img = image::open(tex_path).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mip_blob = prepare_texture_mips_rgba(w, h, rgba.as_raw(), target_size, srgb, is_normal);
    if mip_blob.len() == expected { let _ = write_fast_texture(&cache_path, target_size, &mip_blob); }
    Some(mip_blob)
}

fn fast_texture_header(target_size: u32, len: usize) -> Option<[u8; 16]> {
    let mut header = [0; 16];
    header[..8].copy_from_slice(TEX_MAGIC);
    header[8..12].copy_from_slice(&target_size.to_le_bytes());
    header[12..].copy_from_slice(&u32::try_from(len).ok()?.to_le_bytes());
    Some(header)
}

fn read_fast_texture(path: &Path, target_size: u32, expected: usize) -> Option<Vec<u8>> {
    use std::io::Read;

    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0; 16];
    file.read_exact(&mut header).ok()?;
    if header != fast_texture_header(target_size, expected)? || file.metadata().ok()?.len() != header.len() as u64 + expected as u64 {
        return None;
    }
    let mut blob = vec![0; expected];
    file.read_exact(&mut blob).ok()?;
    Some(blob)
}

fn write_fast_texture(path: &Path, target_size: u32, blob: &[u8]) -> Option<()> {
    let header = fast_texture_header(target_size, blob.len())?;
    cache_write::write(path, &[&header, blob])
}

fn hdr_cache_path(cache_root: &Path, raw: &[u8], mode_tag: &str, sun_exclusion: Option<([f32; 2], f32)>) -> PathBuf {
    let mut hash = blake3::Hasher::new();
    hash.update(b"hdr_2k_v8");
    hash.update(blake3::hash(raw).as_bytes());
    hash.update(mode_tag.as_bytes());
    if let Some(([u, v], radius)) = sun_exclusion {
        hash.update(b"\0hdr_sun_exclusion_v1\0");
        for value in [u, v, radius] { hash.update(&value.to_bits().to_le_bytes()); }
    }
    let hex = hash.finalize().to_hex();
    cache_root.join("fast_v4").join(format!("h_{}.bin", &hex.as_str()[..24]))
}

fn write_hdr_cache(path: &Path, blob: &[u8]) -> Option<()> {
    let mut header = [0u8; 12];
    header[..8].copy_from_slice(HDR_MAGIC);
    header[8..].copy_from_slice(&u32::try_from(blob.len()).ok()?.to_le_bytes());
    cache_write::write(path, &[&header, blob])
}

/// Load a pre-convolved `Rgba16Float` HDRI pyramid from disk cache, or decode and prepare it.
/// The mode tag must identify the transform and all parameters that affect its output.
pub fn load_or_prepare_hdr_f16<F>(
    cache_root: &Path,
    hdr_path: &Path,
    mode_tag: &str,
    transform: F,
) -> Option<Vec<u8>>
where
    F: FnOnce(u32, u32, &mut [f32]),
{
    load_or_prepare_hdr_f16_with_sun_exclusion(cache_root, hdr_path, mode_tag, None, transform)
}

pub(crate) fn load_or_prepare_hdr_f16_with_sun_exclusion<F>(
    cache_root: &Path,
    hdr_path: &Path,
    mode_tag: &str,
    sun_exclusion: Option<([f32; 2], f32)>,
    transform: F,
) -> Option<Vec<u8>>
where
    F: FnOnce(u32, u32, &mut [f32]),
{
    let raw = std::fs::read(hdr_path).ok()?;
    let cache_path = hdr_cache_path(cache_root, &raw, mode_tag, sun_exclusion);
    let expected = prepared_env_hdr_byte_len();
    use std::io::Read;
    let mut header = [0; 12];
    if let Ok(mut file) = std::fs::File::open(&cache_path)
        && file.metadata().is_ok_and(|meta| meta.len() == (12 + expected) as u64)
        && file.read_exact(&mut header).is_ok()
        && &header[..8] == HDR_MAGIC && header[8..] == (expected as u32).to_le_bytes()
    {
        let mut bytes = Vec::with_capacity(expected);
        if file.take(expected as u64).read_to_end(&mut bytes).ok() == Some(expected) { return Some(bytes); }
    }

    let (w, h, mut rgba32f) = match me_render::decode_radiance_hdr_rgba32f(&raw) {
        Ok(decoded) => decoded,
        Err(err) => {
            tracing::warn!(path = %hdr_path.display(), %err, "Failed to decode HDR environment");
            return None;
        }
    };
    transform(w, h, &mut rgba32f);
    let blob = prepare_environment_hdr_f16_with_sun_exclusion(w, h, &rgba32f, sun_exclusion)?;
    if blob.len() == expected { let _ = write_hdr_cache(&cache_path, &blob); }
    Some(blob)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, FileTimes, OpenOptions};

    #[test]
    fn prepared_texture_cache_invalidates_only_previous_srgb_resizes() {
        #[cfg(windows)]
        let _space = cache_write::test_available_bytes(u64::MAX);
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let cache_root = stage.path().join("Library/Cache");
        let cache = cache_root.join("fast_v4");
        let texture = stage.path().join("color.png");
        let pixels = [0, 0, 0, 255, 255, 255, 255, 255];
        image::save_buffer(&texture, &pixels, 2, 1, image::ColorType::Rgba8).unwrap();

        let stale = [19, 23, 29, 255];
        let mut old_entry = b"METEX005".to_vec();
        old_entry.extend_from_slice(&1u32.to_le_bytes());
        old_entry.extend_from_slice(&4u32.to_le_bytes());
        old_entry.extend_from_slice(&stale);
        fs::create_dir_all(&cache).unwrap();
        for tag in ["tex_v5_1_1_0", "tex_v5_1_0_0", "tex_v5_1_0_1"] {
            let key = fast_meta_hash(&texture, tag);
            fs::write(cache.join(format!("t_{key}.bin")), &old_entry).unwrap();
        }

        let expected = prepare_texture_mips_rgba(2, 1, &pixels, 1, true, false);
        assert_ne!(expected.as_slice(), stale.as_slice());
        assert_eq!(load_or_prepare_tex_mips(&cache_root, &texture, 1, true, false).unwrap(), expected);
        let key = fast_meta_hash(&texture, "tex_v6_1_1_0");
        let new_entry = fs::read(cache.join(format!("t_{key}.bin"))).unwrap();
        assert_eq!(&new_entry[..16], &old_entry[..16]);
        assert_eq!(&new_entry[16..], expected.as_slice());
        for is_normal in [false, true] {
            let hit = load_or_prepare_tex_mips(&cache_root, &texture, 1, false, is_normal).unwrap();
            assert_eq!(hit.as_slice(), stale.as_slice());
        }
    }

    #[test]
    fn hdr_cache_invalidates_same_size_same_mtime_replacement() {
        #[cfg(windows)]
        let _space = cache_write::test_available_bytes(u64::MAX);
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let cache = stage.path().join("Library/Cache");
        let hdr = stage.path().join("sky.hdr");
        let mode = "hdr_project_env";
        let mut source = b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n".to_vec();
        source.extend_from_slice(&[128, 64, 32, 129]);
        fs::write(&hdr, &source).unwrap();
        let original = fs::metadata(&hdr).unwrap();

        let mut legacy_key = blake3::Hasher::new();
        legacy_key.update(b"hdr_2k_v7");
        legacy_key.update(blake3::hash(&source).as_bytes());
        legacy_key.update(mode.as_bytes());
        let legacy_hex = legacy_key.finalize().to_hex();
        let legacy_path = cache.join("fast_v4").join(format!("h_{}.bin", &legacy_hex.as_str()[..24]));
        let stale = vec![0; prepared_env_hdr_byte_len()];
        write_hdr_cache(&legacy_path, &stale).expect("write a valid old-version cache entry");

        let cold = load_or_prepare_hdr_f16(&cache, &hdr, mode, |_, _, _| {}).expect("valid source HDR");
        assert_eq!(cold.len(), prepared_env_hdr_byte_len());
        assert!(cold != stale, "old prefilter bytes were reused");
        assert!(fs::read(&legacy_path).unwrap().get(12..) == Some(stale.as_slice()), "old cache entry changed");
        let warm = load_or_prepare_hdr_f16(&cache, &hdr, mode, |_, _, _| panic!("warm cache ran the transform")).unwrap();
        assert!(warm == cold, "warm cache changed the prepared HDR");

        fs::write(&hdr, vec![0; source.len()]).unwrap();
        OpenOptions::new().write(true).open(&hdr).unwrap()
            .set_times(FileTimes::new().set_modified(original.modified().unwrap())).unwrap();
        let replaced = fs::metadata(&hdr).unwrap();
        assert_eq!(replaced.len(), original.len());
        assert_eq!(replaced.modified().unwrap(), original.modified().unwrap());
        assert!(load_or_prepare_hdr_f16(&cache, &hdr, mode, |_, _, _| {}).is_none(), "invalid replacement reused the old HDR");
    }

    #[cfg(windows)]
    #[test]
    fn low_disk_space_returns_prepared_texture_and_preserves_cache_file() {
        let _space = cache_write::test_available_bytes(0);
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let texture = stage.path().join("source.png");
        let cache_root = stage.path().join("Library/Cache");
        let cache = cache_root.join("fast_v4");
        let pixels = [10, 20, 30, 255];
        image::save_buffer(&texture, &pixels, 1, 1, image::ColorType::Rgba8).unwrap();
        let key = fast_meta_hash(&texture, "tex_v5_1_0_0");
        let path = cache.join(format!("t_{key}.bin"));
        fs::create_dir_all(&cache).unwrap();
        fs::write(&path, b"existing cache").unwrap();

        assert_eq!(load_or_prepare_tex_mips(&cache_root, &texture, 1, false, false).unwrap(), pixels);
        assert_eq!(fs::read(path).unwrap(), b"existing cache");
        assert_eq!(fs::read_dir(cache).unwrap().count(), 1);
    }

    #[test]
    fn hdr_cache_key_preserves_v8_and_separates_sun_parameters() {
        let tag = |tint: [f32; 3]| format!("hdr_v5_{:x?}", tint.map(f32::to_bits));
        let cache = Path::new("cache");
        let source = b"same HDR content";
        let mode = tag([1.0; 3]);
        let mut v8 = blake3::Hasher::new();
        v8.update(b"hdr_2k_v8");
        v8.update(blake3::hash(source).as_bytes());
        v8.update(mode.as_bytes());
        let v8_hex = v8.finalize().to_hex();
        let unmasked = cache.join("fast_v4").join(format!("h_{}.bin", &v8_hex.as_str()[..24]));
        assert_eq!(hdr_cache_path(cache, source, &mode, None), unmasked);

        let sun = Some(([0.5, 0.25], 0.75));
        let selected = hdr_cache_path(cache, source, &mode, sun);
        assert_ne!(selected, unmasked);
        assert_ne!(selected, hdr_cache_path(cache, b"other HDR content", &mode, sun));
        assert_ne!(selected, hdr_cache_path(cache, source, &tag([1.0, 0.5, 1.0]), sun));
        for other in [Some(([0.625, 0.25], 0.75)), Some(([0.5, 0.5], 0.75)), Some(([0.5, 0.25], 1.0))] {
            assert_ne!(selected, hdr_cache_path(cache, source, &mode, other));
        }
    }
}
