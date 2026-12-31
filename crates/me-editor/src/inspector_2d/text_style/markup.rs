//! Edit only paired style tags that enclose the complete authored source.
use me_scene::UiText;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SpacingKind { Character, Word, Paragraph }

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Style { Bold, Italic, Spacing(SpacingKind, f32) }

impl Style {
    fn same_kind(self, other: Self) -> bool {
        match (self, other) {
            (Self::Spacing(a, _), Self::Spacing(b, _)) => a == b,
            _ => std::mem::discriminant(&self) == std::mem::discriminant(&other),
        }
    }

    fn tags(self) -> (String, &'static str) {
        match self {
            Self::Bold => ("<b>".into(), "</b>"),
            Self::Italic => ("<i>".into(), "</i>"),
            Self::Spacing(SpacingKind::Character, px) => (format!("<cspace={px}px>"), "</cspace>"),
            Self::Spacing(SpacingKind::Word, px) => (format!("<wspace={px}px>"), "</wspace>"),
            Self::Spacing(SpacingKind::Paragraph, px) => (format!("<pspace={px}px>"), "</pspace>"),
        }
    }
}

pub(super) struct Layer { style: Style, open: Range<usize>, close: Range<usize> }

pub(super) fn layers(text: &UiText) -> Vec<Layer> {
    if !text.rich_text { return Vec::new(); }
    let source = &text.text;
    let mut pairs = me_ui::rich_text_wrappers(source);
    pairs.sort_unstable_by_key(|(open, _)| open.start);
    let mut range = 0..source.len();
    let mut result = Vec::new();
    for (open, close) in pairs {
        if open.start != range.start || close.end != range.end { break; }
        range = open.end..close.start;
        let tag = source[open.clone()].to_ascii_lowercase();
        let style = match tag.as_str() {
            "<b>" => Style::Bold,
            "<i>" => Style::Italic,
            "<u>" | "<s>" => continue,
            _ => {
                let Some((name, arg)) = tag.strip_suffix('>').and_then(|tag| tag.split_once('=')) else { break; };
                let kind = match name {
                    "<cspace" => SpacingKind::Character,
                    "<wspace" => SpacingKind::Word,
                    "<pspace" => SpacingKind::Paragraph,
                    _ => break,
                };
                let Some(px) = super::spacing(arg.strip_suffix("px").unwrap_or(arg)) else { break; };
                Style::Spacing(kind, px)
            }
        };
        result.push(Layer { style, open, close });
    }
    result
}

pub(super) fn enabled(layers: &[Layer], style: Style) -> bool {
    layers.iter().any(|layer| layer.style.same_kind(style))
}

pub(super) fn current_spacing(layers: &[Layer], kind: SpacingKind) -> f32 {
    layers.iter().rev().find_map(|layer| match layer.style {
        Style::Spacing(layer_kind, px) if kind == layer_kind => Some(px),
        _ => None,
    }).unwrap_or(0.0)
}

fn bindings(text: &UiText) -> Vec<me_ui::InlineSpriteBinding<'_>> {
    text.inline_sprite_bindings.iter().map(|sprite| me_ui::InlineSpriteBinding {
        key: &sprite.key, width_em: sprite.width_em, height_em: sprite.height_em, alt: &sprite.alt,
    }).collect()
}

// Sprite-only source already interprets escapes. Preserve the displayed literals and
// the exact tokens for the typed slots when enabling rich text for the first time.
fn promote(text: &UiText) -> Result<String, &'static str> {
    if !text.inline_sprites_enabled { return Ok(me_ui::escape_rich_text(&text.text)); }
    let parsed = me_ui::parse_inline_sprites(&text.text, &bindings(text));
    if !parsed.diagnostics().is_empty() { return Err("Resolve inline sprite diagnostics before editing whole-text style."); }
    let mut out = String::new();
    let mut start = 0;
    for sprite in parsed.inline_sprites() {
        let bytes = parsed.scalar_byte_offsets();
        out.push_str(&me_ui::escape_rich_text(&parsed.text()[start..bytes[sprite.logical_index]]));
        out.push_str(&text.text[sprite.source_range.clone()]);
        start = bytes[sprite.logical_index + 1];
    }
    out.push_str(&me_ui::escape_rich_text(&parsed.text()[start..]));
    Ok(out)
}

