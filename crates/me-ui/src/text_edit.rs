//! UTF-8 input editing and Canvas text geometry without ECS or window state.

use crate::UiRect;
use std::ops::Range;
#[cfg(any(test, feature = "font", all(feature = "browser-font", target_arch = "wasm32")))]
use unicode_segmentation::UnicodeSegmentation;
use unicode_segmentation::GraphemeCursor;

pub const MAX_TEXT_CHARS: usize = 4096;
pub const CARET_WIDTH: f32 = 2.0;
pub const PREEDIT_UNDERLINE_HEIGHT: f32 = 1.5;
pub const CARET_BLINK_INTERVAL_MS: u64 = 530;
pub const TEXT_SCROLL_INSET: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputLineType {
    #[default]
    SingleLine,
    MultiLineSubmit,
    MultiLineNewline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputContentType {
    #[default]
    Standard,
    IntegerNumber,
    DecimalNumber,
    Password,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextEditOptions {
    pub character_limit: u32,
    pub line_type: InputLineType,
    pub content_type: InputContentType,
    pub read_only: bool,
}

impl TextEditOptions {
    pub fn effective_limit(self) -> usize {
        if self.character_limit == 0 { MAX_TEXT_CHARS } else { (self.character_limit as usize).min(MAX_TEXT_CHARS) }
    }

    /// Normalize an initial or loaded value without applying runtime read-only restrictions.
    pub fn normalize(self, text: &str) -> String { self.filter(text, "", "", self.effective_limit()) }

    fn filter(self, text: &str, prefix: &str, suffix: &str, quota: usize) -> String {
        let numeric = matches!(self.content_type, InputContentType::IntegerNumber | InputContentType::DecimalNumber);
        let mut has_dot = numeric && (prefix.contains('.') || suffix.contains('.'));
        if numeric && suffix.starts_with('-') { return String::new(); }
        let mut result = String::new();
        let mut chars = text.chars().peekable();
        let mut remaining = quota;
        while remaining > 0 {
            let Some(mut c) = chars.next() else { break; };
            if c == '\r' {
                chars.next_if_eq(&'\n');
                c = '\n';
            }
            let accepted = if numeric {
                match c {
                    '0'..='9' => true,
                    '-' => prefix.is_empty() && result.is_empty(),
                    '.' => self.content_type == InputContentType::DecimalNumber && !has_dot,
                    _ => false,
                }
            } else {
                !c.is_control() || (c == '\n' && self.line_type != InputLineType::SingleLine)
            };
            if accepted {
                has_dot |= c == '.';
                result.push(c);
                remaining -= 1;
            }
        }
        result
    }
}

/// The host owns the committed value and focus snapshot. All positions below are
/// Unicode scalar offsets, with committed caret and selection positions on grapheme boundaries.
#[derive(Clone, Default)]
pub struct TextEdit {
    caret: usize,
    anchor: usize,
    preedit: String,
    preedit_caret: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMove { Left, Right, Home, End }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEditDisplay {
    pub text: String,
    pub caret: usize,
    pub selection: Range<usize>,
    pub preedit: Range<usize>,
}

impl TextEdit {
    pub fn new(caret: usize) -> Self { Self { caret, anchor: caret, ..Self::default() } }
    pub fn caret(&self) -> usize { self.caret }
    pub fn is_composing(&self) -> bool { !self.preedit.is_empty() }

    pub fn selection(&self) -> Range<usize> { self.anchor.min(self.caret)..self.anchor.max(self.caret) }

    fn selection_in(&self, text: &str) -> Range<usize> {
        let selection = self.selection();
        let start = snap_caret(text, selection.start);
        let end = if selection.is_empty() { start } else { snap_caret(text, selection.end) };
        start..end
    }

    pub fn move_to(&mut self, text: &str, caret: usize, extend: bool) {
        if self.is_composing() { return; }
        self.caret = snap_caret(text, caret);
        self.anchor = if extend { snap_caret(text, self.anchor) } else { self.caret };
    }

    pub fn move_caret(&mut self, text: &str, direction: TextMove, extend: bool) {
        if self.is_composing() { return; }
        let caret = snap_caret(text, self.caret);
        let selection = self.selection_in(text);
        let next = match direction {
            TextMove::Left if !extend && !selection.is_empty() => selection.start,
            TextMove::Right if !extend && !selection.is_empty() => selection.end,
            TextMove::Left => step_caret(text, caret, true),
            TextMove::Right => step_caret(text, caret, false),
            TextMove::Home => caret - text[..byte_at(text, caret)].chars().rev().take_while(|&c| c != '\n').count(),
            TextMove::End => {
                let rest = &text[byte_at(text, caret)..];
                let line = rest.split_once('\n').map_or(rest, |(line, _)| line.strip_suffix('\r').unwrap_or(line));
                caret + line.chars().count()
            }
        };
        self.move_to(text, next, extend);
    }

    pub fn select_all(&mut self, text: &str) {
        if self.is_composing() { return; }
        self.anchor = 0;
        self.caret = text.chars().count();
    }

    /// Update the transient Winit UTF-8 range. Its active end positions the caret.
    /// An absent, inverted, out-of-range or non-character-aligned range uses the end.
    pub fn set_preedit(&mut self, text: &str, utf8_cursor: Option<(usize, usize)>, options: TextEditOptions) {
        if options.read_only {
            self.cancel_preedit();
            return;
        }
        let capped_len = text.char_indices().nth(MAX_TEXT_CHARS).map_or(text.len(), |(byte, _)| byte);
        let text = &text[..capped_len];
        let cursor = utf8_cursor.filter(|&(start, end)| {
            start <= end && end <= text.len() && text.is_char_boundary(start) && text.is_char_boundary(end)
        });
        self.preedit_caret = text[..cursor.map_or(text.len(), |(_, end)| end)].chars().count();
        text.clone_into(&mut self.preedit);
    }

    pub fn cancel_preedit(&mut self) {
        self.preedit.clear();
        self.preedit_caret = 0;
    }

    /// Use for normal input and paste. Returns true only when the committed value changes.
    pub fn insert(&mut self, text: &mut String, input: &str, options: TextEditOptions) -> bool {
        if options.read_only || self.is_composing() || input.is_empty() { return false; }
        self.replace(text, self.selection_in(text), input, options)
    }

    pub fn commit_preedit(&mut self, text: &mut String, input: &str, options: TextEditOptions) -> bool {
        self.cancel_preedit();
        self.insert(text, input, options)
    }

    /// Backspace deletes backward, Delete forward. A selection takes precedence.
    pub fn delete(&mut self, text: &mut String, backward: bool, options: TextEditOptions) -> bool {
        if options.read_only || self.is_composing() { return false; }
        let mut range = self.selection_in(text);
        if range.is_empty() {
            let caret = range.start;
            let next = step_caret(text, caret, backward);
            range = if backward { next..caret } else { caret..next };
        }
        self.replace(text, range, "", options)
    }

    pub fn copy_selection<'a>(&self, text: &'a str, options: TextEditOptions) -> Option<&'a str> {
        if self.is_composing() || options.content_type == InputContentType::Password { return None; }
        let selected = &text[byte_range(text, self.selection_in(text))];
        (!selected.is_empty()).then_some(selected)
    }

    pub fn cut_selection(&mut self, text: &mut String, options: TextEditOptions) -> Option<String> {
        if options.read_only { return None; }
        let copied = self.copy_selection(text, options)?.to_owned();
        self.replace(text, self.selection_in(text), "", options);
        Some(copied)
    }

    fn replace(&mut self, text: &mut String, selection: Range<usize>, input: &str, options: TextEditOptions) -> bool {
        let bytes = byte_range(text, selection);
        let before = &text[..bytes.start];
        let after = &text[bytes.end..];
        let prefix_chars = before.chars().count();
        let quota = options.effective_limit().saturating_sub(prefix_chars + after.chars().count());
        let insert = options.filter(input, before, after, quota);
        let caret = prefix_chars + insert.chars().count();
        let changed = text[bytes.clone()] != insert;
        if changed { text.replace_range(bytes, &insert); }
        self.caret = snap_caret(text, caret);
        self.anchor = self.caret;
        changed
    }

    /// During composition the preedit visually replaces the selection. Committed password
    /// characters remain masked on both sides, and the preedit itself remains readable.
    pub fn display(&self, text: &str, content: InputContentType, bullet_supported: bool) -> TextEditDisplay {
        let count = text.chars().count();
        let mut selection = self.selection_in(text);
        let mut caret = if self.caret < self.anchor { selection.start } else { selection.end };
        let mut text = if content == InputContentType::Password {
            std::iter::repeat_n(if bullet_supported { '•' } else { '*' }, count).collect()
        } else {
            text.to_owned()
        };
        let mut preedit = caret..caret;
        if self.is_composing() {
            let range = byte_range(&text, selection.clone());
            text.replace_range(range, &self.preedit);
            preedit = selection.start..selection.start + self.preedit.chars().count();
            caret = selection.start + self.preedit_caret;
            selection = caret..caret;
        }
        TextEditDisplay { text, caret, selection, preedit }
    }
}

fn byte_at(text: &str, index: usize) -> usize { text.char_indices().nth(index).map_or(text.len(), |(byte, _)| byte) }

fn byte_range(text: &str, chars: Range<usize>) -> Range<usize> {
    byte_at(text, chars.start)..byte_at(text, chars.end)
}

// A public scalar position may refer to the middle of a grapheme or beyond the text.
fn snap_caret(text: &str, index: usize) -> usize {
    if index == 0 { return 0; }
    let byte = byte_at(text, index);
    if byte == text.len() { return text.chars().count(); }
    let mut cursor = GraphemeCursor::new(byte, text.len(), true);
    if cursor.is_boundary(text, 0).unwrap_or(true) { return index; }
    let end = cursor.next_boundary(text, 0).ok().flatten().unwrap_or(text.len());
    index + text[byte..end].chars().count()
}

fn step_caret(text: &str, index: usize, backward: bool) -> usize {
    let byte = byte_at(text, index);
    let mut cursor = GraphemeCursor::new(byte, text.len(), true);
    if backward {
        let previous = cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0);
        index - text[previous..byte].chars().count()
    } else {
        let next = cursor.next_boundary(text, 0).ok().flatten().unwrap_or(text.len());
        index + text[byte..next].chars().count()
    }
}

