//! Visible Canvas text derived from the original line layout and author ranges.

use super::{CachedLayout, CachedRun, CanvasTextStyle, LayoutMode, RichShape, TextAlign, TextAlignV, TextEngine, TextRun, block_y, canvas_mode, line_x};
use crate::{LinkHitSegment, ParsedRichText, UiRect};
use super::characters;
use std::{collections::HashMap, ops::Range, sync::{Arc, Weak}};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CanvasVisibleOverflow { Clip, Ellipsis }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasVisibleAtomKind { Text, InlineSprite(usize) }

#[derive(Clone, Debug)]
pub struct CanvasVisibleAtom {
    /// Byte and scalar ranges in the resolved, parsed text. The inline index
    /// identifies the original markup range and the sprite's author metadata.
    pub source_bytes: Range<usize>,
    pub source_scalars: Range<usize>,
    pub kind: CanvasVisibleAtomKind,
    pub link_span: Option<u32>,
    /// Advance interval and line height, suitable for hit testing.
    pub rect: UiRect,
    wrap_space: bool,
}

#[derive(Clone, Debug)]
pub struct CanvasVisibleLine {
    pub source_bytes: Range<usize>,
    pub rect: UiRect,
    pub baseline: f32,
    pub rtl: bool,
    /// Shaped source atoms in physical left-to-right order.
    pub atoms: Vec<CanvasVisibleAtom>,
    /// Synthetic tail advance with no author range.
    pub marker: Option<UiRect>,
}

#[derive(Clone, Debug)]
pub struct CanvasVisibleText {
    layout: Arc<CachedLayout>,
    intrinsic_size: [f32; 2],
    rect: UiRect,
    lines: Arc<[CanvasVisibleLine]>,
}

const MAX_VISIBLE_LAYOUTS: usize = 256;

#[derive(Eq, Hash, PartialEq)]
struct VisibleKey {
    original: usize,
    rect: [u32; 4],
    horizontal: TextAlign,
    vertical: TextAlignV,
    overflow: CanvasVisibleOverflow,
    links: Vec<(u32, Range<usize>)>,
}

#[derive(Default)]
pub(super) struct VisibleCanvasCache(HashMap<VisibleKey, (Weak<CachedLayout>, CanvasVisibleText)>);

#[cfg(feature = "font")]
impl VisibleCanvasCache {
    pub(super) fn clear(&mut self) { self.0.clear(); }
}

impl CanvasVisibleText {
    /// Backing glyphs and inline items for the existing shaped Canvas emitters.
    /// Use the same run geometry and parsed value, and apply `text_rect` as a clip.
    pub fn layout(&self) -> &CachedLayout { &self.layout }
    pub fn shared_layout(&self) -> Arc<CachedLayout> { self.layout.clone() }
    pub fn text_rect(&self) -> UiRect { self.rect }
    pub fn lines(&self) -> &[CanvasVisibleLine] { &self.lines }
    /// Unwrapped preferred width and height under the original wrap budget.
    pub fn intrinsic_size(&self) -> [f32; 2] { self.intrinsic_size }

    pub fn link_segments(&self, underline_thickness: f32) -> Vec<LinkHitSegment> {
        let mut last_line = HashMap::new();
        for (index, line) in self.lines.iter().enumerate() {
            last_line.extend(line.atoms.iter().filter_map(|atom| atom.link_span.map(|span| (span, index))));
        }
        let mut result: Vec<LinkHitSegment> = Vec::new();
        for (index, line) in self.lines.iter().enumerate() {
            let mut tail_end = HashMap::new();
            for atom in &line.atoms {
                if let Some(span) = atom.link_span && !atom.wrap_space {
                    let end = tail_end.entry(span).or_insert(0);
                    *end = (*end).max(atom.source_scalars.end);
                }
            }
            let mut previous = None;
            for atom in &line.atoms {
                if atom.rect.width == 0.0 { continue; }
                let span = atom.link_span.filter(|span| !atom.wrap_space || last_line[span] == index
                    || atom.source_scalars.end <= tail_end.get(span).copied().unwrap_or(0));
                let Some((span, rect)) = span.zip(intersect(atom.rect, self.rect)) else { previous = None; continue; };
                if previous == Some(span) && let Some(last) = result.last_mut() && rect.x <= last.rect.x + last.rect.width + 0.0001 {
                    last.rect.width = (last.rect.x + last.rect.width).max(rect.x + rect.width) - last.rect.x;
                } else {
                    result.push(LinkHitSegment { span_index: span, line_index: index as u32, rect,
                        underline_y: (line.baseline + 1.0).min(line.rect.y + line.rect.height - underline_thickness.max(0.0)) });
                }
                previous = Some(span);
            }
        }
        result
    }
}