pub(super) fn change(original: &UiText, style: Style) -> Result<Option<UiText>, &'static str> {
    if original.rich_text {
        let parsed = if original.inline_sprites_enabled { me_ui::parse_rich_text_with_sprites(&original.text, &bindings(original)) }
            else { me_ui::parse_rich_text(&original.text) };
        if !parsed.diagnostics().is_empty() { return Err("Resolve markup diagnostics before editing whole-text style."); }
    }
    let layers = layers(original);
    let remove = enabled(&layers, style);
    if let Style::Spacing(kind, px) = style && px == current_spacing(&layers, kind) && (px != 0.0 || !remove) { return Ok(None); }
    let mut body = if original.rich_text { original.text.clone() } else { promote(original)? };
    let mut ranges = Vec::new();
    for layer in layers.iter().filter(|layer| layer.style.same_kind(style)) {
        ranges.extend([layer.open.clone(), layer.close.clone()]);
    }
    ranges.sort_unstable_by_key(|range| std::cmp::Reverse(range.start));
    for range in ranges { body.replace_range(range, ""); }
    let add = match style { Style::Spacing(_, px) => px != 0.0, _ => !remove };
    if add {
        // An odd final backslash would escape the start of the closing tag.
        if body.as_bytes().iter().rev().take_while(|&&c| c == b'\\').count() % 2 == 1 { body.push('\\'); }
        let (open, close) = style.tags();
        body = format!("{open}{body}{close}");
    }
    let parsed = if original.inline_sprites_enabled { me_ui::parse_rich_text_with_sprites(&body, &bindings(original)) } else { me_ui::parse_rich_text(&body) };
    if !parsed.diagnostics().is_empty() { return Err("Resolve markup diagnostics before editing whole-text style."); }
    Ok(Some(UiText { text: body, rich_text: true, ..original.clone() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_authored_runs_links_and_nested_colors_survive_toggle_and_save() {
        let source = r#"<b>A</b><b><link="go"><color=#123456>乙</color></link></b>"#;
        let original = UiText { text: source.into(), rich_text: true, ..Default::default() };
        assert!(!enabled(&layers(&original), Style::Bold));
        let bold = change(&original, Style::Bold).unwrap().unwrap();
        let italic = change(&bold, Style::Italic).unwrap().unwrap();
        let spaced = change(&italic, Style::Spacing(SpacingKind::Character, 12.5)).unwrap().unwrap();
        let restored: UiText = ron::from_str(&ron::ser::to_string(&spaced).unwrap()).unwrap();
        let parsed = me_ui::parse_rich_text(&restored.text);
        assert_eq!(parsed.text(), "A乙");
        assert_eq!(parsed.links(), me_ui::parse_rich_text(source).links());
        let unbold = change(&restored, Style::Bold).unwrap().unwrap();
        let unspaced = change(&unbold, Style::Spacing(SpacingKind::Character, 0.0)).unwrap().unwrap();
        assert_eq!(change(&unspaced, Style::Italic).unwrap().unwrap(), original);
    }

    #[test]
    fn text_word_paragraph_spacing_survives_save_and_independent_clear() {
        use SpacingKind::*;
        let source = "A <wspace=999px>literal</wspace>
B";
        let original = UiText { text: source.into(), ..Default::default() };
        let word = change(&original, Style::Spacing(Word, 5.5)).unwrap().unwrap();
        let paragraph = change(&word, Style::Spacing(Paragraph, 7.0)).unwrap().unwrap();
        let styled = change(&paragraph, Style::Spacing(Character, 2.0)).unwrap().unwrap();
        let restored: UiText = ron::from_str(&ron::ser::to_string(&styled).unwrap()).unwrap();
        let parsed = me_ui::parse_rich_text(&restored.text);
        assert_eq!(parsed.text(), source);
        assert!(parsed.diagnostics().is_empty());
        let spacing = layers(&restored);
        assert_eq!(current_spacing(&spacing, Word), 5.5);
        assert_eq!(current_spacing(&spacing, Paragraph), 7.0);
        assert_eq!(current_spacing(&spacing, Character), 2.0);
        let unword = change(&restored, Style::Spacing(Word, 0.0)).unwrap().unwrap();
        assert_eq!(current_spacing(&layers(&unword), Word), 0.0);
        assert_eq!(current_spacing(&layers(&unword), Paragraph), 7.0);
        let zero = UiText { text: "<pspace=8><pspace=0>A
B</pspace></pspace>".into(), rich_text: true, ..Default::default() };
        assert_eq!(change(&zero, Style::Spacing(Paragraph, 0.0)).unwrap().unwrap().text, "A
B");
    }

    #[test]
    fn inline_only_promotion_preserves_sprite_identity_and_literal_markup() {
        let source = r#"<b>\<literal\></b> <sprite=coin> 🪙"#;
        let original = UiText { text: source.into(), inline_sprites_enabled: true,
            inline_sprite_bindings: vec![me_scene::InlineSpriteBinding { key: "coin".into(), alt: "coin".into(), ..Default::default() }],
            ..Default::default() };
        let parsed = me_ui::parse_inline_sprites(source, &bindings(&original));
        let next = change(&original, Style::Italic).unwrap().unwrap();
        let styled = me_ui::parse_rich_text_with_sprites(&next.text, &bindings(&next));
        assert_eq!(styled.text(), parsed.text());
        assert_eq!(styled.semantic_text(), parsed.semantic_text());
        assert_eq!(styled.inline_sprites().len(), 1);
        assert_eq!(styled.inline_sprites()[0].logical_index, parsed.inline_sprites()[0].logical_index);
        assert!(styled.inline_sprites()[0].style.italic);
        assert!(styled.styles().iter().all(|r| !r.style.bold));
        assert_eq!(next.inline_sprite_bindings, original.inline_sprite_bindings);
    }
}
