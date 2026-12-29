//! Erase the runtime-neutral TypeScript subset while preserving authored line breaks.
mod behaviour;
mod emit;
mod lexer;
#[cfg(test)]
mod tests;
mod types;

use crate::sourcemap::SourceMapV3;
use lexer::{Kind, Token};
use std::ops::Range;

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct StripError {
    pub line: u32,
    pub col: u32,
    pub feature: &'static str,
}

pub(crate) fn strip(source: &str, module: &str, file: &str) -> Result<(String, SourceMapV3), StripError> {
    let (masked, edits) = behaviour::lower(source)?;
    let tokens = lexer::lex(masked.as_deref().unwrap_or(source))?;
    let mut pass = Strip { source, skips: vec![0; tokens.len()], tokens, edits };
    if source.starts_with('\u{feff}') {
        pass.edits.push(Edit { range: 0..'\u{feff}'.len_utf8(), replacement: None });
    }
    pass.scan()?;
    emit::render(source, module, file, &pass.tokens, pass.edits)
}

pub(crate) fn error_at(source: &str, offset: usize, feature: &'static str) -> StripError {
    let (mut line, mut col) = (1, 1);
    for (text, separator) in source_lines(&source[..offset]) {
        if separator.is_empty() { col = text.encode_utf16().count() as u32 + 1; }
        else { line += 1; }
    }
    StripError { line, col, feature }
}

pub(crate) fn source_lines(mut source: &str) -> impl Iterator<Item = (&str, &str)> {
    std::iter::from_fn(move || {
        if source.is_empty() { return None; }
        let Some(split) = source.find(['\r', '\n', '\u{2028}', '\u{2029}']) else {
            return Some((std::mem::take(&mut source), ""));
        };
        let (line, tail) = source.split_at(split);
        let end = if tail.starts_with("\r\n") { 2 } else { tail.chars().next().unwrap().len_utf8() };
        let (separator, rest) = tail.split_at(end);
        source = rest;
        Some((line, separator))
    })
}

struct Edit {
    range: Range<usize>,
    replacement: Option<String>,
}

struct Strip<'a> {
    source: &'a str,
    tokens: Vec<Token<'a>>,
    skips: Vec<usize>,
    edits: Vec<Edit>,
}

