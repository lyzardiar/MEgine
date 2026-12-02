//! Platform font-system initialization. Canvas shaping and rasterization stay shared.

use cosmic_text::FontSystem;

pub(crate) const BUILTIN_TTF: &[u8] = include_bytes!("../assets/fonts/engine-builtin-sans.ttf");

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn font_system() -> FontSystem { FontSystem::new() }

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn font_system() -> FontSystem { embedded_font_system() }

#[cfg(any(test, target_arch = "wasm32", target_os = "android"))]
fn embedded_font_system() -> FontSystem {
    let mut db = cosmic_text::fontdb::Database::new();
    db.load_font_data(BUILTIN_TTF.to_vec());
    let family = db.faces().next().and_then(|face| face.families.first().map(|(name, _)| name.clone()))
        .expect("embedded Canvas Sans must have a family");
    db.set_sans_serif_family(family.clone());
    db.set_serif_family(family.clone());
    db.set_monospace_family(family);
    FontSystem::new_with_locale_and_db("en-US".into(), db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_text::{Attrs, Buffer, Metrics, Shaping};

    #[test]
    fn webgpu_embedded_font_system_shapes_without_system_fonts() {
        let mut system = embedded_font_system();
        assert_eq!(system.db().faces().count(), 1);
        let mut buffer = Buffer::new(&mut system, Metrics::new(18.0, 23.0));
        buffer.set_text("Canvas 2D", &Attrs::new().family(cosmic_text::Family::SansSerif), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut system, false);
        let run = buffer.layout_runs().next().unwrap();
        assert!(run.line_w > 0.0);
        assert!(run.glyphs.iter().all(|glyph| glyph.glyph_id != 0));
    }
}
