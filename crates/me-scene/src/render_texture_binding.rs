//! Refresh authoring hints without touching the live world or its transaction log.

use crate::{EntityRecord, SceneAsset};
use me_asset::{RenderTextureAssetIndex, RenderTextureRef};
use std::{borrow::Cow, path::Path};

impl SceneAsset {
    pub(crate) fn needs_render_texture_guid_backfill(&self) -> bool {
        self.entities.iter().any(|record|
            record.camera_target_texture.as_ref().is_some_and(|camera| needs_guid(camera.target_guid, &camera.target_path))
                || record.ui_image.as_ref().is_some_and(|image| needs_guid(image.render_texture_guid, &image.render_texture_path)))
    }

    /// Fill path-only identities for a loaded document while retaining its authored path hints.
    pub fn backfill_render_texture_guids(&mut self, index: &RenderTextureAssetIndex) {
        for record in &mut self.entities {
            update_record(record, |reference| {
                if reference.guid.is_some_and(|guid| !guid.is_zero()) { return None; }
                let source = index.resolve_ref(&reference).ok().flatten()?;
                Some(RenderTextureRef { guid: Some(source.guid), path: reference.path })
            });
        }
    }
}

fn needs_guid(guid: Option<me_base::AssetGuid>, path: &str) -> bool {
    guid.is_none_or(|guid| guid.is_zero()) && !path.trim().is_empty()
}

pub(crate) fn backfill_for_load(path: &Path, mut scene: SceneAsset) -> SceneAsset {
    if scene.needs_render_texture_guid_backfill() && let Some(root) = project_root(path)
        && let Ok(index) = RenderTextureAssetIndex::scan(root)
    {
        scene.backfill_render_texture_guids(&index);
    }
    scene
}

pub(crate) fn refresh_for_save(path: &Path, scene: &mut Cow<'_, SceneAsset>) {
    if !scene.entities.iter().any(has_binding) { return; }
    let Some(root) = project_root(path) else { return; };
    let Ok(index) = RenderTextureAssetIndex::scan(root) else { return; };
    for record in &mut scene.to_mut().entities {
        update_record(record, |reference| index.resolve_ref(&reference).ok().flatten().map(|source| source.reference()));
    }
}

fn has_binding(record: &EntityRecord) -> bool {
    record.camera_target_texture.as_ref().is_some_and(|camera| !camera.target().is_unbound())
        || record.ui_image.as_ref().is_some_and(crate::UiImage::has_render_texture)
}

fn update_record(record: &mut EntityRecord, resolve: impl Fn(RenderTextureRef) -> Option<RenderTextureRef>) {
    if let Some(camera) = &mut record.camera_target_texture && let Some(target) = resolve(camera.target()) {
        camera.set_target(target);
    }
    if let Some(image) = &mut record.ui_image && image.has_render_texture() && let Some(target) = resolve(image.render_texture()) {
        image.set_render_texture(target);
    }
}

pub(crate) fn project_root(path: &Path) -> Option<&Path> {
    path.ancestors().find(|parent| parent.join(me_project::PROJECT_FILE).is_file()).or_else(|| {
        ["assets", "scenes"].into_iter().find_map(|directory| {
            path.ancestors().find(|parent| parent.file_name().is_some_and(|name| name == directory)).and_then(Path::parent)
        })
    }).map(|parent| if parent.as_os_str().is_empty() { Path::new(".") } else { parent })
}
