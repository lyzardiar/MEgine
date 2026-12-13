//! Outline-only type samples for the Project thumbnail worker.
use image::{Rgba, RgbaImage};
use std::path::Path;
use swash::{
    FontRef,
    scale::{ScaleContext, outline::Outline},
    zeno::{Mask, Transform},
};

const MAX_EDGE: u32 = crate::project_panel::thumbnails::DETAIL_EDGE;
const MAX_POINTS: usize = 8192;
const FALLBACK_GLYPHS: u16 = 64;

pub(super) fn decode(path: &Path, max_edge: u32) -> Option<RgbaImage> {
    let edge = max_edge.min(MAX_EDGE);
    if edge == 0 {
        return None;
    }
    let (bytes, summary) = me_asset::font::read_font_for_preview(path).ok()?;
    // Use the same rasterizer as cosmic-text without registering this face in the
    // application font system. No fallback, embedded bitmap or color strike lookup.
    let font = FontRef::from_index(&bytes, summary.face_index as usize)?;
    let cmap = font.charmap();
    let mut context = ScaleContext::with_max_entries(1);
    let mut scaler = context.builder(font).build();
    let mut outline = |id: u16| {
        if id == 0 || id >= summary.glyph_count {
            return None;
        }
        let glyph = scaler.scale_outline(id)?;
        if !(3..=MAX_POINTS).contains(&glyph.points().len())
            || glyph
                .points()
                .iter()
                .any(|p| !(p.x.abs() <= 65536.0 && p.y.abs() <= 65536.0))
        {
            return None;
        }
        let bounds = glyph.bounds();
        (bounds.width() >= 1.0 && bounds.height() >= 1.0).then_some(glyph)
    };
    let mut glyphs = Vec::with_capacity(2);
    for [first, second] in [['A', 'a'], ['文', '字']] {
        let [a, b] = [cmap.map(first), cmap.map(second)];
        glyphs.extend(outline(a));
        if a != b {
            glyphs.extend(outline(b));
        }
        if !glyphs.is_empty() {
            break;
        }
    }
    if glyphs.is_empty() {
        // Symbol fonts often only map private-use characters. Never use glyph zero
        // (.notdef), and do not scan an entire CJK collection looking for ink.
        glyphs.push((1..summary.glyph_count.min(FALLBACK_GLYPHS + 1)).find_map(outline)?);
    }
    render(&glyphs, edge)
}

fn render(glyphs: &[Outline], edge: u32) -> Option<RgbaImage> {
    // Preserve a common baseline and scale. Fit ink rather than the em square,
    // allowing for negative side bearings, descenders and unusually wide faces.
    let mut bounds = glyphs.first()?.bounds();
    let mut width = 0.0;
    for glyph in glyphs {
        let b = glyph.bounds();
        bounds.min.y = bounds.min.y.min(b.min.y);
        bounds.max.y = bounds.max.y.max(b.max.y);
        width += b.width();
    }
    let size = edge as f32;
    let gap = if glyphs.len() > 1 { 0.055 * size } else { 0.0 };
    let scale = ((0.88 * size - gap) / width).min(0.74 * size / bounds.height());
    let mut x = (size - width * scale - gap) * 0.5;
    let baseline = (size + (bounds.max.y + bounds.min.y) * scale) * 0.5;
    let mut image = RgbaImage::from_pixel(edge, edge, Rgba([35, 40, 51, 255]));
    let mut ink = false;
    for glyph in glyphs {
        let b = glyph.bounds();
        let transform = Transform::new(scale, 0.0, 0.0, -scale, x - b.min.x * scale, baseline);
        // Never size a mask from the font's own dimensions.
        let (mask, _) = Mask::new(glyph.path())
            .transform(Some(transform))
            .size(edge, edge)
            .render();
        for (pixel, coverage) in image.pixels_mut().zip(mask) {
            if coverage == 0 {
                continue;
            }
            ink = true;
            for (channel, target) in pixel.0.iter_mut().zip([230u8, 237, 249]) {
                *channel +=
                    ((u16::from(target - *channel) * u16::from(coverage) + 127) / 255) as u8;
            }
        }
        x += b.width() * scale + gap;
    }
    ink.then_some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_panel::{asset_previews, tests::stage};
    use std::fs;

    #[test]
    fn font_thumbnail_draws_the_selected_file_without_system_fallback() {
        let staging = stage();
        let dir = staging.path();
        let assets = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/canvas-font-assets/assets/Fonts");
        let copy = |source: &Path, target: &str| {
            let path = dir.join(target);
            fs::copy(source, &path).unwrap();
            assert!(asset_previews::supports(&path));
            let image = asset_previews::decode(&path, 80, &std::sync::atomic::AtomicBool::new(false)).unwrap();
            assert_eq!(image.dimensions(), (80, 80));
            assert!(image.pixels().any(|pixel| pixel[0] > 200));
            assert!(image.pixels().any(|pixel| pixel[0] < 60));
            assert!(!me_asset::AssetMeta::sidecar_path(&path).exists());
            image
        };
        let latin = copy(&assets.join("MeTestLatin.ttf"), "Latin.TTF");
        let cjk = copy(&assets.join("MeTestCjk.ttf"), "CJK.otf");
        assert_ne!(
            latin, cjk,
            "different outline proportions, no shared fallback"
        );
        let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-ui/assets/fonts/lucide.ttf");
        assert_ne!(copy(&icons, "Symbols.ttf"), latin);
        let collection = assets.join("MeTestCollection.ttc");
        assert_eq!(
            copy(&collection, "Faces.ttc"),
            copy(&collection, "Other.OTC")
        );
        assert_eq!(
            decode(&collection, u32::MAX).unwrap().dimensions(),
            (MAX_EDGE, MAX_EDGE)
        );
        assert!(decode(&collection, 0).is_none());
    }

    #[test]
    fn font_thumbnail_rejects_corrupt_oversize_and_mismatched_sources() {
        let staging = stage();
        let path = staging.path().join("Sample.ttc");
        fs::write(&path, b"ttcf\0\x01\0\0\0\0\0\x01").unwrap();
        assert!(decode(&path, 80).is_none());
        let single = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/canvas-font-assets/assets/Fonts/MeTestLatin.ttf");
        fs::copy(&single, &path).unwrap();
        assert!(decode(&path, 80).is_none());
        let path = path.with_extension("ttf");
        fs::copy(single, &path).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(me_asset::MAX_FONT_ASSET_BYTES as u64 + 1)
            .unwrap();
        assert!(decode(&path, 80).is_none());
        assert!(!asset_previews::supports(&path.with_extension("woff2")));
    }
}
