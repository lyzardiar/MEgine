//! Packaged Sprite residency using preloaded sidecars and cooked texture entries.

use super::{AtlasPageTexture, LoadedSprite, LoadedSpriteAlpha, SpriteReference, SpriteSampling, describe, refresh_mask_binding};
use crate::SceneRenderer;
use me_asset::{AssetError, AssetMeta, CookedTexture, CookedTextureFormat, ImporterKind, SpriteKey, meta::ASSET_META_SCHEMA_VERSION};
use me_base::AssetGuid;
use me_platform::{Vfs, vfs::normalize_virtual_path};
use std::{collections::{HashMap, hash_map::Entry}, sync::Arc};

type DecodeTexture = fn(&[u8]) -> Result<CookedTexture, AssetError>;

struct SpriteSource {
    meta: AssetMeta,
    cooked_path: String,
}

/// Caller supplies the manifest's `(authored source path, cooked texture path)` entries and the asset codec.
/// Resolve uses the same region metadata and uploads the same texture representation as the desktop renderer.
pub struct VfsSpriteAssets {
    vfs: Arc<Vfs>,
    decode: DecodeTexture,
    by_path: HashMap<String, SpriteSource>,
    by_guid: HashMap<AssetGuid, String>,
    pages: HashMap<String, AtlasPageTexture>,
    alpha_pages: HashMap<String, Arc<[u8]>>,
}

impl VfsSpriteAssets {
    pub fn from_vfs<P: AsRef<str>, C: AsRef<str>>(vfs: Arc<Vfs>, entries: impl IntoIterator<Item = (P, C)>, decode: DecodeTexture) -> Result<Self, String> {
        let mut assets = Self { vfs, decode, by_path: HashMap::new(), by_guid: HashMap::new(), pages: HashMap::new(), alpha_pages: HashMap::new() };
        for (source_path, cooked_path) in entries {
            let source = checked_path(source_path.as_ref())?;
            let cooked_path = checked_path(cooked_path.as_ref())?;
            let entry = match assets.by_path.entry(source.clone()) {
                Entry::Occupied(entry) if entry.get().cooked_path == cooked_path => continue,
                Entry::Occupied(_) => return Err(format!("conflicting cooked payloads for Sprite {source}")),
                Entry::Vacant(entry) => entry,
            };
            let sidecar = format!("{source}.meta");
            let bytes = assets.vfs.read_bytes(&sidecar).map_err(|error| format!("Sprite sidecar {sidecar}: {error}"))?;
            let text = std::str::from_utf8(&bytes).map_err(|error| format!("Sprite sidecar {sidecar}: {error}"))?;
            let meta: AssetMeta = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| format!("Sprite sidecar {sidecar}: {error}"))?;
            if meta.schema_version != ASSET_META_SCHEMA_VERSION || meta.importer != ImporterKind::Sprite || meta.guid.is_zero() {
                return Err(format!("invalid Sprite identity in {sidecar}"));
            }
            if let Some(previous) = assets.by_guid.insert(meta.guid, source.clone()) {
                return Err(format!("duplicate Sprite GUID {}: {previous} and {source}", meta.guid));
            }
            entry.insert(SpriteSource { meta, cooked_path });
        }
        Ok(assets)
    }

    pub fn resolve_mask(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<u64, String> {
        refresh_mask_binding(renderer, reference, |renderer| {
            let path = self.source_path(reference)?;
            let cooked_path = self.by_path[&path].cooked_path.clone();
            let (_, alpha) = self.load_page_with_alpha(renderer, &cooked_path)?;
            let sprite = self.resolve(renderer, reference)?;
            Ok(LoadedSpriteAlpha { sprite, sampling: SpriteSampling::Source { path }, alpha })
        })
    }

    /// Alpha for a packaged source or atlas page. The returned bytes share the page lifetime.
    pub fn load_page_with_alpha(&mut self, renderer: &mut SceneRenderer, cooked_path: &str) -> Result<(AtlasPageTexture, Arc<[u8]>), String> {
        let path = checked_path(cooked_path)?;
        if let (Some(&page), Some(alpha)) = (self.pages.get(&path), self.alpha_pages.get(&path)) { return Ok((page, alpha.clone())); }
        let cooked = self.read_texture(&path)?;
        if !valid_rgba8_mips(&cooked) { return Err(format!("invalid packaged Sprite Alpha page {path}")); }
        let page = match self.pages.entry(path.clone()) {
            Entry::Occupied(page) => *page.get(),
            Entry::Vacant(entry) => *entry.insert(renderer.upload_sprite_page(None, &cooked)?),
        };
        let base = &cooked.data[..cooked.mips[0].byte_len as usize];
        let alpha: Arc<[u8]> = base.chunks_exact(4).map(|pixel| pixel[3]).collect();
        self.alpha_pages.insert(path, alpha.clone());
        Ok((page, alpha))
    }

    pub fn resolve(&mut self, renderer: &mut SceneRenderer, reference: &SpriteReference) -> Result<LoadedSprite, String> {
        let path = self.source_path(reference)?;
        let source = &self.by_path[&path];
        let settings = source.meta.sprite.clone();
        let key = SpriteKey { guid: source.meta.guid, slice_id: reference.slice_id };
        let cooked_path = source.cooked_path.clone();
        if let Some(&page) = self.pages.get(&cooked_path) {
            let region = settings.region_for_geometry(page.size, key.slice_id).map_err(|error| format!("Sprite {path}: {error}"))?;
            return Ok(LoadedSprite { key, texture: describe(page, region, region.rect_px) });
        }
        let cooked = self.read_texture(&cooked_path)?;
        let region = settings.region_for_geometry([cooked.width, cooked.height], key.slice_id).map_err(|error| format!("Sprite {path}: {error}"))?;
        let page = renderer.upload_sprite_page(None, &cooked)?;
        self.pages.insert(cooked_path, page);
        Ok(LoadedSprite { key, texture: describe(page, region, region.rect_px) })
    }

    /// Upload a packaged atlas page through the same checked RGBA8 residency path.
    pub fn load_page(&mut self, renderer: &mut SceneRenderer, cooked_path: &str) -> Result<AtlasPageTexture, String> {
        let path = checked_path(cooked_path)?;
        if let Some(&page) = self.pages.get(&path) { return Ok(page); }
        let cooked = self.read_texture(&path)?;
        let page = renderer.upload_sprite_page(None, &cooked)?;
        self.pages.insert(path, page);
        Ok(page)
    }

    fn source_path(&self, reference: &SpriteReference) -> Result<String, String> {
        if let Some(guid) = reference.guid.filter(|guid| !guid.is_zero()) {
            if let Some(path) = self.by_guid.get(&guid) { return Ok(path.clone()); }
            if let Ok(path) = checked_path(&reference.path) && let Some(other) = self.by_path.get(&path) {
                return Err(format!("Sprite {path} has GUID {}, expected {guid}", other.meta.guid));
            }
            return Err(format!("missing packaged Sprite GUID {guid}"));
        }
        let path = checked_path(&reference.path)?;
        if self.by_path.contains_key(&path) { Ok(path) } else { Err(format!("missing packaged Sprite {path}")) }
    }

    fn read_texture(&self, path: &str) -> Result<CookedTexture, String> {
        let bytes = self.vfs.read_bytes(path).map_err(|error| format!("Sprite texture {path}: {error}"))?;
        (self.decode)(&bytes).map_err(|error| format!("Sprite texture {path}: {error}"))
    }
}

