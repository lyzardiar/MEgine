use super::{Edit, StripError, enum_number, error_at};
use crate::{MAX_SCRIPT_LIST_LEN, ScriptComponentType, ScriptFieldType};
use crate::callback::Hook;
use crate::schema::is_valid_script_field_name;
use std::{collections::{HashMap, HashSet}, ops::Range};
use tree_sitter::{Node, Parser};

pub(super) fn lower(source: &str) -> Result<(Option<String>, Vec<Edit>), StripError> {
    if !source.contains("@mengine/sdk") || source.match_indices('@').nth(1).is_none() { return Ok((None, Vec::new())); }
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
        .map_err(|_| error_at(source, 0, "TypeScript component grammar"))?;
    let Some(tree) = parser.parse(source, None) else { return Ok((None, Vec::new())); };
    let root = tree.root_node();
    let imports = imports(root, source);
    let mut pass = Lower { source, imports, edits: Vec::new() };
    for export in named(root).into_iter().filter(|node| node.kind() == "export_statement" && has(*node, "default")) {
        let Some(class) = export.child_by_field_name("declaration").or_else(|| export.child_by_field_name("value"))
            .filter(|node| matches!(node.kind(), "class" | "class_declaration")) else { continue; };
        pass.component(root, export, class)?;
    }
    if pass.edits.is_empty() { return Ok((None, pass.edits)); }
    let mut masked = source.to_owned();
    for edit in pass.edits.iter().filter(|edit| edit.replacement.is_none()) {
        // Keep both the byte offsets used by the lexer and its UTF-16 diagnostics.
        let padding: String = source[edit.range.clone()].chars().map(|ch| match ch {
            '\r' => "\r", '\n' => "\n", '\u{2028}' => "\u{2028}", '\u{2029}' => "\u{2029}",
            ch => match ch.len_utf8() { 1 => " ", 2 => "\u{a0}", 3 => "\u{2000}", _ => "\u{a0}\u{a0}" },
        }).collect();
        masked.replace_range(edit.range.clone(), &padding);
    }
    Ok((Some(masked), pass.edits))
}

#[derive(Clone, Copy)]
struct Import<'a> { sdk: Option<&'a str>, value: bool }

fn imports<'a>(root: Node<'_>, source: &'a str) -> HashMap<&'a str, Import<'a>> {
    let mut imports = HashMap::new();
    for statement in named(root).into_iter().filter(|node| node.kind() == "import_statement") {
        let Some(module) = statement.child_by_field_name("source") else { continue; };
        let Some(clause) = child(statement, "import_clause") else { continue; };
        let sdk = matches!(text(source, module), "'@mengine/sdk'" | "\"@mengine/sdk\"");
        let value = !has(statement, "type") && !has(statement, "typeof");
        for item in named(clause) {
            match item.kind() {
                "identifier" => { imports.insert(text(source, item), Import { sdk: None, value }); }
                "named_imports" => {
                    for specifier in named(item) {
                        let Some(name) = specifier.child_by_field_name("name") else { continue; };
                        let local = specifier.child_by_field_name("alias").unwrap_or(name);
                        let imported = text(source, name);
                        let value = value && !has(specifier, "type") && !has(specifier, "typeof");
                        imports.insert(text(source, local), Import { sdk: sdk.then_some(imported.trim_matches(['\'', '"'])), value });
                    }
                }
                _ => {}
            }
        }
    }
    imports
}

struct Lower<'a> {
    source: &'a str,
    imports: HashMap<&'a str, Import<'a>>,
    edits: Vec<Edit>,
}

