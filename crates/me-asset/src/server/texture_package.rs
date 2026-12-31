//! Resolve source-less desktop packages through the same manifest used for publication.
use super::{AssetError, CookedTexture, HashMap, Vfs, VfsError};
use std::sync::OnceLock;

const MANIFEST: &str = "build-manifest.ron";

#[derive(Default, serde::Deserialize)]
struct Manifest {
    #[serde(default)]
    texture_cache_sources: HashMap<String, String>,
    #[serde(default)]
    texture_cache_payload: HashMap<String, String>,
}

#[derive(Default)]
pub(super) struct Index(OnceLock<Manifest>);

impl Index {
    pub(super) fn load(&self, vfs: &Vfs, path: &str) -> Result<CookedTexture, AssetError> {
        let index = if let Some(index) = self.0.get() { index } else {
            let bytes = match vfs.read_shared_bytes(MANIFEST) {
                Ok(bytes) => bytes,
                Err(VfsError::NotFound(_)) => return Err(VfsError::NotFound(path.into()).into()),
                Err(error) => return Err(error.into()),
            };
            let parsed = ron::de::from_bytes(&bytes).map_err(|error| AssetError::InvalidMeta(format!("{MANIFEST}: {error}")))?;
            self.0.get_or_init(|| parsed)
        };
        let key = index.texture_cache_sources.get(path).ok_or_else(|| VfsError::NotFound(path.into()))?;
        let invalid = || AssetError::InvalidMeta(format!("{MANIFEST}: invalid texture cache entry for {path}"));
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) { return Err(invalid()); }
        let hash = index.texture_cache_payload.get(key).ok_or_else(invalid)?;
        let file = format!("Library/Cache/{}/{key}.mcook", &key[..2]);
        let bytes = vfs.read_shared_bytes(&file)?;
        if blake3::hash(&bytes).to_hex().as_str() != hash {
            return Err(AssetError::CorruptCooked(format!("{path}: package hash mismatch for {file}")));
        }
        crate::decode_cooked_texture_bytes(&bytes)
    }
}