fn checked_path(path: &str) -> Result<String, String> {
    if path.contains([':', '\0']) { return Err(format!("invalid packaged Sprite path {path:?}")); }
    normalize_virtual_path(path).map_err(|error| error.to_string())
}

pub(super) fn valid_rgba8_mips(cooked: &CookedTexture) -> bool {
    let longest = cooked.width.max(cooked.height);
    if cooked.width == 0 || cooked.height == 0 || !matches!(cooked.format, CookedTextureFormat::Rgba8Srgb | CookedTextureFormat::Rgba8Unorm)
        || cooked.mips.is_empty() || cooked.mips.len() > longest.ilog2() as usize + 1 { return false; }
    let mut cursor = 0usize;
    for (level, mip) in cooked.mips.iter().enumerate() {
        let width = (cooked.width >> level).max(1);
        let height = (cooked.height >> level).max(1);
        let expected = (u64::from(width) * u64::from(height)).checked_mul(4);
        if mip.width != width || mip.height != height || mip.offset as usize != cursor || Some(u64::from(mip.byte_len)) != expected { return false; }
        let Some(end) = cursor.checked_add(mip.byte_len as usize) else { return false; };
        cursor = end;
    }
    cursor == cooked.data.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::MipSlice;
    use me_platform::MemoryMount;

    fn decode(bytes: &[u8]) -> Result<CookedTexture, AssetError> {
        if bytes.len() != 20 { return Err(AssetError::CorruptCooked("expected 2x2 and 1x1 fixture mips".into())); }
        Ok(CookedTexture { width: 2, height: 2, format: CookedTextureFormat::Rgba8Srgb, data: bytes.to_vec(), mips: vec![
            MipSlice { width: 2, height: 2, offset: 0, byte_len: 16 }, MipSlice { width: 1, height: 1, offset: 16, byte_len: 4 },
        ] })
    }

    #[test]
    fn webgpu_vfs_sprite_uses_packaged_metadata_and_texture_bytes() {
        let paths = ["assets/Sprite.png", "Library/Cache/sprite.mcook"];
        let meta = AssetMeta::for_path(paths[0], ImporterKind::Sprite);
        let mount = Arc::new(MemoryMount::new());
        mount.insert("assets/Sprite.png.meta", ron::to_string(&meta).unwrap().into_bytes()).unwrap();
        mount.insert(paths[1], vec![255; 20]).unwrap();
        let mut vfs = Vfs::new();
        vfs.mount(0, mount);
        let assets = VfsSpriteAssets::from_vfs(Arc::new(vfs), [(paths[0], paths[1])], decode).unwrap();
        let reference = SpriteReference { guid: Some(meta.guid), path: "assets/Old.png".into(), slice_id: 0 };
        assert_eq!(assets.source_path(&reference).unwrap(), paths[0]);
        let mut texture = assets.read_texture(paths[1]).unwrap();
        assert!(valid_rgba8_mips(&texture));
        texture.mips[1].offset = 15;
        assert!(!valid_rgba8_mips(&texture));
        assert!(assets.source_path(&SpriteReference { guid: Some(AssetGuid::from_hash(b"other")), path: paths[0].into(), slice_id: 0 }).unwrap_err().contains("expected"));
        assert!(checked_path("C:/Sprite.png").is_err());
        assert!(checked_path("../Sprite.png").is_err());
    }
}