impl<'a> Lower<'a> {
    fn text(&self, node: Node<'_>) -> &'a str { text(self.source, node) }
    fn sdk_value(&self, node: Node<'_>, name: &str) -> bool {
        node.kind() == "identifier" && self.imports.get(self.text(node)).is_some_and(|import| import.value && import.sdk == Some(name))
    }
    fn error(&self, node: Node<'_>, feature: &'static str) -> StripError { error_at(self.source, node.start_byte(), feature) }
    fn erase(&mut self, node: Node<'_>) { self.edits.push(Edit { range: node.byte_range(), replacement: None }); }
    fn insert(&mut self, at: usize, text: String) { self.edits.push(Edit { range: at..at, replacement: Some(text) }); }

    fn decorator<'tree>(&self, node: Node<'tree>, name: &str) -> Option<Vec<Node<'tree>>> {
        let expression = named(node).into_iter().next()?;
        if self.sdk_value(expression, name) { return Some(Vec::new()); }
        if expression.kind() != "call_expression" || expression.child_by_field_name("type_arguments").is_some()
            || !self.sdk_value(expression.child_by_field_name("function")?, name) { return None; }
        Some(named(expression.child_by_field_name("arguments")?))
    }

    fn component(&mut self, root: Node<'_>, export: Node<'_>, class: Node<'_>) -> Result<(), StripError> {
        let mut decorators = named(export).into_iter().chain(named(class))
            .filter(|node| node.kind() == "decorator" && self.decorator(*node, "component").is_some());
        let Some(decorator) = decorators.next() else { return Ok(()); };
        if let Some(duplicate) = decorators.next() { return Err(self.error(duplicate, "duplicate component decorator")); }
        if !self.decorator(decorator, "component").unwrap().is_empty() { return Err(self.error(decorator, "component decorator arguments")); }
        let extends = child(class, "class_heritage").and_then(|heritage| child(heritage, "extends_clause"));
        let base = extends.and_then(|clause| clause.child_by_field_name("value"));
        if !base.is_some_and(|base| self.sdk_value(base, "Behaviour")) { return Err(self.error(decorator, "component must extend SDK Behaviour")); }
        let Some(body) = class.child_by_field_name("body") else { return Err(self.error(decorator, "component class body")); };
        self.erase(decorator);

        let members = named(body);
        let mut bindings = None;
        let aliases = type_aliases(root, self.source);
        let mut metadata = String::from(" static [\"__mengine_component\"] = true; static fields = {");
        for &member in &members {
            let name = self.member_name(member);
            if has(member, "static") && name.is_some_and(|name| name == "fields" || name.starts_with("__mengine_")) {
                return Err(self.error(member, "reserved component metadata"));
            }
            if member.kind() == "decorator" && self.decorator(member, "serializeField").is_some() {
                return Err(self.error(member, "serializeField requires an instance field"));
            }
            if member.kind() != "public_field_definition" { continue; }
            if !has(member, "static") && name.is_some_and(lifecycle) {
                return Err(self.error(member, "component lifecycle must be a method"));
            }
            let mut decorators = named(member).into_iter()
                .filter(|node| node.kind() == "decorator" && self.decorator(*node, "serializeField").is_some());
            let Some(decorator) = decorators.next() else { continue; };
            if let Some(duplicate) = decorators.next() { return Err(self.error(duplicate, "duplicate serializeField decorator")); }
            let (name, field) = self.field(root, member, decorator, &mut bindings, &aliases)?;
            if members.iter().any(|&other| other != member && !has(other, "static") && self.member_name(other) == Some(name)) {
                return Err(self.error(decorator, "duplicate serialized field"));
            }
            self.erase(decorator);
            metadata.push_str(&format!("\"{name}\":{field},"));
        }
        metadata.push_str("}; ");
        self.insert(body.start_byte() + 1, metadata);
        self.component_calls(root, &members, &mut bindings)
    }