impl TextEngine {
    /// Shape a resolved logical string, optionally with author markup and inline
    /// dimensions. The unmodified measurement and the visible layout are independent.
    pub fn shape_canvas_visible_text(&mut self, parsed: Option<&ParsedRichText>, run: TextRun<'_>, style: CanvasTextStyle<'_>, overflow: CanvasVisibleOverflow) -> CanvasVisibleText {
        let plain;
        let parsed = match parsed {
            Some(parsed) => parsed,
            None => { plain = ParsedRichText::plain_for_layout(run.text.to_owned()); &plain }
        };
        let original = self.shape_canvas_rich_text_mode(parsed, run, style, true);
        let rect = run.rect;
        let dimensions = [rect.x, rect.y, rect.width, rect.height];
        let has_area = dimensions.into_iter().all(f32::is_finite) && rect.width > 0.0 && rect.height > 0.0;
        // The original cached shape identifies the parsed glyph styles, text,
        // inline dimensions, font stack/epoch and original wrap/line height.
        let key = (has_area && !original.runs.is_empty()).then(|| VisibleKey {
            original: Arc::as_ptr(&original) as usize, rect: dimensions.map(f32::to_bits), horizontal: run.align, vertical: style.layout.vertical, overflow,
            links: parsed.links().iter().map(|link| (link.span_index, link.char_range.clone())).collect(),
        });
        if let Some((weak, cached)) = key.as_ref().and_then(|key| self.visible_canvas_cache.0.get(key))
            && weak.strong_count() > 0
        {
            return cached.clone();
        }
        let width = if style.layout.wrap && original.preferred_width.is_none() {
            let mut unwrapped = style;
            unwrapped.layout.wrap = false;
            self.shape_canvas_rich_text_mode(parsed, run, unwrapped, true).metrics.width
        } else { original.preferred_size()[0] };
        let intrinsic_size = [width, original.metrics.height];
        if !has_area {
            let layout = rebuilt(&original, Vec::new());
            return CanvasVisibleText { layout, intrinsic_size, rect, lines: Arc::new([]) };
        }
        let original_identity = Arc::downgrade(&original);
        let atoms = source_atoms(parsed);
        let (layout, marker) = if overflow == CanvasVisibleOverflow::Ellipsis {
            self.ellipsize_canvas(parsed, run, style, &atoms, original)
        } else { (original, None) };
        let y = block_y(run, &layout, Some(style.layout));
        let lines = layout.runs.iter().enumerate().filter_map(|(index, line)| {
            let edit = line.edit_line.as_ref()?;
            let rect = UiRect { x: line_x(run, line.line_w, true), y: y + edit.top, width: line.line_w, height: edit.height };
            let marker = marker.filter(|&(tail, _)| tail == index).map(|(_, width)| UiRect {
                x: if line.rtl { rect.x } else { rect.x + rect.width - width }, width, ..rect
            });
            Some(CanvasVisibleLine { source_bytes: line.source_bytes.clone(), rect, baseline: y + line.line_y, rtl: line.rtl,
                atoms: line_atoms(line, rect, &atoms), marker })
        }).collect::<Vec<_>>().into();
        let visible = CanvasVisibleText { layout, intrinsic_size, rect, lines };
        if let Some(key) = key {
            let cache = &mut self.visible_canvas_cache.0;
            if cache.len() >= MAX_VISIBLE_LAYOUTS {
                cache.retain(|_, (weak, _)| weak.strong_count() > 0);
                if cache.len() >= MAX_VISIBLE_LAYOUTS {
                    cache.clear();
                }
            }
            // A weak reference prevents allocation address reuse while the key lives.
            cache.insert(key, (original_identity, visible.clone()));
        }
        visible
    }

