//! Statement and lexical-scope metadata for the debug-only source transform.

use crate::{LoadedScriptModule, ScriptFault, ScriptFaultKind, SourceLocation, SourceMapV3, StackFrameMapper, loader::validate_project_path};
use std::collections::{BTreeSet, HashMap};
use tree_sitter::{Node, Parser, Tree};

pub(crate) const DEBUG_GLOBAL: &str = "__me_script_debug__";

#[derive(Clone, Debug)]
pub struct DebugFunction {
    pub id: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub start: SourceLocation,
    pub end: SourceLocation,
    pub parameters: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct StatementSite {
    pub id: u32,
    pub function_id: u32,
    pub location: SourceLocation,
    pub locals: Vec<String>,
    pub(crate) handled: bool,
}

#[derive(Clone, Debug)]
pub struct DebugModule {
    pub path: String,
    pub functions: Vec<DebugFunction>,
    /// Source order after mapping (IDs remain in allocation order).
    pub sites: Vec<StatementSite>,
    pub(crate) base: u32,
}

impl DebugModule {
    /// Resolve a 1-based request, snapping forward only within the same function.
    pub fn resolve(&self, line: u32, col: Option<u32>) -> Option<&StatementSite> {
        if line == 0 || col == Some(0) { return None; }
        let point = (line, col.unwrap_or(1));
        let owner = self.functions.iter().rev().find(|f| {
            if col.is_some() { position(&f.start) <= point && point < position(&f.end) }
            else { f.start.line <= line && line <= f.end.line }
        })?;
        if let Some(exact) = self.sites.iter().find(|site| site.location.line == line
            && col.is_none_or(|c| c <= site.location.col && site.function_id == owner.id)) {
            return Some(exact);
        }
        self.sites.iter().find(|site| site.function_id == owner.id && site.location.line > line)
    }
}

fn position(loc: &SourceLocation) -> (u32, u32) { (loc.line, loc.col) }

pub struct DebugRewrite {
    pub javascript: String,
    pub module: DebugModule,
    pub(crate) inserted: HashMap<u32, Vec<(u32, u32)>>,
}

/// Transform already-transpiled JS. Supply the parsed SourceMap via `mapper`
/// for mapped modules. `first_site` is a monotonically allocated VM-wide ID.
pub fn rewrite_script_module(source: &LoadedScriptModule, mapper: Option<&dyn StackFrameMapper>, first_site: u32) -> Result<DebugRewrite, ScriptFault> {
    let path = validate_project_path(&source.module_specifier)?;
    let js = &source.executable_js;
    if u32::try_from(js.len().max(1)).ok().and_then(|len| first_site.checked_add(len)).is_none() {
        return Err(ScriptFault::new(ScriptFaultKind::OutOfMemory, &path, "Debugger site ID space exhausted"));
    }
    let tree = parse(js).ok_or_else(|| ScriptFault::new(ScriptFaultKind::SyntaxError, &path, "debug parser could not parse JavaScript"))?;
    let root = tree.root_node();
    if !tree_depth_supported(root) {
        return Err(ScriptFault::new(ScriptFaultKind::SyntaxError, &path, "JavaScript nesting exceeds the debugger's source rewrite limit"));
    }
    let mut prefix = format!("__me_d{first_site}_");
    while js.contains(&prefix) { prefix.push('_'); }
    let mut pass = Rewrite {
        js, source, path: &path, mapper, source_map: source.source_map().ok().flatten(), prefix, base: first_site,
        functions: Vec::new(), sites: Vec::new(), edits: Vec::new(), protected: 0,
    };
    let module_end = root.end_byte();
    pass.add_function(None, "<module>".into(), root, Vec::new());
    let mut scope = Scope::default();
    block_bindings(root, js, &mut scope.names);
    import_bindings(root, js, &mut scope.names);
    var_bindings(root, js, &mut scope.names);
    let begin = prologue(root, js, 0);
    let d = &pass.prefix;
    let separator = if begin == js.len() && js.starts_with("#!") && !js.contains('\n') { "\n" } else { "" };
    pass.insert(begin, format!(
        "{separator};const {d}api={DEBUG_GLOBAL},{d}bp={d}api.bitmap({first_site}),{d}c={d}api.control,{d}f0={d}api.enter({first_site},0,({d}k)=>eval==={d}api.eval?eval({d}k):{d}api.unavailable());"
    ));
    for child in children(root) {
        if child.start_byte() >= begin { pass.visit(child, &scope, Placement::List); }
    }
    pass.insert(module_end, format!("\n;{}api.leave({}f0);", pass.prefix, pass.prefix));
    pass.sites.sort_by_key(|site| (position(&site.location), site.id));
    pass.edits.sort_by_key(|(offset, _)| *offset);
    let mut javascript = String::with_capacity(js.len());
    let mut inserted: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
    let mut line_starts = vec![0];
    line_starts.extend(js.match_indices('\n').map(|(offset, _)| offset + 1));
    let mut line_start = 0;
    let mut line_shift = 0;
    let mut cursor = 0;
    for (offset, text) in pass.edits {
        javascript.push_str(&js[cursor..offset]);
        while line_starts.get(line_start + 1).is_some_and(|&start| start <= offset) {
            line_start += 1;
            line_shift = 0;
        }
        let bytes = text.split('\n').next().unwrap().len() as u32;
        if bytes != 0 {
            inserted.entry(line_start as u32 + 1).or_default().push(((offset - line_starts[line_start]) as u32 + 1 + line_shift, bytes));
            line_shift += bytes;
        }
        javascript.push_str(&text);
        cursor = offset;
    }
    javascript.push_str(&js[cursor..]);
    Ok(DebugRewrite { javascript, inserted, module: DebugModule { path: path.clone(), base: first_site, functions: pass.functions, sites: pass.sites } })
}

pub(crate) fn parse(text: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).ok()?;
    parser.parse(text, None).filter(|tree| !tree.root_node().has_error())
}