    fn field(&self, root: Node<'_>, member: Node<'_>, decorator: Node<'_>, bindings: &mut Option<LocalBindings<'a>>, aliases: &TypeAliases<'a, '_>) -> Result<(&'a str, String), StripError> {
        let bad_name = || self.error(decorator, "invalid serialized field name");
        let name = member.child_by_field_name("name").filter(|node| node.kind() == "property_identifier").ok_or_else(bad_name)?;
        let name = self.text(name);
        if !is_valid_script_field_name(name) || name.starts_with("__mengine_") || reserved(name) { return Err(bad_name()); }
        if ["static", "declare", "abstract", "accessor"].into_iter().any(|kind| has(member, kind)) {
            return Err(self.error(decorator, "serializeField requires an instance field"));
        }
        let args = self.decorator(decorator, "serializeField").unwrap();
        let annotation = member.child_by_field_name("type").and_then(|node| named(node).into_iter().next());
        let value = member.child_by_field_name("value");
        if let Some((target, component)) = annotation.and_then(|node| self.component_annotation(node, aliases)) {
            let bindings = bindings.get_or_insert_with(|| local_bindings(root, self.source));
            if local_class_binding(bindings, self.text(target), target.start_byte()).is_some() {
                return Err(self.error(target, "unsupported serialized field type"));
            }
            if !args.is_empty() { return Err(self.error(decorator, "component field requires inferred serializeField type")); }
            if let Some(value) = value && value.kind() != "null" { return Err(self.error(value, "component field requires a null default")); }
            let component = component.as_str();
            return Ok((name, format!("{{type:\"entity\",componentType:\"{component}\",default:null}}")));
        }
        let annotated_kind = annotation.and_then(|node| self.field_type(node, aliases));
        let mut data_schema = String::new();
        let kind = match args.as_slice() {
            [] => if annotation.is_some() { annotated_kind }
                else { value.and_then(|value| self.infer_type(value)) },
            [kind] => quoted(self.text(*kind)).and_then(ScriptFieldType::parse).map(ScriptFieldType::as_str),
            [kind, schema] if quoted(self.text(*kind)) == Some("asset") => {
                if annotated_kind.is_some_and(|kind| kind.ends_with("[]")) { return Err(self.error(decorator, "dataSchema requires a scalar asset field")); }
                let schema_name = quoted(self.text(*schema)).filter(|name| me_asset::project_data::typed::valid_name(name))
                    .ok_or_else(|| self.error(*schema, "invalid dataSchema name"))?;
                data_schema = format!(",dataSchema:\"{schema_name}\"");
                Some("asset")
            }
            [_, _] => return Err(self.error(decorator, "dataSchema requires an asset field")),
            _ => return Err(self.error(decorator, "invalid dataSchema name")),
        }.ok_or_else(|| self.error(decorator, "unsupported serialized field type"))?;
        if let Some(annotation) = annotation {
            let kind_is_list = kind.ends_with("[]");
            let annotation_is_list = resolve_type(annotation, aliases, self.source).and_then(|node| array_element(node, self.source)).is_some();
            if kind_is_list != annotation_is_list || kind_is_list && annotated_kind != Some(kind) && !(kind == "i32[]" && annotated_kind == Some("f32[]")) {
                return Err(self.error(annotation, "unsupported serialized field type"));
            }
        }
        let default = if let Some(value) = value {
            let default = self.default_value(kind, value).ok_or_else(|| self.error(value, if data_schema.is_empty() { "invalid serialized field default" } else { "invalid dataSchema default" }))?;
            format!(",default:{default}")
        } else { String::new() };
        Ok((name, format!("{{type:\"{kind}\"{data_schema}{default}}}")))
    }

