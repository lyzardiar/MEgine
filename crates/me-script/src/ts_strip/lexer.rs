use super::{StripError, error_at};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind { Word, Number, String, Regex, Punct, NonNull, TemplateStart, TemplateEnd }

#[derive(Clone, Copy, Debug)]
pub(super) struct Token<'a> {
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
    pub mate: Option<usize>,
    pub newline: bool,
}

pub(super) fn lex(source: &str) -> Result<Vec<Token<'_>>, StripError> {
    let mut lexer = Lexer { source, pos: 0, tokens: Vec::new() };
    lexer.code(None, 0)?;
    Ok(lexer.tokens)
}

struct Lexer<'a> {
    source: &'a str,
    pos: usize,
    tokens: Vec<Token<'a>>,
}

impl<'a> Lexer<'a> {
    fn code(&mut self, group: Option<(usize, char)>, depth: usize) -> Result<(), StripError> {
        if depth >= 256 { return Err(self.error(self.pos, "syntax nesting limit")); }
        let for_header = group.is_some_and(|(open, end)| end == ')' && self.control_keyword(open) == Some("for"));
        let mut expression = true;
        while let Some(ch) = self.rest().chars().next() {
            let start = self.pos;
            if ch.is_whitespace() || ch == '\u{feff}' {
                self.bump();
                continue;
            }
            if self.rest().starts_with("//") || (start == 0 && self.rest().starts_with("#!")) {
                self.pos += self.rest().find(['\n', '\r', '\u{2028}', '\u{2029}']).unwrap_or(self.rest().len());
                continue;
            }
            if self.rest().starts_with("/*") {
                self.pos += 2;
                self.pos += self.rest().find("*/").ok_or_else(|| self.error(start, "unclosed block comment"))? + 2;
                continue;
            }
            match ch {
                ')' | ']' | '}' => {
                    let Some((open, _)) = group.filter(|&(_, end)| ch == end) else {
                        return Err(self.error(start, "unmatched closing delimiter"));
                    };
                    self.bump();
                    let close = self.emit(start, Kind::Punct);
                    self.link(open, close);
                    return Ok(());
                }
                '(' | '[' | '{' => {
                    let previous = self.tokens.last().copied();
                    let control = ch == '(' && self.control_keyword(self.tokens.len()).is_some();
                    let block = ch == '{' && (previous.is_none_or(|token| matches!(token.text, ";" | "{" | "else" | "try" | "catch" | "finally" | "do"))
                        || previous.is_some_and(|token| token.text == ")" && token.mate.is_some_and(|open| self.control_keyword(open).is_some()))
                        || self.declaration_body());
                    self.bump();
                    let open = self.emit(start, Kind::Punct);
                    let end = match ch { '(' => ')', '[' => ']', _ => '}' };
                    self.code(Some((open, end)), depth + 1)?;
                    expression = control || block;
                }
                '\'' | '"' => {
                    self.quoted(ch, start)?;
                    self.emit(start, Kind::String);
                    expression = false;
                }
                '\u{60}' => {
                    self.template(depth + 1)?;
                    expression = false;
                }
                '/' if expression && !self.tokens.last().is_some_and(|token| token.text == "<") => {
                    self.regex(start)?;
                    self.emit(start, Kind::Regex);
                    expression = false;
                }
                _ if identifier_start(ch) => {
                    self.bump();
                    while self.rest().chars().next().is_some_and(identifier_continue) { self.bump(); }
                    let word = self.emit(start, Kind::Word);
                    let text = self.tokens[word].text;
                    expression = !self.member_name(word)
                        && (matches!(text, "return" | "throw" | "case" | "default" | "yield" | "await" | "else" | "do" | "in" | "instanceof" | "void" | "delete" | "typeof" | "new")
                            || text == "of" && for_header && !expression);
                }
                _ if ch.is_ascii_digit() || (ch == '.' && self.rest().as_bytes().get(1).is_some_and(u8::is_ascii_digit)) => {
                    self.number();
                    self.emit(start, Kind::Number);
                    expression = false;
                }
                _ => {
                    let operator = ["...", "===", "!==", "=>", "?.", "??", "&&", "||", "++", "--", "==", "!=", "**", "+=", "-=", "*=", "/=", "%="]
                        .into_iter().find(|operator| self.rest().starts_with(operator));
                    self.pos += operator.map_or(ch.len_utf8(), str::len);
                    let index = self.emit(start, Kind::Punct);
                    expression = match self.tokens[index].text {
                        "." | "?." => false,
                        "!" => {
                            if expression || self.tokens[index].newline { true }
                            else { self.tokens[index].kind = Kind::NonNull; false }
                        }
                        "++" | "--" => expression,
                        _ => true,
                    };
                }
            }
        }
        if let Some((open, _)) = group {
            return Err(self.error(self.tokens[open].start, "unclosed delimiter"));
        }
        Ok(())
    }

    fn member_name(&self, index: usize) -> bool {
        index.checked_sub(1).is_some_and(|before| matches!(self.tokens[before].text, "." | "?." | "#"))
    }

