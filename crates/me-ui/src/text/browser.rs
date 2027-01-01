//! Browser-backed runs. Only Rust values cross the ECS boundary. The scratch
//! context lives on its owning thread and is shared by measurement and paint.
use super::{CachedLayout, FontKind, LayoutMode, RichShape, ShapedTextMetrics, TextEngine};
use crate::{CanvasFontCatalog, CanvasFontFaceKey, CanvasFontQuery, MissingGlyphDiagnostic, RichTextStyle};
use me_gpu::{GlyphAtlas, GlyphRegion, GpuDevice};
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{HtmlCanvasElement, ImageData, OffscreenCanvas, TextMetrics};

#[path = "browser_layout.rs"]
mod layout;
pub(super) use layout::shape;

// Both CanvasRenderingContext2D and OffscreenCanvasRenderingContext2D implement
// these structural methods. No JS module imports or DOM overlays are required.
#[wasm_bindgen]
extern "C" {
    type Context;
    #[wasm_bindgen(method, structural, setter = font)]
    fn set_font(this: &Context, font: &str);
    #[wasm_bindgen(method, structural, setter = direction)]
    fn set_direction(this: &Context, direction: &str);
    #[wasm_bindgen(method, structural, setter = textAlign)]
    fn set_align(this: &Context, align: &str);
    #[wasm_bindgen(method, structural, setter = letterSpacing)]
    fn set_spacing(this: &Context, spacing: &str);
    #[wasm_bindgen(method, structural, setter = fillStyle)]
    fn set_fill(this: &Context, fill: &str);
    #[wasm_bindgen(method, structural, catch, js_name = measureText)]
    fn measure(this: &Context, text: &str) -> Result<TextMetrics, JsValue>;
    #[wasm_bindgen(method, structural, js_name = clearRect)]
    fn clear(this: &Context, x: u32, y: u32, width: u32, height: u32);
    #[wasm_bindgen(method, structural, catch, js_name = fillText)]
    fn draw(this: &Context, text: &str, x: i32, y: i32) -> Result<(), JsValue>;
    #[wasm_bindgen(method, structural, catch, js_name = getImageData)]
    fn pixels(this: &Context, x: u32, y: u32, width: u32, height: u32) -> Result<ImageData, JsValue>;
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Font {
    size: u32,
    spacing: u32,
    weight: u16,
    italic: bool,
    mono: bool,
    rtl: bool,
}

impl Font {
    fn new(size: f32, kind: FontKind, style: RichTextStyle, rtl: bool) -> Self {
        Self {
            size: style.size.unwrap_or(size).to_bits(),
            spacing: style.spacing_px.unwrap_or_default().to_bits(),
            weight: if style.bold { 700 } else if kind == FontKind::SansSemibold { 600 } else { 400 },
            italic: style.italic || kind == FontKind::SansItalic, mono: kind == FontKind::Mono, rtl,
        }
    }

    fn size(self) -> f32 { f32::from_bits(self.size) }

    fn scaled(self, scale: f32) -> Self {
        Self { size: (self.size() * scale).to_bits(), spacing: (f32::from_bits(self.spacing) * scale).to_bits(), ..self }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct CacheKey {
    font: Font,
    text: Arc<str>,
}

thread_local! {
    static SCRATCH: RefCell<Option<Canvas>> = RefCell::new(Canvas::new());
}

struct Canvas {
    surface: JsValue,
    ctx: Context,
    dimensions: [u32; 2],
    active: Option<Font>,
}

impl Canvas {
    fn new() -> Option<Self> {
        let options = js_sys::Object::new();
        js_sys::Reflect::set(&options, &"willReadFrequently".into(), &JsValue::TRUE).ok()?;
        let offscreen = || {
            let canvas = OffscreenCanvas::new(1, 1).ok()?;
            let ctx = canvas.get_context_with_context_options("2d", &options).ok()??;
            Some((canvas.into(), ctx))
        };
        let dom = || {
            let canvas: HtmlCanvasElement = web_sys::window()?.document()?.create_element("canvas").ok()?.dyn_into().ok()?;
            let ctx = canvas.get_context_with_context_options("2d", &options).ok()??;
            Some((canvas.into(), ctx))
        };
        let (surface, ctx) = offscreen().or_else(dom)?;
        Some(Self { surface, ctx: ctx.unchecked_into(), dimensions: [1, 1], active: None })
    }

    fn select(&mut self, font: Font) {
        if self.active == Some(font) { return; }
        let style = if font.italic { "italic " } else { "" };
        let family = if font.mono { "monospace" } else { "sans-serif" };
        self.ctx.set_font(&format!("{style}{} {}px {family}", font.weight, font.size()));
        self.ctx.set_direction(if font.rtl { "rtl" } else { "ltr" });
        self.ctx.set_spacing(&format!("{}px", f32::from_bits(font.spacing)));
        self.ctx.set_align("left");
        self.ctx.set_fill("#fff");
        self.active = Some(font);
    }

    fn width(&mut self, font: Font, text: &str) -> f32 {
        self.select(font);
        self.ctx.measure(text).map_or(0.0, |m| m.width() as f32)
    }

    fn raster(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, key: &CacheKey) -> Option<CachedGlyph> {
        self.select(key.font);
        let metrics = self.ctx.measure(&key.text).ok()?;
        let left = -metrics.actual_bounding_box_left().ceil() as i32;
        let top = metrics.actual_bounding_box_ascent().ceil() as i32;
        let width = metrics.actual_bounding_box_right().ceil() as i32 - left;
        let height = metrics.actual_bounding_box_descent().ceil() as i32 + top;
        if width <= 0 || height <= 0 { return None; }
        let (w, h) = (width as u32, height as u32);
        if w + 2 > atlas.texture.width() || h + 2 > atlas.texture.height() { return None; }
        for ((name, size), current) in [("width", w), ("height", h)].into_iter().zip(&mut self.dimensions) {
            if size <= *current { continue; }
            let capacity = size.next_power_of_two();
            js_sys::Reflect::set(&self.surface, &name.into(), &capacity.into()).ok()?;
            *current = capacity;
            self.active = None; // Resizing the bitmap resets all Canvas state.
        }
        self.select(key.font);
        self.ctx.clear(0, 0, w, h);
        self.ctx.draw(&key.text, -left, top).ok()?;
        let rgba = self.ctx.pixels(0, 0, w, h).ok()?.data();
        let region = atlas.allocate_and_upload(gpu, w, h, &rgba.0)?;
        Some(CachedGlyph { region, left, top })
    }
}

#[derive(Clone, Copy)]
pub(super) struct CachedGlyph {
    pub(super) region: GlyphRegion,
    pub(super) left: i32,
    pub(super) top: i32,
}

#[derive(Default)]
pub(super) struct RasterCache {
    glyphs: HashMap<CacheKey, CachedGlyph>,
    stamp: Option<(u64, u64)>,
    generation: u64,
}

impl RasterCache {
    pub(super) fn new() -> Self { Self::default() }

    pub(super) fn bind_atlas(&mut self, atlas: &GlyphAtlas) -> u64 {
        let stamp = atlas.cache_stamp();
        if self.stamp != Some(stamp) {
            self.glyphs.clear();
            self.stamp = Some(stamp);
            self.generation = self.generation.wrapping_add(1);
        }
        self.generation
    }

    pub(super) fn fetch_or_upload(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, key: &CacheKey, scale: f32) -> Option<CachedGlyph> {
        self.bind_atlas(atlas);
        let scaled;
        let key = if scale == 1.0 { key } else {
            scaled = CacheKey { font: key.font.scaled(scale), text: key.text.clone() };
            &scaled
        };
        if let Some(&cached) = self.glyphs.get(key) {
            if atlas.is_region_live(cached.region) {
                atlas.touch_region(cached.region);
                return Some(cached);
            }
            self.glyphs.remove(key);
        }
        let cached = SCRATCH.with_borrow_mut(|canvas| canvas.as_mut()?.raster(gpu, atlas, key))?;
        self.glyphs.insert(key.clone(), cached);
        Some(cached)
    }

    pub(super) fn fetch_for_paint(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, key: &CacheKey, x: f32, scale: f32) -> Option<(CachedGlyph, f32, f32)> {
        if scale > 1.0 && scale.is_finite() && key.font.size() * scale < atlas.texture.height() as f32
            && let Some(cached) = self.fetch_or_upload(gpu, atlas, key, scale) {
            return Some((cached, x, scale.recip()));
        }
        self.fetch_or_upload(gpu, atlas, key, 1.0).map(|cached| (cached, x, 1.0))
    }
}

impl TextEngine {
    pub fn font_backend_available() -> bool { SCRATCH.with_borrow(Option::is_some) }

    pub(super) fn measure_uncached(&mut self, text: &str, size: f32, font: FontKind, width: f32) -> ShapedTextMetrics {
        shape(text, size, font, Some(width), f32::INFINITY, LayoutMode::Widget, None, None).metrics
    }

    pub(super) fn shape_raw_with_styles(&mut self, text: &str, size: f32, font: FontKind, width: f32, height: f32, mode: LayoutMode, rich: Option<RichShape<'_>>) -> CachedLayout {
        let limit = match mode {
            LayoutMode::Widget => Some(width.max(16.0)),
            LayoutMode::Canvas { wrap: true, .. } => Some(width),
            _ => None,
        };
        shape(text, size, font, limit, height, mode, rich, None)
    }

    // Project face selection and diagnostics belong to the font-assets build.
    pub fn init_canvas_font_catalog(&mut self, _: CanvasFontCatalog) -> bool { false }
    pub fn canvas_project_faces_by_line(&self, layout: &CachedLayout) -> Vec<Vec<CanvasFontFaceKey>> { vec![Vec::new(); layout.runs.len()] }
    pub fn canvas_project_stack(&mut self, _: CanvasFontQuery<'_>) -> Arc<[CanvasFontFaceKey]> { Arc::from([]) }
    pub fn take_canvas_missing_glyph_diagnostics(&mut self) -> Vec<MissingGlyphDiagnostic> { Vec::new() }
    pub fn supports_canvas_password_bullet(&mut self, _: FontKind, _: CanvasFontQuery<'_>) -> bool { Self::font_backend_available() }
}