pub(crate) fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> + '_ {
    (0..node.named_child_count()).filter_map(move |index| node.named_child(index))
        .filter(|node| !node.is_extra())
}

#[derive(Clone, Default)]
struct Scope {
    function: u32,
    names: BTreeSet<String>,
}

#[derive(Clone, Copy)]
enum Placement { List, Single, Nested }

struct Rewrite<'a> {
    js: &'a str,
    source: &'a LoadedScriptModule,
    path: &'a str,
    mapper: Option<&'a dyn StackFrameMapper>,
    source_map: Option<SourceMapV3>,
    prefix: String,
    base: u32,
    functions: Vec<DebugFunction>,
    sites: Vec<StatementSite>,
    edits: Vec<(usize, String)>,
    protected: usize,
}

impl Rewrite<'_> {
    fn insert(&mut self, offset: usize, text: impl Into<String>) { self.edits.push((offset, text.into())); }

    fn location(&self, byte: usize, point: tree_sitter::Point) -> SourceLocation {
        let line = point.row as u32 + 1;
        let col = self.js[byte - point.column..byte].encode_utf16().count() as u32 + 1;
        self.source_map.as_ref().and_then(|map| map.original_position(line, col).map(|(line, col)| SourceLocation { script_path: self.path.into(), line, col }))
            .or_else(|| self.mapper.map(|mapper| mapper.map_module_location(self.source, line, col)))
            .filter(|loc| loc.line != 0 && loc.col != 0 && loc.script_path == self.path)
            .unwrap_or_else(|| SourceLocation { script_path: self.path.into(), line, col })
    }

    fn add_function(&mut self, parent: Option<u32>, name: String, node: Node<'_>, parameters: Vec<String>) -> u32 {
        let id = self.functions.len() as u32;
        let start = self.location(node.start_byte(), node.start_position());
        let end = self.location(node.end_byte(), node.end_position());
        self.functions.push(DebugFunction { id, parent, name, start, end, parameters });
        id
    }

    fn accessor(&self) -> String { format!("({0}k)=>eval==={0}api.eval?eval({0}k):{0}api.unavailable()", self.prefix) }

    fn site(&mut self, node: Node<'_>, scope: &Scope, debugger: bool, may_call: bool) -> u32 {
        let local = self.sites.len() as u32;
        let id = self.base + local;
        let location = self.location(node.start_byte(), node.start_position());
        self.sites.push(StatementSite { id, function_id: scope.function, location, locals: scope.names.iter().cloned().collect(), handled: self.protected > 0 });
        let d = &self.prefix;
        let args = format!("{d}f{},{id},{}", scope.function, self.accessor());
        let probe = if debugger {
            format!("{d}api.hit({args},true);")
        } else {
            let checkpoint = format!("if({d}c[0]|{d}bp[{local}]){d}api.hit({args},false);");
            if may_call { format!("{checkpoint}else {d}api.site({args});") } else { checkpoint }
        };
        self.insert(node.start_byte(), probe);
        id
    }

    fn visit(&mut self, node: Node<'_>, scope: &Scope, where_: Placement) {
        let kind = node.kind();
        if is_function(kind) {
            self.function(node, scope);
            return;
        }
        let wrap = matches!(where_, Placement::Single) && kind != "statement_block";
        if wrap { self.insert(node.start_byte(), "{"); }
        if !matches!(where_, Placement::Nested) && (is_statement(kind) || wrap) {
            self.site(node, scope, kind == "debugger_statement", can_call(node));
        }

        match kind {
            "statement_block" | "switch_body" => {
                let mut inner = scope.clone();
                block_bindings(node, self.js, &mut inner.names);
                for child in children(node) { self.visit(child, &inner, Placement::List); }
            }
            "switch_case" | "switch_default" => {
                let test = node.child_by_field_name("value");
                for child in children(node) {
                    let place = if Some(child) == test { Placement::Nested } else { Placement::List };
                    self.visit(child, scope, place);
                }
            }
            "if_statement" | "else_clause" | "while_statement" | "do_statement" => {
                for child in children(node) {
                    let place = if child_is(node, child, "condition") || child_is(node, child, "object") || child.kind() == "else_clause" {
                        Placement::Nested
                    } else { Placement::Single };
                    self.visit(child, scope, place);
                }
                if matches!(kind, "while_statement" | "do_statement") { self.empty_loop(node, scope); }
            }
            "for_statement" | "for_in_statement" => {
                let mut inner = scope.clone();
                if let Some(initializer) = node.child_by_field_name("initializer") { declaration(initializer, self.js, &mut inner.names, false); }
                if node.child_by_field_name("kind").is_some_and(|kind| matches!(kind.kind(), "const" | "let")) {
                    if let Some(left) = node.child_by_field_name("left") { binding(left, self.js, &mut inner.names); }
                }
                for child in children(node) {
                    self.visit(child, &inner, if child_is(node, child, "body") { Placement::Single } else { Placement::Nested });
                }
                self.empty_loop(node, &inner);
            }
            // A legacy with body performs dynamic name resolution, including for hook names.
            "with_statement" => {}
            "labeled_statement" => {
                if let Some(body) = node.child_by_field_name("body") {
                    let place = if body.kind() == "debugger_statement" { Placement::Single } else { Placement::Nested };
                    self.visit(body, scope, place);
                }
            }
            "export_statement" => {
                if let Some(child) = node.child_by_field_name("declaration").or_else(|| node.child_by_field_name("value")) {
                    if is_statement(child.kind()) || node.child_by_field_name("value").is_some() {
                        // A probe belongs before the export, never between export and its declaration.
                        self.site(node, scope, false, can_call(child));
                    }
                    self.visit(child, scope, Placement::Nested);
                }
            }
            "try_statement" => {
                let handler = node.child_by_field_name("handler");
                if let Some(body) = node.child_by_field_name("body") {
                    let d = self.prefix.clone();
                    let f = scope.function;
                    self.insert(body.start_byte() + 1, "try{");
                    self.protected += usize::from(handler.is_some());
                    self.visit(body, scope, Placement::Nested);
                    self.protected -= usize::from(handler.is_some());
                    self.insert(body.end_byte() - 1, format!("}}catch({d}e){{{d}api.exception({d}f{f},{d}e,false);throw {d}e;}}"));
                }
                for child in children(node).filter(|child| !child_is(node, *child, "body")) {
                    self.visit(child, scope, Placement::Nested);
                }
            }
            "catch_clause" => {
                let mut inner = scope.clone();
                if let Some(param) = node.child_by_field_name("parameter") { binding(param, self.js, &mut inner.names); }
                if let Some(body) = node.child_by_field_name("body") {
                    self.insert(body.start_byte() + 1, format!("{}api.caught();", self.prefix));
                    self.visit(body, &inner, Placement::Nested);
                }
            }
            "throw_statement" => {
                if let Some(arg) = children(node).next() {
                    let d = &self.prefix;
                    self.insert(arg.start_byte(), format!("{d}api.raise({d}f{}, {}, (", scope.function, self.accessor()));
                    self.visit(arg, scope, Placement::Nested);
                    self.insert(arg.end_byte(), "))");
                }
            }
            _ => for child in children(node) { self.visit(child, scope, Placement::Nested); },
        }
        if wrap { self.insert(node.end_byte(), "}"); }
    }

    fn empty_loop(&mut self, node: Node<'_>, scope: &Scope) {
        if let Some(body) = node.child_by_field_name("body").filter(|body| body.kind() == "statement_block" && !block_has_probe(*body)) {
            let offset = body.start_byte() + 1;
            let mut inner = scope.clone();
            block_bindings(body, self.js, &mut inner.names);
            self.site(body, &inner, false, false);
            self.edits.last_mut().unwrap().0 = offset;
        }
    }

    fn function(&mut self, node: Node<'_>, outer: &Scope) {
        let Some(body) = node.child_by_field_name("body") else { return; };
        let Some(params) = node.child_by_field_name("parameters").or_else(|| node.child_by_field_name("parameter")) else { return; };
        // A suspended async/generator activation cannot remain on the synchronous shadow stack.
        if node.kind().starts_with("generator") || self.js[node.start_byte()..params.start_byte()].split_whitespace().next() == Some("async")
            || node.child(0).is_some_and(|child| matches!(child.kind(), "async" | "*")) {
            return;
        }
        let mut parameters = BTreeSet::new();
        binding(params, self.js, &mut parameters);
        let name = node.child_by_field_name("name").or_else(|| node.parent().and_then(|parent| match parent.kind() {
            "pair" => parent.child_by_field_name("key"),
            "variable_declarator" => parent.child_by_field_name("name"),
            _ => None,
        })).map_or_else(|| "<anonymous>".into(), |name| self.js[name.byte_range()].into());
        let f = self.add_function(Some(outer.function), name, node, parameters.iter().cloned().collect());
        let mut scope = outer.clone();
        scope.function = f;
        scope.names.extend(parameters);
        if let Some(name) = node.child_by_field_name("name").filter(|_| node.kind() == "function_expression") {
            binding(name, self.js, &mut scope.names);
        }
        let block = body.kind() == "statement_block";
        let begin = if block { prologue(body, self.js, body.start_byte() + 1) } else { body.start_byte() };
        let end = body.end_byte() - usize::from(block);
        let d = &self.prefix;
        self.insert(begin, format!("{};const {d}f{f}={d}api.enter({},{f},{});try{{", if block { "" } else { "{" }, self.base, self.accessor()));
        let protected = std::mem::take(&mut self.protected);
        if block {
            block_bindings(body, self.js, &mut scope.names);
            var_bindings(body, self.js, &mut scope.names);
            for child in children(body) {
                if child.start_byte() >= begin { self.visit(child, &scope, Placement::List); }
            }
        } else {
            self.site(body, &scope, false, can_call(body));
            self.insert(begin, "return (");
            self.visit(body, &scope, Placement::Nested);
            self.insert(end, ");");
        }
        self.protected = protected;
        let d = &self.prefix;
        self.insert(end, format!("}}catch({d}e){{{d}api.exception({d}f{f},{d}e,true);throw {d}e;}}finally{{{d}api.leave({d}f{f});}}{}", if block { "" } else { "}" }));
    }
}

