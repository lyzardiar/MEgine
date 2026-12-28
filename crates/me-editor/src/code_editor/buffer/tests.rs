use super::{expand, width, Buffer};

#[test]
fn visual_columns_match_expanded_tabs_and_unicode_graphemes() {
    let line = "中\t👩‍💻e\u{301}";
    let mut buffer = Buffer::new(line.to_owned());
    assert_eq!(width(line), 7);
    assert_eq!(expand(line), "中  👩‍💻e\u{301}");
    assert_eq!(width("abc\r\n\t"), width(&expand("abc\r\n\t")));
    assert_eq!(buffer.offset(0, 1), "中".len());
    assert_eq!(buffer.offset(0, 3), "中\t".len());
    assert_eq!(buffer.offset(0, 5), "中\t👩‍💻".len());

    buffer.set("中\t👩".len(), false);
    assert_eq!(buffer.position(), (0, 4));
    buffer.horizontal(true, false, false);
    assert_eq!(buffer.position(), (0, 6));
    buffer.delete(false, false);
    assert_eq!(buffer.text, "中\t👩‍💻");
    buffer.delete(true, false);
    assert_eq!(buffer.text, "中\t");
}

#[test]
fn movement_preserves_target_column_across_short_and_mixed_lines() {
    let mut buffer = Buffer::new("abcdef\r\n中\nabcdef\r\n".to_owned());
    assert_eq!(buffer.line_count(), 4);
    assert_eq!(buffer.line(1), "中");
    assert_eq!(buffer.line(3), "");
    buffer.set(buffer.offset(0, 5), false);
    buffer.vertical(1, true);
    assert_eq!(buffer.position(), (1, 2));
    buffer.vertical(1, true);
    assert_eq!(buffer.position(), (2, 5));
    assert_eq!(buffer.selected(), "f\r\n中\nabcde");
    buffer.home_end(true, false, false);
    buffer.horizontal(true, false, false);
    assert_eq!(buffer.position(), (3, 0));
    buffer.delete(true, false);
    assert_eq!(buffer.text, "abcdef\r\n中\nabcdef");
    assert_eq!(buffer.line_count(), 3);
    buffer.newline();
    assert_eq!(buffer.text, "abcdef\r\n中\nabcdef\n");
}

#[test]
fn paired_edits_keep_line_endings_and_undo_as_one_operation() {
    let mut buffer = Buffer::new("\tfn main() \r\nend\n".to_owned());
    buffer.home_end(true, false, false);
    buffer.type_text("{");
    assert_eq!(buffer.position(), (0, 15));
    buffer.newline();
    assert_eq!(buffer.text, "\tfn main() {\r\n\t\t\r\n\t}\r\nend\n");
    assert_eq!(buffer.position(), (1, 8));
    assert_eq!(buffer.line(2), "\t}");
    buffer.undo();
    assert_eq!(buffer.text, "\tfn main() {}\r\nend\n");
    assert_eq!(buffer.revision, 3);
    buffer.redo();
    assert_eq!(buffer.position(), (1, 8));
    assert_eq!(buffer.revision, 4);
}

#[test]
fn commenting_and_indenting_restore_reverse_selection() {
    let mut buffer = Buffer::new("\ta\r\n  b\nc".to_owned());
    let end = buffer.line_start(2);
    buffer.set(end, false);
    buffer.set(0, true);
    buffer.toggle_comment();
    assert_eq!(buffer.text, "\t// a\r\n  // b\nc");
    assert_eq!((buffer.caret, buffer.anchor), (0, buffer.line_start(2)));
    buffer.indent(false);
    assert_eq!(buffer.text, "\t\t// a\r\n      // b\nc");
    buffer.indent(true);
    buffer.toggle_comment();
    assert_eq!(buffer.text, "\ta\r\n  b\nc");
    for _ in 0..4 {
        buffer.undo();
    }
    assert_eq!(buffer.text, "\ta\r\n  b\nc");
    assert_eq!((buffer.caret, buffer.anchor), (0, end));
}

#[test]
fn replace_all_handles_adjacent_unicode_matches_and_line_indexes() {
    let mut buffer = Buffer::new("a\n😀😀\r\nz".to_owned());
    assert!(buffer.find("😀", true));
    assert_eq!(buffer.selection(), 6..10);
    assert!(buffer.find("😀", true));
    assert_eq!(buffer.selection(), 2..6);
    assert!(buffer.find("😀", true));
    assert_eq!(buffer.selection(), 6..10);
    assert_eq!(buffer.replace_all("😀", ""), 2);
    assert_eq!(buffer.text, "a\n\r\nz");
    assert_eq!(buffer.line(1), "");
    assert_eq!(buffer.line_start(2), 4);
    buffer.undo();
    assert_eq!(buffer.line(1), "😀😀");
    assert_eq!(buffer.selection(), 6..10);
    buffer.redo();
    assert_eq!(buffer.line_start(2), 4);
    assert_eq!(buffer.revision, 3);
}

#[test]
fn empty_and_large_documents_keep_valid_line_lookup() {
    let mut empty = Buffer::new(String::new());
    assert_eq!(empty.line_count(), 1);
    empty.delete(true, true);
    empty.select_word();
    empty.undo();
    assert_eq!(empty.revision, 0);
    empty.newline();
    assert_eq!(empty.line_count(), 2);

    let mut buffer = Buffer::new("line\r\n".repeat(20_000));
    buffer.set(buffer.line_start(12_000), false);
    buffer.insert("中\n");
    assert_eq!(buffer.line(12_000), "中");
    assert_eq!(buffer.line(12_001), "line");
    assert_eq!(buffer.line_count(), 20_002);
    buffer.undo();
    assert_eq!(buffer.line_start(19_999), 119_994);
    assert_eq!(buffer.line(20_000), "");
}

#[test]
fn dense_replace_preserves_selection_and_allows_undo() {
    let count = 2 * 1024 * 1024 - 1;
    let mut buffer = Buffer::new("a".repeat(count));
    buffer.set(count - 1, false);
    buffer.set(0, true);
    assert_eq!(buffer.replace_all("a", "中"), count);
    assert_eq!(buffer.text.len(), count * "中".len());
    assert_eq!((buffer.caret, buffer.anchor), ("中".len(), buffer.text.len()));
    buffer.undo();
    assert_eq!(buffer.text.len(), count);
    assert!(buffer.text.bytes().all(|byte| byte == b'a'));
    assert_eq!((buffer.caret, buffer.anchor), (0, count - 1));
    buffer.redo();
    assert_eq!((buffer.caret, buffer.anchor), ("中".len(), count * "中".len()));
}

#[test]
fn dense_line_edits_keep_history_and_line_indexes() {
    let count = 400_000;
    let original = "line\n".repeat(count);
    let mut buffer = Buffer::new(original.clone());
    buffer.insert("x");
    buffer.select_all();
    buffer.indent(false);
    assert_eq!(buffer.line(count - 1), "    line");
    assert_eq!(buffer.line_count(), count + 1);
    assert_eq!(buffer.anchor, 4);
    buffer.undo();
    assert_eq!(buffer.line(0), "xline");

    buffer.toggle_comment();
    assert_eq!(buffer.line(count - 1), "// line");
    assert_eq!(buffer.line_count(), count + 1);
    assert_eq!(buffer.anchor, 3);
    buffer.undo();
    assert_eq!(buffer.line(0), "xline");
    buffer.undo();
    assert!(buffer.text == original);
}
