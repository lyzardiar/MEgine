//! Lightweight, editor-only language assistance. Offsets use UTF-8 bytes.
mod lex;
mod sdk;
mod symbols;

use self::{lex::{Kind, Lexeme}, sdk::{Member, Sdk}, symbols::{Symbol, Symbols}};
use std::{collections::HashSet, ops::Range};

const MAX_ITEMS: usize = 24;
const JS: &str = "async await break case catch class const continue debugger default delete do else export extends false finally for from function get if import in instanceof let new null of return set static super switch this throw true try typeof undefined var void while yield";
const TS: &str = "abstract any as asserts boolean declare enum implements infer interface is keyof namespace never number override private protected public readonly satisfies string symbol type unknown";
const RUST: &str = "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while";
const WGSL: &str = "alias break case const const_assert continue continuing default diagnostic discard else enable false fn for if let loop override requires return struct switch true var while";
const RON: &str = "false None Some true";

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub label: String,
    pub detail: String,
    pub insert: String,
    pub range: Range<usize>,
    pub cursor: usize,
    pub model: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token { Keyword, Comment, String, Number, Function, Type }

fn keywords(ext: &str) -> impl Iterator<Item = &'static str> {
    let (common, extra) = match ext {
        "js" | "mjs" => (JS, ""),
        "ts" => (JS, TS),
        "rs" => (RUST, ""),
        "wgsl" => (WGSL, ""),
        "json" => ("false null true", ""),
        "ron" => (RON, ""),
        _ => ("", ""),
    };
    common.split_whitespace().chain(extra.split_whitespace())
}

pub(super) fn script(ext: &str) -> bool { matches!(ext, "js" | "mjs" | "ts") }

pub(crate) fn highlight(line: &str, ext: &str) -> Vec<(Range<usize>, Token)> {
    if keywords(ext).next().is_none() { return Vec::new(); }
    let words: HashSet<_> = keywords(ext).collect();
    let tokens = lex::scan(line, ext);
    tokens.iter().enumerate().filter_map(|(i, word)| {
        let previous = at(&tokens, i.wrapping_sub(1));
        let next = at(&tokens, i + 1);
        let token = match word.kind {
            Kind::Comment => Token::Comment,
            Kind::String => Token::String,
            Kind::Number => Token::Number,
            Kind::Word if words.contains(word.text) => Token::Keyword,
            Kind::Word if !matches!(ext, "json" | "ron") && (matches!(previous, "fn" | "function") || next == "(") => Token::Function,
            Kind::Word if !matches!(ext, "json" | "ron") && (matches!(previous, "as" | "class" | "enum" | "interface" | "struct" | "trait" | "type")
                || word.text.chars().next().is_some_and(char::is_uppercase)) => Token::Type,
            _ => return None,
        };
        Some((word.range.clone(), token))
    }).collect()
}

fn at<'a>(tokens: &[Lexeme<'a>], i: usize) -> &'a str { tokens.get(i).map_or("", |token| token.text) }

fn word_at(tokens: &[Lexeme<'_>], caret: usize) -> Option<usize> {
    let next = tokens.partition_point(|token| token.range.start < caret);
    if let Some(i) = next.checked_sub(1).filter(|&i| tokens[i].kind == Kind::Word && caret <= tokens[i].range.end) { return Some(i); }
    tokens.get(next).filter(|token| token.kind == Kind::Word && token.range.start == caret).map(|_| next)
}

fn receiver<'a>(tokens: &[Lexeme<'a>], word: usize) -> Option<Vec<&'a str>> {
    if at(tokens, word.wrapping_sub(1)) != "." { return None; }
    let mut dot = word - 1;
    let mut path = Vec::new();
    loop {
        let Some(i) = dot.checked_sub(if at(tokens, dot.wrapping_sub(1)) == "?" { 2 } else { 1 }) else { break; };
        if tokens[i].kind != Kind::Word { break; }
        path.push(tokens[i].text);
        if at(tokens, i.wrapping_sub(1)) != "." { break; }
        dot = i - 1;
    }
    path.reverse();
    Some(path)
}

