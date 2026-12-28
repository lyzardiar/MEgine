//! Lightweight no-op Canvas font stubs compiled when feature `font` is disabled.

use me_base::AssetGuid;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CanvasFontFaceKey {
    pub guid: AssetGuid,
    pub face_index: u32,
}

#[derive(Clone, Eq, PartialEq)]
pub struct CanvasFontFace {
    pub key: CanvasFontFaceKey,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Default, Eq, PartialEq)]
pub struct CanvasFontCatalog {
    pub faces: Vec<CanvasFontFace>,
    pub project_stack: Vec<CanvasFontFaceKey>,
    pub allow_system_fallback: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CanvasFontQuery<'a> {
    pub stack: &'a [CanvasFontFaceKey],
    pub entity_or_context: &'a str,
    pub entity_bits: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissingGlyphDiagnostic {
    pub entity_or_context: String,
    pub entity_bits: u64,
    pub font_stack_hash: u64,
    pub codepoint: u32,
    pub char_repr: char,
    pub tried_fonts: Arc<[CanvasFontFaceKey]>,
}