    fn component_annotation<'tree>(&self, node: Node<'tree>, aliases: &TypeAliases<'a, 'tree>) -> Option<(Node<'tree>, ScriptComponentType)> {
        let node = resolve_type(node, aliases, self.source)?;
        let target = if node.kind() == "union_type" { resolve_type(self.non_null_type(node)?, aliases, self.source)? } else { node };
        if target.kind() != "type_identifier" { return None; }
        let component = ScriptComponentType::parse(self.imports.get(self.text(target))?.sdk?)?;
        Some((target, component))
    }

    fn non_null_type<'tree>(&self, node: Node<'tree>) -> Option<Node<'tree>> {
        let [first, second] = named(node)[..] else { return None; };
        if self.text(first) == "null" { Some(second) } else if self.text(second) == "null" { Some(first) } else { None }
    }

    fn field_type<'tree>(&self, node: Node<'tree>, aliases: &TypeAliases<'a, 'tree>) -> Option<&'static str> {
        let node = resolve_type(node, aliases, self.source)?;
        if let Some(element) = array_element(node, self.source) {
            let element = self.scalar_type(element, aliases)?;
            return ScriptFieldType::parse(element)?.list_type().map(ScriptFieldType::as_str);
        }
        self.scalar_type(node, aliases)
    }

    fn scalar_type<'tree>(&self, node: Node<'tree>, aliases: &TypeAliases<'a, 'tree>) -> Option<&'static str> {
        let node = resolve_type(node, aliases, self.source)?;
        let nullable = node.kind() == "union_type";
        let node = if nullable { resolve_type(self.non_null_type(node)?, aliases, self.source)? } else { node };
        let kind = self.scalar_kind(node, aliases)?;
        (!nullable || matches!(kind, "entity" | "asset")).then_some(kind)
    }

    fn scalar_kind<'tree>(&self, node: Node<'tree>, aliases: &TypeAliases<'a, 'tree>) -> Option<&'static str> {
        match node.kind() {
            "predefined_type" => match self.text(node) { "number" => Some("f32"), "boolean" => Some("bool"), "string" => Some("string"), _ => None },
            "type_identifier" => match self.imports.get(self.text(node)).and_then(|import| import.sdk)? {
                "ScriptVec2" => Some("vec2"), "ScriptVec3" => Some("vec3"), "ScriptRgba" => Some("color"),
                "EntityId" | "Entity" | "ScriptEntityRef" => Some("entity"), "ScriptAssetRef" => Some("asset"), _ => None,
            },
            "tuple_type" => {
                let items = named(node);
                if items.iter().any(|&item| resolve_type(item, aliases, self.source).is_none_or(|item| item.kind() != "predefined_type" || self.text(item) != "number")) { return None; }
                vector_type(items.len())
            }
            _ => None,
        }
    }

    fn infer_type(&self, node: Node<'_>) -> Option<&'static str> {
        match node.kind() {
            "number" | "unary_expression" if self.number(node).is_some() => Some("f32"),
            "true" | "false" => Some("bool"),
            "string" => Some("string"),
            "array" => vector_type(named(node).len()),
            _ => None,
        }
    }

    fn number(&self, node: Node<'_>) -> Option<(String, f64)> {
        if node.kind() == "unary_expression" {
            let sign = self.text(node.child_by_field_name("operator")?);
            let literal = node.child_by_field_name("argument")?;
            if !matches!(sign, "+" | "-") || literal.kind() != "number" { return None; }
            let (source, number) = self.number(literal)?;
            return Some((format!("{sign}{source}"), if sign == "-" { -number } else { number }));
        }
        if node.kind() != "number" { return None; }
        let literal = self.text(node);
        if literal.starts_with('0') && literal.as_bytes().get(1).is_some_and(u8::is_ascii_digit) { return None; }
        enum_number(literal).filter(|number| number.is_finite()).map(|number| (literal.to_owned(), number))
    }

    fn default_value(&self, kind: &str, node: Node<'_>) -> Option<String> {
        if let Some(element) = kind.strip_suffix("[]") {
            let items = array_items(node)?;
            if items.len() > MAX_SCRIPT_LIST_LEN { return None; }
            return self.array_default(element, items);
        }
        match kind {
            "bool" if matches!(node.kind(), "true" | "false") => Some(self.text(node).to_owned()),
            "string" => self.string(node),
            "i32" => self.number(node).filter(|(_, n)| (i32::MIN as f64..=i32::MAX as f64).contains(n) && n.fract() == 0.0).map(|(s, _)| s),
            "f32" => self.number(node).filter(|(_, n)| (*n as f32).is_finite()).map(|(s, _)| s),
            "vec2" | "vec3" | "color" => {
                let items = array_items(node)?;
                if vector_type(items.len()) != Some(kind) { return None; }
                self.array_default("f32", items)
            }
            "entity" | "asset" if node.kind() == "null" => Some("null".into()),
            "entity" => self.number(node).filter(|(_, n)| (0.0..=9_007_199_254_740_991.0).contains(n) && n.fract() == 0.0).map(|(s, _)| s),
            "asset" if node.kind() == "object" => {
                let mut values = Vec::new();
                let mut keys = HashSet::new();
                for pair in named(node) {
                    if pair.kind() != "pair" { return None; }
                    let key = self.text(pair.child_by_field_name("key")?);
                    let key = quoted(key).unwrap_or(key);
                    if !matches!(key, "guid" | "path") || !keys.insert(key) { return None; }
                    let value = pair.child_by_field_name("value")?;
                    let value = if key == "guid" && value.kind() == "null" { "null".into() } else { self.string(value)? };
                    values.push(format!("{key}:{value}"));
                }
                Some(format!("{{{}}}", values.join(",")))
            }
            _ => None,
        }
    }

    fn array_default(&self, kind: &str, items: Vec<Node<'_>>) -> Option<String> {
        let items = items.into_iter().map(|item| self.default_value(kind, item)).collect::<Option<Vec<_>>>()?;
        Some(format!("[{}]", items.join(",")))
    }

    fn string(&self, node: Node<'_>) -> Option<String> {
        let source = self.text(node);
        (node.kind() == "string" && !source.contains(['\r', '\n', '\u{2028}', '\u{2029}'])).then(|| source.to_owned())
    }

    fn member_name(&self, member: Node<'_>) -> Option<&'a str> {
        let node = member.child_by_field_name("name")?;
        if node.kind() == "computed_property_name" { return quoted(self.text(child(node, "string")?)); }
        let name = self.text(node);
        Some(quoted(name).unwrap_or(name))
    }

    fn component_calls(&mut self, root: Node<'_>, members: &[Node<'_>], bindings: &mut Option<LocalBindings<'a>>) -> Result<(), StripError> {
        if !self.source.contains("getComponent") { return Ok(()); }
        let shadows = |name| members.iter().any(|&member| !has(member, "static") && self.member_name(member) == Some(name));
        let own_getter = shadows("getComponent");
        let own_object = shadows("gameObject");
        let mut stack: Vec<_> = members.iter().rev().filter(|&&member| !has(member, "static")).filter_map(|member| match member.kind() {
            "method_definition" => member.child_by_field_name("body"),
            "public_field_definition" => member.child_by_field_name("value"),
            _ => None,
        }).collect();
        while let Some(node) = stack.pop() {
            if new_this(node) { continue; }
            stack.extend(named(node).into_iter().rev());
            let Some((args, types)) = lookup_call(self.source, node, own_getter, own_object) else { continue; };
            let [target] = named(types)[..] else { return Err(self.error(types, "getComponent requires one runtime class type")); };
            let name = self.text(target);
            let bindings = bindings.get_or_insert_with(|| local_bindings(root, self.source));
            let bound = local_class_binding(bindings, name, target.start_byte());
            if target.kind() != "type_identifier" || !bound.unwrap_or_else(|| self.imports.get(name).is_some_and(|import| import.value)) {
                return Err(self.error(target, "getComponent type has no runtime class binding"));
            }
            self.insert(args.start_byte() + 1, name.to_owned());
        }
        Ok(())
    }
}