fn tree_depth_supported(root: Node<'_>) -> bool {
    let mut stack = vec![(root, 0)];
    while let Some((node, depth)) = stack.pop() {
        if depth > 256 { return false; }
        stack.extend(children(node).map(|child| (child, depth + 1)));
    }
    true
}

fn child_is(parent: Node<'_>, child: Node<'_>, field: &str) -> bool { parent.child_by_field_name(field) == Some(child) }

fn is_function(kind: &str) -> bool {
    matches!(kind, "function_declaration" | "function_expression" | "method_definition" | "arrow_function" | "generator_function" | "generator_function_declaration")
}

fn is_statement(kind: &str) -> bool {
    matches!(kind, "expression_statement" | "lexical_declaration" | "variable_declaration" | "class_declaration"
        | "return_statement" | "throw_statement" | "if_statement" | "switch_statement" | "for_statement" | "for_in_statement"
        | "while_statement" | "do_statement" | "try_statement" | "debugger_statement" | "break_statement" | "continue_statement" | "labeled_statement")
}

fn block_has_probe(block: Node<'_>) -> bool {
    children(block).any(|child| is_statement(child.kind()) || child.kind() == "statement_block" && block_has_probe(child))
}

fn can_call(node: Node<'_>) -> bool {
    match node.kind() {
        "call_expression" | "new_expression" | "member_expression" | "subscript_expression" | "throw_statement" | "for_in_statement"
        | "binary_expression" | "update_expression" | "unary_expression" | "augmented_assignment_expression"
        | "array_pattern" | "object_pattern" | "spread_element" | "template_substitution" => true,
        "labeled_statement" => node.child_by_field_name("body").is_some_and(can_call),
        "for_statement" => ["initializer", "condition", "increment"].into_iter().filter_map(|field| node.child_by_field_name(field)).any(can_call),
        kind if is_function(kind) || kind == "statement_block" => false,
        _ => children(node).filter(|child| !is_statement(child.kind())).any(can_call),
    }
}

