use tree_sitter::{Node, Parser};

pub(crate) fn javascript_parser() -> Result<Parser, String> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).map_err(|error| error.to_string())?;
    Ok(parser)
}

pub(crate) enum ModuleImport<'tree> {
    Static(Node<'tree>),
    Dynamic(Option<Node<'tree>>),
}

pub(crate) fn module_import(node: Node<'_>) -> Option<ModuleImport<'_>> {
    match node.kind() {
        "import_statement" | "export_statement" => node.child_by_field_name("source").map(ModuleImport::Static),
        "call_expression" if node.child_by_field_name("function").is_some_and(|node| node.kind() == "import") => {
            Some(ModuleImport::Dynamic(node.child_by_field_name("arguments")))
        }
        _ => None,
    }
}

pub(crate) fn literal_specifier(raw: &str) -> Result<&str, String> {
    raw.get(1..raw.len().saturating_sub(1)).filter(|name| !name.contains(['\\', ':']) && !name.chars().any(char::is_control))
        .ok_or_else(|| format!("unsupported script module specifier {raw:?}"))
}

pub(crate) fn resolve_import(base: &str, import: &str) -> Result<String, String> {
    if !import.starts_with("./") && !import.starts_with("../") { return Err(format!("{base}: expected a relative module import, got {import:?}")); }
    let (parent, _) = base.rsplit_once('/').unwrap_or(("", base));
    let mut parts: Vec<_> = parent.split('/').filter(|part| !part.is_empty()).collect();
    for part in import.split('/') {
        match part {
            "." => {}
            ".." if parts.pop().is_some() => {}
            ".." | "" => return Err(format!("{base}: invalid relative import {import:?}")),
            _ => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}
