//! Link geometry in the aligned, top-down space of a shaped Canvas text run.

use crate::{ParsedRichText, TextEditLayout, UiRect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkHitSegment {
    pub span_index: u32,
    pub line_index: u32,
    pub rect: UiRect,
    pub underline_y: f32,
}

/// Build one hit rectangle per covered visual line using the actual scalar advances.
pub fn link_hit_segments(parsed: &ParsedRichText, geometry: &TextEditLayout, underline_thickness: f32) -> Vec<LinkHitSegment> {
    let thickness = underline_thickness.max(0.0);
    let mut segments = Vec::new();
    for link in parsed.links() {
        let range = &link.char_range;
        let lines = geometry.lines();
        let covers = |line: &crate::TextEditLine| line.start < range.end && range.start < line.end
            && line.spans.iter().any(|span| range.contains(&span.index));
        let Some(last) = lines.iter().rposition(covers) else { continue; };
        for (index, line) in lines[..=last].iter().enumerate().filter(|(_, line)| covers(line)) {
            let covered = line.spans.iter().filter(|span| range.contains(&span.index));
            let mut end = covered.clone().map(|span| span.index + 1).max().unwrap_or(range.start);
            if index < last {
                while end > range.start && scalar_is_wrap_space(parsed, end - 1) { end -= 1; }
            }
            let (left, right) = covered.filter(|span| span.index < end).fold((f32::INFINITY, f32::NEG_INFINITY), |(left, right), span| {
                (left.min(span.leading.min(span.trailing)), right.max(span.leading.max(span.trailing)))
            });
            if left.is_finite() && right.is_finite() && right > left && line.height > 0.0 {
                segments.push(LinkHitSegment {
                    span_index: link.span_index, line_index: index as u32,
                    rect: UiRect { x: left, y: line.top, width: right - left, height: line.height },
                    underline_y: (line.baseline + 1.0).min(line.top + line.height - thickness),
                });
            }
        }
    }
    segments
}

fn scalar_is_wrap_space(parsed: &ParsedRichText, index: usize) -> bool {
    parsed.byte_range(index..index + 1).is_some_and(|range| matches!(&parsed.text()[range], " " | "\t"))
}

/// Left/top inclusive and right/bottom exclusive. The caller applies Canvas clipping first.
pub fn hit_link(segments: &[LinkHitSegment], [x, y]: [f32; 2]) -> Option<&LinkHitSegment> {
    segments.iter().find(|segment| {
        let rect = segment.rect;
        rect.x <= x && x < rect.x + rect.width && rect.y <= y && y < rect.y + rect.height
    })
}

#[cfg(test)]
#[path = "text/text_links_tests.rs"]
mod tests;
