//! Pure-Rust Chlumský MTSDF (Multi-Channel + True Signed Distance Field) glyph generator.

mod coloring;
mod contour;
mod distance;
mod render;

use ttf_parser::{Face, GlyphId};

/// Canonical em height in atlas texels used for size-independent SDF generation.
pub const CANONICAL_EM_HEIGHT: f32 = 48.0;
/// Full signed-distance range in atlas texels (`0.5 + sd / px_range`).
pub const SDF_PX_RANGE: f32 = 8.0;
/// Texel padding added around the glyph bounding box on each side.
pub const SDF_PADDING: u32 = 8;
/// Upper dimension guard for pathological outlines; larger glyphs fall back to bitmap.
pub(super) const SDF_MAX_DIM: u32 = 256;

/// Size-independent `Rgba8Unorm` MTSDF glyph bitmap.
/// `left` and `top` are normalized `em` bearings (`font_size = 1.0`).
#[derive(Clone, Debug)]
pub struct SdfGlyphBitmap {
    pub width: u32,
    pub height: u32,
    pub left: f32,
    pub top: f32,
    pub em_scale: f32,
    pub px_range: f32,
    pub rgba: Vec<u8>,
}

/// Generate a canonical MTSDF bitmap from raw SFNT bytes for one glyph ID.
/// Returns `None` for empty/whitespace glyphs, missing outlines, or oversized bounds.
pub fn generate_mtsdf_glyph(
    sfnt_data: &[u8],
    face_index: u32,
    glyph_id: u16,
    synthetic_bold: bool,
) -> Option<SdfGlyphBitmap> {
    generate_mtsdf_glyph_with_config(
        sfnt_data,
        face_index,
        glyph_id,
        synthetic_bold,
        400,
        CANONICAL_EM_HEIGHT,
        SDF_PX_RANGE,
    )
}

/// Generate an MTSDF bitmap with explicit variable-font weight and atlas metrics.
pub fn generate_mtsdf_glyph_with_config(
    sfnt_data: &[u8],
    face_index: u32,
    glyph_id: u16,
    synthetic_bold: bool,
    font_weight: u16,
    em_height: f32,
    px_range: f32,
) -> Option<SdfGlyphBitmap> {
    if !em_height.is_finite() || em_height <= 0.0 || !px_range.is_finite() || px_range <= 0.0 {
        return None;
    }
    let mut face = Face::parse(sfnt_data, face_index).ok()?;
    if !synthetic_bold && face.is_variable() {
        let _ = face.set_variation(ttf_parser::Tag::from_bytes(b"wght"), f32::from(font_weight));
    }
    let gid = GlyphId(glyph_id);
    if face.is_color_glyph(gid)
        || face.glyph_svg_image(gid).is_some()
        || face.tables().sbix.and_then(|s| s.best_strike(u16::MAX)).and_then(|st| st.get(gid)).is_some()
        || face.tables().cbdt.and_then(|c| c.get(gid, u16::MAX)).is_some()
    {
        return None;
    }
    let units_per_em = f64::from(face.units_per_em());
    if units_per_em <= 0.0 {
        return None;
    }
    let scale = f64::from(em_height) / units_per_em;
    let mut builder = contour::ShapeBuilder::new(scale, 0.1);
    face.outline_glyph(gid, &mut builder)?;
    let mut shape = builder.build();
    if shape.is_empty() {
        return None;
    }
    coloring::color_shape(&mut shape);
    render::render_mtsdf_with_config(&shape, synthetic_bold, em_height, px_range)
}

#[cfg(test)]
mod tests;
