//! Authored inline sprites for Canvas text.

use crate::UiText;
use me_base::AssetGuid;
use me_render::sprite_assets::SpriteReference;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_INLINE_SPRITE_BINDINGS: usize = 64;
pub const MAX_INLINE_SPRITE_KEY_BYTES: usize = 64;
pub const MAX_INLINE_SPRITE_ALT_BYTES: usize = 256;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct InlineSpriteRef {
    pub guid: Option<AssetGuid>,
    pub path: String,
    pub slice_id: u32,
}

impl From<&InlineSpriteRef> for SpriteReference {
    fn from(sprite: &InlineSpriteRef) -> Self {
        Self { guid: sprite.guid, path: sprite.path.clone(), slice_id: sprite.slice_id }
    }
}

impl From<SpriteReference> for InlineSpriteRef {
    fn from(sprite: SpriteReference) -> Self {
        Self { guid: sprite.guid, path: sprite.path, slice_id: sprite.slice_id }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct InlineSpriteBinding {
    pub key: String,
    pub sprite: InlineSpriteRef,
    pub width_em: f32,
    pub height_em: f32,
    pub alt: String,
}

impl Default for InlineSpriteBinding {
    fn default() -> Self {
        Self { key: String::new(), sprite: InlineSpriteRef::default(), width_em: 1.0, height_em: 1.0, alt: String::new() }
    }
}

impl InlineSpriteBinding {
    pub fn sprite_reference(&self) -> SpriteReference { (&self.sprite).into() }
}

pub fn is_valid_inline_sprite_key(key: &str) -> bool {
    (1..=MAX_INLINE_SPRITE_KEY_BYTES).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum InlineSpriteBindingError {
    #[error("at most {} inline sprite bindings are allowed", MAX_INLINE_SPRITE_BINDINGS)]
    TooManyBindings,
    #[error("inline sprite binding {index} needs an ASCII key of 1–64 letters, digits, underscores or hyphens")]
    InvalidKey { index: usize },
    #[error("inline sprite binding {index} repeats an existing key")]
    DuplicateKey { index: usize },
    #[error("inline sprite binding {index} needs a width in 0.25–4 em")]
    InvalidWidth { index: usize },
    #[error("inline sprite binding {index} needs a height in 0.25–4 em")]
    InvalidHeight { index: usize },
    #[error("inline sprite binding {index} needs a single-line alt of at most {} UTF-8 bytes", MAX_INLINE_SPRITE_ALT_BYTES)]
    InvalidAlt { index: usize },
}

impl UiText {
    /// Validate author input without querying assets. Missing references can be kept for repair.
    pub fn validate_inline_sprite_bindings(&self) -> Result<(), InlineSpriteBindingError> {
        use InlineSpriteBindingError::*;
        if self.inline_sprite_bindings.len() > MAX_INLINE_SPRITE_BINDINGS { return Err(TooManyBindings); }
        let mut keys = HashSet::with_capacity(self.inline_sprite_bindings.len());
        for (index, binding) in self.inline_sprite_bindings.iter().enumerate() {
            if !is_valid_inline_sprite_key(&binding.key) { return Err(InvalidKey { index }); }
            if !keys.insert(binding.key.as_str()) { return Err(DuplicateKey { index }); }
            if !(0.25..=4.0).contains(&binding.width_em) { return Err(InvalidWidth { index }); }
            if !(0.25..=4.0).contains(&binding.height_em) { return Err(InvalidHeight { index }); }
            if binding.alt.len() > MAX_INLINE_SPRITE_ALT_BYTES || binding.alt.contains(['\n', '\r', '\u{000b}', '\u{000c}', '\u{0085}', '\u{2028}', '\u{2029}']) {
                return Err(InvalidAlt { index });
            }
        }
        Ok(())
    }

    pub(crate) fn has_inline_sprite_data(&self) -> bool { self.inline_sprites_enabled || !self.inline_sprite_bindings.is_empty() }
}
