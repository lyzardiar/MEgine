//! Raw Image dependencies from the same materialized scene roots used by desktop packaging.
use crate::{font_pack::regular_source, package_output::hash_payload_file};
use me_asset::{CookCache, color_texture::{ColorTextureIndex, PACKAGED_DIRECTORY, PACKAGE_INDEX, PackagedColorTexture}};
use me_scene::{SceneAsset, UiRawImage};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

#[derive(Default)]
pub(crate) struct RawImagePack {
    textures: BTreeMap<me_base::AssetGuid, (PackagedColorTexture, PathBuf)>,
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
                    entry.insert((PackagedColorTexture { guid: source.meta.guid, relative: source.relative.clone(), payload,
                        raw_image_filter: source.meta.texture.raw_image_filter }, file));
                }
            }
        }
        Ok(pack)
    }

    pub(crate) fn generic_cache_files<'a>(&self, cooked: &'a BTreeMap<String, PathBuf>) -> BTreeMap<&'a str, &'a Path> {
        // Filter by source before de-duplicating keys. A second asset may use the same pixels.
        let raw: BTreeSet<_> = self.textures.values().map(|(row, _)| row.relative.as_str()).collect();
        cooked.iter().filter(|(name, _)| !raw.contains(name.as_str())).map(|(name, path)| (name.as_str(), path.as_path())).collect()
    }

    pub(crate) fn stage(&self, output: &Path) -> Result<BTreeMap<String, String>, String> {
        let mut hashes = BTreeMap::new();
        if self.textures.is_empty() { return Ok(hashes); }
        fs::create_dir_all(output.join(PACKAGED_DIRECTORY)).map_err(|error| error.to_string())?;
        let mut index = Vec::with_capacity(self.textures.len());
        for (row, source) in self.textures.values() {
            fs::copy(source, output.join(&row.payload)).map_err(|error| format!("{}: {error}", row.relative))?;
            hashes.insert(row.payload.clone(), hash_payload_file(&output.join(&row.payload))?);
            index.push(row);
        }
        let text = ron::to_string(&index).map_err(|error| error.to_string())?;
        fs::write(output.join(PACKAGE_INDEX), text).map_err(|error| error.to_string())?;
        hashes.insert(PACKAGE_INDEX.into(), hash_payload_file(&output.join(PACKAGE_INDEX))?);
        Ok(hashes)
    }
}

pub(crate) fn check_output(output: &Path, old: &BTreeMap<String, String>, next: &BTreeMap<String, String>,
    obsolete: &mut BTreeMap<PathBuf, String>) -> Result<(), String> {
    for (name, expected) in old.iter().chain(next.iter().filter(|(name, _)| !old.contains_key(*name))) {
        let payload = Path::new(name);
        if name != PACKAGE_INDEX && !payload.file_stem().and_then(|s| s.to_str()?.parse::<me_base::AssetGuid>().ok())
            .is_some_and(|guid| !guid.is_zero() && *name == format!("{PACKAGED_DIRECTORY}/{guid}.mcook")) {
            return Err(format!("Invalid RawImage payload path {name:?}"));
        }
        let Some(file) = regular_source(output, payload)? else { continue; };
        if hash_payload_file(&file)? != *expected { return Err(format!("RawImagePackageFileChanged: {}", file.display())); }
        if !next.contains_key(name) { obsolete.insert(file, expected.clone()); }
    }
    Ok(())
}
