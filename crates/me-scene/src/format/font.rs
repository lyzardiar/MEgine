//! Canonical authored font references shared by scene records, Prefabs and Text edits.

use crate::UiText;
use me_base::{FontAssetRef, MAX_FALLBACK_FONTS};
use serde::{Deserialize, Deserializer};

fn normalize_reference(reference: &mut FontAssetRef) {
    if reference.guid.is_some_and(|guid| guid.is_zero()) { reference.guid = None; }
    if reference.path.contains('\\') { reference.path = reference.path.replace('\\', "/"); }
}

pub(crate) fn normalize_primary(mut font: Option<FontAssetRef>) -> Option<FontAssetRef> {
    let reference = font.as_mut()?;
    normalize_reference(reference);
    font.filter(|reference| reference.guid.is_some() || !reference.path.is_empty())
}

pub(crate) fn normalize_fallbacks(mut fallbacks: Vec<FontAssetRef>) -> Vec<FontAssetRef> {
    if fallbacks.len() > MAX_FALLBACK_FONTS {
        tracing::warn!(count = fallbacks.len(), limit = MAX_FALLBACK_FONTS, "FallbackFontLimitExceeded");
        fallbacks.truncate(MAX_FALLBACK_FONTS);
    }
    fallbacks.iter_mut().for_each(normalize_reference);
    fallbacks
}

pub(crate) fn needs_normalization(text: &UiText) -> bool {
    let malformed = |reference: &FontAssetRef| reference.guid.is_some_and(|guid| guid.is_zero()) || reference.path.contains('\\');
    text.font.as_ref().is_some_and(|font| (font.guid.is_none() && font.path.is_empty()) || malformed(font))
        || text.fallback_fonts.len() > MAX_FALLBACK_FONTS || text.fallback_fonts.iter().any(malformed)
}

pub(crate) fn normalize_ui_text_fonts(mut text: UiText) -> UiText {
    text.font = normalize_primary(text.font);
    text.fallback_fonts = normalize_fallbacks(text.fallback_fonts);
    text
}

pub(crate) fn deserialize_primary<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<FontAssetRef>, D::Error> {
    Option::deserialize(deserializer).map(normalize_primary)
}

pub(crate) fn deserialize_fallbacks<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<FontAssetRef>, D::Error> {
    Vec::deserialize(deserializer).map(normalize_fallbacks)
}
