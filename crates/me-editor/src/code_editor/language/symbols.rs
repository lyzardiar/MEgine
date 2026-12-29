use super::lex::{Kind, Lexeme};

const NONE: usize = usize::MAX;

pub(super) struct Symbol {
    pub index: usize,
    pub detail: &'static str,
    pub scope: usize,
    pub callback: Option<(usize, usize)>,
}

pub(super) struct Symbols {
    pub declarations: Vec<Symbol>,
    scopes: Vec<usize>,
    pairs: Vec<usize>,
    classes: Vec<(usize, Option<usize>)>,
    callable_bodies: Vec<(usize, bool)>,
}

fn at<'a>(tokens: &[Lexeme<'a>], i: usize) -> &'a str { tokens.get(i).map_or("", |token| token.text) }
fn word(tokens: &[Lexeme<'_>], i: usize) -> bool { tokens.get(i).is_some_and(|token| token.kind == Kind::Word) }

impl Symbols {
    pub fn scan(tokens: &[Lexeme<'_>]) -> Self {
        let mut index = Self { declarations: Vec::new(), scopes: Vec::with_capacity(tokens.len()), pairs: vec![NONE; tokens.len()], classes: Vec::new(), callable_bodies: Vec::new() };
        let mut stack = Vec::new();
        let mut scope = NONE;
        for (i, token) in tokens.iter().enumerate() {
            index.scopes.push(scope);
            match token.text {
                "{" | "[" | "(" => {
                    stack.push(i);
                    if token.text == "{" { scope = i; }
                }
                "}" | "]" | ")" => {
                    let opener = match token.text { "}" => "{", "]" => "[", _ => "(" };
                    if let Some(open) = stack.last().copied().filter(|&j| tokens[j].text == opener) {
                        stack.pop();
                        index.pairs[open] = i;
                        if opener == "{" { scope = index.scopes[open]; }
                    }
                }
                _ => {}
            }
        }
        index.scopes.push(scope);
        for (i, token) in tokens.iter().enumerate() {
            let detail = match token.text {
                "let" | "const" | "var" => "Local variable",
                "function" | "fn" => "Local function",
                "class" if at(tokens, i.wrapping_sub(1)) != "." => { index.class_body(tokens, i); "Local type" }
                "enum" | "interface" | "type" | "struct" | "trait" | "namespace" | "mod" => "Local type",
                "(" => { index.parameters(tokens, i); continue; }
                "import" => { index.imports(tokens, i); continue; }
                _ => continue,
            };
            let next = i + if at(tokens, i + 1) == "*" { 2 } else { 1 };
            if word(tokens, next) && at(tokens, i.wrapping_sub(1)) != "." && !(token.text == "class" && at(tokens, next) == "extends") {
                index.declare(next, detail, index.scopes[i], None);
            }
        }
        index
    }

    fn declare(&mut self, index: usize, detail: &'static str, scope: usize, callback: Option<(usize, usize)>) {
        if self.declarations.last().is_none_or(|symbol| symbol.index != index) {
            self.declarations.push(Symbol { index, detail, scope, callback });
        }
    }

    fn class_body(&mut self, tokens: &[Lexeme<'_>], class: usize) {
        let (mut i, mut angles, mut base) = (class + 1, 0, None);
        while i < tokens.len() {
            match at(tokens, i) {
                "{" if angles == 0 => { self.classes.push((i, base)); break; }
                "extends" if angles == 0 => { base = word(tokens, i + 1).then_some(i + 1); }
                "<" => angles += 1,
                ">" if angles != 0 && at(tokens, i - 1) != "=" => angles -= 1,
                ";" | "}" | ":" | "=" if angles == 0 => break,
                _ => {}
            }
            i = self.pairs[i].checked_add(1).unwrap_or(i + 1);
        }
    }

    fn parameters(&mut self, tokens: &[Lexeme<'_>], open: usize) {
        let close = self.pairs[open];
        if close == NONE { return; }
        let name = callable_name(tokens, open);
        let method = word(tokens, name) && !matches!(at(tokens, name), "if" | "for" | "while" | "switch" | "with" | "function" | "return" | "throw" | "catch")
            && at(tokens, name.wrapping_sub(1)) != ".";
        let before = name.wrapping_sub(1);
        let function = matches!(at(tokens, name), "function" | "catch") || at(tokens, before) == "function"
            || at(tokens, before) == "*" && at(tokens, before.wrapping_sub(1)) == "function";
        let mut body = close + 1;
        if at(tokens, body) == ":" {
            let Some(found) = (body + 1..tokens.len()).take(32).find(|&i| matches!(at(tokens, i), "{" | ";" | "=" | "}")) else { return; };
            body = found;
        }
        let arrow = at(tokens, body) == "=" && at(tokens, body + 1) == ">";
        if arrow { body += 2; }
        if at(tokens, body) != "{" || !(method || arrow || function) { return; }
        if !arrow && at(tokens, name) != "catch" {
            let static_method = tokens[..name.min(tokens.len())].iter().rev()
                .take_while(|token| matches!(token.text, "static" | "async" | "get" | "set" | "public" | "private" | "protected" | "override" | "*"))
                .any(|token| token.text == "static");
            self.callable_bodies.push((body, method && !function && !static_method));
        }
        if method { self.declare(name, "Local function", self.scopes[open], None); }
        let mut i = open + 1;
        let mut at_start = true;
        let mut position = 0;
        while i < close {
            if at(tokens, i) == "," { at_start = true; }
            else if at_start && word(tokens, i) {
                self.declare(i, "Parameter", body, method.then_some((name, position)));
                position += 1;
                at_start = false;
            } else if self.pairs[i] != NONE {
                i = self.pairs[i];
                position += usize::from(at_start);
                at_start = false;
            }
            i += 1;
        }
    }

    fn imports(&mut self, tokens: &[Lexeme<'_>], start: usize) {
        let scope = self.scopes[start];
        let mut i = start + 1;
        while i < tokens.len() && !matches!(at(tokens, i), "from" | ";" | "(" | ":") && tokens[i].kind != Kind::String {
            if word(tokens, i) && !matches!(at(tokens, i), "type" | "as") && at(tokens, i + 1) != "as" {
                self.declare(i, "Import", scope, None);
            }
            i += 1;
        }
    }

    pub fn visible(&self, tokens: &[Lexeme<'_>], caret: usize) -> impl Iterator<Item = &Symbol> {
        let next = tokens.partition_point(|token| token.range.start < caret);
        let mut scopes = vec![self.scopes[next]];
        while let Some(&scope) = scopes.last().filter(|&&scope| scope != NONE) { scopes.push(self.scopes[scope]); }
        self.declarations.iter().filter(move |symbol| scopes.contains(&symbol.scope))
    }

    pub fn find(&self, tokens: &[Lexeme<'_>], name: &str, caret: usize) -> Option<&Symbol> {
        self.visible(tokens, caret).filter(|s| tokens[s.index].text == name).min_by_key(|s| {
            let offset = tokens[s.index].range.start;
            (s.scope == NONE, std::cmp::Reverse(s.scope), offset > caret, caret.abs_diff(offset))
        })
    }

    pub fn pair_end(&self, open: usize) -> Option<usize> { self.pairs.get(open).copied().filter(|&end| end != NONE) }

    pub fn object_members<'a>(&self, tokens: &'a [Lexeme<'a>], object: usize) -> impl Iterator<Item = (usize, &'a str)> {
        let brace = object + 2;
        let end = self.pairs.get(brace).copied().unwrap_or(NONE).min(tokens.len());
        let start = if at(tokens, object + 1) == "=" && at(tokens, brace) == "{" { (brace + 1).min(end) } else { end };
        (start..end).filter_map(move |i| {
            (self.scopes[i] == brace && self.property(tokens, i)).then_some((i, tokens[i].text))
        })
    }

    pub fn inside_behaviour(&self, tokens: &[Lexeme<'_>], caret: usize) -> bool {
        self.behaviour_member(tokens, tokens.partition_point(|token| token.range.start < caret))
    }

    pub fn behaviour_member(&self, tokens: &[Lexeme<'_>], index: usize) -> bool {
        let brace = self.scopes[index];
        at(tokens, brace.wrapping_sub(1)) == "default" && at(tokens, brace.wrapping_sub(2)) == "export"
    }

    pub fn inside_class(&self, tokens: &[Lexeme<'_>], caret: usize) -> bool {
        let brace = self.scopes[tokens.partition_point(|token| token.range.start < caret)];
        self.classes.iter().any(|&(body, _)| body == brace)
    }

    pub fn this_class_base(&self, tokens: &[Lexeme<'_>], caret: usize) -> Option<usize> {
        self.this_class(tokens, caret)?.1
    }

    pub fn this_field(&self, tokens: &[Lexeme<'_>], caret: usize, name: &str) -> Option<Symbol> {
        let (body, _) = self.this_class(tokens, caret)?;
        let index = (body + 1..self.pairs[body].min(tokens.len())).find(|&i| {
            if self.scopes[i] != body || at(tokens, i) != name || !matches!(at(tokens, i + 1), ":" | "=" | "?" | "!") { return false; }
            let modifiers = tokens[..i].iter().rev().take_while(|t| matches!(t.text, "public" | "protected" | "private" | "readonly" | "declare" | "override" | "static"));
            !modifiers.clone().any(|t| t.text == "static") && matches!(at(tokens, i.saturating_sub(modifiers.count() + 1)), "{" | "}" | ";")
        })?;
        Some(Symbol { index, detail: "Field", scope: body, callback: None })
    }

    fn this_class(&self, tokens: &[Lexeme<'_>], caret: usize) -> Option<(usize, Option<usize>)> {
        let mut scope = self.scopes[tokens.partition_point(|token| token.range.start < caret)];
        while scope != NONE {
            if let Some(&class) = self.classes.iter().find(|&&(body, _)| body == scope) { return Some(class); }
            let parent = self.scopes[scope];
            if at(tokens, scope.wrapping_sub(1)) == "static"
                || self.callable_bodies.iter().any(|&(body, method)| body == scope && (!method || !self.classes.iter().any(|&(class, _)| class == parent))) {
                return None;
            }
            scope = parent;
        }
        None
    }

    pub fn instance_fields<'a>(&self, tokens: &'a [Lexeme<'a>], caret: usize) -> impl Iterator<Item = (usize, &'a str)> {
        let mut brace = self.scopes[tokens.partition_point(|token| token.range.start < caret)];
        while brace != NONE && !(at(tokens, brace.wrapping_sub(1)) == "default" && at(tokens, brace.wrapping_sub(2)) == "export") {
            brace = self.scopes[brace];
        }
        let end = self.pairs.get(brace).copied().unwrap_or(NONE).min(tokens.len());
        let fields = (brace.saturating_add(1).min(end)..end).find(|&i| {
            self.scopes[i] == brace && tokens[i].text == "fields" && at(tokens, i + 1) == ":" && at(tokens, i + 2) == "{"
        });
        let body = fields.map_or(NONE, |i| i + 2);
        let end = self.pairs.get(body).copied().unwrap_or(NONE).min(tokens.len());
        (body.saturating_add(1).min(end)..end).filter_map(move |i| {
            (self.scopes[i] == body && self.property(tokens, i)).then_some((i, tokens[i].text))
        })
    }

    fn property(&self, tokens: &[Lexeme<'_>], index: usize) -> bool {
        word(tokens, index) && matches!(at(tokens, index.wrapping_sub(1)), "{" | ",") && matches!(at(tokens, index + 1), ":" | "(" | "," | "}")
    }
}

fn callable_name(tokens: &[Lexeme<'_>], open: usize) -> usize {
    let name = open.wrapping_sub(1);
    if at(tokens, name) != ">" { return name; }
    let mut depth = 1;
    for i in (0..name).rev() {
        match at(tokens, i) {
            ">" if at(tokens, i.wrapping_sub(1)) != "=" => depth += 1,
            "<" => {
                depth -= 1;
                if depth == 0 { return i.wrapping_sub(1); }
            }
            _ => {}
        }
    }
    name
}