    fn control_keyword(&self, open: usize) -> Option<&'a str> {
        let mut before = open.checked_sub(1)?;
        if self.tokens[before].text == "await" && before > 0 && self.tokens[before - 1].text == "for" { before -= 1; }
        let keyword = self.tokens[before].text;
        (matches!(keyword, "if" | "for" | "while" | "switch" | "with" | "catch") && !self.member_name(before)).then_some(keyword)
    }

    fn declaration_body(&self) -> bool {
        let end = self.tokens.len();
        let mut pos = end;
        // Skip complete parameter/type groups and find the header for this brace.
        while let Some(index) = pos.checked_sub(1).filter(|&index| end - index <= 128) {
            match self.tokens[index].text {
                "class" => return self.declaration_start(index),
                ")" if pos == end || (pos + 1 < end && self.tokens[pos].text == ":") => {
                    let open = self.tokens[index].mate.unwrap();
                    if let Some(function) = self.function_keyword(open) { return self.declaration_start(function); }
                    pos = open;
                    continue;
                }
                "=" | ";" | "=>" | "{" => break,
                "}" if !self.tokens[index].mate.is_some_and(|open| open > 0 && self.tokens[open - 1].text == ":") => break,
                ")" | "]" | "}" => {
                    pos = self.tokens[index].mate.unwrap();
                    continue;
                }
                _ => {}
            }
            pos = index;
        }
        false
    }

    fn function_keyword(&self, params: usize) -> Option<usize> {
        let mut pos = params.checked_sub(1)?;
        if self.tokens[pos].text == ">" {
            let mut depth = 1;
            while depth != 0 {
                pos = pos.checked_sub(1)?;
                match self.tokens[pos].text { ">" => depth += 1, "<" => depth -= 1, _ => {} }
            }
            pos = pos.checked_sub(1)?;
        }
        if self.tokens[pos].kind == Kind::Word && self.tokens[pos].text != "function" { pos = pos.checked_sub(1)?; }
        if self.tokens[pos].text == "*" { pos = pos.checked_sub(1)?; }
        (self.tokens[pos].text == "function").then_some(pos)
    }

    fn declaration_start(&self, mut index: usize) -> bool {
        if index > 0 && self.tokens[index - 1].text == "async" { index -= 1; }
        index == 0 || matches!(self.tokens[index - 1].text, ";" | "{" | "}" | "export")
            || index >= 2 && self.tokens[index - 2].text == "export" && self.tokens[index - 1].text == "default"
    }

    fn template(&mut self, depth: usize) -> Result<(), StripError> {
        let start = self.pos;
        self.bump();
        let open = self.emit(start, Kind::TemplateStart);
        while let Some(ch) = self.rest().chars().next() {
            let at = self.pos;
            match ch {
                '\u{60}' => {
                    self.bump();
                    let close = self.emit(at, Kind::TemplateEnd);
                    self.link(open, close);
                    return Ok(());
                }
                '\\' => { self.bump(); self.bump(); }
                '$' if self.rest().starts_with("\x24{") => {
                    self.pos += 2;
                    let substitution = self.emit(at, Kind::Punct);
                    self.code(Some((substitution, '}')), depth + 1)?;
                }
                _ => self.bump(),
            }
        }
        Err(self.error(start, "unclosed template literal"))
    }

    fn quoted(&mut self, quote: char, start: usize) -> Result<(), StripError> {
        self.bump();
        while let Some(ch) = self.rest().chars().next() {
            self.bump();
            match ch {
                ch if ch == quote => return Ok(()),
                '\\' => {
                    if self.rest().starts_with("\r\n") { self.pos += 2; } else { self.bump(); }
                }
                '\r' | '\n' => break,
                _ => {}
            }
        }
        Err(self.error(start, "unclosed string literal"))
    }

    fn regex(&mut self, start: usize) -> Result<(), StripError> {
        self.bump();
        let mut class = false;
        while let Some(ch) = self.rest().chars().next() {
            self.bump();
            match ch {
                '\\' if !self.rest().starts_with(['\r', '\n', '\u{2028}', '\u{2029}']) => self.bump(),
                '[' => class = true,
                ']' => class = false,
                '\r' | '\n' | '\u{2028}' | '\u{2029}' => break,
                '/' if !class => {
                    while self.rest().chars().next().is_some_and(identifier_continue) { self.bump(); }
                    return Ok(());
                }
                _ => {}
            }
        }
        Err(self.error(start, "unclosed regular expression"))
    }

    fn number(&mut self) {
        let mut previous = '\0';
        while let Some(ch) = self.rest().chars().next() {
            if !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.') || (matches!(ch, '+' | '-') && matches!(previous, 'e' | 'E'))) { break; }
            previous = ch;
            self.bump();
        }
    }

    fn emit(&mut self, start: usize, kind: Kind) -> usize {
        let end = self.pos;
        let previous_end = self.tokens.last().map_or(0, |token| token.end);
        let newline = self.source[previous_end..start].contains(['\r', '\n', '\u{2028}', '\u{2029}']);
        self.tokens.push(Token { text: &self.source[start..end], start, end, kind, mate: None, newline });
        self.tokens.len() - 1
    }

    fn link(&mut self, open: usize, close: usize) {
        self.tokens[open].mate = Some(close);
        self.tokens[close].mate = Some(open);
    }

    fn rest(&self) -> &'a str { &self.source[self.pos..] }

    fn bump(&mut self) {
        if let Some(ch) = self.rest().chars().next() { self.pos += ch.len_utf8(); }
    }

    fn error(&self, offset: usize, feature: &'static str) -> StripError { error_at(self.source, offset, feature) }
}

fn identifier_start(ch: char) -> bool { matches!(ch, '_' | '$') || ch.is_alphabetic() }

fn identifier_continue(ch: char) -> bool {
    identifier_start(ch) || ch.is_numeric() || matches!(ch, '\u{200c}' | '\u{200d}' | '\u{0300}'..='\u{036f}')
}
