use super::{Choice, EditorState};
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
use me_base::AssetGuid;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) struct Identity {
    pub(super) guid: Option<AssetGuid>,
    region: Option<u64>,
}

fn fingerprint(slice: &SpriteSlice) -> u64 {
    let mut hash = DefaultHasher::new();
    slice.name.hash(&mut hash);
    slice.rect_px.hash(&mut hash);
    slice.pivot.map(|v| v.map(f32::to_bits)).hash(&mut hash);
    slice.border.map(|v| v.map(f32::to_bits)).hash(&mut hash);
    hash.finish()
}

impl Identity {
    pub(super) fn new(guid: Option<AssetGuid>, region: Option<&SpriteSlice>) -> Self {
        Self { guid, region: region.map(fingerprint) }
    }

    fn matches_region(&self, slices: &[SpriteSlice], id: u32) -> bool {
        let Some(expected) = self.region else { return id == 0 };
        let mut matches = slices.iter().filter(|slice| slice.id == id);
        matches.next().is_some_and(|slice| fingerprint(slice) == expected) && matches.next().is_none()
    }

    pub(super) fn resolve(&self, state: &EditorState, choice: &Choice) -> Option<AssetGuid> {
        let entry = state.asset_index.get(choice.index)?;
        if entry.is_dir || state.rel_path(&entry.path) != choice.path
            || !state.asset_refresh.sprite_picker_eligible(choice.index)
        {
            return None;
        }
        let expected = self.guid.unwrap_or_else(|| AssetGuid::from_hash(choice.path.as_bytes()));
        if state.asset_refresh.sprite_guid(choice.index).is_some_and(|guid| guid != expected) { return None; }
        match state.sprite_picker_guid_indices.get(&expected) {
            Some(index) if *index == Some(choice.index) => {}
            None if self.guid.is_none() => {}
            _ => return None,
        }
        if self.region.is_some() {
            let source = state.project_sprite_sources.get(&entry.path)?;
            if source.guid != expected || !self.matches_region(&source.slices, choice.slice) { return None; }
        }

        // Refresh may still be in flight. Read only the clicked asset's metadata
        // and commit this verified GUID directly, without opening it a second time.
        let _asset = me_project::open_plain_file(&entry.path, false, false).ok()?;
        let sidecar = AssetMeta::sidecar_path(&entry.path);
        let meta = match std::fs::symlink_metadata(&sidecar) {
            Ok(_) => me_asset::project_scan::sprite_meta(&entry.path)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && self.guid.is_none() && choice.slice == 0 => {
                // First import keeps the path-derived identity. An existing or racing
                // sidecar must never be overwritten by a stale browser selection.
                let _parents = crate::asset_db::creation::pin_folder(state, entry.path.parent()?).ok()?;
                let meta = AssetMeta::for_path(&choice.path, ImporterKind::Sprite);
                me_project::atomic_ron(&sidecar, &meta, false).ok()?;
                meta
            }
            _ => return None,
        };
        (meta.guid == expected && meta.importer == ImporterKind::Sprite
            && (choice.slice == 0 || meta.sprite.mode == SpriteMode::Multiple)
            && self.matches_region(&meta.sprite.slices, choice.slice)).then_some(expected)
    }
}
