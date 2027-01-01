//! Font publication and Canvas-only text shaping shared by Editor and Player.

use crate::canvas_content_fit::canvas_text_layout;
use crate::canvas_dropdown::{caption_text, caption_text_entity};
use crate::canvas_input_field::{CanvasInputFields, input_text_layout};
use crate::{CanvasFrame, CanvasNode};
use bevy_ecs::prelude::*;
use me_asset::{FontAssetIndex, FontAssetIssue};
use me_base::{FontAssetRef, FontFaceKey, MAX_FALLBACK_FONTS};
use me_gpu::{GlyphAtlas, GpuDevice};
use me_project::ProjectFontSettings;
use me_scene::{CanvasBindingSlot, InputContentType, SceneName, UiDropdown, UiInputField, UiText};
use me_ui::{CachedLayout, CanvasFontCatalog, CanvasFontFace, CanvasFontFaceKey, CanvasFontQuery, CanvasTextLayout, CanvasTextStyle, FontKind, MissingGlyphDiagnostic, ParsedRichText, ShapedTextMetrics, TextEngine, UiRect};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicPtr, Ordering};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CanvasFontScope { Project, Text(Entity) }

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MissingFontAssetDiagnostic {
    pub epoch: u64,
    pub scope: CanvasFontScope,
    pub reference: Option<FontAssetRef>,
    pub issue: FontAssetIssue,
}

/// Publish a validated disk or VFS index together with the project settings.
/// A Canvas frame will keep this publication until its next top-level layout.
#[derive(Clone, Resource)]
pub struct CanvasFontAssets(Arc<FontPublication>);

struct FontPublication {
    epoch: u64,
    index: Arc<FontAssetIndex>,
    project: ProjectFontSettings,
    has_project_stack: bool,
    project_issues: Vec<MissingFontAssetDiagnostic>,
    engine: FrameTextEngine,
    reported: Mutex<HashSet<MissingFontAssetDiagnostic>>,
    prepared_atlases: Mutex<HashSet<u64>>,
    glyph_issues: Mutex<Vec<MissingGlyphDiagnostic>>,
}

impl CanvasFontAssets {
    pub fn new(index: Arc<FontAssetIndex>, project: ProjectFontSettings, gpu: &GpuDevice, atlas: &mut GlyphAtlas) -> Self {
        Self::with_epoch(index, project, 1, gpu, atlas)
    }

    fn with_epoch(index: Arc<FontAssetIndex>, project: ProjectFontSettings, epoch: u64, gpu: &GpuDevice, atlas: &mut GlyphAtlas) -> Self {
        let mut project_issues = Vec::new();
        let project_stack = resolve_stack(&index, project.ordered_refs(), epoch, CanvasFontScope::Project, &mut project_issues);
        if !project.allow_system_fallback && project_stack.is_empty() && !project_issues.is_empty() {
            project_issues.push(exhausted(epoch, CanvasFontScope::Project));
        }
        let faces = index.sources().map(|source| CanvasFontFace { key: face_key(source.key), bytes: source.bytes.clone() }).collect();
        let has_project_stack = !project_stack.is_empty();
        let catalog = CanvasFontCatalog { faces, project_stack, allow_system_fallback: project.allow_system_fallback };
        let is_default_catalog = catalog.faces.is_empty() && catalog.project_stack.is_empty() && catalog.allow_system_fallback;
        if !is_default_catalog || epoch > 1 {
            atlas.reset(gpu);
        }
        let engine = FrameTextEngine::with_catalog((!is_default_catalog).then_some(catalog));
        let prepared_atlases = Mutex::new(HashSet::from([atlas.cache_stamp().0]));
        Self(Arc::new(FontPublication { epoch, index, project, has_project_stack, project_issues, engine, reported: Mutex::default(), prepared_atlases, glyph_issues: Mutex::default() }))
    }

    pub fn epoch(&self) -> u64 { self.0.epoch }

    /// A reused index and unchanged settings are already published.
    pub fn publish(&mut self, index: Arc<FontAssetIndex>, project: ProjectFontSettings, gpu: &GpuDevice, atlas: &mut GlyphAtlas) -> bool {
        if Arc::ptr_eq(&self.0.index, &index) && self.0.project == project { return false; }
        *self = Self::with_epoch(index, project, self.epoch() + 1, gpu, atlas);
        true
    }

