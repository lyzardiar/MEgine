//! Raw Image dependencies from the same materialized scene roots used by desktop packaging.
use me_asset::{CookCache, CookKey, color_texture::{ColorTextureIndex, PACKAGED_DIRECTORY, PACKAGE_INDEX, PackagedColorTexture}};
use me_scene::{SceneAsset, UiRawImage};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

#[derive(Default)]
pub(crate) struct RawImagePack {
    textures: BTreeMap<me_base::AssetGuid, (PackagedColorTexture, PathBuf)>,
    generic_color_copies: BTreeSet<PathBuf>,
}

impl RawImagePack {
    pub(crate) fn collect(project: &Path, scenes: impl IntoIterator<Item = (impl AsRef<Path>, impl std::borrow::Borrow<SceneAsset>)>) -> Result<Self, String> {
        let mut pack = Self::default();
        let mut index = None;
        let mut cache = None;
        for (path, scene) in scenes {
            for record in &scene.borrow().entities {
                let Some(raw) = &record.ui_raw_image else { continue; };
                let context = |error: String| format!("{} entity {} ({}) ui_raw_image {:?}: {error}", path.as_ref().display(), record.stable_id, record.name, raw.texture);
                if record.ui_image.is_some() { return Err(context("conflicts with UiImage".into())); }
                if !UiRawImage::valid_uv(raw.uv_rect) { return Err(context("invalid UV Rect".into())); }
                if !UiRawImage::valid_tint(raw.tint) { return Err(context("invalid Tint".into())); }
                if raw.texture.is_empty() { continue; }
                let index = index.get_or_insert_with(|| ColorTextureIndex::scan(project)).as_ref().map_err(|error| context(error.clone()))?;
                let source = index.resolve(raw.texture.guid, &raw.texture.path).map_err(&context)?;
                if let std::collections::btree_map::Entry::Vacant(entry) = pack.textures.entry(source.meta.guid) {
                    let cache = cache.get_or_insert_with(|| CookCache::new(project.join("Library/RawImageCache"), u64::MAX))
                        .as_ref().map_err(|error| context(error.to_string()))?;
                    let (file, _) = source.cook(cache).map_err(&context)?;
                    let payload = format!("{PACKAGED_DIRECTORY}/{}.mcook", source.meta.guid);
                    entry.insert((PackagedColorTexture { guid: source.meta.guid, relative: source.relative.clone(), payload }, file));
                }
            }
        }
        if let Some(Ok(index)) = index {
            let generic_cache = CookCache::new(project.join("Library/Cache"), u64::MAX).map_err(|error| error.to_string())?;
            // The desktop staging pass copies the generic cache wholesale. Explicit
            // color images for this project are published through the identity map.
            for source in index.iter() {
                if let Ok(bytes) = fs::read(&source.path) {
                    pack.generic_color_copies.insert(generic_cache.path_for(CookKey::compute(&bytes, &[], b"bc7_srgb_mips")));
                }
            }
        }
        Ok(pack)
    }

    pub(crate) fn generic_color_copies(&self) -> &BTreeSet<PathBuf> { &self.generic_color_copies }

    pub(crate) fn stage(&self, output: &Path) -> Result<(), String> {
        if self.textures.is_empty() { return Ok(()); }
        fs::create_dir_all(output.join(PACKAGED_DIRECTORY)).map_err(|error| error.to_string())?;
        let mut index = Vec::with_capacity(self.textures.len());
        for (row, source) in self.textures.values() {
            fs::copy(source, output.join(&row.payload)).map_err(|error| format!("{}: {error}", row.relative))?;
            index.push(row);
        }
        let text = ron::to_string(&index).map_err(|error| error.to_string())?;
        fs::write(output.join(PACKAGE_INDEX), text).map_err(|error| error.to_string())
    }
}
