use std::sync::{Arc, OnceLock};

use cosmic_text::{
    Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight, Wrap,
    fontdb,
};
use image::{Rgba, RgbaImage};

use super::{
    Mat4, Sprite, Value, Vec2, color, flag, mapping::Mapping, number, positive, textures::Frame,
    unsigned,
};

const MAX_PIXELS: usize = 4 * 1024 * 1024;
const MAX_WORK: usize = 64 * 1024 * 1024;
const LIMIT: &str = "Label exceeds preview size, glyph or raster work limits";

#[derive(Default)]
pub(super) struct Labels {
    engine: Option<Box<Engine>>,
    count: usize,
    chars: usize,
    pixels: usize,
    work: usize,
}

struct Engine {
    fonts: FontSystem,
    cache: SwashCache,
}

impl Engine {
    fn new() -> Self {
        // Share the host font inventory only. Project strings and glyph caches live for one import.
        static HOST: OnceLock<fontdb::Database> = OnceLock::new();
        let db = HOST.get_or_init(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            db
        });
        Self {
            fonts: FontSystem::new_with_locale_and_db("zh-CN".into(), db.clone()),
            cache: SwashCache::new(),
        }
    }
}

pub(super) struct Label {
    pub(super) quad: Sprite,
    pub(super) missing: bool,
    pub(super) ignored_effects: bool,
}

impl Labels {
    pub(super) fn prepare(
        &mut self,
        raw: &Value,
        size: Vec2,
        pivot: Vec2,
        world: Mat4,
    ) -> Result<Option<Label>, &'static str> {
        let text = raw["_string"].as_str().unwrap_or_default();
        if text.is_empty() {
            return Ok(None);
        }
        if !flag(raw, "_isSystemFontUsed", true)
            || !raw["_font"].is_null()
            || !raw["_customMaterial"].is_null()
        {
            return Err("Only system-font labels without custom materials are supported");
        }
        if !positive(size) || !world.is_finite() || !pivot.is_finite() {
            return Err("Label requires a valid UITransform rectangle");
        }
        let overflow = unsigned(raw, "_overflow", 0);
        let requested = number(raw, "_fontSize", 40.0);
        let font = if overflow == 2 {
            number(raw, "_actualFontSize", requested).min(requested)
        } else {
            requested
        };
        let mut line = number(raw, "_lineHeight", font);
        if line <= 0.0 {
            line = font;
        } else if overflow == 2 {
            line *= font / requested;
        }
        let outline = if flag(raw, "_enableOutline", false) {
            number(raw, "_outlineWidth", 2.0).round()
        } else {
            0.0
        };
        if size.max_element() > 2048.0
            || !(1.0..=128.0).contains(&font)
            || !(1.0..=512.0).contains(&line)
            || !(0.0..=6.0).contains(&outline)
            || text.len() > 2048
            || self.count >= 256
        {
            return Err(LIMIT);
        }
        let chars = text.chars().count();
        let width = size.x.ceil() as usize;
        let height = size.y.ceil() as usize;
        let pixels = width * height;
        let radius = outline as usize;
        let work = pixels * (1 + 2 * radius).pow(2) + chars * (font.ceil() as usize).pow(2);
        if chars > 512
            || self.chars + chars > 8192
            || self.pixels + pixels > MAX_PIXELS
            || self.work + work > MAX_WORK
        {
            return Err(LIMIT);
        }
        self.count += 1;
        self.chars += chars;
        self.pixels += pixels;
        self.work += work;
        let engine = self.engine.get_or_insert_with(|| Box::new(Engine::new()));
        let attrs = Attrs::new()
            .family(Family::Name(raw["_fontFamily"].as_str().unwrap_or("Arial")))
            .weight(if flag(raw, "_isBold", false) {
                Weight::BOLD
            } else {
                Weight::NORMAL
            })
            .style(if flag(raw, "_isItalic", false) {
                Style::Italic
            } else {
                Style::Normal
            });
        let wrap = overflow == 3 || (overflow != 0 && flag(raw, "_enableWrapText", true));
        let mut buffer = Buffer::new(&mut engine.fonts, Metrics::new(font, line));
        buffer.set_size(wrap.then_some((size.x - 2.0 * outline).max(1.0)), None);
        buffer.set_wrap(if wrap { Wrap::WordOrGlyph } else { Wrap::None });
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut engine.fonts, false);
        let text_height = buffer
            .layout_runs()
            .last()
            .map_or(0.0, |run| run.line_top + run.line_height);
        let y = align(
            size.y - text_height,
            unsigned(raw, "_verticalAlign", 0),
            outline,
        );
        let mut mask = vec![0u8; pixels];
        let mut missing = false;
        for run in buffer.layout_runs() {
            let x = align(
                size.x - run.line_w,
                unsigned(raw, "_horizontalAlign", 0),
                outline,
            );
            for glyph in run.glyphs {
                if glyph.glyph_id == 0 {
                    missing = true;
                    continue;
                }
                let physical = glyph.physical((x, y + run.line_y), 1.0);
                if engine.cache.image_cache.len() >= 128 {
                    engine.cache.image_cache.clear();
                }
                engine.cache.with_pixels(
                    &mut engine.fonts,
                    physical.cache_key,
                    Color::rgb(255, 255, 255),
                    |dx, dy, c| {
                        let x = (physical.x + dx) as usize;
                        let y = (physical.y + dy) as usize;
                        if x < width && y < height {
                            let alpha = &mut mask[y * width + x];
                            *alpha = (*alpha).max(c.a());
                        }
                    },
                );
            }
        }
        if mask.iter().all(|&a| a == 0) {
            return if text.trim().is_empty() {
                Ok(None)
            } else {
                Err("No visible system font glyphs in the saved Label rectangle")
            };
        }
        let fill = color(raw, "_color", [255; 4]);
        let edge = color(raw, "_outlineColor", [0, 0, 0, 255]);
        let image = composite(&mask, width, height, radius, fill, edge);
        let min = -size * pivot;
        let frame = Frame {
            image: Arc::new(image),
            crop: [0, 0, width as u32, height as u32],
            original_size: size,
            offset: Vec2::ZERO,
            nearest: [false; 2],
        };
        let quad = Sprite {
            frame,
            world,
            min,
            max: min + size,
            mapping: Mapping::Simple,
            color: [255; 4],
        };
        let ignored_effects = flag(raw, "_enableShadow", false)
            || flag(raw, "_isUnderline", false)
            || number(raw, "_spacingX", 0.0) != 0.0;
        Ok(Some(Label {
            quad,
            missing,
            ignored_effects,
        }))
    }
}

