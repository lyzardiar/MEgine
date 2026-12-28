use super::lex::{Kind, Lexeme};

const NONE: usize = usize::MAX;

pub(super) struct Symbol {
    pub index: usize,
    pub detail: &'static str,
    pub scope: usize,
    pub callback: Option<usize>,
}

pub(super) struct Symbols {
    pub declarations: Vec<Symbol>,
    scopes: Vec<usize>,
    pairs: Vec<usize>,
}

fn at<'a>(tokens: &[Lexeme<'a>], i: usize) -> &'a str { tokens.get(i).map_or("", |token| token.text) }
fn word(tokens: &[Lexeme<'_>], i: usize) -> bool { tokens.get(i).is_some_and(|token| token.kind == Kind::Word) }

impl Symbols {
    pub fn scan(tokens: &[Lexeme<'_>]) -> Self {
        let mut index = Self { declarations: Vec::new(), scopes: Vec::with_capacity(tokens.len()), pairs: vec![NONE; tokens.len()] };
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
                "class" | "enum" | "interface" | "type" | "struct" | "trait" | "namespace" | "mod" => "Local type",
                "(" => { index.parameters(tokens, i); continue; }
                "import" => { index.imports(tokens, i); continue; }
                _ => continue,
            };
            let next = i + if at(tokens, i + 1) == "*" { 2 } else { 1 };
            if word(tokens, next) && at(tokens, i.wrapping_sub(1)) != "." {
                index.declare(next, detail, index.scopes[i], None);
            }
        }
        index
    }

    fn declare(&mut self, index: usize, detail: &'static str, scope: usize, callback: Option<usize>) {
        if self.declarations.last().is_none_or(|symbol| symbol.index != index) {
            self.declarations.push(Symbol { index, detail, scope, callback });
        }
    }

    fn parameters(&mut self, tokens: &[Lexeme<'_>], open: usize) {
        let close = self.pairs[open];
        if close == NONE { return; }
        let name = open.wrapping_sub(1);
        let method = word(tokens, name) && !matches!(at(tokens, name), "if" | "for" | "while" | "switch" | "with" | "function" | "return" | "throw" | "catch")
            && at(tokens, name.wrapping_sub(1)) != ".";
        let mut body = close + 1;
        if at(tokens, body) == ":" {
            let Some(found) = (body + 1..tokens.len()).take(32).find(|&i| matches!(at(tokens, i), "{" | ";" | "=" | "}")) else { return; };
            body = found;
        }
        let arrow = at(tokens, body) == "=" && at(tokens, body + 1) == ">";
        if arrow { body += 2; }
        if at(tokens, body) != "{" || !(method || arrow || matches!(at(tokens, name), "function" | "catch")) { return; }
        if method { self.declare(name, "Local function", self.scopes[open], None); }
        let mut i = open + 1;
        let mut at_start = true;
        let mut first = true;
        while i < close {
            if at(tokens, i) == "," { at_start = true; }
            else if at_start && word(tokens, i) {
                self.declare(i, "Parameter", body, (first && method).then_some(name));
                first = false;
                at_start = false;
            } else if self.pairs[i] != NONE {
                i = self.pairs[i];
                at_start = false;
                first = false;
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

    pub fn object_members<'a>(&self, tokens: &'a [Lexeme<'a>], object: usize) -> impl Iterator<Item = (usize, &'a str)> {
        let brace = object + 2;
        let end = self.pairs.get(brace).copied().unwrap_or(NONE).min(tokens.len());
        let start = if at(tokens, object + 1) == "=" && at(tokens, brace) == "{" { (brace + 1).min(end) } else { end };
        (start..end).filter_map(move |i| {
            (self.scopes[i] == brace && self.property(tokens, i)).then_some((i, tokens[i].text))
        })
    }

    pub fn inside_behaviour(&self, tokens: &[Lexeme<'_>], caret: usize) -> bool {
        let brace = self.scopes[tokens.partition_point(|token| token.range.start < caret)];
        at(tokens, brace.wrapping_sub(1)) == "default" && at(tokens, brace.wrapping_sub(2)) == "export"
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