impl Strip<'_> {
    fn at(&self, index: usize) -> &str { self.tokens.get(index).map_or("", |token| token.text) }
    fn kind(&self, index: usize) -> Option<Kind> { self.tokens.get(index).map(|token| token.kind) }

    fn after_group(&self, open: usize) -> Option<usize> {
        self.tokens.get(open)?.mate.filter(|&end| end > open).map(|end| end + 1)
    }

    fn error(&self, index: usize, feature: &'static str) -> StripError {
        error_at(self.source, self.tokens.get(index).map_or(self.source.len(), |token| token.start), feature)
    }

    fn erase(&mut self, start: usize, end: usize) { self.replace(start, end, None); }

    fn replace(&mut self, start: usize, end: usize, replacement: Option<String>) {
        debug_assert!(start < end);
        self.skips[start] = end;
        self.edits.push(Edit { range: self.tokens[start].start..self.tokens[end - 1].end, replacement });
    }

    fn previous(&self, index: usize) -> &str { index.checked_sub(1).map_or("", |index| self.at(index)) }

    fn statement_start(&self, index: usize) -> bool {
        index == 0 || self.tokens[index].newline || matches!(self.previous(index), ";" | "{" | "}" | "export" | "declare")
    }

    fn scan(&mut self) -> Result<(), StripError> {
        let mut pos = 0;
        while pos < self.tokens.len() {
            if self.skips[pos] > pos {
                pos = self.skips[pos];
                continue;
            }
            match self.at(pos) {
                "@" => return Err(self.error(pos, "decorator")),
                "namespace" | "module" if self.statement_start(pos)
                    && matches!(self.kind(pos + 1), Some(Kind::Word | Kind::String))
                    && matches!(self.at(pos + 2), "{" | ".") => return Err(self.error(pos, "namespace")),
                "const" if self.at(pos + 1) == "enum"
                    && self.kind(pos + 2) == Some(Kind::Word) => return Err(self.error(pos, "const enum")),
                "enum" if self.statement_start(pos) && self.kind(pos + 1) == Some(Kind::Word) => self.enum_decl(pos)?,
                "import" | "export" if !matches!(self.previous(pos), "." | "?.") => {
                    if let Some(end) = self.module_clause(pos)? { pos = end; continue; }
                }
                "interface" if self.statement_start(pos) && self.kind(pos + 1) == Some(Kind::Word) => {
                    pos = self.interface(pos)?;
                    continue;
                }
                "type" if self.statement_start(pos) && self.kind(pos + 1) == Some(Kind::Word) => {
                    pos = self.type_alias(pos)?;
                    continue;
                }
                "declare" if self.statement_start(pos) && matches!(self.at(pos + 1), "namespace" | "module") => return Err(self.error(pos + 1, "namespace")),
                "declare" if self.statement_start(pos) && self.kind(pos + 1) == Some(Kind::Word) => return Err(self.error(pos, "ambient declaration")),
                "const" | "let" | "var" if !matches!(self.previous(pos), "." | "?.") => self.bindings(pos + 1, self.tokens.len(), false, false)?,
                "class" if !matches!(self.previous(pos), "." | "?.") => self.class(pos)?,
                "(" => self.signature(pos)?,
                "<" => self.generic_or_jsx(pos)?,
                "as" | "satisfies" if self.is_assertion(pos) => {
                    let end = self.ty(pos + 1, 0).ok_or_else(|| self.error(pos + 1, "type assertion"))?;
                    self.erase(pos, end);
                }
                "!" if self.kind(pos) == Some(Kind::NonNull) && self.ends_expression(pos) => self.erase(pos, pos + 1),
                _ => {}
            }
            pos = (pos + 1).max(self.skips[pos]);
        }
        Ok(())
    }

    fn declaration_start(&self, pos: usize) -> usize {
        if self.previous(pos) == "export" { pos - 1 } else { pos }
    }

    fn type_alias(&mut self, start: usize) -> Result<usize, StripError> {
        let mut pos = start + 2;
        if self.at(pos) == "<" {
            pos = self.angles(pos, true, 0).ok_or_else(|| self.error(pos, "type alias generic parameters"))?;
        }
        if self.at(pos) != "=" { return Err(self.error(pos, "type alias assignment")); }
        let end = self.ty(pos + 1, 0).ok_or_else(|| self.error(pos + 1, "type alias"))?;
        if !matches!(self.at(end), "" | ";" | "}") && !self.tokens[end].newline {
            return Err(self.error(end, "type alias"));
        }
        self.check_type_span(pos + 1, end)?;
        let end = end + usize::from(self.at(end) == ";");
        self.erase(self.declaration_start(start), end);
        Ok(end)
    }

    fn interface(&mut self, start: usize) -> Result<usize, StripError> {
        let mut pos = start + 2;
        if self.at(pos) == "<" {
            pos = self.angles(pos, true, 0).ok_or_else(|| self.error(pos, "interface generic parameters"))?;
        }
        if self.at(pos) == "extends" {
            loop {
                pos = self.ty(pos + 1, 0).ok_or_else(|| self.error(pos + 1, "interface base type"))?;
                if self.at(pos) != "," { break; }
            }
        }
        let end = self.after_group(pos).filter(|_| self.at(pos) == "{").ok_or_else(|| self.error(pos, "interface body"))?;
        self.check_type_span(pos + 1, end)?;
        let end = end + usize::from(self.at(end) == ";");
        self.erase(self.declaration_start(start), end);
        Ok(end)
    }

    fn check_type_span(&self, start: usize, end: usize) -> Result<(), StripError> {
        for pos in start..end {
            if self.at(pos) == ":" && matches!(self.at(pos + 1), "" | ";" | "," | "}" | "]" | ")") {
                return Err(self.error(pos + 1, "missing type"));
            }
            if self.at(pos) == "@" { return Err(self.error(pos, "decorator")); }
        }
        Ok(())
    }

    fn module_clause(&mut self, start: usize) -> Result<Option<usize>, StripError> {
        let import = self.at(start) == "import";
        let first = start + 1;
        let type_only = self.at(first) == "type" && (import
            && !matches!(self.at(first + 1), ":" | "(" | "." | "," | "from" | "")
            || !import && matches!(self.at(first + 1), "{" | "*"));
        let first = first + usize::from(type_only);
        if import && self.kind(first) == Some(Kind::String) { return Ok(Some(first + 1)); }
        if (import && !matches!(self.at(first), "(" | "." | ":" | "}" | "")
            && (matches!(self.at(first), "{" | "*") || self.kind(first) == Some(Kind::Word)))
            || (!import && matches!(self.at(first), "{" | "*"))
        {
            let mut pos = first;
            if import && self.kind(pos) == Some(Kind::Word) {
                pos += 1;
                if self.at(pos) == "," { pos += 1; }
            }
            let group = (self.at(pos) == "{").then_some(pos);
            if let Some(open) = group {
                pos = self.after_group(open).unwrap();
            } else if self.at(pos) == "*" {
                pos += 1;
                if self.at(pos) == "as" { pos += 2; }
            }
            if self.at(pos) == "from" {
                if self.kind(pos + 1) != Some(Kind::String) { return Err(self.error(pos + 1, "module specifier")); }
                pos += 2;
            } else if import || group.is_none() {
                return Err(self.error(pos, "module import or re-export"));
            }
            let end = pos + usize::from(self.at(pos) == ";");
            if type_only || group.is_some_and(|open| self.inline_type_items(open, !import || first == open)) {
                self.erase(start, end);
            }
            return Ok(Some(end));
        }
        Ok(None)
    }

    /// Type entries may occur beside value entries, including a value literally named "type".
    fn inline_type_items(&mut self, open: usize, can_erase_clause: bool) -> bool {
        let close = self.after_group(open).unwrap() - 1;
        let mut pos = open + 1;
        let mut type_items = Vec::new();
        let mut has_values = false;
        while pos < close {
            let start = pos;
            while pos < close && self.at(pos) != "," { pos += 1; }
            if self.at(start) == "type" && pos > start + 1
                && (self.at(start + 1) != "as" || (pos >= start + 4 && self.at(start + 2) == "as"))
            {
                let (left, right) = if pos < close { (start, pos + 1) } else if start > open + 1 { (start - 1, pos) } else { (start, pos) };
                type_items.push(left..right);
            } else if pos > start {
                has_values = true;
            }
            pos += 1;
        }
        if !has_values && can_erase_clause && !type_items.is_empty() { return true; }
        // Adjacent entries can both claim the comma before a trailing type item.
        let mut end = 0;
        for range in type_items {
            let start = range.start.max(end);
            self.erase(start, range.end);
            end = range.end;
        }
        false
    }

    fn bindings(&mut self, mut pos: usize, limit: usize, parameters: bool, constructor: bool) -> Result<(), StripError> {
        while pos < limit {
            let start = pos;
            if self.at(pos) == "..." { pos += 1; }
            if constructor && class_modifier(self.at(pos)) && self.kind(pos + 1) == Some(Kind::Word) {
                return Err(self.error(pos, "constructor parameter property"));
            }
            if matches!(self.at(pos), "{" | "[") {
                pos = self.after_group(pos).unwrap();
            } else if self.kind(pos) == Some(Kind::Word) {
                pos += 1;
            } else {
                return Ok(());
            }
            let body = pos;
            pos = self.annotation(pos)?;
            if pos != body && parameters && self.at(start) == "this" {
                // Shift the annotation edit to include the pseudo-parameter and one comma.
                let annotation = self.edits.pop().unwrap();
                debug_assert_eq!(annotation.range.start, self.tokens[body].start);
                self.skips[body] = 0;
                if self.at(pos) == "," {
                    self.erase(start, pos + 1);
                    pos += 1;
                    continue;
                }
                self.erase(if self.previous(start) == "," { start - 1 } else { start }, pos);
            }
            if self.at(pos) == "=" { pos = self.initializer_end(pos + 1, limit, parameters); }
            if self.at(pos) != "," { return Ok(()); }
            pos += 1;
        }
        Ok(())
    }

    fn annotation(&mut self, pos: usize) -> Result<usize, StripError> {
        let colon = pos + usize::from(matches!(self.at(pos), "?" | "!") && self.at(pos + 1) == ":");
        if self.at(colon) != ":" { return Ok(pos); }
        let end = self.ty(colon + 1, 0).ok_or_else(|| self.error(colon + 1, "type annotation"))?;
        self.check_type_span(colon + 1, end)?;
        self.erase(pos, end);
        Ok(end)
    }

    fn initializer_end(&self, mut pos: usize, limit: usize, parameters: bool) -> usize {
        while pos < limit {
            let text = self.at(pos);
            if matches!(text, "," | ";" | ")" | "}" | "in" | "of")
                || (!parameters && self.tokens[pos].newline && matches!(text, "const" | "let" | "var" | "return" | "export" | "type" | "interface" | "class"))
            {
                break;
            }
            let generic = (text == "<").then(|| self.angles(pos, false, 0)).flatten().filter(|&end| self.at(end) == "(");
            pos = generic.or_else(|| self.after_group(pos)).unwrap_or(pos + 1);
        }
        pos
    }

    fn signature(&mut self, open: usize) -> Result<(), StripError> {
        let close = self.after_group(open).unwrap() - 1;
        let next = close + 1;
        let previous = self.previous(open);
        if matches!(previous, "if" | "for" | "while" | "switch" | "with") { return Ok(()); }
        let method = open > 0 && (matches!(self.kind(open - 1), Some(Kind::Word | Kind::String | Kind::Number))
            || matches!(previous, "]" | ">"));
        let named = method && !matches!(previous, "return" | "throw" | "yield" | "void" | "typeof" | "delete" | "new")
            && !matches!(open.checked_sub(2).map(|i| self.at(i)), Some("." | "?." | "new"));
        let return_end = if self.at(next) == ":" && (named || self.is_arrow_head(open)) {
            let typed = self.ty(next + 1, 0);
            typed.filter(|&end| (self.at(end) == "=>" && self.is_arrow_head(open)) || named && self.at(end) == "{")
        } else { None };
        let signature = return_end.is_some() || self.at(next) == "=>"
            || (named && self.at(next) == "{" && !self.tokens[next].newline)
            || (matches!(previous, "function" | "catch") || open.checked_sub(2).is_some_and(|i| self.at(i) == "function")) && self.at(next) == "{";
        if signature {
            self.bindings(open + 1, close, true, previous == "constructor")?;
            if let Some(end) = return_end { self.erase(next, end); }
        }
        Ok(())
    }

    fn is_arrow_head(&self, open: usize) -> bool {
        if !self.ends_expression(open) || matches!(self.previous(open), "async" | "return" | "throw" | "yield" | "default") {
            return true;
        }
        // The only remaining arrow head with a preceding expression token is
        // one after a generic arrow's closing '>'. The erased '<' identifies it.
        if self.previous(open) != ">" { return false; }
        let mut depth = 1;
        for pos in (0..open - 1).rev() {
            match self.at(pos) {
                ">" => depth += 1,
                "<" => {
                    depth -= 1;
                    if depth == 0 {
                        let previous = self.previous(pos);
                        return self.skips[pos] == open && (!self.ends_expression(pos) || matches!(previous, "async" | "return" | "default"));
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn generic_or_jsx(&mut self, open: usize) -> Result<(), StripError> {
        let declaration = matches!(self.previous(open), "function" | "class")
            || open.checked_sub(2).is_some_and(|i| matches!(self.at(i), "function" | "class"));
        let optional_call = self.previous(open) == "?.";
        let expression = !optional_call && (!self.ends_expression(open) || matches!(self.previous(open), "async" | "return" | "throw" | "yield" | "await" | "case" | "default"));
        let end = if declaration || expression {
            self.angles(open, true, 0)
        } else {
            self.angles(open, false, 0).or_else(|| self.angles(open, true, 0))
        };
        if let Some(end) = end {
            let following = self.at(end);
            let arrow = self.after_group(end).filter(|_| following == "(").is_some_and(|after| {
                let after = if self.at(after) == ":" { self.ty(after + 1, 0).unwrap_or(after) } else { after };
                self.at(after) == "=>"
            });
            if (expression && !declaration && arrow)
                || (declaration && matches!(following, "(" | "{" | "extends" | "implements"))
                || (!expression && (matches!(following, "(" | "." | "?." | ";" | "," | ")" | "]" | "}" | "") || self.kind(end) == Some(Kind::TemplateStart)))
            {
                self.erase(open, end);
                return Ok(());
            }
        }
        if expression && (matches!(self.kind(open + 1), Some(Kind::Word)) || matches!(self.at(open + 1), ">" | "/")) {
            return Err(self.error(open, "JSX or angle-bracket assertion"));
        }
        Ok(())
    }

    fn ends_expression(&self, index: usize) -> bool {
        index.checked_sub(1).is_some_and(|i| matches!(self.tokens[i].kind, Kind::Word | Kind::String | Kind::Number | Kind::Regex | Kind::TemplateEnd)
            || matches!(self.at(i), ")" | "]" | "}" | "!"))
    }

    fn is_assertion(&self, pos: usize) -> bool {
        self.ends_expression(pos) && !self.tokens[pos].newline && !matches!(self.previous(pos), "return" | "throw" | "yield" | "case" | "default")
            && !matches!(self.at(pos + 1), "" | ":" | "=" | "(" | "," | ";" | "}" | ")" | "]")
    }

    fn class(&mut self, start: usize) -> Result<(), StripError> {
        let mut pos = start + 1;
        if self.kind(pos) == Some(Kind::Word) && !matches!(self.at(pos), "extends" | "implements") { pos += 1; }
        if self.at(pos) == "<" {
            let end = self.angles(pos, true, 0).ok_or_else(|| self.error(pos, "class generic parameters"))?;
            self.erase(pos, end);
            pos = end;
        }
        if self.at(pos) == "extends" {
            pos += 1;
            while !matches!(self.at(pos), "" | "{" | "implements" | ":" | "," | "}") {
                if self.at(pos) == "<" && let Some(end) = self.angles(pos, false, 0) {
                    self.erase(pos, end);
                    pos = end;
                } else {
                    pos = self.after_group(pos).unwrap_or(pos + 1);
                }
            }
        }
        if self.at(pos) == "implements" {
            let start = pos;
            loop {
                pos = self.ty(pos + 1, 0).ok_or_else(|| self.error(pos + 1, "implemented type"))?;
                if self.at(pos) != "," { break; }
            }
            self.erase(start, pos);
        }
        if self.at(pos) != "{" { return Ok(()); }
        let limit = self.after_group(pos).unwrap() - 1;
        pos += 1;
        while pos < limit {
            if self.at(pos) == ";" { pos += 1; continue; }
            let modifiers = pos;
            while class_modifier(self.at(pos)) && !matches!(self.at(pos + 1), ":" | "=" | "?" | "!" | "(" | "<" | ";" | "}") { pos += 1; }
            if pos > modifiers { self.erase(modifiers, pos); }
            while matches!(self.at(pos), "static" | "async" | "get" | "set")
                && !matches!(self.at(pos + 1), ":" | "=" | "?" | "!" | "(" | "<" | ";" | "}")
                && !self.tokens.get(pos + 1).is_some_and(|token| token.newline)
            {
                pos += 1;
            }
            if self.at(pos) == "{" {
                pos = self.after_group(pos).unwrap();
                continue;
            }
            if matches!(self.at(pos), "#" | "*") { pos += 1; }
            let member = pos;
            pos = self.after_group(pos).filter(|_| self.at(pos) == "[").unwrap_or(pos + 1);
            if self.at(pos) == "<" {
                pos = self.angles(pos, true, 0).ok_or_else(|| self.error(pos, "method generic parameters"))?;
            }
            if self.at(pos) == "(" {
                pos = self.after_group(pos).unwrap();
                if self.at(pos) == ":" { pos = self.ty(pos + 1, 0).ok_or_else(|| self.error(pos + 1, "return type"))?; }
                if self.at(pos) == "{" { pos = self.after_group(pos).unwrap(); }
                continue;
            }
            if matches!(self.kind(member), Some(Kind::Word | Kind::String | Kind::Number)) || self.at(member) == "[" {
                let annotated = self.annotation(pos)?;
                if annotated == pos && matches!(self.at(pos), "?" | "!") { self.erase(pos, pos + 1); pos += 1; } else { pos = annotated; }
            }
            if self.at(pos) == "=" {
                pos += 1;
                let value = pos;
                while pos < limit && self.at(pos) != ";" {
                    if pos > value && self.tokens[pos].newline && (matches!(self.kind(pos), Some(Kind::Word)) || self.at(pos) == "#") { break; }
                    let generic = (self.at(pos) == "<").then(|| self.angles(pos, false, 0)).flatten().filter(|&end| self.at(end) == "(");
                    pos = generic.or_else(|| self.after_group(pos)).unwrap_or(pos + 1);
                }
            }
        }
        Ok(())
    }

    fn enum_decl(&mut self, start: usize) -> Result<(), StripError> {
        let name = self.at(start + 1);
        let open = start + 2;
        let end = self.after_group(open).filter(|_| self.at(open) == "{").ok_or_else(|| self.error(open, "enum body"))?;
        let mut code = format!("const {name} = Object.freeze({{");
        let mut auto = Some(0.0);
        let mut pos = open + 1;
        while pos < end - 1 {
            let member = self.at(pos);
            let key = match self.kind(pos) {
                Some(Kind::Word | Kind::Number) => format!("\"{member}\""),
                Some(Kind::String) if !member.contains(['\r', '\n', '\u{2028}', '\u{2029}']) => member.to_owned(),
                _ => return Err(self.error(pos, "enum member name")),
            };
            pos += 1;
            let value = if self.at(pos) == "=" {
                pos += 1;
                let start = pos;
                let negative = self.at(pos) == "-";
                if negative { pos += 1; }
                let literal = self.at(pos);
                let text = match self.kind(pos) {
                    Some(Kind::String) if !negative && !literal.contains(['\r', '\n', '\u{2028}', '\u{2029}']) => { auto = None; literal.to_owned() }
                    Some(Kind::Number) => {
                        let value = enum_number(literal).filter(|value| value.is_finite()).ok_or_else(|| self.error(start, "numeric enum initializer"))?;
                        auto = Some(if negative { -value } else { value } + 1.0);
                        format!("{}{literal}", if negative { "-" } else { "" })
                    }
                    _ => return Err(self.error(start, "non-literal enum initializer")),
                };
                pos += 1;
                text
            } else {
                let value = auto.ok_or_else(|| self.error(pos - 1, "enum member requires an initializer"))?;
                auto = Some(value + 1.0);
                value.to_string()
            };
            use std::fmt::Write;
            let _ = write!(code, "[{key}]: {value}, ");
            if self.at(pos) == "," { pos += 1; } else if pos != end - 1 { return Err(self.error(pos, "non-literal enum initializer")); }
        }
        code.push_str("});");
        self.replace(start, end, Some(code));
        Ok(())
    }
}

fn class_modifier(text: &str) -> bool { matches!(text, "public" | "private" | "protected" | "readonly" | "override") }

fn enum_number(literal: &str) -> Option<f64> {
    let text = literal.replace('_', "");
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if text.get(..2).is_some_and(|text| text.eq_ignore_ascii_case(prefix)) {
            return u64::from_str_radix(&text[2..], radix).ok().map(|value| value as f64);
        }
    }
    text.parse().ok()
}