struct Matches<'a> {
    prefix: &'a str,
    folded: String,
    range: Range<usize>,
    explicit: bool,
    items: Vec<(u8, Item)>,
}

impl Matches<'_> {
    fn add(&mut self, label: &str, detail: &str, insert: String, cursor: usize, rank: u8) {
        let score = if label.starts_with(self.prefix) { 0 }
            else if label.to_lowercase().starts_with(&self.folded) { 25 }
            else if self.explicit && label.to_lowercase().contains(&self.folded) { 50 }
            else { return; };
        self.items.push((rank + score, Item { label: label.to_owned(), detail: detail.to_owned(), insert, range: self.range.clone(), cursor, model: false }));
    }

    fn word(&mut self, label: &str, detail: &str, rank: u8) { self.add(label, detail, label.to_owned(), label.len(), rank); }

    fn member(&mut self, member: &Member, existing_call: bool) {
        if let Some(args) = &member.call && !existing_call {
            let cursor = member.label.len() + if args.is_empty() { 2 } else { 1 };
            let generic_without_args = args.is_empty() && member.detail[member.label.len()..].starts_with('<');
            self.add(&member.label, &member.detail, format!("{}()", member.label), cursor, u8::from(generic_without_args));
        } else { self.word(&member.label, &member.detail, 0); }
    }

    fn snippet(&mut self, label: &str, detail: &str, before: &str, after: &str, indent: &str, rank: u8) {
        let insert = format!("{before}\n{indent}  \n{indent}{after}");
        self.add(label, detail, insert, before.len() + indent.len() + 3, rank);
    }

    fn finish(mut self) -> Vec<Item> {
        self.items.sort_by(|(left, a), (right, b)| left.cmp(right).then(a.label.len().cmp(&b.label.len())).then(a.label.cmp(&b.label)));
        let mut seen = HashSet::new();
        self.items.into_iter().filter_map(|(_, item)| seen.insert(item.label.clone()).then_some(item)).take(MAX_ITEMS).collect()
    }
}

pub(crate) fn complete(text: &str, caret: usize, ext: &str, explicit: bool) -> Vec<Item> {
    let Some(before) = text.get(..caret) else { return Vec::new(); };
    if keywords(ext).next().is_none() || !explicit && !before.chars().next_back().is_some_and(|c| c == '.' || lex::word_continue(c)) {
        return Vec::new();
    }
    let mut tokens = lex::scan(text, ext);
    let next = tokens.partition_point(|token| token.range.start < caret);
    if next.checked_sub(1).is_some_and(|i| {
        let token = &tokens[i];
        matches!(token.kind, Kind::Comment | Kind::String | Kind::Number)
            && (caret < token.range.end || (!token.closed || token.kind == Kind::Number) && caret == token.range.end)
    }) { return Vec::new(); }
    tokens.retain(|token| token.kind != Kind::Comment);
    let word = word_at(&tokens, caret);
    let range = word.map_or(caret..caret, |i| tokens[i].range.clone());
    let prefix = &text[range.start..caret];
    let mut results = Matches { prefix, folded: prefix.to_lowercase(), range, explicit, items: Vec::new() };
    let word = word.unwrap_or_else(|| tokens.partition_point(|token| token.range.start < caret));
    let symbols = Symbols::scan(&tokens);
    if let Some(path) = receiver(&tokens, word) {
        let suffix = text[results.range.end..].trim_start();
        let existing_call = suffix.starts_with('(') || ext == "ts" && sdk::after_type_arguments(suffix).is_some_and(|tail| tail.trim_start().starts_with('('));
        if script(ext) { script_members(&mut results, &path, &tokens, &symbols, caret, existing_call); }
        for (_, name) in local_members(&path, &tokens, &symbols, caret) { results.word(name, "Local member", 1); }
    } else {
        for symbol in symbols.visible(&tokens, caret).filter(|s| s.index != word) {
            results.word(tokens[symbol.index].text, symbol.detail, 1);
        }
        if script(ext) { script_words(&mut results, text, &tokens, &symbols, caret, word, ext); }
        for name in keywords(ext) { results.word(name, "Keyword", 12); }
    }
    results.finish()
}