    /// Run at frame start, before any Canvas or host text quads use this atlas.
    /// Each live atlas is cleared once per publication, across all viewports.
    pub fn prepare_glyph_atlas(&self, gpu: &GpuDevice, atlas: &mut GlyphAtlas) {
        if self.0.prepared_atlases.lock().insert(atlas.cache_stamp().0) { atlas.reset(gpu); }
    }
}

/// The pointer is only compared to an existing &mut borrow. It is never
/// dereferenced and stays valid while the owning publication or frame lives.
#[derive(Default)]
struct FrameTextEngine {
    engine: Mutex<Option<Box<TextEngine>>>,
    pending_catalog: Mutex<Option<CanvasFontCatalog>>,
    identity: AtomicPtr<TextEngine>,
}

impl FrameTextEngine {
    fn with_catalog(catalog: Option<CanvasFontCatalog>) -> Self {
        Self {
            engine: Mutex::default(),
            pending_catalog: Mutex::new(catalog),
            identity: AtomicPtr::default(),
        }
    }

    fn with<R>(&self, f: impl FnOnce(&mut TextEngine) -> R) -> R {
        let mut slot = self.engine.lock();
        let engine = slot.get_or_insert_with(|| {
            let mut engine = Box::new(TextEngine::new());
            if let Some(catalog) = self.pending_catalog.lock().take() {
                engine.init_canvas_font_catalog(catalog);
            }
            self.identity.store(&mut *engine, Ordering::Relaxed);
            engine
        });
        f(engine)
    }
}

#[derive(Default)]
pub(crate) struct CanvasFrameFonts {
    publication: Option<CanvasFontAssets>,
    legacy_engine: FrameTextEngine,
    nodes: HashMap<Entity, NodeFontStack>,
    nodes_resolved: bool,
    missing: Vec<MissingFontAssetDiagnostic>,
}

struct NodeFontStack {
    local: Vec<CanvasFontFaceKey>,
    name: String,
}

impl CanvasFrameFonts {
    pub fn begin(&mut self, world: &World) -> bool {
        let next = world.get_resource::<CanvasFontAssets>();
        let changed = match (self.publication.as_ref(), next) {
            (Some(previous), Some(next)) => !Arc::ptr_eq(&previous.0, &next.0),
            (None, None) => false,
            _ => true,
        };
        self.publication = next.cloned();
        self.nodes.clear();
        self.nodes_resolved = false;
        self.missing.clear();
        changed
    }

    fn epoch(&self) -> u64 { self.publication.as_ref().map_or(0, CanvasFontAssets::epoch) }

    pub fn identity(&self) -> (u64, usize) {
        (self.epoch(), self.publication.as_ref().map_or(0, |assets| Arc::as_ptr(&assets.0) as usize))
    }

    fn has_project_stack(&self, entity: Entity) -> bool {
        self.publication.as_ref().is_some_and(|assets| !assets.0.project.allow_system_fallback || assets.0.has_project_stack
            || self.nodes.get(&entity).is_some_and(|stack| !stack.local.is_empty()))
    }

    pub fn resolve_nodes(&mut self, world: &World, entities: &[Entity], report_missing: bool) {
        if self.nodes_resolved { return; }
        let Some(publication) = self.publication.as_ref().map(|assets| &assets.0) else { return; };
        self.nodes_resolved = true;
        self.missing.clone_from(&publication.project_issues);
        for &entity in entities {
            let Some(text) = world.get::<UiText>(entity) else { continue; };
            let scope = CanvasFontScope::Text(entity);
            let start = self.missing.len();
            let refs = text.font.iter().chain(text.fallback_fonts.iter().take(MAX_FALLBACK_FONTS));
            let local = resolve_stack(&publication.index, refs, publication.epoch, scope, &mut self.missing);
            if !publication.project.allow_system_fallback && local.is_empty() && !publication.has_project_stack && start < self.missing.len() {
                self.missing.push(exhausted(publication.epoch, scope));
            }
            let name = world.get::<SceneName>(entity).map_or_else(String::new, |name| name.0.clone());
            self.nodes.insert(entity, NodeFontStack { local, name });
        }
        if !report_missing { return; }
        let mut reported = publication.reported.lock();
        for issue in &self.missing {
            if reported.insert(issue.clone()) {
                tracing::warn!(epoch = issue.epoch, scope = ?issue.scope, font = ?issue.reference, code = issue.issue.code(), "Canvas font asset unavailable");
            }
        }
    }

    fn engine(&self) -> &FrameTextEngine {
        self.publication.as_ref().map_or(&self.legacy_engine, |assets| &assets.0.engine)
    }

