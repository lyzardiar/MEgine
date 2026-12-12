use crate::{canvas_preview, state::EditorState};
use me_scene::UiImage;

pub(super) struct Source { pub(super) label: String, pub(super) region: Option<me_asset::SpriteRegion>, pub(super) missing: bool }

impl Source {
    pub(super) fn size(&self) -> Option<[u32; 2]> {
        self.region.map(|region| [region.rect_px[2], region.rect_px[3]])
    }
}

pub(super) fn resolve(state: &EditorState, image: &UiImage) -> Source {
    let (guid, hint, slice) = (image.sprite_guid, image.sprite_path.as_str(), image.sprite_slice_id);
    if guid.is_none() && hint.is_empty() && slice == 0 { return Source { label: "None (Sprite)".into(), region: None, missing: false }; }
    let path = canvas_preview::resolve_sprite_source(state, guid, hint);
    let reference = canvas_preview::sprite_reference_label(guid, hint);
    let filename = path.as_deref().unwrap_or_else(|| std::path::Path::new(&reference)).file_name().and_then(|name| name.to_str()).unwrap_or("Sprite");
    let missing = || Source { label: format!("Missing ({filename})"), region: None, missing: true };
    let Some((dimensions, meta)) = path.as_deref().and_then(|path| {
        let (w, h) = image::ImageReader::open(path).ok()?.into_dimensions().ok()?;
        Some(([w, h], canvas_preview::asset_meta(path)?))
    }) else { return missing(); };
    let Ok(region) = meta.sprite.region(dimensions, slice) else {
        return if slice == 0 { missing() } else { Source { label: format!("Missing Slice #{slice} ({filename})"), region: None, missing: true } };
    };
    if state.missing_sprite_references.contains(&(guid, hint.to_owned(), slice)) { return missing(); }
    let label = meta.sprite.slices.iter().find(|part| slice != 0 && part.id == slice)
        .map_or_else(|| filename.to_owned(), |part| format!("{filename} / {} #{slice}", part.name));
    Source { label, region: Some(region), missing: false }
}
