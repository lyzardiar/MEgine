//! Confirm the current set of affected references before publishing new slice metadata.
use crate::sprite_importer::SpriteImportDraft;
use me_app::App;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_scene::SceneName;
use std::collections::HashSet;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SliceUse {
    owner: u64,
    slot: &'static str,
    slice: u32,
    label: String,
}

pub(super) fn confirmed(draft: &mut SpriteImportDraft, app: &mut App, relative: &str) -> bool {
    let affected = references(draft, app, relative);
    // A confirmation is valid only for this attempt, even if publishing fails.
    if affected.is_empty() || affected == draft.confirm_removed {
        draft.confirm_removed.clear();
        return true;
    }
    let mut labels = affected.iter().take(8).map(|r| r.label.clone()).collect::<Vec<_>>().join(", ");
    if affected.len() > 8 { labels.push_str(&format!(" (+{} more)", affected.len() - 8)); }
    draft.error = Some(format!("Apply again to remove slices used by: {labels}"));
    draft.confirm_removed = affected;
    false
}

fn references(draft: &SpriteImportDraft, app: &mut App, relative: &str) -> Vec<SliceUse> {
    let Some(meta) = draft.original_meta() else { return Vec::new() };
    if meta.sprite.slices.is_empty() { return Vec::new(); }
    let keep: HashSet<_> = draft.settings.slices.iter().map(|s| s.id).collect();
    let removed: HashSet<_> = meta.sprite.slices.iter().map(|s| s.id).filter(|id| !keep.contains(id)).collect();
    if removed.is_empty() { return Vec::new(); }

    let mut result = Vec::new();
    let mut check = |entity: Entity, name: Option<&SceneName>, slot: &'static str,
                     guid: Option<AssetGuid>, path: &str, slice: u32| {
        if !removed.contains(&slice) { return; }
        let matches = match guid.filter(|id| !id.is_zero()) {
            Some(id) => id == meta.guid,
            None => path.replace('\\', "/") == relative,
        };
        if !matches { return; }
        let title = name.map(|n| n.0.as_str()).filter(|n| !n.is_empty()).unwrap_or(slot);
        result.push(SliceUse { owner: entity.to_bits(), slot, slice, label: format!("{title} (#{slice})") });
    };
    for (entity, name, sprite) in app.world.query::<(Entity, Option<&SceneName>, &me_render::SpriteRenderer)>().iter(&app.world) {
        check(entity, name, "SpriteRenderer", sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id);
    }
    for (entity, name, image) in app.world.query::<(Entity, Option<&SceneName>, &me_scene::UiImage)>().iter(&app.world) {
        check(entity, name, "UI Image", image.sprite_guid, &image.sprite_path, image.sprite_slice_id);
    }
    result.sort_unstable();
    result
}