    fn ellipsize_canvas(&mut self, parsed: &ParsedRichText, run: TextRun<'_>, style: CanvasTextStyle<'_>, atoms: &[CanvasVisibleAtom],
        original: Arc<CachedLayout>,
    ) -> (Arc<CachedLayout>, Option<(usize, f32)>) {
        let mut tail = None;
        for (index, line) in original.runs.iter().enumerate() {
            let edit = line.edit_line.as_ref().expect("visible Canvas uses rich geometry");
            if edit.top + edit.height > run.rect.height {
                let Some(previous) = index.checked_sub(1) else { return (rebuilt(&original, Vec::new()), None); };
                tail = Some(previous);
                break;
            }
            if line.line_w > run.rect.width {
                tail = Some(index);
                break;
            }
        }
        let Some(mut tail) = tail else { return (original, None); };
        // A glyph-level soft break can straddle a grapheme in the source.
        // Move the truncation line back so an earlier fragment cannot survive alone.
        while tail > 0 {
            let start = original.runs[tail].source_bytes.start;
            let first = atoms.partition_point(|atom| atom.source_bytes.end <= start);
            let Some(atom) = atoms.get(first).filter(|atom| atom.source_bytes.start < start) else { break; };
            let Some(index) = original.runs[..tail].iter().rposition(|line| line.source_bytes.start <= atom.source_bytes.start
                && atom.source_bytes.start < line.source_bytes.end) else { break; };
            tail = index;
        }
        let source = &original.runs[tail];
        let mut runs = original.runs[..tail].to_vec();
        #[cfg(feature = "font")]
        let stack = self.canvas_registry.resolve(style.fonts.stack);
        #[cfg(feature = "font")]
        let legacy = self.uses_legacy_canvas_fonts(&stack);
        let mode = canvas_mode(run.font_size, style.layout, false, false);
        let LayoutMode::Canvas { line_height_bits, .. } = mode else { unreachable!() };
        let shape = |parsed: &ParsedRichText| {
            let rich = RichShape { styles: parsed.shaping_styles(), paragraph_gaps: &[], canvas: style.layout, base_size: run.font_size, min_line_height: f32::from_bits(line_height_bits), explicit_visible: true };
            #[cfg(feature = "font")]
            let inline = (!parsed.inline_sprites().is_empty()).then_some(parsed);
            #[cfg(feature = "font")]
            let layout = self.shape_resolved_canvas(parsed.text(), run.font_size, run.font, &stack, legacy, mode, None, Some(rich), inline);
            #[cfg(not(feature = "font"))]
            let layout = super::raster::shape(parsed.text(), run.font_size, run.font, None, f32::INFINITY, mode, Some(rich), Some(parsed));
            layout.runs.into_iter().next()
        };
        #[cfg(feature = "font")]
        let mut shape = shape;
        let ellipsis = shape(&ParsedRichText::plain_for_layout("…".into()));
        #[cfg(feature = "font")]
        let has_glyphs = |line: &CachedRun| !line.glyphs.is_empty() && line.glyphs.iter().all(|(glyph, _, _)| glyph.glyph_id != 0);
        #[cfg(not(feature = "font"))]
        let has_glyphs = |line: &CachedRun| !line.glyphs.is_empty();
        let marker = if ellipsis.as_ref().is_some_and(has_glyphs) { ellipsis } else {
            shape(&ParsedRichText::plain_for_layout("...".into())).filter(has_glyphs).or(ellipsis)
        };
        let mut line = empty_tail(source, parsed);
        let mut marker_geometry = None;
        if let Some(marker) = marker.filter(|marker| marker.line_w <= run.rect.width) {
            let start = prefix_start(parsed.text(), &original.runs, tail);
            let first = atoms.partition_point(|atom| atom.source_bytes.start < start);
            let last = atoms.partition_point(|atom| atom.source_bytes.end <= source.source_bytes.end);
            for atom in atoms[first.min(last)..last].iter().rev().filter(|atom| !atom.wrap_space) {
                let bytes = start..atom.source_bytes.end;
                let (fragment, scalar_start, sprite_start) = parsed.shape_fragment(bytes.clone(), source.rtl);
                let Some(prefix) = shape(&fragment).filter(|line| line.line_w + marker.line_w <= run.rect.width) else { continue; };
                line = remap_prefix(prefix, source, bytes, scalar_start, sprite_start, if source.rtl { marker.line_w } else { 0.0 });
                break;
            }
            let x = if source.rtl { 0.0 } else { line.line_w };
            line.glyphs.extend(marker.glyphs.into_iter().map(|(glyph, gx, gy)| (glyph, gx + x, gy)));
            line.line_w += marker.line_w;
            marker_geometry = Some((tail, marker.line_w));
        }
        runs.push(line);
        (rebuilt(&original, runs), marker_geometry)
    }
}