type TypeAliases<'source, 'tree> = HashMap<&'source str, Node<'tree>>;

fn type_aliases<'source, 'tree>(root: Node<'tree>, source: &'source str) -> TypeAliases<'source, 'tree> {
    named(root).into_iter().filter_map(|node| {
        let node = if node.kind() == "export_statement" { node.child_by_field_name("declaration")? } else { node };
        if node.kind() != "type_alias_declaration" || node.child_by_field_name("type_parameters").is_some() { return None; }
        Some((text(source, node.child_by_field_name("name")?), node.child_by_field_name("value")?))
    }).collect()
}

fn resolve_type<'tree>(mut node: Node<'tree>, aliases: &TypeAliases<'_, 'tree>, source: &str) -> Option<Node<'tree>> {
    let mut seen = HashSet::new();
    loop {
        node = match node.kind() {
            "parenthesized_type" | "readonly_type" => named(node).into_iter().next()?,
            "type_identifier" => match aliases.get(text(source, node)) {
                Some(&alias) if seen.insert(alias.id()) => alias,
                Some(_) => return None,
                None => return Some(node),
            },
            _ => return Some(node),
        };
    }
}

fn array_element<'tree>(node: Node<'tree>, source: &str) -> Option<Node<'tree>> {
    match node.kind() {
        "array_type" => named(node).into_iter().next(),
        "generic_type" if matches!(text(source, node.child_by_field_name("name")?), "Array" | "ReadonlyArray") => {
            let [element] = named(node.child_by_field_name("type_arguments")?)[..] else { return None; };
            Some(element)
        }
        _ => None,
    }
}