/// A scalar's leading and trailing edges in one shaped visual line.
#[derive(Clone, Copy, Debug)]
pub struct CharSpan {
    pub index: usize,
    pub leading: f32,
    pub trailing: f32,
}

#[derive(Default, Debug)]
pub struct TextEditLayout {
    pub(crate) lines: Vec<TextEditLine>,
    grapheme_interiors: Vec<Range<usize>>,
}

#[derive(Clone, Debug)]
pub struct TextEditLine {
    pub x: f32,
    pub top: f32,
    pub height: f32,
    pub baseline: f32,
    pub start: usize,
    pub end: usize,
    pub spans: Vec<CharSpan>,
}

impl TextEditLayout {
    #[cfg(any(test, feature = "font", all(feature = "browser-font", target_arch = "wasm32")))]
    pub(crate) fn new(lines: Vec<TextEditLine>, text: &str) -> Self {
        if text.is_ascii() && !text.contains("\r\n") { return Self { lines, grapheme_interiors: Vec::new() }; }
        let mut offset = 0;
        let grapheme_interiors = text.graphemes(true).filter_map(|grapheme| {
            let start = offset;
            offset += grapheme.chars().count();
            (offset > start + 1).then_some(start + 1..offset)
        }).collect();
        Self { lines, grapheme_interiors }
    }