fn script_members(results: &mut Matches<'_>, path: &[&str], tokens: &[Lexeme<'_>], symbols: &Symbols, caret: usize, existing_call: bool) {
    let sdk = Sdk::current();
    let local = |name: &str| {
        if let Some(symbol) = symbols.find(tokens, name, caret) {
            Some(declared_type(sdk, tokens, symbols, symbol).unwrap_or_default())
        } else { script_root(tokens, symbols, caret, name).map(str::to_owned) }
    };
    let field = match path {
        ["this", name, ..] => symbols.this_field(tokens, caret, name).and_then(|field| declared_type(sdk, tokens, symbols, &field)),
        _ => None,
    };
    let section = if field.as_deref() == Some("PrefabPool") { sdk.namespace(&path[1..], |_| field) } else { sdk.namespace(path, local) };
    if let Some(section) = section {
        for member in sdk.members(&section) { results.member(member, existing_call); }
    }
    let standard = match path {
        ["Array"] => "from of isArray",
        ["console"] => "log info warn error debug assert",
        ["JSON"] => "parse stringify",
        ["Math"] => "abs acos asin atan atan2 ceil cos floor hypot max min pow random round sign sin sqrt tan trunc",
        ["Number"] => "isFinite isInteger isNaN isSafeInteger parseFloat parseInt",
        ["Object"] => "assign create entries freeze fromEntries hasOwn keys values",
        ["String"] => "fromCharCode fromCodePoint raw",
        _ => "",
    };
    for name in standard.split_whitespace() {
        if existing_call { results.word(name, "JavaScript method", 9); }
        else { results.add(name, "JavaScript method", format!("{name}()"), name.len() + if name == "random" { 2 } else { 1 }, 9); }
    }
}

fn script_root<'a>(tokens: &[Lexeme<'a>], symbols: &Symbols, caret: usize, name: &str) -> Option<&'a str> {
    if name == "ctx" { return Some("ScriptContext"); }
    if name != "this" { return None; }
    let base = symbols.this_class_base(tokens, caret)?;
    let symbol = symbols.find(tokens, tokens[base].text, tokens[base].range.start)?;
    let class = sdk_import(tokens, symbol, false)?;
    matches!(class, "Behaviour" | "Component").then_some(class)
}

fn sdk_import<'a>(tokens: &[Lexeme<'a>], symbol: &Symbol, allow_type: bool) -> Option<&'a str> {
    if symbol.detail != "Import" { return None; }
    let index = symbol.index;
    let imported = if at(tokens, index.wrapping_sub(1)) == "as" { index.checked_sub(2)? } else { index };
    let previous = at(tokens, imported.wrapping_sub(1));
    if !matches!(previous, "{" | "," | "type") || previous == "type" && !allow_type { return None; }
    let statement = (0..imported).rev().take_while(|&i| at(tokens, i) != ";").find(|&i| at(tokens, i) == "import")?;
    if !allow_type && at(tokens, statement + 1) == "type" { return None; }
    let from = (index + 1..tokens.len()).take_while(|&i| at(tokens, i) != ";")
        .find(|&i| at(tokens, i) == "from" && tokens.get(i + 1).is_some_and(|token| token.kind == Kind::String))?;
    matches!(at(tokens, from + 1), "'@mengine/sdk'" | "\"@mengine/sdk\"").then_some(tokens[imported].text)
}