fn prologue(block: Node<'_>, js: &str, mut end: usize) -> usize {
    for node in children(block) {
        match node.kind() {
            "hash_bang_line" => {
                end = node.end_byte() + js[node.end_byte()..].find('\n').map_or(0, |lf| lf + 1);
            }
            "expression_statement" if children(node).next().is_some_and(|expr| expr.kind() == "string") => end = node.end_byte(),
            _ => break,
        }
    }
    end
}

fn binding(node: Node<'_>, js: &str, names: &mut BTreeSet<String>) {
    match node.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => { names.insert(js[node.byte_range()].into()); }
        "assignment_pattern" | "object_assignment_pattern" => {
            if let Some(left) = node.child_by_field_name("left") { binding(left, js, names); }
        }
        "pair_pattern" => {
            if let Some(value) = node.child_by_field_name("value") { binding(value, js, names); }
        }
        "formal_parameters" | "array_pattern" | "object_pattern" | "rest_pattern" => {
            for child in children(node) { binding(child, js, names); }
        }
        _ => {}
    }
}

fn declaration(node: Node<'_>, js: &str, names: &mut BTreeSet<String>, vars: bool) {
    match node.kind() {
        "lexical_declaration" if !vars => {}
        "variable_declaration" if vars => {}
        "class_declaration" | "function_declaration" | "generator_function_declaration" if !vars => {
            if let Some(name) = node.child_by_field_name("name") { binding(name, js, names); }
            return;
        }
        _ => return,
    }
    for child in children(node) {
        if let Some(name) = child.child_by_field_name("name") { binding(name, js, names); }
    }
}