    fn pointer_boundary(&self, index: usize) -> usize {
        let next = self.grapheme_interiors.partition_point(|range| range.end <= index);
        self.grapheme_interiors.get(next).filter(|range| range.contains(&index)).map_or(index, |range| range.end)
    }

    fn nearest_caret(&self, line: &TextEditLine, x: f32) -> usize {
        let edges = line.spans.iter().flat_map(|span| [(span.index, span.leading), (span.index + 1, span.trailing)]);
        edges.filter(|(index, _)| self.pointer_boundary(*index) == *index)
            .min_by(|(_, a), (_, b)| (x - *a).abs().total_cmp(&(x - *b).abs()))
            .map_or_else(|| self.pointer_boundary(line.start), |(index, _)| index)
    }

    pub fn lines(&self) -> &[TextEditLine] { &self.lines }

    /// Rectangles and points use the same top-down coordinates as the glyph draw call.
    pub fn caret_rect(&self, index: usize) -> Option<UiRect> {
        let line = self.lines.iter().rev().find(|line| (line.start..=line.end).contains(&index))?;
        let x = line.spans.iter().find(|span| span.index == index).map(|span| span.leading)
            .or_else(|| line.spans.iter().find(|span| span.index + 1 == index).map(|span| span.trailing)).unwrap_or(line.x);
        Some(UiRect { x, y: line.top, width: CARET_WIDTH, height: line.height })
    }