    pub fn with_text<R>(&self, f: impl FnOnce(&mut TextEngine) -> R) -> R { self.engine().with(f) }

    /// Some hosts already call append_primitives inside with_layout_text.
    pub fn with_draw_text<R>(&self, supplied: &mut TextEngine, f: impl FnOnce(&mut TextEngine) -> R) -> R {
        let engine = self.engine();
        if std::ptr::eq(engine.identity.load(Ordering::Relaxed), supplied) { f(supplied) }
        else { engine.with(f) }
    }

    pub fn query(&self, entity: Option<Entity>) -> CanvasFontQuery<'_> {
        let stack = entity.and_then(|entity| self.nodes.get(&entity));
        CanvasFontQuery {
            stack: stack.map_or(&[], |stack| stack.local.as_slice()),
            entity_or_context: stack.map_or("Canvas", |stack| &stack.name),
            entity_bits: entity.map_or(0, Entity::to_bits),
        }
    }

    pub fn shape(&self, entity: Option<Entity>, display: &str, size: f32, layout: CanvasTextLayout, width: Option<f32>, edit: bool) -> Arc<CachedLayout> {
        let style = CanvasTextStyle { layout, fonts: self.query(entity) };
        self.with_text(|engine| engine.shape_canvas_text(display, size, FontKind::Sans, style, width, edit))
    }

    pub(crate) fn measure_rich(&self, entity: Entity, text: &UiText, parsed: &ParsedRichText, layout: CanvasTextLayout, width: Option<f32>) -> ShapedTextMetrics {
        let run = me_ui::TextRun { text: parsed.text(), font_size: intrinsic_size(text, false), font: FontKind::Sans, color: text.color,
            rect: UiRect { width: width.unwrap_or(f32::INFINITY), ..Default::default() }, clip: [0.0; 4], align: me_ui::TextAlign::Left, ellipsis: false };
        self.with_text(|engine| engine.shape_canvas_rich_text(parsed, run, CanvasTextStyle { layout, fonts: self.query(Some(entity)) }).metrics())
    }
}

impl CanvasFrame {
    pub fn font_epoch(&self) -> u64 { self.fonts.epoch() }

    pub fn prepare_font_atlas(&self, gpu: &GpuDevice, atlas: &mut GlyphAtlas) {
        if let Some(assets) = &self.fonts.publication { assets.prepare_glyph_atlas(gpu, atlas); }
    }

    /// Resolve the same local chain as drawing a Canvas text command.
    pub fn font_query(&self, entity: Option<Entity>) -> CanvasFontQuery<'_> { self.fonts.query(entity) }

    pub fn missing_font_assets(&self) -> &[MissingFontAssetDiagnostic] { &self.fonts.missing }

    pub fn missing_glyphs(&self) -> Vec<MissingGlyphDiagnostic> {
        let Some(assets) = &self.fonts.publication else { return Vec::new(); };
        self.with_layout_text(|engine| {
            let mut issues = assets.0.glyph_issues.lock();
            issues.extend(engine.take_canvas_missing_glyph_diagnostics());
            issues.iter().filter(|issue| issue.entity_bits == 0 || Entity::try_from_bits(issue.entity_bits).is_some_and(|entity| self.fonts.nodes.contains_key(&entity))).cloned().collect()
        })
    }

    pub fn shape_font_text(&self, entity: Entity, display: &str, size: f32, layout: CanvasTextLayout, width: Option<f32>, edit: bool) -> Arc<CachedLayout> {
        self.fonts.shape(Some(entity), display, size, layout, width, edit)
    }

    /// Measure in caller-supplied logical or paint units using the frame's font stack.
    pub fn measure_font_text(&self, entity: Entity, display: &str, size: f32, layout: CanvasTextLayout, width: Option<f32>, edit: bool) -> ShapedTextMetrics {
        self.shape_font_text(entity, display, size, layout, width, edit).metrics()
    }
}

fn face_key(key: FontFaceKey) -> CanvasFontFaceKey { CanvasFontFaceKey { guid: key.guid, face_index: key.face_index } }

fn exhausted(epoch: u64, scope: CanvasFontScope) -> MissingFontAssetDiagnostic {
    MissingFontAssetDiagnostic { epoch, scope, reference: None, issue: FontAssetIssue::AllChainExhausted }
}