fn block_bindings(node: Node<'_>, js: &str, names: &mut BTreeSet<String>) {
    for child in children(node) {
        match child.kind() {
            "switch_case" | "switch_default" => block_bindings(child, js, names),
            "export_statement" => {
                if let Some(decl) = child.child_by_field_name("declaration") { declaration(decl, js, names, false); }
            }
            _ => declaration(child, js, names, false),
        }
    }
}

fn import_bindings(root: Node<'_>, js: &str, names: &mut BTreeSet<String>) {
    fn add(node: Node<'_>, js: &str, names: &mut BTreeSet<String>) {
        match node.kind() {
            "import_specifier" => {
                if let Some(local) = node.child_by_field_name("alias").or_else(|| node.child_by_field_name("name")) {
                    binding(local, js, names);
                }
            }
            "import_clause" | "namespace_import" | "named_imports" => {
                for node in children(node) { add(node, js, names); }
            }
            "identifier" => binding(node, js, names),
            _ => {}
        }
    }
    for node in children(root).filter(|node| node.kind() == "import_statement") {
        for part in children(node) { add(part, js, names); }
    }
}

fn var_bindings(node: Node<'_>, js: &str, names: &mut BTreeSet<String>) {
    if is_function(node.kind()) || node.kind() == "class_static_block" { return; }
    if node.kind() == "for_in_statement" && node.child_by_field_name("kind").is_some_and(|kind| kind.kind() == "var") {
        if let Some(left) = node.child_by_field_name("left") { binding(left, js, names); }
    }
    declaration(node, js, names, true);
    for child in children(node) { var_bindings(child, js, names); }
}
