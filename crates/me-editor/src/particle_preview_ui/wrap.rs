use crate::kit;
use me_ui::FontKind;

pub(super) fn wrap(text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            let trial = format!("{line} {word}");
            if kit::measure(&trial, 11.0, FontKind::Sans) <= width { line = trial; continue; }
            lines.push(std::mem::take(&mut line));
        }
        if kit::measure(word, 11.0, FontKind::Sans) > width {
            for ch in word.chars() {
                line.push(ch);
                if kit::measure(&line, 11.0, FontKind::Sans) > width && line.len() > ch.len_utf8() {
                    line.pop();
                    lines.push(std::mem::take(&mut line));
                    line.push(ch);
                }
            }
        } else {
            line.push_str(word);
        }
    }
    if !line.is_empty() { lines.push(line); }
    lines
}
