use me_ui::TextEngine;
use std::{cell::RefCell, path::Path};

thread_local! { static TEXT: RefCell<TextEngine> = RefCell::new(TextEngine::new()); }
pub fn text_width(text: &str, size: f32) -> f32 {
    TEXT.with_borrow_mut(|engine| engine.measure(text, size, f32::MAX).width)
}

pub fn display_path(path: &Path) -> String { clean_error_text(&path.to_string_lossy()) }

pub fn format_byte_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if bytes < KB { format!("{bytes} B") }
    else if bytes < MB { format!("{:.1} KB", bytes as f64 / KB as f64) }
    else if bytes < GB { format!("{:.1} MB", bytes as f64 / MB as f64) }
    else { format!("{:.2} GB", bytes as f64 / GB as f64) }
}
pub fn clean_error_text(text: &str) -> String {
    let mut parts = text.split(r"\\?\");
    let mut clean = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        if part.get(..4).is_some_and(|prefix| prefix.eq_ignore_ascii_case(r"UNC\")) {
            clean.push_str(r"\\");
            clean.push_str(&part[4..]);
        } else { clean.push_str(part); }
    }
    clean
}

fn sep(c: char) -> bool { matches!(c, '\\' | '/') }
/// Width excludes label padding and uses the same logical font size as the label.
pub fn middle_elide_path(path: &Path, max_w: f32, size: f32) -> String {
    let text = display_path(path);
    let fits = |s: &str| text_width(s, size) <= max_w;
    if fits(&text) { return text; }
    let path = text.trim_end_matches(sep);
    let cuts: Vec<_> = path.match_indices(sep).map(|(i, _)| i + 1).collect();
    let last = cuts.last().copied().unwrap_or_default();
    let root = if path.starts_with(r"\\") { cuts.get(3).copied().unwrap_or(last) }
        else if path.as_bytes().get(1) == Some(&b':') || path.starts_with('/') { cuts.first().copied().unwrap_or_default() }
        else { 0 };
    let head = cuts.iter().copied().find(|&i| i > root).unwrap_or(root);
    let parent = cuts.iter().rev().nth(1).copied().unwrap_or(last);
    let tail = if path[last..].contains('.') && parent >= root { parent } else { last };
    let slash = path[..last].chars().next_back().unwrap_or('\\');
    for start in [tail, last] {
        for end in [head, root, 0] {
            if end > start || start == 0 { continue; }
            let candidate = format!("{}...{slash}{}", &path[..end], &path[start..]);
            if fits(&candidate) { return candidate; }
        }
    }
    if fits(&path[last..]) { return path[last..].to_owned(); }
    elide_start(&path[last..], fits)
}

fn elide_start(text: &str, fits: impl Fn(&str) -> bool) -> String {
    if !fits("…") { return String::new(); }
    let mut cuts = vec![text.len()];
    cuts.extend(text.char_indices().rev().map(|(i, _)| i));
    let count = cuts.partition_point(|&i| fits(&format!("…{}", &text[i..])));
    format!("…{}", &text[cuts[count - 1]..])
}

fn break_after(c: char) -> bool {
    c.is_whitespace() || sep(c) || matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{323af}')
}

/// On overflow retain the start of the reason and the end, where parser and OS errors often add details.
pub fn wrap_text(text: &str, max_w: f32, size: f32, max_lines: usize) -> Vec<String> {
    let fits = |s: &str| text_width(s, size) <= max_w;
    let mut lines = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() && lines.len() < max_lines {
        let paragraph = rest.split('\n').next().unwrap_or_default().trim_end();
        if fits(paragraph) && (paragraph == rest || lines.len() + 1 < max_lines) {
            lines.push(paragraph.to_owned());
            rest = rest[paragraph.len()..].trim_start();
        } else if lines.len() + 1 == max_lines {
            let tail = rest.lines().last().unwrap_or_default().trim();
            lines.push(elide_start(tail, fits));
            break;
        } else {
            let cuts: Vec<_> = paragraph.char_indices().skip(1).map(|(i, _)| i).collect();
            let count = cuts.partition_point(|&i| fits(paragraph[..i].trim_end()));
            let Some(&cap) = count.checked_sub(1).and_then(|i| cuts.get(i)) else {
                lines.push(elide_start(rest.lines().last().unwrap_or_default(), fits)); break;
            };
            let end = paragraph[..cap].char_indices().rev().find(|&(_, c)| break_after(c))
                .map_or(cap, |(i, c)| i + c.len_utf8());
            lines.push(paragraph[..end].trim_end().to_owned());
            rest = rest[end..].trim_start();
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_prefixes_and_chinese_paths() {
        let path = Path::new(r"\\?\G:\work\很长的 中间目录\又一个 中间目录\已迁移 星海 2D 工程\meproject.ron");
        let expected = r"G:\work\...\已迁移 星海 2D 工程\meproject.ron";
        let width = text_width(expected, 11.0);
        assert_eq!(middle_elide_path(path, width, 11.0), expected);
        assert_eq!(middle_elide_path(path, 0.0, 11.0), "");
        assert_eq!(display_path(Path::new(r"\\?\uNc\server\share\项目 文件")), r"\\server\share\项目 文件");
        assert_eq!(clean_error_text(r"error \\?\G:\工作 区 and \\?\UNC\server\share"), r"error G:\工作 区 and \\server\share");
        let (unc, shortened) = (Path::new(r"\\?\UNC\server\share\work\第一层 深目录\第二层 深目录\中文 工程"), r"\\server\share\work\...\中文 工程");
        assert_eq!(middle_elide_path(unc, text_width(shortened, 11.0), 11.0), shortened);
    }

    #[test]
    fn wrap_retains_reason_and_line_column_within_width() {
        let width = text_width("expected scene magic", 11.0) + 5.0;
        let last = "123:45: invalid RON";
        let text = format!(r"expected scene magic 找不到路径\中文工程\更多中文目录\场景文件 {last}");
        let lines = wrap_text(&text, width, 11.0, 3);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "expected scene magic");
        assert!(lines[2].ends_with(last), "{lines:?}");
        assert!(lines.iter().all(|line| text_width(line, 11.0) <= width), "{lines:?}");
        assert_eq!(wrap_text("中文工程", text_width("中文", 11.0), 11.0, 3), ["中文", "工程"]);
    }
}
