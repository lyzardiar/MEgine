//! Static inspection of the exported behavior object. No QuickJS evaluation or syntax VM.

use super::{RawJsSourceLoader, is_ts, read_source};
use crate::{ScriptError, ScriptFault, ScriptFaultKind, anim_events::is_reserved_animation_event_function, ts_strip};
use me_base::AssetGuid;
use std::{collections::{BTreeMap, BTreeSet, HashMap}, sync::Arc};
use tree_sitter::{Node, Parser};

pub(super) type Cache = HashMap<String, ([u8; 32], Arc<[String]>)>;

impl RawJsSourceLoader {
    pub fn event_source_path(&self, guid: Option<AssetGuid>, hint: &str) -> Result<String, ScriptError> {
        self.resolve(guid, hint).map(|(_, module)| module)
    }

    /// Returns directly discoverable synchronous instance methods of a default behavior object.
    pub fn event_methods(&self, guid: Option<AssetGuid>, hint: &str) -> Result<Arc<[String]>, ScriptError> {
        let (path, module) = self.resolve(guid, hint)?;
        let source = read_source(&path, &module)?;
        let hash = *blake3::hash(source.as_bytes()).as_bytes();
        let mut cache = self.event_methods.lock().unwrap();
        if let Some((_, methods)) = cache.get(&module).filter(|(cached, _)| *cached == hash) {
            return Ok(Arc::clone(methods));
        }
        let source = source.trim_start_matches('\u{feff}');
        let js = if is_ts(&path) {
            Some(ts_strip::strip(source, &module, "event-methods.mjs").map_err(|issue| {
                ScriptFault::new(ScriptFaultKind::TsUnsupportedSyntax { feature: issue.feature }, &module,
                    format!("{}:{} unsupported {}", issue.line, issue.col, issue.feature))
            })?.0)
        } else { None };
        let methods: Arc<[String]> = scan(js.as_deref().unwrap_or(source)).ok_or_else(|| {
            ScriptFault::new(ScriptFaultKind::SyntaxError, &module, "Cannot parse script for event method candidates")
        })?.into();
        cache.insert(module, (hash, Arc::clone(&methods)));
        Ok(methods)
    }
}

fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    (0..node.named_child_count()).filter_map(move |index| node.named_child(index))
}

fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str { &source[node.byte_range()] }

fn unwrap_parens(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(child) = children(node).find(|child| child.kind() != "comment") else { break; };
        node = child;
    }
    node
}

fn member_name<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    let node = if node.kind() == "computed_property_name" { node.named_child(0).filter(|child| child.kind() == "string")? } else { node };
    let name = text(node, source);
    if node.kind() == "string" { name.get(1..name.len().checked_sub(1)?) }
    else { matches!(node.kind(), "property_identifier" | "identifier" | "shorthand_property_identifier").then_some(name) }
}

fn valid_identifier(name: &str) -> bool {
    let start = |b: u8| b.is_ascii_alphabetic() || matches!(b, b'_' | b'$');
    name.as_bytes().split_first().is_some_and(|(&first, rest)| start(first) && rest.iter().all(|&b| start(b) || b.is_ascii_digit()))
}

fn is_sync_callable(node: Node<'_>) -> bool {
    matches!(node.kind(), "function_declaration" | "function_expression" | "arrow_function" | "method_definition")
        && (0..node.child_count()).filter_map(|index| node.child(index)).all(|child| !matches!(child.kind(), "async" | "*" | "get" | "set"))
}

fn scan(source: &str) -> Option<Vec<String>> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).ok()?;
    let parsed = parser.parse(source, None)?;
    let root = parsed.root_node();
    if root.has_error() { return None; }
    let mut bindings = HashMap::new();
    let mut export = None;
    for node in children(root) {
        let declaration = if node.kind() == "export_statement" {
            if (0..node.child_count()).filter_map(|index| node.child(index)).any(|child| child.kind() == "default") {
                export = node.child_by_field_name("value").or_else(|| node.child_by_field_name("declaration"));
            } else if node.child_by_field_name("source").is_none()
                && let Some(clause) = children(node).find(|child| child.kind() == "export_clause")
            {
                export = children(clause).find_map(|child| {
                    (text(child.child_by_field_name("alias")?, source) == "default").then(|| child.child_by_field_name("name")).flatten()
                }).or(export);
            }
            node.child_by_field_name("declaration")
        } else { Some(node) };
        let Some(node) = declaration else { continue; };
        if node.kind() == "lexical_declaration" && node.child(0).is_some_and(|child| child.kind() == "const") {
            for declarator in children(node).filter(|child| child.kind() == "variable_declarator") {
                if let Some(name) = declarator.child_by_field_name("name").filter(|name| name.kind() == "identifier")
                    && let Some(value) = declarator.child_by_field_name("value")
                {
                    bindings.insert(text(name, source), unwrap_parens(value));
                }
            }
        } else if node.kind() == "function_declaration" && let Some(name) = node.child_by_field_name("name") {
            bindings.insert(text(name, source), node);
        }
    }
    let lookup = |node| {
        let node = unwrap_parens(node);
        if node.kind() == "identifier" { bindings.get(text(node, source)).copied().unwrap_or(node) } else { node }
    };
    let Some(behavior) = export.map(lookup).filter(|node| node.kind() == "object") else { return Some(Vec::new()); };
    let mut methods = BTreeMap::new();
    let mut fields = BTreeSet::new();
    for member in children(behavior) {
        let (key, value) = match member.kind() {
            "method_definition" => (member.child_by_field_name("name"), Some(member)),
            "pair" => (member.child_by_field_name("key"), member.child_by_field_name("value").map(lookup)),
            "shorthand_property_identifier" => (Some(member), bindings.get(text(member, source)).copied()),
            _ => continue,
        };
        let Some(name) = key.and_then(|key| member_name(key, source)) else { continue; };
        if name == "fields" {
            fields.clear();
            if let Some(object) = value.filter(|node| node.kind() == "object") {
                fields.extend(children(object).filter_map(|entry| member_name(entry.child_by_field_name("key").unwrap_or(entry), source)));
            }
        } else {
            methods.insert(name, value.is_some_and(is_sync_callable));
        }
    }
    Some(methods.into_iter().filter(|(name, callable)| *callable && valid_identifier(name) && name.len() <= 64
        && !is_reserved_animation_event_function(name) && !fields.contains(name)).map(|(name, _)| name.into()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_event_methods_filter_hooks_noncallable_fields_and_async() {
        let source = r#"
            throw new Error("must never run");
            const helper = (param) => param;
            const behavior = {
                fields: { counter: { type: 'i32' } },
                counter() {}, onAwake() {}, onUpdate() {}, onCanvasClick() {}, onCanvasLinkClick() {},
                async returnsPromise() {}, *generator() {}, get computed() {},
                keep() { function nested() {} }, "quoted"(p) {}, ['literal']() {},
                callbacks: {}, alias: helper, helper, overwritten() {}, overwritten: 42,
            };
            export { behavior as default };
        "#;
        assert_eq!(scan(source).unwrap(), ["alias", "helper", "keep", "literal", "quoted"]);
        assert_eq!(scan("export default { marker() {} }").unwrap(), ["marker"]);
        assert!(scan("export default { broken( }").is_none());
    }
}
