//! Canvas-only font snapshots, exact face registration and diagnostic identity.

mod coverage;

use cosmic_text::{Attrs, Fallback, Family, FontSystem, fontdb};
use coverage::FontCodepointMap;
use me_base::AssetGuid;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use ttf_parser::{Face, GlyphId};
use unicode_script::Script;

const NO_ROAM: &str = "__me_canvas_no_roam";
use crate::font_loader::BUILTIN_TTF;
const TOFU_SENTINEL_TTF: &[u8] = include_bytes!("../assets/fonts/tofu-sentinel.ttf");

/// Stable project identity of one selected face, including faces in collections.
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

/// Resolved project snapshot supplied by the host. Invalid assets are omitted by
/// the resolver. The registry also checks the selected face before using it.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct CanvasFontCatalog {
    pub faces: Vec<CanvasFontFace>,
    pub project_stack: Vec<CanvasFontFaceKey>,
    pub allow_system_fallback: bool,
}

/// The stack contains local faces in author order. The engine appends the
/// snapshot's project stack and keeps the first occurrence of every valid key.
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

struct CanvasIsolatedFallback;

impl Fallback for CanvasIsolatedFallback {
    fn common_fallback(&self) -> &[&'static str] { &[] }
    fn forbidden_fallback(&self) -> &[&'static str] { &[NO_ROAM] }
    fn script_fallback(&self, _: Script, _: &str) -> &[&'static str] { &[] }
}

pub(crate) struct RegisteredFace {
    family: String,
    bold_family: String,
    bold_weight: fontdb::Weight,
    pub id: fontdb::ID,
    pub weight: fontdb::Weight,
    style: fontdb::Style,
    stretch: fontdb::Stretch,
    coverage: FontCodepointMap,
    pub ascender: f32,
    pub descender: f32,
    pub notdef_advance: Option<f32>,
    pub space_advance: Option<f32>,
    pub tab_advance: Option<f32>,
}

impl RegisteredFace {
    fn new(system: &mut FontSystem, slot: usize, mut info: fontdb::FaceInfo, face: &Face<'_>) -> Option<Self> {
        let family = format!("__me_canvas_face_{slot}");
        // A second name for the same static face splits ligatures at a bold
        // boundary without changing which project font covers the cluster.
        let bold_family = format!("{family}_bold");
        let language = fontdb::Language::English_UnitedStates;
        info.families = vec![(family.clone(), language), (bold_family.clone(), language), (NO_ROAM.into(), language)];
        let weight = info.weight;
        let style = info.style;
        let stretch = info.stretch;
        let id = system.db_mut().push_face_info(info);
        let Some(font) = system.get_font(id, weight) else {
            system.db_mut().remove_face(id);
            return None;
        };
        let bold_weight = font.as_swash().variations().find_by_tag(u32::from_be_bytes(*b"wght"))
            .map(|axis| fontdb::Weight(weight.0.max((axis.max_value() as u16).min(fontdb::Weight::BOLD.0))))
            .unwrap_or(weight);
        let em = f32::from(face.units_per_em());
        let advance = |id| face.glyph_hor_advance(id).filter(|&width| width > 0).map(|width| f32::from(width) / em);
        let notdef = GlyphId(0);
        let notdef_advance = face.glyph_bounding_box(notdef)
            .filter(|bounds| bounds.x_min < bounds.x_max && bounds.y_min < bounds.y_max)
            .and_then(|_| advance(notdef));
        Some(Self {
            family, bold_family, bold_weight, id, weight, style, stretch,
            coverage: FontCodepointMap::new(face),
            ascender: f32::from(face.ascender()).max(0.0) / em,
            descender: (-f32::from(face.descender())).max(0.0) / em,
            notdef_advance,
            space_advance: face.glyph_index(' ').filter(|id| id.0 != 0).and_then(advance),
            tab_advance: face.glyph_index('\t').filter(|id| id.0 != 0).and_then(advance),
        })
    }

    pub fn attrs(&self) -> Attrs<'_> {
        Attrs::new().family(Family::Name(&self.family)).weight(self.weight).style(self.style).stretch(self.stretch)
    }

    pub fn bold_attrs(&self) -> Attrs<'_> {
        // cosmic-text's exact-family lookup rejects a weight the face lacks.
        // Carry synthetic bold as metadata until the shape has selected this face.
        self.attrs().family(Family::Name(&self.bold_family)).weight(self.bold_weight)
            .metadata(usize::from(self.bold_weight.0 < fontdb::Weight::BOLD.0))
    }

    pub fn covers(&self, ch: char) -> bool { self.coverage.contains(ch) }
    pub fn covers_variation(&self, base: char, selector: char) -> bool { self.coverage.contains_variation(base, selector) }
}

pub(crate) struct ResolvedStack {
    pub id: u64,
    pub indices: Vec<usize>,
    pub(crate) keys: Arc<[CanvasFontFaceKey]>,
    hash: u64,
}

pub(crate) struct CanvasFontRegistry {
    pub snapshot: CanvasFontCatalog,
    pub system: FontSystem,
    pub faces: Vec<RegisteredFace>,
    pub builtin: usize,
    pub sentinel: usize,
    by_key: HashMap<CanvasFontFaceKey, usize>,
    stacks: HashMap<Vec<usize>, Arc<ResolvedStack>>,
    system_ids: Vec<fontdb::ID>,
    system_faces: HashMap<fontdb::ID, Option<usize>>,
    system_clusters: HashMap<String, Option<usize>>,
    reported: HashSet<(u64, char)>,
    pub diagnostics: Vec<MissingGlyphDiagnostic>,
    sdf_configs: HashMap<CanvasFontFaceKey, (u32, u32)>,
    pub(crate) sdf_configs_by_id: HashMap<fontdb::ID, (u32, u32)>,
}

impl CanvasFontRegistry {
    pub fn new(snapshot: CanvasFontCatalog, host_db: &fontdb::Database) -> Self {
        let mut system = FontSystem::new_with_locale_and_db_and_fallback("en-US".into(), fontdb::Database::new(), CanvasIsolatedFallback);
        let mut faces = Vec::new();
        let mut by_key = HashMap::new();
        for entry in &snapshot.faces {
            if let Some(face) = register_binary(&mut system, faces.len(), entry.bytes.clone(), entry.key.face_index) {
                by_key.insert(entry.key, faces.len());
                faces.push(face);
            }
        }
        let builtin = faces.len();
        faces.push(register_binary(&mut system, builtin, BUILTIN_TTF.into(), 0).expect("embedded Canvas ASCII face"));
        let sentinel = faces.len();
        faces.push(register_binary(&mut system, sentinel, TOFU_SENTINEL_TTF.into(), 0).expect("embedded Canvas missing-glyph face"));
        let mut system_ids = Vec::new();
        if snapshot.allow_system_fallback {
            let sans = host_db.family_name(&fontdb::Family::SansSerif);
            let candidates = host_db.faces().filter(|face| !face.families.iter().any(|(name, _)| name == "lucide"));
            let (preferred, others): (Vec<_>, Vec<_>) = candidates.partition(|face| face.families.iter().any(|(name, _)| name == sans));
            let mut preferred = preferred;
            me_base::sort::sort_by_key(&mut preferred, |face| (face.style != fontdb::Style::Normal, face.weight.0.abs_diff(400)));
            system_ids.extend(preferred.into_iter().chain(others).map(|face| face.id));
        }
        Self {
            snapshot, system, faces, builtin, sentinel, by_key, system_ids,
            stacks: HashMap::new(), system_faces: HashMap::new(), system_clusters: HashMap::new(),
            reported: HashSet::new(), diagnostics: Vec::new(),
            sdf_configs: HashMap::new(), sdf_configs_by_id: HashMap::new(),
        }
    }