fn array_items(node: Node<'_>) -> Option<Vec<Node<'_>>> {
    if node.kind() != "array" { return None; }
    let mut cursor = node.walk();
    // Reject elisions, including a leading or extra trailing comma.
    let mut item = true;
    for child in node.children(&mut cursor).filter(|node| !matches!(node.kind(), "[" | "]" | "comment")) {
        if (child.kind() != ",") != item { return None; }
        item = !item;
    }
    Some(named(node))
}

fn lookup_call<'tree>(source: &str, node: Node<'tree>, own_getter: bool, own_object: bool) -> Option<(Node<'tree>, Node<'tree>)> {
    if node.kind() != "call_expression" { return None; }
    let function = node.child_by_field_name("function")?;
    if function.kind() != "member_expression" || text(source, function.child_by_field_name("property")?) != "getComponent" { return None; }
    let receiver = function.child_by_field_name("object")?;
    let is_entity = receiver.kind() == "member_expression"
        && receiver.child_by_field_name("object").is_some_and(|node| node.kind() == "this")
        && receiver.child_by_field_name("property").is_some_and(|node| text(source, node) == "gameObject");
    if !((receiver.kind() == "this" && !own_getter) || (is_entity && !own_object)) { return None; }
    let args = node.child_by_field_name("arguments").filter(|node| node.kind() == "arguments" && named(*node).is_empty())?;
    Some((args, node.child_by_field_name("type_arguments")?))
}

type LocalBindings<'a> = HashMap<&'a str, Vec<(Range<usize>, bool)>>;

fn local_class_binding(bindings: &LocalBindings<'_>, name: &str, offset: usize) -> Option<bool> {
    bindings.get(name).and_then(|entries| entries.iter().filter(|(range, _)| range.contains(&offset))
        .min_by_key(|(range, class)| (range.len(), *class))).map(|(_, class)| *class)
}