    pub fn hit_test(&self, point: [f32; 2]) -> Option<usize> {
        if !point.into_iter().all(f32::is_finite) { return None; }
        let line = self.lines.iter().min_by(|a, b| {
            let distance = |line: &TextEditLine| (point[1] - (line.top + line.height * 0.5)).abs();
            distance(a).total_cmp(&distance(b))
        })?;
        Some(self.nearest_caret(line, point[0]))
    }

    pub fn caret_on_adjacent_line(&self, index: usize, down: bool) -> Option<usize> {
        let current = self.lines.iter().rposition(|line| (line.start..=line.end).contains(&index))?;
        let adjacent = if down { current + 1 } else { current.checked_sub(1)? };
        Some(self.nearest_caret(self.lines.get(adjacent)?, self.caret_rect(index)?.x))
    }

    pub fn selection_rects(&self, range: Range<usize>) -> Vec<UiRect> { self.range_rects(range, false) }

    pub fn preedit_underlines(&self, range: Range<usize>) -> Vec<UiRect> { self.range_rects(range, true) }

    /// Compute the single-line scroll offset using unscrolled, left-aligned metrics.
    /// Subtract it from glyph and decoration origins, or add it to a hit position.
    pub fn horizontal_scroll(&self, caret: usize, current: f32, viewport: UiRect) -> f32 {
        let Some(caret) = self.caret_rect(caret) else { return 0.0; };
        self.horizontal_scroll_for_rect(caret, current, viewport)
    }

    /// Follow an authored caret rectangle in the same unscrolled space as the shaped text.
    pub fn horizontal_scroll_for_rect(&self, caret: UiRect, current: f32, viewport: UiRect) -> f32 {
        let end = self.lines.iter().flat_map(|line| &line.spans)
            .map(|span| span.leading.max(span.trailing)).fold(caret.x, f32::max);
        follow_horizontal_scroll(current, caret, end, viewport)
    }

    /// Keep the caret inside a multiline viewport, including centered or bottom-aligned text.
    pub fn vertical_scroll(&self, caret: usize, current: f32, viewport: UiRect) -> f32 {
        let Some(caret) = self.caret_rect(caret) else { return 0.0; };
        let Some((first, last)) = self.lines.first().zip(self.lines.last()) else { return 0.0; };
        if viewport.height <= 0.0
            || ![caret.y, caret.height, first.top, last.top, last.height, viewport.y, viewport.height].into_iter().all(f32::is_finite)
        {
            return 0.0;
        }
        let bottom = viewport.y + viewport.height;
        let start = caret.y - viewport.y;
        let end = (caret.y + caret.height - bottom).min(start);
        let min_scroll = (first.top - viewport.y).min(0.0);
        let max_scroll = (last.top + last.height - bottom).max(0.0);
        let current = if current.is_finite() { current } else { 0.0 };
        current.clamp(end, start).clamp(min_scroll, max_scroll)
    }