    /// Store per-face SDF generation metrics `(glyph_size, spread)` (0 selects defaults `(48, 8)`).
    pub fn set_sdf_config(&mut self, key: CanvasFontFaceKey, glyph_size: u32, spread: u32) {
        let size = if glyph_size == 0 { 48 } else { glyph_size.clamp(24, 96) };
        let px_range = if spread == 0 { 8 } else { spread.clamp(2, 16) };
        self.sdf_configs.insert(key, (size, px_range));
        if let Some(&slot) = self.by_key.get(&key) {
            self.sdf_configs_by_id.insert(self.faces[slot].id, (size, px_range));
        }
    }

    pub fn resolve(&mut self, local: &[CanvasFontFaceKey]) -> Arc<ResolvedStack> {
        let mut indices = Vec::new();
        let mut keys = Vec::new();
        for key in local.iter().chain(&self.snapshot.project_stack) {
            if let Some(index) = self.by_key.get(key).copied().filter(|index| !indices.contains(index)) {
                indices.push(index);
                keys.push(*key);
            }
        }
        if let Some(stack) = self.stacks.get(&indices) { return stack.clone(); }
        let hash = keys.iter().flat_map(|key| key.guid.0.into_iter().chain(key.face_index.to_le_bytes()))
            .chain([u8::from(self.snapshot.allow_system_fallback)])
            .fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3));
        let stack = Arc::new(ResolvedStack { id: self.stacks.len() as u64 + 1, indices: indices.clone(), keys: keys.into(), hash });
        self.stacks.insert(indices, stack.clone());
        stack
    }

    pub(crate) fn project_face_ids(&self) -> impl Iterator<Item = (fontdb::ID, CanvasFontFaceKey)> + '_ {
        self.by_key.iter().map(|(&key, &index)| (self.faces[index].id, key))
    }

    pub fn has_system_fonts(&self) -> bool { !self.system_ids.is_empty() }

    /// Register a host face only after an explicitly enabled fallback selects it.
    /// It gets the same isolation tag as project faces.
    pub fn system_face(&mut self, host: &fontdb::Database, cluster: &str, covers: impl Fn(&Face<'_>) -> bool) -> Option<usize> {
        if self.system_ids.is_empty() { return None; }
        if let Some(&hit) = self.system_clusters.get(cluster) { return hit; }
        let mut selected = None;
        for &id in &self.system_ids {
            if self.system_faces.get(&id) == Some(&None) { continue; }
            let result = host.with_face_data(id, |bytes, index| {
                let face = Face::parse(bytes, index).ok()?;
                if !covers(&face) { return None; }
                let slot = *self.system_faces.entry(id).or_insert_with(|| {
                    let next = self.faces.len();
                    self.faces.push(RegisteredFace::new(&mut self.system, next, host.face(id)?.clone(), &face)?);
                    Some(next)
                });
                slot
            }).flatten();
            if result.is_some() {
                selected = result;
                break;
            }
        }
        if self.system_clusters.len() >= 4096 { self.system_clusters.clear(); }
        self.system_clusters.insert(cluster.to_owned(), selected);
        selected
    }

    pub fn report(&mut self, stack: &ResolvedStack, query: CanvasFontQuery<'_>, missing: &[char]) {
        for &ch in missing {
            if !self.reported.insert((stack.hash, ch)) { continue; }
            let diagnostic = MissingGlyphDiagnostic {
                entity_or_context: query.entity_or_context.to_owned(), entity_bits: query.entity_bits,
                font_stack_hash: stack.hash, codepoint: u32::from(ch), char_repr: ch, tried_fonts: stack.keys.clone(),
            };
            tracing::warn!(entity_or_context = diagnostic.entity_or_context, entity_bits = diagnostic.entity_bits,
                font_stack_hash = diagnostic.font_stack_hash, codepoint = diagnostic.codepoint,
                char_repr = %ch, tried_fonts = ?diagnostic.tried_fonts, "MissingGlyph");
            self.diagnostics.push(diagnostic);
        }
    }
}

fn register_binary(system: &mut FontSystem, slot: usize, bytes: Arc<[u8]>, index: u32) -> Option<RegisteredFace> {
    let face = Face::parse(&bytes, index).ok()?;
    let tables = face.tables();
    if tables.cmap.is_none() || (tables.glyf.is_none() && tables.cff.is_none() && tables.cff2.is_none()) {
        return None;
    }
    let info = fontdb::FaceInfo {
        id: fontdb::ID::dummy(),
        source: fontdb::Source::Binary(Arc::new(bytes.clone())),
        index,
        families: Vec::new(),
        post_script_name: format!("MECanvasFace{slot}"),
        style: match face.style() {
            ttf_parser::Style::Normal => fontdb::Style::Normal,
            ttf_parser::Style::Italic => fontdb::Style::Italic,
            ttf_parser::Style::Oblique => fontdb::Style::Oblique,
        },
        weight: fontdb::Weight(face.weight().to_number()),
        stretch: face.width(),
        monospaced: face.is_monospaced(),
    };
    RegisteredFace::new(system, slot, info, &face)
}
