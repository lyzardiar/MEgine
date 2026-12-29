//! Read bounded static GLB cache hits without cooking or restoring texture residency.

use super::{CookCache, CookedGltfModel, Source, corrupt, key_for, valid_mesh};
use crate::cooker::envelope;
use crate::gltf_skin::{ArchivedCookedGltfModel, parse_gltf};
use std::{fs::File, io::Read, path::{Path, PathBuf}};

const MAX_GLB_BYTES: u64 = 512 * 1024;
const MAX_JSON_BYTES: u32 = 96 * 1024;
const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;

fn source_len(path: &Path) -> Option<usize> {
    let metadata = path.symlink_metadata().ok()?;
    (metadata.is_file() && !crate::file::is_link(&metadata) && metadata.len() <= MAX_GLB_BYTES).then(|| metadata.len() as usize)
}

fn read_source(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = vec![0; source_len(path)?];
    File::open(path).ok()?.read_exact(&mut bytes).ok()?;
    (source_len(path) == Some(bytes.len())).then_some(bytes)
}

pub struct PreparedStaticModel {
    path: PathBuf,
    source_hash: blake3::Hash,
    model: CookedGltfModel,
}

impl PreparedStaticModel {
    pub fn into_current(self, path: &Path) -> Option<CookedGltfModel> {
        if self.path.as_path() != path { return None; }
        let bytes = read_source(path)?;
        (blake3::hash(&bytes) == self.source_hash).then_some(self.model)
    }
}

pub struct StaticModelCache(CookCache);

impl StaticModelCache {
    pub fn open(root: PathBuf) -> Option<Self> { CookCache::open_existing(root).map(Self) }

    pub fn prepare(&self, path: &Path) -> Option<PreparedStaticModel> {
        let bytes = read_source(path)?;
        if !bytes.starts_with(b"glTF") { return None; }
        let json_len = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?);
        if json_len > MAX_JSON_BYTES { return None; }
        let gltf = parse_gltf(&bytes).ok()?;
        let json = gltf.document.as_json();
        if !json.skins.is_empty() || !json.images.is_empty() || !json.textures.is_empty()
            || json.buffers.len() > 1 || json.buffers.iter().any(|buffer| buffer.uri.is_some()) { return None; }
        let source = Source::from_gltf(gltf, None).ok()?;
        let key = key_for(&bytes, &source, 0);
        let mut model = envelope::read_file_bounded(&self.0.path_for(key), MAX_PAYLOAD_BYTES, |parts| {
            if parts.header != key.0 { return Err(corrupt("glTF cache key mismatch")); }
            let mut aligned = rkyv::util::AlignedVec::<16>::with_capacity(parts.payload.len());
            aligned.extend_from_slice(&parts.payload);
            let archived = rkyv::access::<ArchivedCookedGltfModel, rkyv::rancor::Error>(&aligned).map_err(corrupt)?;
            let geometry_bytes = archived.mesh.vertices.len() * size_of::<crate::cooker::CookedVertex>() + archived.mesh.indices.len() * size_of::<u32>();
            if archived.skin.is_some() || !archived.warnings.is_empty() || geometry_bytes > MAX_PAYLOAD_BYTES {
                return Err(corrupt("glTF cache is outside the static preload limits"));
            }
            let model = rkyv::deserialize::<CookedGltfModel, rkyv::rancor::Error>(archived).map_err(corrupt)?;
            if !valid_mesh(&model.mesh) { return Err(corrupt("glTF cache contains invalid geometry")); }
            Ok(model)
        }).ok()?;
        if !model.restore_materials(&source, 0) { return None; }
        Some(PreparedStaticModel { path: path.to_owned(), source_hash: blake3::hash(&bytes), model })
    }
}