    fn range_rects(&self, range: Range<usize>, underline: bool) -> Vec<UiRect> {
        let mut rects: Vec<UiRect> = Vec::new();
        for line in &self.lines {
            let start = rects.len();
            let height = if underline { PREEDIT_UNDERLINE_HEIGHT } else { line.height };
            let y = if underline { (line.baseline + 1.0).min(line.top + line.height - height) } else { line.top };
            let mut spans: Vec<_> = line.spans.iter().filter(|span| range.contains(&span.index))
                .map(|span| (span.leading.min(span.trailing), span.leading.max(span.trailing))).collect();
            me_base::sort::sort_by(&mut spans, |a, b| a.0.total_cmp(&b.0));
            for (left, right) in spans {
                if right <= left { continue; }
                if rects.len() > start && let Some(last) = rects.last_mut() {
                    if left <= last.x + last.width + 0.01 {
                        last.width = (last.x + last.width).max(right) - last.x;
                        continue;
                    }
                }
                rects.push(UiRect { x: left, y, width: right - left, height });
            }
        }
        rects
    }
}

fn follow_horizontal_scroll(current: f32, caret: UiRect, text_end: f32, viewport: UiRect) -> f32 {
    if ![caret.x, caret.width, text_end, viewport.x, viewport.width].into_iter().all(f32::is_finite) || viewport.width <= 0.0 { return 0.0; }
    let inset = TEXT_SCROLL_INSET.min(((viewport.width - caret.width) * 0.5).max(0.0));
    let left_limit = (caret.x - viewport.x - inset).max(0.0);
    let right_limit = (caret.x - viewport.x + caret.width + inset - viewport.width).max(0.0);
    let max_scroll = (text_end - viewport.x + caret.width + inset - viewport.width).max(0.0);
    let high = left_limit.min(max_scroll);
    if !high.is_finite() || !right_limit.is_finite() { return 0.0; }
    let current = if current.is_finite() { current } else { 0.0 };
    current.clamp(right_limit.min(high), high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasTextLayout, FontKind, TextAlign, TextAlignV, TextEngine, TextRun};

    #[test]
    fn unicode_selection_replacement_and_commit_quota() {
        let options = TextEditOptions { character_limit: 8, ..Default::default() };
        let mut text = "Hero".to_owned();
        let mut edit = TextEdit::new(4);
        assert!(edit.commit_preedit(&mut text, "张三丰李四", options));
        assert_eq!(text, "Hero张三丰李");
        assert_eq!(edit.caret(), 8);
        assert!(!edit.insert(&mut text, "超", options));
        edit.move_to(&text, 6, true);
        assert_eq!(edit.selection(), 6..8);
        assert!(edit.insert(&mut text, "🙂猫狗", options));
        assert_eq!(text, "Hero张三🙂猫");
        assert!(edit.delete(&mut text, true, options));
        assert_eq!(text, "Hero张三🙂");
        edit.move_caret(&text, TextMove::Left, false);
        assert!(edit.delete(&mut text, false, options));
        assert_eq!(text, "Hero张三");
        let long = TextEditOptions::default().normalize(&"🎨".repeat(MAX_TEXT_CHARS + 1));
        assert_eq!(long.chars().count(), MAX_TEXT_CHARS);
        assert_eq!(long.len(), 16_384);
    }

    #[test]
    fn editing_selects_and_deletes_complete_graphemes_at_scalar_offsets() {
        let options = TextEditOptions::default();
        let source = "e\u{301}👍🏽👩‍💻🇨🇳中";
        let mut edit = TextEdit::default();
        for (start, end, cluster) in [(0, 2, "e\u{301}"), (2, 4, "👍🏽"), (4, 7, "👩‍💻"), (7, 9, "🇨🇳"), (9, 10, "中")] {
            edit.move_to(source, start, false);
            edit.move_caret(source, TextMove::Right, true);
            assert_eq!(edit.selection(), start..end);
            assert_eq!(edit.copy_selection(source, options), Some(cluster));
            edit.move_caret(source, TextMove::Right, false);
            assert_eq!(edit.caret(), end);
            edit.move_caret(source, TextMove::Left, true);
            assert_eq!(edit.selection(), start..end);
            let expected = source.replacen(cluster, "", 1);
            let mut selected = source.to_owned();
            assert_eq!(edit.cut_selection(&mut selected, options).as_deref(), Some(cluster));
            assert_eq!(selected, expected);
            for (caret, backward) in [(start, false), (end, true)] {
                let mut text = source.to_owned();
                edit.move_to(&text, caret, false);
                assert!(edit.delete(&mut text, backward, options));
                assert_eq!(text, expected);
            }
        }
    }

    #[test]
    fn insertion_composition_and_line_end_preserve_scalar_offsets() {
        let options = TextEditOptions::default();
        let mut text = "\u{301}中".to_owned();
        let mut edit = TextEdit::default();
        assert!(edit.insert(&mut text, "e", options));
        assert_eq!(text, "e\u{301}中");
        assert_eq!(edit.caret(), 2);
        edit.move_to(&text, 1, false);
        assert_eq!(edit.caret(), 2);
        edit.move_caret(&text, TextMove::Left, true);
        edit.set_preedit("o\u{308}", Some((0, 1)), options);
        assert_eq!(edit.display(&text, options.content_type, true), TextEditDisplay {
            text: "o\u{308}中".to_owned(), caret: 1, selection: 1..1, preedit: 0..2,
        });
        assert!(edit.commit_preedit(&mut text, "o\u{308}", options));
        assert_eq!(text, "o\u{308}中");
        assert_eq!(edit.caret(), 2);

        let lines = "e\u{301}\r\n中";
        edit.move_to(lines, 0, false);
        edit.move_caret(lines, TextMove::End, false);
        assert_eq!(edit.caret(), 2);
        edit.move_caret(lines, TextMove::Right, false);
        assert_eq!(edit.caret(), 4);
        edit.move_caret(lines, TextMove::Home, false);
        assert_eq!(edit.caret(), 4);
    }

    #[test]
    fn filters_numeric_replacement_control_characters_and_newlines() {
        let mut options = TextEditOptions { content_type: InputContentType::DecimalNumber, ..Default::default() };
        assert_eq!(options.normalize("-12.3-.四.4"), "-12.34");
        let mut text = "-1.2".to_owned();
        let mut edit = TextEdit::new(0);
        assert!(!edit.insert(&mut text, "97", options));
        edit.move_to(&text, 2, false);
        edit.move_to(&text, 3, true);
        assert!(edit.insert(&mut text, "3..x", options));
        assert_eq!(text, "-13.2");
        edit.move_to(&text, 1, false);
        assert!(!edit.insert(&mut text, ".", options));
        options.content_type = InputContentType::IntegerNumber;
        assert_eq!(options.normalize("-1.2－٣\r\n"), "-12");
        options.content_type = InputContentType::Standard;
        assert_eq!(options.normalize("a\r\nb\r中文\t"), "ab中文");
        options.line_type = InputLineType::MultiLineNewline;
        assert_eq!(options.normalize("a\r\nb\r中文\t"), "a\nb\n中文");
    }

    #[test]
    fn preedit_validates_utf8_range_and_isolates_committed_text() {
        let options = TextEditOptions { character_limit: 3, ..Default::default() };
        let mut text = "甲乙丙".to_owned();
        let mut edit = TextEdit::new(1);
        edit.move_to(&text, 2, true);
        edit.set_preedit("中文🙂", Some((0, 3)), options);
        assert_eq!(edit.display(&text, options.content_type, true), TextEditDisplay {
            text: "甲中文🙂丙".to_owned(), caret: 2, selection: 2..2, preedit: 1..4,
        });
        for invalid in [Some((0, 2)), Some((1, 3)), Some((0, 11)), Some((6, 3)), None] {
            edit.set_preedit("中文🙂", invalid, options);
            assert_eq!(edit.display(&text, options.content_type, true).caret, 4);
        }
        edit.move_caret(&text, TextMove::End, false);
        assert!(!edit.delete(&mut text, true, options));
        assert!(!edit.insert(&mut text, "a", options));
        assert_eq!(text, "甲乙丙");
        edit.set_preedit("", None, options);
        assert!(!edit.is_composing());
        assert_eq!(edit.selection(), 1..2);
        edit.set_preedit("zhongwenshuru", None, options);
        assert_eq!(edit.display(&text, options.content_type, true).preedit.len(), 13);
        assert!(edit.commit_preedit(&mut text, "中英", options));
        assert_eq!(text, "甲中丙");
        assert!(!edit.is_composing());
        assert_eq!(edit.selection(), 2..2);
    }

    #[test]
    fn read_only_keeps_navigation_and_password_keeps_selection_private() {
        let mut text = "密🙂码".to_owned();
        let readonly = TextEditOptions { read_only: true, ..Default::default() };
        let mut edit = TextEdit::default();
        edit.select_all(&text);
        assert_eq!(edit.copy_selection(&text, readonly), Some(text.as_str()));
        assert_eq!(edit.cut_selection(&mut text, readonly), None);
        assert!(!edit.delete(&mut text, true, readonly));
        assert!(!edit.insert(&mut text, "x", readonly));
        edit.set_preedit("pin", None, readonly);
        assert!(!edit.is_composing());
        assert!(!edit.commit_preedit(&mut text, "串", readonly));
        assert_eq!(text, "密🙂码");
        let password = TextEditOptions { content_type: InputContentType::Password, ..Default::default() };
        assert_eq!(edit.copy_selection(&text, password), None);
        assert_eq!(edit.cut_selection(&mut text, password), None);
        assert_eq!(edit.display(&text, password.content_type, true).text, "•••");
        assert_eq!(edit.display(&text, password.content_type, false).text, "***");
        edit.move_to(&text, 1, false);
        edit.set_preedit("han", Some((0, 2)), password);
        assert_eq!(edit.display(&text, password.content_type, true).text, "•han••");
        assert!(edit.commit_preedit(&mut text, "汉", password));
        assert_eq!(edit.display(&text, password.content_type, true).text, "••••");
        assert_eq!(text, "密汉🙂码");
    }

    fn measure(engine: &mut TextEngine, text: &str, width: f32, wrap: bool) -> TextEditLayout {
        let rect = UiRect { x: 10.0, y: 20.0, width, height: 180.0 };
        let run = TextRun { text, rect, font_size: 16.0, font: FontKind::Sans, color: [1.0; 4], clip: [0.0; 4], align: TextAlign::Left, ellipsis: false };
        engine.layout_canvas_edit_text(run, CanvasTextLayout { line_height_scale: 1.5, vertical: TextAlignV::Top, wrap, pixel_perfect: false })
    }

    #[test]
    fn shaped_geometry_provides_caret_selection_ime_and_horizontal_scroll() {
        let mut engine = TextEngine::new();
        let layout = measure(&mut engine, "Aa中文Ww0123456789", 64.0, false);
        let caret = layout.caret_rect(3).unwrap();
        assert_eq!([caret.y, caret.width, caret.height], [20.0, 2.0, 24.0]);
        assert_eq!(layout.hit_test([caret.x, caret.y + 4.0]), Some(3));
        let selected = layout.selection_rects(2..4);
        let underline = layout.preedit_underlines(2..4);
        assert_eq!(selected.len(), 1);
        assert_eq!(underline.len(), 1);
        assert_eq!(underline[0].height, 1.5);
        assert_eq!((selected[0].x, selected[0].width), (underline[0].x, underline[0].width));
        let view = UiRect { x: 10.0, y: 20.0, width: 64.0, height: 24.0 };
        let end = layout.caret_rect(16).unwrap();
        let scroll = layout.horizontal_scroll(16, 0.0, view);
        assert!(scroll > 0.0);
        assert!((end.x + end.width - scroll - (view.x + view.width - 4.0)).abs() < 0.001);
        assert_eq!(layout.horizontal_scroll(0, scroll, view), 0.0);
        assert_eq!(layout.horizontal_scroll(16, scroll, UiRect { width: 512.0, ..view }), 0.0);
    }

    #[test]
    fn multiline_pointer_and_vertical_navigation_use_grapheme_edges() {
        let line = |start, end, top| {
            let spans = (start..end).enumerate().map(|(i, index)| CharSpan { index, leading: i as f32 * 10.0, trailing: (i + 1) as f32 * 10.0 }).collect();
            TextEditLine { x: 0.0, top, height: 20.0, baseline: top + 16.0, start, end, spans }
        };
        let layout = TextEditLayout::new(vec![line(0, 4, 0.0), line(5, 9, 20.0), line(10, 11, 40.0)], "abcd\ne\u{301}🇨🇳\n中");
        assert_eq!(layout.hit_test([9.0, 30.0]), Some(5));
        assert_eq!(layout.hit_test([11.0, 30.0]), Some(7));
        assert_eq!(layout.hit_test([31.0, 30.0]), Some(9));
        assert_eq!(layout.hit_test([9.0, 50.0]), Some(11));
        assert_eq!(layout.caret_on_adjacent_line(2, true), Some(7));
        assert_eq!(layout.caret_on_adjacent_line(7, false), Some(2));
        assert_eq!(layout.caret_rect(6).unwrap().x, 10.0);
        assert_eq!(layout.preedit_underlines(5..6)[0].width, 10.0);

        let shaped = measure(&mut TextEngine::new(), "e\u{301}\n中", 64.0, true);
        let interior = shaped.caret_rect(1).unwrap();
        assert!(matches!(shaped.hit_test([interior.x, interior.y + 4.0]), Some(0 | 2)));
    }

    #[test]
    fn multiline_hit_testing_tracks_wrap_and_empty_final_line() {
        let mut engine = TextEngine::new();
        let empty = measure(&mut engine, "", 64.0, false);
        assert_eq!(empty.caret_rect(0).unwrap().x, 10.0);
        let layout = measure(&mut engine, "甲乙\nA\n", 64.0, true);
        let first = layout.caret_rect(0).unwrap();
        let second = layout.caret_rect(3).unwrap();
        let third = layout.caret_rect(5).unwrap();
        assert_eq!([first.y, second.y, third.y], [20.0, 44.0, 68.0]);
        assert_eq!(layout.hit_test([third.x, third.y + 4.0]), Some(5));
        assert_eq!(layout.selection_rects(0..4).len(), 2);
        let wrapped = measure(&mut engine, "ABCD EF", 35.0, true);
        assert!(wrapped.caret_rect(7).unwrap().y > first.y);
        for i in 0..=7 {
            assert!(wrapped.caret_rect(i).is_some(), "missing char boundary {i}");
        }
    }
}

#[cfg(test)]
#[test]
fn multiline_input_scroll_respects_negative_offsets_and_oversized_caret() {
    let line = |index, top, height| TextEditLine {
        x: 0.0, top, height, baseline: top + height, start: index, end: index, spans: Vec::new(),
    };
    let layout = TextEditLayout::new(vec![line(0, 76.0, 12.0), line(1, 100.0, 12.0), line(2, 124.0, 12.0)], "ab");
    let viewport = UiRect { x: 0.0, y: 100.0, width: 80.0, height: 24.0 };
    assert_eq!(layout.vertical_scroll(0, 0.0, viewport), -24.0);
    assert_eq!(layout.vertical_scroll(1, 0.0, viewport), 0.0);
    assert_eq!(layout.vertical_scroll(2, 0.0, viewport), 12.0);
    let oversized = TextEditLayout::new(vec![line(0, 110.0, 40.0)], "");
    assert_eq!(oversized.vertical_scroll(0, 25.0, viewport), 10.0);
}
