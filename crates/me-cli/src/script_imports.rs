use crate::web_manifest::slash;
use me_asset::{ScriptAssetIndex, is_script_asset};
use std::{collections::BTreeSet, fs, io::ErrorKind, path::Path};
use tree_sitter::{Node, Parser};

/// Only nested projects keep template scripts outside the asset mount.
pub(crate) fn project_scripts(root: &Path) -> Result<BTreeSet<String>, String> {
    let mut paths = ScriptAssetIndex::source_files(root).map_err(|error| error.to_string())?
        .into_iter().map(|(relative, _)| relative).collect();
    if me_project::asset_mount(root) != root { collect_conventional_scripts(root, &root.join("scripts"), &mut paths)?; }
    Ok(paths)
}

fn collect_conventional_scripts(root: &Path, dir: &Path, paths: &mut BTreeSet<String>) -> Result<(), String> {
    match fs::symlink_metadata(dir) {
        Ok(metadata) if metadata.is_dir() && !crate::font_pack::reparse(&metadata) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        _ => return Err(format!("{}: expected a regular script directory", dir.display())),
    };
    for entry in fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        if !me_project::asset_entry_visible(&entry) { continue; }
        let path = entry.path();
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        if kind.is_dir() {
            collect_conventional_scripts(root, &path, paths)?;
        } else if kind.is_file() && is_script_asset(&path) {
            paths.insert(slash(path.strip_prefix(root).expect("script lies in project")));
        }
    }
    Ok(())
}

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

/// Resolve a project dependency. The built-in SDK has no project source or identity.
pub(crate) fn resolve_import(base: &str, import: &str) -> Result<Option<String>, String> {
    if import == me_script::BEHAVIOUR_SDK_MODULE { return Ok(None); }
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
    Ok(Some(parts.join("/")))
}
