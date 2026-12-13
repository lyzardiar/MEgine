//! Dispatch non-image previews to the matching background decoder.
use super::{audio_previews, material_previews, model_previews};
use std::path::Path;
use std::sync::atomic::AtomicBool;

mod font;

struct Preview {
    supports: fn(&Path) -> bool,
    decode: fn(&Path, u32) -> Option<image::RgbaImage>,
}

const TYPES: &[Preview] = &[
    Preview { supports: me_asset::is_font_asset, decode: font::decode },
    Preview { supports: material_previews::supports, decode: material_previews::decode },
    Preview { supports: model_previews::supports, decode: model_previews::decode },
];

pub(super) fn supports(path: &Path) -> bool {
    super::document_previews::supports(path) || audio_previews::supports(path) || TYPES.iter().any(|kind| (kind.supports)(path))
}

pub(super) fn decode(path: &Path, max_edge: u32, cancelled: &AtomicBool) -> Option<image::RgbaImage> {
    if audio_previews::supports(path) {
        return audio_previews::decode(path, max_edge, cancelled);
    }
    let kind = TYPES.iter().find(|kind| (kind.supports)(path))?;
    (kind.decode)(path, max_edge)
}
