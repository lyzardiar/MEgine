//! One metadata closure for all three build targets.

use me_asset::{AssetMeta, RenderTextureAssetIndex, RenderTextureAssetSource, render_texture::RENDER_TEXTURE_SUFFIX};
use me_project::ProjectError;
use me_scene::SceneAsset;
use std::{collections::BTreeMap, fs, io, path::Path};

#[derive(Default)]
pub(crate) struct RenderTexturePack(BTreeMap<String, RenderTextureAssetSource>);

impl RenderTexturePack {
    pub(crate) fn collect<'a>(root: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<Self, ProjectError> {
        let index = scan(root)?;
        let mut pack = Self::default();
        for (path, scene) in scenes {
            for record in &scene.entities {
                let references = [
                    ("camera_target_texture", record.camera_target_texture.as_ref().map(|camera| camera.target())),
                    ("ui_image.render_texture", record.ui_image.as_ref().map(|image| image.render_texture())),
                ];
                for (field, reference) in references {
                    let Some(reference) = reference else { continue };
                    let source = index.resolve_ref(&reference).map_err(|error| ProjectError::at(
                        "RenderTexturePreflightFailed", path, format!("entity {} ({}) {field}: {error}", record.stable_id, record.name)))?;
                    if let Some(source) = source {
                        pack.0.entry(source.path.clone()).or_insert_with(|| source.clone());
                    }
                }
            }
        }
        Ok(pack)
    }

    pub(crate) fn stage(&self, output: &Path) -> io::Result<()> {
        for source in self.0.values() {
            let target = output.join(&source.path);
            fs::create_dir_all(target.parent().expect("render texture parent"))?;
            fs::write(&target, &source.descriptor_bytes)?;
            fs::write(AssetMeta::sidecar_path(&target), &source.sidecar_bytes)?;
        }
        Ok(())
    }
}

pub(crate) fn loose_render_texture(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    name.strip_suffix(".meta").unwrap_or(name).ends_with(RENDER_TEXTURE_SUFFIX)
}

fn scan(root: &Path) -> Result<RenderTextureAssetIndex, ProjectError> {
    RenderTextureAssetIndex::scan(root).map_err(|error| ProjectError::at("RenderTexturePreflightFailed", root, error))
}

pub(crate) fn validate_metadata(root: &Path) -> Result<(), ProjectError> {
    let index = scan(root)?;
    if let Some((path, error)) = index.validate_all().next() {
        return Err(ProjectError::at("RenderTexturePreflightFailed", Path::new(path), error));
    }
    Ok(())
}