fn prefix_start(text: &str, runs: &[CachedRun], tail: usize) -> usize {
    let start = runs[tail].source_bytes.start;
    let lower = tail.checked_sub(1).map_or(0, |index| runs[index].source_bytes.end).min(start);
    // Shaped ranges begin at the first glyph. Keep any leading author controls
    // of this row in the candidate even though they produce no advance box.
    text[lower..start].char_indices().rev().take_while(|&(_, ch)| characters::is_format_control(ch)
        && !matches!(ch, '\n' | '\r' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}'))
        .last().map_or(start, |(offset, _)| lower + offset)
}

fn rebuilt(original: &CachedLayout, runs: Vec<CachedRun>) -> Arc<CachedLayout> {
    let mut metrics = original.metrics;
    metrics.width = runs.iter().map(|line| line.line_w).fold(0.0, f32::max);
    metrics.height = runs.last().and_then(|line| line.edit_line.as_ref()).map_or(0.0, |line| line.top + line.height);
    metrics.line_count = runs.len();
    metrics.glyph_count = runs.iter().map(|line| line.glyphs.len()).sum();
    Arc::new(CachedLayout { metrics, preferred_width: original.preferred_width, runs, missing: original.missing.clone(), registered_fonts: original.registered_fonts })
}

fn empty_tail(source: &CachedRun, parsed: &ParsedRichText) -> CachedRun {
    let scalar = parsed.scalar_byte_offsets().partition_point(|&byte| byte < source.source_bytes.start);
    let mut edit_line = source.edit_line.clone();
    if let Some(edit) = &mut edit_line {
        edit.start = scalar;
        edit.end = scalar;
        edit.spans.clear();
    }
    CachedRun { line_y: source.line_y, line_w: 0.0, source_bytes: source.source_bytes.start..source.source_bytes.start,
        rtl: source.rtl, glyphs: Vec::new(), edit_line, rich_glyphs: Vec::new(), inline: Vec::new() }
}

fn remap_prefix(mut line: CachedRun, source: &CachedRun, bytes: Range<usize>, scalar_start: usize, sprite_start: usize, x: f32) -> CachedRun {
    let mut hidden = Vec::new();
    let scalar = |index: usize| scalar_start + index.saturating_sub(1);
    for (index, (glyph, mut meta)) in std::mem::take(&mut line.glyphs).into_iter().zip(std::mem::take(&mut line.rich_glyphs)).enumerate() {
        if meta.char_range.end <= 1 { hidden.push(index); continue; }
        meta.char_range = scalar(meta.char_range.start)..scalar(meta.char_range.end);
        line.glyphs.push((glyph.0, glyph.1 + x, glyph.2));
        line.rich_glyphs.push(meta);
    }
    for sprite in &mut line.inline {
        sprite.glyph_offset -= hidden.partition_point(|&index| index < sprite.glyph_offset);
        sprite.index += sprite_start;
        sprite.rect.x += x;
        sprite.rect.y += source.line_y - line.line_y;
    }
    let edit = line.edit_line.as_mut().unwrap();
    let original = source.edit_line.as_ref().unwrap();
    edit.top = original.top;
    edit.height = original.height;
    edit.baseline = original.baseline;
    edit.start = scalar(edit.start);
    edit.end = scalar(edit.end);
    edit.spans.retain_mut(|span| {
        if span.index == 0 { return false; }
        span.index = scalar(span.index);
        span.leading += x;
        span.trailing += x;
        true
    });
    line.line_y = source.line_y;
    line.source_bytes = bytes;
    line
}

fn source_atoms(parsed: &ParsedRichText) -> Vec<CanvasVisibleAtom> {
    let text = parsed.text();
    let offsets = parsed.scalar_byte_offsets();
    let mut atoms = Vec::new();
    let mut push = |source_bytes: Range<usize>, kind, wrap_space| {
        let source_scalars = offsets.partition_point(|&byte| byte < source_bytes.start)..offsets.partition_point(|&byte| byte < source_bytes.end);
        let index = parsed.links().partition_point(|link| link.char_range.end <= source_scalars.start);
        let link_span = parsed.links().get(index).filter(|link| link.char_range.start <= source_scalars.start
            && source_scalars.end <= link.char_range.end).map(|link| link.span_index);
        atoms.push(CanvasVisibleAtom { source_bytes, source_scalars, kind, link_span, rect: UiRect::default(), wrap_space });
    };
    let mut start = 0;
    for (index, sprite) in parsed.inline_sprites().iter().map(Some).chain([None]).enumerate() {
        let end = sprite.map_or(text.len(), |sprite| offsets[sprite.logical_index]);
        for (offset, cluster) in text[start..end].grapheme_indices(true) {
            let wrap_space = cluster.chars().all(|ch| ch.is_whitespace() && !matches!(ch, '\u{a0}' | '\u{2007}' | '\u{202f}'));
            if cluster.chars().any(|ch| characters::is_visible(ch) || (ch.is_whitespace() && !ch.is_control()) || ch == '\t') {
                push(start + offset..start + offset + cluster.len(), CanvasVisibleAtomKind::Text, wrap_space);
            }
        }
        if let Some(sprite) = sprite {
            start = offsets[sprite.logical_index + 1];
            push(end..start, CanvasVisibleAtomKind::InlineSprite(index), false);
        }
    }
    atoms
}

fn line_atoms(line: &CachedRun, rect: UiRect, atoms: &[CanvasVisibleAtom]) -> Vec<CanvasVisibleAtom> {
    let first = atoms.partition_point(|atom| atom.source_bytes.end <= line.source_bytes.start);
    let last = atoms.partition_point(|atom| atom.source_bytes.start < line.source_bytes.end);
    let atoms = &atoms[first.min(last)..last];
    let mut bounds = vec![[f32::INFINITY, f32::NEG_INFINITY]; atoms.len()];
    for span in &line.edit_line.as_ref().unwrap().spans {
        let index = atoms.partition_point(|atom| atom.source_scalars.end <= span.index);
        if let Some(atom) = atoms.get(index).filter(|atom| atom.source_scalars.contains(&span.index)) {
            let [left, right] = &mut bounds[index];
            *left = left.min(span.leading.min(span.trailing));
            *right = right.max(span.leading.max(span.trailing));
            debug_assert!(!atom.source_scalars.is_empty());
        }
    }
    let mut positioned: Vec<_> = atoms.iter().zip(bounds).filter(|(_, [left, right])| left <= right).map(|(atom, [left, right])| {
        CanvasVisibleAtom { rect: UiRect { x: rect.x + left, width: right - left, ..rect }, ..atom.clone() }
    }).collect();
    me_base::sort::sort_by(&mut positioned, |a, b| a.rect.x.total_cmp(&b.rect.x));
    positioned
}

fn intersect(a: UiRect, b: UiRect) -> Option<UiRect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let width = (a.x + a.width).min(b.x + b.width) - x;
    let height = (a.y + a.height).min(b.y + b.height) - y;
    (width > 0.0 && height > 0.0).then_some(UiRect { x, y, width, height })
}
