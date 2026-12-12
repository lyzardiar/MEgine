//! Choose an exact face for each extended grapheme before applying OpenType shaping.

use crate::canvas_font::{CanvasFontRegistry, RegisteredFace, ResolvedStack};
use crate::text::RichShape;
use cosmic_text::{AttrsList, CacheKeyFlags, ShapeGlyph, ShapeLine, Shaping, fontdb};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Face(usize),
    Blank(usize),
    Missing,
}

struct FallbackSpan {
    range: Range<usize>,
    binding: Binding,
}

pub(crate) fn shape_line(registry: &mut CanvasFontRegistry, host: &fontdb::Database, stack: &ResolvedStack, line: &str, missing: &mut Vec<char>,
    rich: Option<(RichShape<'_>, usize)>,
) -> ShapeLine {
    let primary = stack.indices.first().copied().unwrap_or(registry.builtin);
    let spans = segment_fallback_spans(registry, host, stack, line, primary, missing);
    let mut attrs = AttrsList::new(&registry.faces[primary].attrs());
    for span in &spans {
        let index = match span.binding {
            Binding::Face(index) => index,
            Binding::Blank(_) => registry.builtin,
            Binding::Missing => registry.sentinel,
        };
        let face = registry.faces[index].attrs();
        if index != primary && rich.is_none() { attrs.add_span(span.range.clone(), &face); }
        if let Some((rich, offset)) = rich {
            rich.apply_face(&mut attrs, span.range.clone(), offset, &face, &registry.faces[index].bold_attrs());
        }
    }
    // Shape the original Unicode so BiDi levels and word-break opportunities
    // still refer to author text. Apply synthetic advances before cosmic layout.
    let mut shaped = ShapeLine::new(&mut registry.system, line, &attrs, Shaping::Advanced, 8);
    let notdef = stack.indices.first().map(|&i| &registry.faces[i]).filter(|face| face.notdef_advance.is_some())
        .unwrap_or(&registry.faces[registry.sentinel]);
    normalize_glyphs(registry, line, &spans, notdef, &attrs, &mut shaped);
    shaped
}

pub(crate) fn supports_char(registry: &mut CanvasFontRegistry, host: &fontdb::Database, stack: &ResolvedStack, ch: char) -> bool {
    let mut bytes = [0; 4];
    !matches!(choose_binding(registry, host, stack, ch.encode_utf8(&mut bytes)), Binding::Missing)
}

fn segment_fallback_spans(registry: &mut CanvasFontRegistry, host: &fontdb::Database, stack: &ResolvedStack, line: &str, primary: usize, missing: &mut Vec<char>) -> Vec<FallbackSpan> {
    let mut spans: Vec<FallbackSpan> = Vec::new();
    let mut previous = Binding::Face(primary);
    for (start, cluster) in line.grapheme_indices(true) {
        let binding = if cluster.chars().all(is_format_control) {
            previous
        } else {
            choose_binding(registry, host, stack, cluster)
        };
        if binding == Binding::Missing { missing.extend(cluster.chars().filter(|&ch| is_visible(ch))); }
        let end = start + cluster.len();
        match spans.last_mut() {
            Some(span) if span.binding == binding => span.range.end = end,
            _ => spans.push(FallbackSpan { range: start..end, binding }),
        }
        previous = binding;
    }
    spans
}

fn choose_binding(registry: &mut CanvasFontRegistry, host: &fontdb::Database, stack: &ResolvedStack, cluster: &str) -> Binding {
    let primary_chain = stack.indices.iter().copied();
    let builtin = registry.builtin;
    let use_builtin = stack.indices.is_empty() || registry.snapshot.allow_system_fallback;
    let covered = |ch, face: &ttf_parser::Face<'_>| face.glyph_index(ch).is_some_and(|id| id.0 != 0);
    if let Some(ch) = cluster.chars().find(|&ch| !is_format_control(ch) || ch == '\t').filter(|ch| ch.is_whitespace()) {
        let mut bytes = [0; 4];
        let selected = primary_chain.clone().find(|&i| registry.faces[i].covers(ch))
            .or_else(|| registry.system_face(host, ch.encode_utf8(&mut bytes), |face| covered(ch, face)))
            .or_else(|| (use_builtin && registry.faces[builtin].covers(ch)).then_some(builtin));
        let space = || primary_chain.clone().find(|&i| registry.faces[i].space_advance.is_some()).unwrap_or(builtin);
        return match selected {
            Some(index) if ch != '\t' => Binding::Face(index),
            Some(index) => Binding::Blank(index),
            None => Binding::Blank(space()),
        };
    }
    let full = primary_chain.clone().find(|&i| covers_cluster(cluster, |ch| registry.faces[i].covers(ch), |base, selector| registry.faces[i].covers_variation(base, selector)))
        .or_else(|| registry.system_face(host, cluster, |face| {
            covers_cluster(cluster, |ch| covered(ch, face), |base, selector| face.glyph_variation_index(base, selector).is_some_and(|id| id.0 != 0))
        })).or_else(|| (use_builtin && covers_cluster(cluster, |ch| registry.faces[builtin].covers(ch), |_, _| false)).then_some(builtin));
    if let Some(index) = full { return Binding::Face(index); }

    let mut visible = cluster.chars().filter(|&ch| is_visible(ch));
    let Some(base) = visible.next() else { return Binding::Face(stack.indices.first().copied().unwrap_or(builtin)); };
    let regional = |ch: char| ('\u{1f1e6}'..='\u{1f1ff}').contains(&ch);
    let atomic_sequence = visible.clone().next().is_some() && (cluster.contains('\u{200d}') || (regional(base) && visible.all(regional)));
    if atomic_sequence { return Binding::Missing; }
    let mut bytes = [0; 4];
    primary_chain.clone().find(|&i| registry.faces[i].covers(base))
        .or_else(|| registry.system_face(host, base.encode_utf8(&mut bytes), |face| covered(base, face)))
        .or_else(|| (use_builtin && registry.faces[builtin].covers(base)).then_some(builtin))
        .map_or(Binding::Missing, Binding::Face)
}

fn covers_cluster(cluster: &str, covers: impl Fn(char) -> bool, variation: impl Fn(char, char) -> bool) -> bool {
    let mut chars = cluster.chars().peekable();
    while let Some(ch) = chars.next() {
        if is_format_control(ch) { continue; }
        let supported = match chars.next_if(|&next| is_variation_selector(next)) {
            Some(selector) => variation(ch, selector),
            None => covers(ch),
        };
        if !supported { return false; }
    }
    true
}

fn normalize_glyphs(registry: &CanvasFontRegistry, text: &str, spans: &[FallbackSpan], notdef: &RegisteredFace, attrs: &AttrsList, shaped: &mut ShapeLine) {
    // Replacing a cosmic-text glyph also replaces its advance. Preserve tracking
    // on fallback spaces and missing glyphs without adding it twice on real faces.
    let spacing = |byte| attrs.get_span(byte).letter_spacing_opt.map_or(0.0, |em| em.0);
    let mut pen = 0.0;
    for span in &mut shaped.spans {
        for word in &mut span.words {
            let source = std::mem::take(&mut word.glyphs);
            for group in source.chunk_by(|a, b| a.start == b.start && a.end == b.end) {
                let glyph = &group[0];
                let range = glyph.start..glyph.end;
                let part = &text[range.clone()];
                if part.chars().all(is_format_control) { continue; }
                let index = spans.partition_point(|span| span.range.end <= range.start);
                let start = word.glyphs.len();
                match spans[index].binding {
                    Binding::Face(_) => {
                        for mut glyph in group.iter().filter(|g| g.glyph_id != 0).cloned() {
                            // Consume the registered face's bold marker before inline
                            // sprites use metadata as their layout slot.
                            if glyph.metadata != 0 {
                                glyph.metadata = 0;
                                glyph.font_weight = cosmic_text::Weight::BOLD;
                            }
                            word.glyphs.push(glyph);
                        }
                    }
                    Binding::Blank(index) => {
                        let face = &registry.faces[index];
                        let mut advance = face.space_advance.unwrap_or(0.25);
                        if part == "\t" {
                            let tab = 8.0 * face.tab_advance.unwrap_or(advance);
                            advance = ((pen / tab).floor() + 1.0) * tab - pen;
                        }
                        word.glyphs.push(synthetic_glyph(range, &registry.faces[registry.builtin], advance + spacing(glyph.start), glyph));
                    }
                    Binding::Missing => {
                        let advance = notdef.notdef_advance.expect("positive missing-glyph advance");
                        for (offset, ch) in part.char_indices().filter(|&(_, ch)| is_visible(ch)) {
                            let byte = range.start + offset;
                            word.glyphs.push(synthetic_glyph(byte..byte + ch.len_utf8(), notdef, advance + spacing(byte), glyph));
                        }
                        if span.level.is_rtl() { word.glyphs[start..].reverse(); }
                    }
                }
                // The tab stop includes the widths of the completed prior groups.
                pen += word.glyphs[start..].iter().map(|glyph| glyph.x_advance).sum::<f32>();
            }
        }
    }
}

fn synthetic_glyph(range: Range<usize>, face: &RegisteredFace, advance: f32, source: &ShapeGlyph) -> ShapeGlyph {
    ShapeGlyph {
        start: range.start, end: range.end,
        x_advance: advance, y_advance: 0.0, x_offset: 0.0, y_offset: 0.0,
        ascent: face.ascender, descent: face.descender, font_monospace_em_width: None,
        font_id: face.id, font_weight: face.weight, glyph_id: 0, color_opt: source.color_opt, metadata: 0,
        cache_key_flags: CacheKeyFlags::empty(), metrics_opt: source.metrics_opt,
    }
}

pub(crate) fn is_visible(ch: char) -> bool { !ch.is_whitespace() && !is_format_control(ch) }

fn is_variation_selector(ch: char) -> bool { matches!(ch, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}' | '\u{180b}'..='\u{180d}' | '\u{180f}') }

pub(crate) fn is_format_control(ch: char) -> bool {
    (ch.is_control() && ch != '\t') || is_variation_selector(ch)
        || matches!(ch, '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}