fn resolve_stack<'a>(index: &FontAssetIndex, refs: impl Iterator<Item = &'a FontAssetRef>, epoch: u64, scope: CanvasFontScope, issues: &mut Vec<MissingFontAssetDiagnostic>) -> Vec<CanvasFontFaceKey> {
    let mut stack = Vec::new();
    for reference in refs.filter(|reference| reference.guid.is_some_and(|guid| !guid.is_zero()) || !reference.path.is_empty()) {
        match index.resolve(reference) {
            Ok(source) => {
                let key = face_key(source.key);
                if !stack.contains(&key) { stack.push(key); }
            }
            Err(issue) => {
                let diagnostic = MissingFontAssetDiagnostic { epoch, scope, reference: Some(reference.clone()), issue };
                if !issues.contains(&diagnostic) { issues.push(diagnostic); }
            }
        }
    }
    stack
}

/// Custom fonts shape in logical units even when an axis-aligned Overlay
/// paints into a scaled and pixel-snapped target rectangle.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CanvasTextGeometry {
    pub shape: UiRect,
    paint_origin: [f32; 2],
    pub scale: [f32; 2],
    pub logical: bool,
}

impl CanvasTextGeometry {
    pub fn new(frame: &CanvasFrame, node: &CanvasNode, paint: UiRect) -> Self {
        Self::for_text(node, paint, frame.fonts.has_project_stack(node.entity))
    }

    pub(crate) fn for_text(node: &CanvasNode, paint: UiRect, logical_font: bool) -> Self {
        let logical = node.local_rect.size();
        if node.legacy && logical_font && logical.x > 0.0 && logical.y > 0.0 && paint.width > 0.0 && paint.height > 0.0 {
            return Self {
                shape: UiRect { x: 0.0, y: 0.0, width: logical.x, height: logical.y },
                paint_origin: [paint.x, paint.y], scale: [paint.width / logical.x, paint.height / logical.y], logical: true,
            };
        }
        Self { shape: paint, paint_origin: [0.0; 2], scale: [1.0; 2], logical: false }
    }

    pub fn to_shape(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [(x - self.paint_origin[0]) / self.scale[0], (y - self.paint_origin[1]) / self.scale[1]]
    }

    pub fn to_paint(self, rect: UiRect) -> UiRect {
        let [scale_x, scale_y] = self.scale;
        UiRect {
            x: self.paint_origin[0] + rect.x * scale_x, y: self.paint_origin[1] + rect.y * scale_y,
            width: rect.width * scale_x, height: rect.height * scale_y,
        }
    }

    pub fn glyph_raster_scale(self) -> f32 { self.scale[0].max(self.scale[1]).max(1.0) }
}

// Content Size Fitter needs a stable preferred size before solving either axis.
// Resolve Auto Size against the final rectangle only, without feeding it back.
pub(crate) fn intrinsic_size(text: &UiText, edit: bool) -> f32 {
    if text.auto_size.enabled && !edit { text.auto_size.bounds()[1] } else { text.font_size }
}

pub(crate) struct LayoutTextInputs<'a> {
    pub has_auto_size: bool,
    pub overrides: HashMap<Entity, LayoutTextOverride<'a>>,
    pub displays: HashMap<Entity, std::borrow::Cow<'a, str>>,
    pub markup: HashMap<Entity, ParsedRichText>,
    pub overflow: HashMap<Entity, me_ui::CanvasVisibleOverflow>,
}

pub(crate) struct LayoutTextOverride<'a> {
    display: std::borrow::Cow<'a, str>,
    layout: CanvasTextLayout,
    edit: bool,
}

impl LayoutTextOverride<'_> {
    pub fn parts(&self) -> (&str, CanvasTextLayout, bool) { (&self.display, self.layout, self.edit) }
}