fn local_bindings<'a>(root: Node<'_>, source: &'a str) -> LocalBindings<'a> {
    let mut out = HashMap::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        stack.extend(named(node));
        let start = node.parent().unwrap_or(root);
        let (pattern, scope, is_class) = match node.kind() {
            "class_declaration" | "abstract_class_declaration" | "class" => {
                let scope = if node.kind() == "class" && start.kind() != "export_statement" { node } else { lexical_scope(start) };
                (node.child_by_field_name("name"), scope, start.kind() != "ambient_declaration")
            }
            "function_expression" | "generator_function" => (node.child_by_field_name("name"), node, false),
            "function_declaration" | "generator_function_declaration" | "interface_declaration" | "type_alias_declaration"
            | "enum_declaration" | "function_signature" => (node.child_by_field_name("name"), lexical_scope(start), false),
            "variable_declarator" => {
                let scope = if start.kind() == "variable_declaration" { function_scope(start) } else { lexical_scope(start) };
                (node.child_by_field_name("name"), scope, false)
            }
            "required_parameter" | "optional_parameter" if start.kind() == "formal_parameters" => {
                (node.child_by_field_name("pattern").or_else(|| node.child_by_field_name("name")), start.parent().unwrap_or(start), false)
            }
            "type_parameter" => (node.child_by_field_name("name"), start.parent().unwrap_or(start), false),
            "arrow_function" => (node.child_by_field_name("parameter"), node, false),
            "catch_clause" => (node.child_by_field_name("parameter"), node, false),
            "for_in_statement" if node.child_by_field_name("kind").is_some() => {
                let scope = if has(node, "var") { function_scope(start) } else { node };
                (node.child_by_field_name("left"), scope, false)
            }
            _ => continue,
        };
        if let Some(pattern) = pattern { add_pattern(&mut out, source, pattern, scope, is_class); }
    }
    out
}

fn add_pattern<'a>(out: &mut LocalBindings<'a>, source: &'a str, pattern: Node<'_>, scope: Node<'_>, is_class: bool) {
    let mut pending = vec![pattern];
    while let Some(part) = pending.pop() {
        match part.kind() {
            "identifier" | "type_identifier" | "shorthand_property_identifier_pattern" => {
                out.entry(text(source, part)).or_default().push((scope.byte_range(), is_class));
            }
            "array_pattern" | "object_pattern" | "rest_pattern" => pending.extend(named(part)),
            "assignment_pattern" | "object_assignment_pattern" => pending.extend(part.child_by_field_name("left")),
            "pair_pattern" => pending.extend(part.child_by_field_name("value")),
            _ => {}
        }
    }
}

fn lexical_scope(mut node: Node<'_>) -> Node<'_> {
    while !matches!(node.kind(), "program" | "statement_block" | "switch_body" | "for_statement" | "for_in_statement") {
        let Some(parent) = node.parent() else { break; };
        node = parent;
    }
    node
}

fn function_scope(mut node: Node<'_>) -> Node<'_> {
    while node.kind() != "program" && node.kind() != "arrow_function" && !new_this(node) {
        let Some(parent) = node.parent() else { break; };
        node = parent;
    }
    node
}

fn new_this(node: Node<'_>) -> bool {
    matches!(node.kind(), "function_expression" | "function_declaration" | "generator_function" | "generator_function_declaration"
        | "method_definition" | "class" | "class_declaration" | "abstract_class_declaration")
}

fn named(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).filter(|node| node.kind() != "comment").collect()
}

fn child<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).find(|node| node.kind() == kind)
}

fn has(node: Node<'_>, kind: &str) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor).any(|node| node.kind() == kind)
}

fn text<'a>(source: &'a str, node: Node<'_>) -> &'a str { &source[node.byte_range()] }

fn quoted(text: &str) -> Option<&str> { text.strip_prefix('"').and_then(|text| text.strip_suffix('"')).or_else(|| text.strip_prefix('\'').and_then(|text| text.strip_suffix('\''))) }

fn reserved(name: &str) -> bool {
    matches!(name, "entity" | "gameObject" | "transform" | "ctx" | "slotId" | "getComponent" | "getComponents" | "fields" | "reloadState" | "constructor" | "__proto__") || lifecycle(name)
}

fn vector_type(length: usize) -> Option<&'static str> {
    match length { 2 => Some("vec2"), 3 => Some("vec3"), 4 => Some("color"), _ => None }
}

fn lifecycle(name: &str) -> bool {
    matches!(name, "onHotReload" | "onBeforeHotReload") || Hook::ALL.into_iter().any(|hook| hook.name() == name)
}
