use crate::{canvas_preview, state::EditorState};
use me_scene::UiImage;

pub(super) struct Source { pub(super) label: String, pub(super) size: Option<[u32; 2]>, pub(super) missing: bool }

pub(super) fn resolve(state: &EditorState, image: &UiImage) -> Source {
    let (guid, hint, slice) = (image.sprite_guid, image.sprite_path.as_str(), image.sprite_slice_id);
    if guid.is_none() && hint.is_empty() && slice == 0 { return Source { label: "None (Solid Quad)".into(), size: None, missing: false }; }
    let path = canvas_preview::resolve_sprite_source(state, guid, hint);
    let reference = canvas_preview::sprite_reference_label(guid, hint);
    let filename = path.as_deref().unwrap_or_else(|| std::path::Path::new(&reference)).file_name().and_then(|name| name.to_str()).unwrap_or("Sprite");
    let missing = || Source { label: format!("Missing ({filename})"), size: None, missing: true };
    let Some((dimensions, meta)) = path.as_deref().and_then(|path| {
        let (w, h) = image::ImageReader::open(path).ok()?.into_dimensions().ok()?;
        Some(([w, h], canvas_preview::asset_meta(path)?))
    }) else { return missing(); };
    let Ok(region) = meta.sprite.region(dimensions, slice) else {
        return if slice == 0 { missing() } else { Source { label: format!("Missing Slice #{slice} ({filename})"), size: None, missing: true } };
    };
    if state.missing_sprite_references.contains(&(guid, hint.to_owned(), slice)) { return missing(); }
    let label = meta.sprite.slices.iter().find(|part| slice != 0 && part.id == slice)
        .map_or_else(|| filename.to_owned(), |part| format!("{filename} / {} #{slice}", part.name));
    Source { label, size: Some([region.rect_px[2], region.rect_px[3]]), missing: false }
}