fn align(space: f32, mode: u32, padding: f32) -> f32 {
    match mode {
        1 => space * 0.5,
        2 => space - padding,
        _ => padding,
    }
}

// Dilate the glyph mask with a round kernel for the stroke, then composite straight-alpha ink.
fn composite(
    mask: &[u8],
    width: usize,
    height: usize,
    radius: usize,
    fill: [u8; 4],
    edge: [u8; 4],
) -> RgbaImage {
    let mut stroke = vec![0u8; mask.len()];
    if radius > 0 {
        for (i, &alpha) in mask.iter().enumerate() {
            if alpha == 0 {
                continue;
            }
            let (x, y) = (i % width, i / width);
            for row in y.saturating_sub(radius)..=(y + radius).min(height - 1) {
                for column in x.saturating_sub(radius)..=(x + radius).min(width - 1) {
                    if row.abs_diff(y).pow(2) + column.abs_diff(x).pow(2) <= radius * radius {
                        let value = &mut stroke[row * width + column];
                        *value = (*value).max(alpha);
                    }
                }
            }
        }
    }
    RgbaImage::from_fn(width as u32, height as u32, |x, y| {
        let i = y as usize * width + x as usize;
        let ink = f32::from(mask[i]) / 255.0;
        let rim = f32::from(stroke[i]) * f32::from(edge[3]) * (1.0 - ink) / 65025.0;
        let alpha = ink + rim;
        if alpha == 0.0 {
            return Rgba([0; 4]);
        }
        let mut rgba = fill;
        for channel in 0..3 {
            rgba[channel] = ((ink * f32::from(fill[channel]) + rim * f32::from(edge[channel]))
                / alpha)
                .round() as u8;
        }
        rgba[3] = (alpha * f32::from(fill[3])).round() as u8;
        Rgba(rgba)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn labels_reject_excessive_work_before_loading_system_fonts() {
        let mut cache = Labels::default();
        let text = json!({"_string": "a".repeat(513)});
        assert!(
            cache
                .prepare(&text, Vec2::splat(80.0), Vec2::ZERO, Mat4::IDENTITY)
                .is_err()
        );
        for size in [Vec2::splat(0.), Vec2::splat(4096.), Vec2::splat(f32::NAN)] {
            assert!(
                cache
                    .prepare(&json!({"_string":"X"}), size, Vec2::ZERO, Mat4::IDENTITY)
                    .is_err()
            );
        }
        assert!(
            cache
                .prepare(
                    &json!({"_string":""}),
                    Vec2::ONE,
                    Vec2::ZERO,
                    Mat4::IDENTITY
                )
                .unwrap()
                .is_none()
        );
        assert!(cache.engine.is_none());
    }

    #[test]
    fn system_label_outline_is_clipped_and_respects_opacity() {
        let mut mask = vec![0; 9];
        mask[0] = 255;
        let image = composite(&mask, 3, 3, 1, [255, 80, 0, 128], [0, 12, 15, 255]);
        assert_eq!(image.get_pixel(0, 0).0, [255, 80, 0, 128]);
        assert_eq!(image.get_pixel(1, 0).0, [0, 12, 15, 128]);
        assert_eq!(image.get_pixel(0, 1).0, [0, 12, 15, 128]);
        assert_eq!(image.get_pixel(2, 2).0, [0; 4]);
    }
}