pub(crate) fn layout_text_inputs<'a>(world: &'a World, entities: &[Entity], inputs: Option<&CanvasInputFields>, fonts: &CanvasFrameFonts, preview: Option<&crate::canvas_script_layout::LayoutPreview<'a>>) -> LayoutTextInputs<'a> {
    let mut has_auto_size = false;
    let mut overrides = HashMap::new();
    let mut displays = HashMap::new();
    let mut input_placeholders = HashSet::new();
    let effective_text = |entity| preview.map_or_else(|| crate::canvas_localization::effective_ui_text(world, entity).unwrap_or_default().into(), |preview| preview.effective_text(world, entity));
    for &owner in entities {
        if let Some(control) = world.get::<UiDropdown>(owner) && let Some(entity) = caption_text_entity(world, owner)
            && let Some(text) = world.get::<UiText>(entity)
        {
            let display = preview.map_or_else(|| caption_text(world, owner, control).into(), |preview| preview.caption_text(world, owner, control));
            overrides.insert(entity, LayoutTextOverride { display, layout: canvas_text_layout(text, false), edit: false });
        }
        if let Some(field) = world.get::<UiInputField>(owner) && let Ok(entity) = CanvasBindingSlot::InputText.resolve(world, owner)
            && let Some(text) = world.get::<UiText>(entity)
        {
            // Intrinsic layout can affect public bounds. Keep password geometry independent of its value and preedit.
            let display = if field.content_type == InputContentType::Password { "M".into() }
            else { fonts.with_text(|engine| {
                if let Some(inputs) = inputs { inputs.layout_display(owner, field, engine, fonts.query(Some(entity))) }
                else { crate::canvas_input_field::input_display(field, preview.and_then(|preview| preview.edit(owner, field)), engine, fonts.query(Some(entity))).0.text }
            }) };
            overrides.insert(entity, LayoutTextOverride { display: display.into(), layout: input_text_layout(text, field, false), edit: true });
        }
        if world.get::<UiInputField>(owner).is_some() && let Ok(entity) = CanvasBindingSlot::InputPlaceholder.resolve(world, owner) {
            input_placeholders.insert(entity);
            if let Some(text) = world.get::<UiText>(entity).filter(|text| text.rich_text || text.inline_sprites_enabled) {
                overrides.entry(entity).or_insert_with(|| LayoutTextOverride { display: effective_text(entity), layout: canvas_text_layout(text, false), edit: false });
            }
        }
    }
    let mut input_mirrors = HashSet::new();
    if let Some(mut fields) = world.try_query::<&UiInputField>() {
        for field in fields.iter(world) {
            for binding in [&field.on_value_changed, &field.on_submit, &field.on_end_edit] {
                if let me_scene::InputTextBinding::SyncText { target_name, .. } = binding { input_mirrors.insert(target_name.as_str()); }
            }
        }
    }
    let mut markup = HashMap::new();
    let mut overflow = HashMap::new();
    for &entity in entities {
        let Some(text) = world.get::<UiText>(entity) else { continue; };
        has_auto_size |= text.auto_size.enabled;
        if overrides.contains_key(&entity) { continue; }
        let display = effective_text(entity);
        let mirror = world.get::<SceneName>(entity).is_some_and(|name| input_mirrors.contains(name.0.as_str()));
        if !mirror && !display.is_empty() && let Some(parsed) = parse_canvas_display(text, &display) { markup.insert(entity, parsed); }
        displays.insert(entity, display);
        if mirror { continue; }
        if input_placeholders.contains(&entity) { continue; }
        let mode = match world.get::<me_scene::UiTextOverflow>(entity) {
            Some(me_scene::UiTextOverflow::Clip) => me_ui::CanvasVisibleOverflow::Clip,
            Some(me_scene::UiTextOverflow::Ellipsis) => me_ui::CanvasVisibleOverflow::Ellipsis,
            _ => continue,
        };
        overflow.insert(entity, mode);
    }
    LayoutTextInputs { has_auto_size, overrides, displays, markup, overflow }
}

#[cfg(test)]
pub(crate) fn parse_canvas_text(text: &UiText) -> Option<ParsedRichText> { parse_canvas_display(text, &text.text) }

pub(crate) fn parse_canvas_display(text: &UiText, display: &str) -> Option<ParsedRichText> {
    let has_spacing = (text.character_spacing.is_finite() && text.character_spacing != 0.0)
        || (text.word_spacing.is_finite() && text.word_spacing > 0.0)
        || (text.paragraph_spacing.is_finite() && text.paragraph_spacing > 0.0);
    let parsed = if !text.inline_sprites_enabled {
        if text.rich_text {
            Some(me_ui::parse_rich_text(display))
        } else if has_spacing {
            Some(ParsedRichText::plain_for_layout(display.to_owned()))
        } else {
            None
        }
    } else {
        let bindings = text.inline_sprite_bindings.iter().take(me_scene::MAX_INLINE_SPRITE_BINDINGS).map(|binding| me_ui::InlineSpriteBinding {
            key: &binding.key, width_em: binding.width_em, height_em: binding.height_em, alt: &binding.alt,
        }).collect::<Vec<_>>();
        Some(if text.rich_text { me_ui::parse_rich_text_with_sprites(display, &bindings) } else { me_ui::parse_inline_sprites(display, &bindings) })
    };
    parsed.map(|p| {
        if has_spacing {
            p.with_base_spacing(text.character_spacing, text.word_spacing, text.paragraph_spacing)
        } else {
            p
        }
    })
}
