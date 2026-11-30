use super::{Strip, lexer::Kind};

impl Strip<'_> {
    pub(super) fn ty(&self, start: usize, depth: u8) -> Option<usize> {
        if depth >= 64 { return None; }
        let mut end = self.union(start, depth + 1)?;
        if self.at(end) == "extends" && !self.tokens[end].newline {
            let bound = self.union(end + 1, depth + 1)?;
            if self.at(bound) == "?" {
                let yes = self.ty(bound + 1, depth + 1)?;
                if self.at(yes) != ":" { return None; }
                end = self.ty(yes + 1, depth + 1)?;
            }
        } else if self.at(end) == "is" && !self.tokens[end].newline {
            end = self.ty(end + 1, depth + 1)?;
        }
        Some(end)
    }

    fn union(&self, mut start: usize, depth: u8) -> Option<usize> {
        if matches!(self.at(start), "|" | "&") { start += 1; }
        let mut end = self.type_atom(start, depth)?;
        while matches!(self.at(end), "|" | "&") {
            end = self.type_atom(end + 1, depth)?;
        }
        Some(end)
    }

    fn type_atom(&self, start: usize, depth: u8) -> Option<usize> {
        if depth >= 64 { return None; }
        let token = self.tokens.get(start)?;
        let mut end = match token.text {
            "keyof" | "typeof" | "readonly" | "unique" | "infer" | "asserts" => self.type_atom(start + 1, depth + 1)?,
            "-" if self.kind(start + 1) == Some(Kind::Number) => start + 2,
            "<" | "new" => {
                let params = start + usize::from(token.text == "new");
                let open = if self.at(params) == "<" { self.angles(params, true, depth + 1)? } else { params };
                if self.at(open) != "(" { return None; }
                let arrow = self.after_group(open)?;
                if self.at(arrow) != "=>" { return None; }
                self.ty(arrow + 1, depth + 1)?
            }
            "{" | "[" | "(" => {
                let end = self.after_group(start)?;
                // A parenthesized function type has parameter bindings. A simple
                // parenthesized return annotation can precede the runtime arrow.
                if token.text == "(" && self.at(end) == "=>" && self.type_parameters(start, end - 1) {
                    self.ty(end + 1, depth + 1)?
                } else {
                    end
                }
            }
            _ if token.kind == Kind::TemplateStart => self.after_group(start)?,
            _ if matches!(token.kind, Kind::Word | Kind::String | Kind::Number)
                && !matches!(token.text, "const" | "let" | "var" | "export" | "return" | "throw" | "else") => start + 1,
            "const" => start + 1, // const assertions
            _ => return None,
        };
        while end < self.tokens.len() && !self.tokens[end].newline {
            match self.at(end) {
                "." if self.kind(end + 1) == Some(Kind::Word) => end += 2,
                "<" => {
                    let Some(next) = self.angles(end, false, depth + 1) else { break };
                    end = next;
                }
                "[" => {
                    let next = self.after_group(end)?;
                    if next == end + 2 || self.ty(end + 1, depth + 1) == Some(next - 1) { end = next; } else { break; }
                }
                _ => break,
            }
        }
        Some(end)
    }

    fn type_parameters(&self, start: usize, close: usize) -> bool {
        let mut pos = start + 1;
        if pos == close { return true; }
        while pos < close {
            if matches!(self.at(pos), ":" | "..." | ",") { return true; }
            pos = self.after_group(pos).unwrap_or(pos + 1);
        }
        false
    }

    pub(super) fn angles(&self, open: usize, parameters: bool, depth: u8) -> Option<usize> {
        if depth >= 64 || self.at(open) != "<" { return None; }
        let mut pos = open + 1;
        loop {
            if parameters {
                while matches!(self.at(pos), "const" | "in" | "out") && self.kind(pos + 1) == Some(Kind::Word) { pos += 1; }
                if self.kind(pos) != Some(Kind::Word) { return None; }
                pos += 1;
                if self.at(pos) == "extends" { pos = self.ty(pos + 1, depth + 1)?; }
                if self.at(pos) == "=" { pos = self.ty(pos + 1, depth + 1)?; }
            } else {
                pos = self.ty(pos, depth + 1)?;
            }
            if self.at(pos) == ">" { return Some(pos + 1); }
            if self.at(pos) != "," { return None; }
            pos += 1;
            if self.at(pos) == ">" { return Some(pos + 1); }
        }
    }
}
