//! Borrow the exact source for copying, including indentation and original line endings.

#[derive(Debug, PartialEq)]
pub(super) enum Block<'a> {
    Text(&'a str),
    Code { language: &'a str, source: &'a str },
}

pub(super) struct Blocks<'a>(pub(super) &'a str);

impl<'a> Iterator for Blocks<'a> {
    type Item = Block<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let text = self.0;
        if text.is_empty() { return None; }
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            let open = line.trim_start();
            let Some(marker @ ('~' | '`')) = open.chars().next() else { start += line.len(); continue };
            let count = open.bytes().take_while(|&ch| ch == marker as u8).count();
            if count < 3 || marker == '`' && open[count..].contains('`') { start += line.len(); continue; }
            if start > 0 {
                self.0 = &text[start..];
                return Some(Block::Text(&text[..start]));
            }
            let language = open[count..].trim();
            let body = &text[line.len()..];
            let mut end = 0;
            for next in body.split_inclusive('\n') {
                let close = next.trim();
                if close.len() >= count && close.bytes().all(|byte| byte == marker as u8) {
                    self.0 = &body[end + next.len()..];
                    return Some(Block::Code { language, source: &body[..end] });
                }
                end += next.len();
            }
            // A streaming reply may not have delivered its closing fence yet.
            self.0 = "";
            return Some(Block::Code { language, source: body });
        }
        self.0 = "";
        Some(Block::Text(text))
    }
}

#[cfg(test)]
mod tests {
    use super::{Block::*, Blocks};

    #[test]
    fn fences_preserve_code_bytes_and_prose() {
        let msg = "Before 🌋\r\n```ts file=1\r\n\tlet x = '甲';  \r\n\r\n```\r\nAfter\n~~~rs\nfn f() {}\n~~~";
        assert_eq!(Blocks(msg).collect::<Vec<_>>(), vec![
            Text("Before 🌋\r\n"), Code { language: "ts file=1", source: "\tlet x = '甲';  \r\n\r\n" },
            Text("After\n"), Code { language: "rs", source: "fn f() {}\n" },
        ]);
    }

    #[test]
    fn streaming_and_nested_fences_do_not_drop_content() {
        assert_eq!(Blocks("````text\n```\n中\n````").next(), Some(Code { language: "text", source: "```\n中\n" }));
        assert_eq!(Blocks("```rs\nlet n = 42;").next(), Some(Code { language: "rs", source: "let n = 42;" }));
        assert_eq!(Blocks("```").next(), Some(Code { language: "", source: "" }));
        assert_eq!(Blocks("```inline```").next(), Some(Text("```inline```")));
        assert_eq!(Blocks("").next(), None);
    }
}