fn explicit_or_hook_type(sdk: &Sdk, tokens: &[Lexeme<'_>], symbols: &Symbols, symbol: &Symbol) -> Option<String> {
    let index = symbol.index;
    let next = index + if matches!(at(tokens, index + 1), "?" | "!") { 2 } else { 1 };
    let caret = tokens[index].range.start;
    if at(tokens, next) == ":" {
        let name = at(tokens, next + 1);
        if let Some(binding) = symbols.find(tokens, name, caret) {
            if sdk_import(tokens, binding, true) == Some("PrefabPool") { return Some("PrefabPool".to_owned()); }
            if name == "PrefabPool" { return None; }
        }
        return Some(name.to_owned());
    }
    if let Some((callback, position)) = symbol.callback {
        let name = at(tokens, callback);
        if position == 0 || position == 1 && matches!(name, "onEvent" | "onTimer") && (symbols.behaviour_member(tokens, callback)
            || script_root(tokens, symbols, tokens[symbol.scope].range.end, "this") == Some("Behaviour")) {
            if let Some(ty) = sdk.members("BehaviourModule").find(|m| m.label == name).and_then(|m| m.call.as_deref())
                .and_then(|args| args.split(',').nth(position)).and_then(|arg| arg.split_once(':')).map(|(_, ty)| ty.trim()) {
                return Some(ty.to_owned());
            }
        }
    }
    None
}

fn declared_type(sdk: &Sdk, tokens: &[Lexeme<'_>], symbols: &Symbols, symbol: &Symbol) -> Option<String> {
    if let Some(ty) = explicit_or_hook_type(sdk, tokens, symbols, symbol) { return Some(ty); }
    let index = symbol.index;
    let next = index + if matches!(at(tokens, index + 1), "?" | "!") { 2 } else { 1 };
    let caret = tokens[index].range.start;
    if at(tokens, next) != "=" { return None; }
    if at(tokens, next + 1) == "new" {
        let name = at(tokens, next + 2);
        let binding = symbols.find(tokens, name, caret)?;
        return (at(tokens, next + 3) == "(" && sdk_import(tokens, binding, false) == Some("PrefabPool")).then(|| "PrefabPool".to_owned());
    }
    let mut chain = vec![at(tokens, next + 1)];
    let mut end = next + 2;
    while at(tokens, end) == "." && tokens.get(end + 1).is_some_and(|token| token.kind == Kind::Word) {
        chain.push(at(tokens, end + 1));
        end += 2;
    }
    if at(tokens, end) == "(" {
        let (method, receiver) = chain.split_last()?;
        let root = |name: &str| {
            if let Some(binding) = symbols.find(tokens, name, caret) {
                Some(explicit_or_hook_type(sdk, tokens, symbols, binding).unwrap_or_default())
            } else { script_root(tokens, symbols, caret, name).map(str::to_owned) }
        };
        let section = sdk.namespace(receiver, root)?;
        if section != "ScriptAssetReader" { return None; }
        let end = symbols.pair_end(end)?;
        if matches!(at(tokens, end + 1), "." | "?" | "[" | "(") { return None; }
        return sdk.members(&section).find(|m| m.label == *method)?.return_type().map(str::to_owned);
    }
    sdk.namespace(&chain, |name| script_root(tokens, symbols, caret, name).map(str::to_owned))
}

fn script_words(results: &mut Matches<'_>, text: &str, tokens: &[Lexeme<'_>], symbols: &Symbols, caret: usize, index: usize, ext: &str) {
    let sdk = Sdk::current();
    for member in &sdk.globals { results.word(&member.label, &member.detail, 3); }
    let previous = at(tokens, index.wrapping_sub(1));
    if let Some(constructor) = sdk.constructor("PrefabPool") {
        let detail = format!("PrefabPool{}", &constructor.detail["constructor".len()..]);
        if previous == "new" {
            for symbol in symbols.visible(tokens, caret).filter(|symbol| sdk_import(tokens, symbol, false) == Some("PrefabPool")) {
                let name = tokens[symbol.index].text;
                if symbols.find(tokens, name, caret).is_some_and(|binding| binding.index == symbol.index) {
                    if text[results.range.end..].trim_start().starts_with('(') { results.word(name, &detail, 0); }
                    else { results.add(name, &detail, format!("{name}()"), name.len() + 1, 0); }
                }
            }
        } else if previous != "as" && symbols.declarations.iter().any(|symbol| symbol.index == index && sdk_import(tokens, symbol, true).is_some()) {
            results.word("PrefabPool", &detail, 0);
        }
    }
    let type_context = matches!(previous, ":" | "as" | "satisfies" | "extends" | "implements");
    if ext == "ts" && (type_context || results.prefix.chars().next().is_some_and(char::is_uppercase)) {
        for name in &sdk.types {
            if name != "PrefabPool" || type_context { results.word(name, "MEngine SDK type", 4); }
        }
    }
    let before = &text[..caret];
    let after = text[results.range.end..].trim_start();
    let line = before.rsplit(['\n', '\r']).next().unwrap_or(before);
    let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
    let object_hook = matches!(previous, "{" | ",") && symbols.inside_behaviour(tokens, caret);
    let class_hook = matches!(previous, "{" | "}" | ";") && symbols.inside_class(tokens, caret)
        && script_root(tokens, symbols, caret, "this") == Some("Behaviour");
    if object_hook || class_hook {
        for member in sdk.members("BehaviourModule").filter(|m| object_hook || matches!(m.label.as_str(), "onEvent" | "onTimer")) {
            if let Some(args) = &member.call && !after.starts_with('(') {
                let params = args.split(", ").filter_map(|arg| arg.split_once(':').map(|(name, _)| name.trim_end_matches('?'))).collect::<Vec<_>>().join(", ");
                let tail = if class_hook { "}" } else { "}," };
                results.snippet(&member.label, &member.detail, &format!("{}({params}) {{", member.label), tail, indent, 0);
            } else { results.word(&member.label, &member.detail, 5); }
        }
    }
    if line.trim_start() == results.prefix && !after.starts_with('(') {
        for (label, detail, head, tail) in [
            ("behaviour", "MEngine behaviour", "export default {", "};"),
            ("forof", "For-of loop", "for (const item of items) {", "}"),
            ("function", "Function declaration", "function name() {", "}"),
            ("trycatch", "Try/catch block", "try {", "} catch (error) {\n}"),
        ] { results.snippet(label, detail, head, tail, indent, 8); }
    }
}

fn local_members<'a>(path: &[&str], tokens: &'a [Lexeme<'a>], symbols: &'a Symbols, caret: usize) -> impl Iterator<Item = (usize, &'a str)> {
    let fields = matches!(path, ["this"]).then(|| symbols.instance_fields(tokens, caret));
    let object = match path {
        [name] => symbols.find(tokens, name, caret).map(|symbol| symbols.object_members(tokens, symbol.index)),
        _ => None,
    };
    fields.into_iter().flatten().chain(object.into_iter().flatten())
}

pub(super) fn identifier(text: &str, caret: usize, ext: &str) -> Option<String> {
    let tokens = lex::scan(text, ext);
    Some(tokens[word_at(&tokens, caret)?].text.to_owned())
}

pub(crate) fn definition(text: &str, caret: usize) -> Option<usize> {
    if !text.is_char_boundary(caret) { return None; }
    let mut tokens = lex::scan(text, "");
    tokens.retain(|token| token.kind != Kind::Comment);
    let index = word_at(&tokens, caret)?;
    let name = tokens[index].text;
    let symbols = Symbols::scan(&tokens);
    let target = if let Some(path) = receiver(&tokens, index) {
        local_members(&path, &tokens, &symbols, caret).find(|(_, member)| *member == name)?.0
    } else { symbols.find(&tokens, name, caret)?.index };
    (target != index).then_some(tokens[target].range.start)
}

#[cfg(test)]
mod tests;
