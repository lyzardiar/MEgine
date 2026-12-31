//! Paint text decorations from the glyph layout already used by this draw. These
//! quads inherit the text's clip, projection, source, masks and Canvas effects.
use super::*;
use crate::CanvasRichTextPaint;
use me_ui::{CharSpan, RichTextGlyph};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq)]
struct Ink {
    color: [f32; 4],
    size: f32,
    link_thickness: Option<f32>,
    underline: bool,
    strikethrough: bool,
}

fn ink_at(rich: CanvasRichTextPaint<'_>, base: Ink, scalar: usize) -> Option<Ink> {
    let parsed = &rich.layout.parsed;
    let sprites = parsed.inline_sprites();
    let slot = sprites.partition_point(|sprite| sprite.logical_index < scalar);
    if sprites.get(slot).is_some_and(|sprite| sprite.logical_index == scalar) { return None; }
    let offset = *parsed.scalar_byte_offsets().get(scalar)?;
    let styles = parsed.styles();
    let index = styles.partition_point(|style| style.byte_range.end <= offset);
    let style = styles.get(index).filter(|style| style.byte_range.contains(&offset)).map(|r| r.style).unwrap_or_default();
    let glyph = RichTextGlyph { char_range: scalar..scalar + 1, color: style.color };
    let color = rich.glyph_color(&glyph, glyph.authored_color(base.color), base.color);
    let links = parsed.links();
    let index = links.partition_point(|link| link.char_range.end <= scalar);
    let linked = rich.underline() && links.get(index).is_some_and(|link| link.char_range.contains(&scalar));
    // When the component underline is off, the link pass paints this range.
    Some(Ink { color, size: style.size.unwrap_or(base.size), link_thickness: linked.then_some(rich.layout.thickness),
        underline: base.underline || style.underline && !linked, strikethrough: base.strikethrough || style.strikethrough })
}

// Coalesce adjacent visual advances of equal style, including ligatures and
// right-to-left runs. Inline sprites leave a gap. An ellipsis has no source span.
fn spans(base: Ink, rich: Option<CanvasRichTextPaint<'_>>, line: usize, rect: UiRect,
    advances: &[CharSpan], mut paint: impl FnMut(f32, f32, Ink)) {
    let Some(rich) = rich else { paint(rect.x, rect.x + rect.width, base); return };
    let mut pending: Option<(f32, f32, Ink)> = None;
    for span in advances {
        let left = rect.x + span.leading.min(span.trailing).max(0.0);
        let right = rect.x + span.leading.max(span.trailing).min(rect.width);
        if right <= left { continue; }
        let Some(ink) = ink_at(rich, base, span.index) else { continue };
        if let Some((x, end, old)) = &mut pending
            && ink == *old && left <= *end + 0.001 && right >= *x - 0.001 {
            *x = (*x).min(left);
            *end = (*end).max(right);
        } else {
            if let Some((x, end, old)) = pending { paint(x, end, old); }
            pending = Some((left, right, ink));
        }
    }
    if let Some((x, end, ink)) = pending { paint(x, end, ink); }
    if let Some(marker) = rich.layout.visible.as_ref().and_then(|v| v.lines().get(line)).and_then(|line| line.marker) {
        paint(marker.x, marker.x + marker.width, base);
    }
}

impl CanvasFrame {
    pub(super) fn emit_text_lines(&self, world: &World, engine: &mut TextEngine, command: &CanvasDrawCommand<'_>,
        mut emit: impl FnMut(UiRect, [f32; 4])) {
        let Some(text) = command.font_entity().and_then(|owner| world.get::<UiText>(owner)) else { return };
        let CanvasPrimitive::Text { rich, .. } = command.primitive else { return };
        if !text.underline && !text.strikethrough && !rich.is_some_and(|rich| rich.layout.parsed.styles().iter()
            .any(|run| run.style.underline || run.style.strikethrough)) { return; }
        let Some((run, layout, edit, geometry)) = self.command_text_run(command) else { return };
        if run.text.is_empty() || !run.font_size.is_finite() || run.font_size <= 0.0 { return; }
        let visible = rich.is_some_and(|r| r.layout.visible.is_some());
        if !visible && (run.rect.width < 1.0 || run.rect.height < 1.0) { return; }
        let mut shaping = layout;
        if geometry.is_some_and(|g| g.logical) { shaping.pixel_perfect = false; }
        let shaped = if let Some(rich) = rich { rich.layout.shaped.clone() } else {
            let style = CanvasTextStyle { layout: shaping, fonts: self.font_query(command.font_entity()) };
            engine.shape_canvas_text(run.text, run.font_size, run.font, style, Some(run.rect.width), edit)
        };
        let scale = geometry.map_or(1.0, |g| g.scale[1]);
        let base = Ink { color: run.color, size: run.font_size, link_thickness: None, underline: text.underline, strikethrough: text.strikethrough };
        shaped.visit_canvas_lines(run, shaping, |line, bounds, baseline, advances| {
            if !(bounds.height > 0.0 && baseline.is_finite()) { return; }
            spans(base, rich, line, bounds, advances, |left, right, ink| {
                if ink.color[3] <= 0.0 { return; }
                let mut rule = |offset: f32, thickness: f32| {
                    let height = thickness.min(bounds.height);
                    let y = (baseline + offset).clamp(bounds.y, bounds.y + (bounds.height - height).max(0.0));
                    let rect = UiRect { x: left, y, width: right - left, height };
                    let mut rect = geometry.map_or(rect, |g| g.to_paint(rect));
                    if layout.pixel_perfect {
                        let end = (rect.x + rect.width).round();
                        rect.x = rect.x.round();
                        rect.width = end - rect.x;
                        rect.y = rect.y.round();
                        rect.height = rect.height.round().max(1.0);
                    }
                    if let Some(visible) = intersect_rect(rect, command.clip) { emit(visible, ink.color); }
                };
                // Font-relative placement follows nested size spans and Auto Size.
                let thickness = (ink.size / 16.0).max(1.0);
                if ink.underline {
                    if let Some(link) = ink.link_thickness { rule(1.0, link / scale); }
                    else { rule(ink.size * 0.08, thickness); }
                }
                if ink.strikethrough { rule(-ink.size * 0.30, thickness); }
            });
        });
    }
}
