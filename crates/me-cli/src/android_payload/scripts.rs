use crate::{font_pack::regular_source, web_manifest::slash};
use me_asset::{AssetMeta, ImporterKind, ScriptAssetIndex, is_script_asset};
use me_base::AssetGuid;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::ErrorKind, path::{Path, PathBuf}};
use tree_sitter::{Node, Parser};

pub(super) fn collect<'a>(root: &Path, entry: &str, scenes: impl Iterator<Item = &'a me_scene::SceneAsset>) -> Result<BTreeMap<String, PathBuf>, String> {
    let slots = scenes.flat_map(|scene| &scene.entities).flat_map(|entity| &entity.scripts);
    let index = script_index(root)?;
    let mut pending = Vec::new();
    if !entry.is_empty() { pending.push(entry.to_owned()); }
    for slot in slots {
        match slot.script_guid {
            Some(guid) => {
                let [path] = index.get(&guid).map(Vec::as_slice).unwrap_or_default() else {
                    return Err(format!("missing or ambiguous script {guid} ({})", slot.script_path));
                };
                pending.push(path.clone());
            }
            None if !slot.script_path.is_empty() => pending.push(slash(&me_project::relative_path(Path::new(&slot.script_path)).map_err(|error| error.to_string())?)),
            None => {}
        }
    }
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).map_err(|error| error.to_string())?;
    let mut files = BTreeMap::new();
    let mut identities = BTreeMap::new();
    while let Some(relative) = pending.pop() {
        if files.contains_key(&relative) { continue; }
        let path = Path::new(&relative);
        if !is_script_asset(path) { return Err(format!("unsupported runtime script {relative}")); }
        let source = regular_source(root, path)?.ok_or_else(|| format!("missing script {relative}"))?;
        if regular_source(root, &AssetMeta::sidecar_path(path))?.is_some() {
            let meta = AssetMeta::read(&source, &relative, ImporterKind::Script).map_err(|error| format!("{relative}: {error}"))?;
            if meta.importer != ImporterKind::Script || meta.guid.is_zero() { return Err(format!("invalid script sidecar {relative}.meta")); }
            if let Some(previous) = identities.insert(meta.guid, relative.clone()) {
                return Err(format!("duplicate Script GUID {}: {previous}, {relative}", meta.guid));
            }
        }
        let text = fs::read_to_string(&source).map_err(|error| format!("{relative}: {error}"))?;
        let tree = parser.parse(&text, None).ok_or_else(|| format!("could not parse {relative}"))?;
        if !relative.to_ascii_lowercase().ends_with(".ts") && tree.root_node().has_error() {
            return Err(format!("invalid JavaScript source {relative}"));
        }
        let mut nodes = vec![tree.root_node()];
        while let Some(node) = nodes.pop() {
            if let Some(import) = import_path(node, &text)? {
                pending.push(resolve_import(&relative, import)?);
            }
            let mut cursor = node.walk();
            nodes.extend(node.named_children(&mut cursor));
        }
        files.insert(relative, source);
    }
    Ok(files)
}

fn script_index(root: &Path) -> Result<BTreeMap<AssetGuid, Vec<String>>, String> {
    let mut paths: BTreeSet<_> = ScriptAssetIndex::source_files(root).map_err(|error| error.to_string())?
        .into_iter().map(|(relative, _)| relative).collect();
    collect_conventional_scripts(root, &root.join("scripts"), &mut paths)?;
    let mut index = BTreeMap::<_, Vec<_>>::new();
    for relative in paths {
        let source = Path::new(&relative);
        if regular_source(root, &AssetMeta::sidecar_path(source))?.is_none() { continue; }
        if let Ok(meta) = AssetMeta::read(&root.join(source), &relative, ImporterKind::Script)
            && meta.importer == ImporterKind::Script && !meta.guid.is_zero() {
            index.entry(meta.guid).or_default().push(relative);
        }
    }
    Ok(index)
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

fn import_path<'a>(node: Node<'_>, source: &'a str) -> Result<Option<&'a str>, String> {
    let value = match node.kind() {
        "import_statement" | "export_statement" => node.child_by_field_name("source"),
        "call_expression" if node.child_by_field_name("function").is_some_and(|node| node.kind() == "import") => {
            node.child_by_field_name("arguments").and_then(|args| args.named_child(0)).filter(|arg| arg.kind() == "string")
        }
        _ => None,
    };
    let Some(value) = value else { return Ok(None); };
    let raw = &source[value.byte_range()];
    let specifier = raw.get(1..raw.len().saturating_sub(1)).filter(|name| !name.contains(['\\', ':']) && !name.chars().any(char::is_control))
        .ok_or_else(|| format!("unsupported script module specifier {raw:?}"))?;
    if specifier.to_ascii_lowercase().ends_with(".d.ts")
        && source[node.start_byte()..value.start_byte()].split_whitespace().nth(1) == Some("type") {
        return Ok(None);
    }
    Ok(Some(specifier))
}

fn resolve_import(base: &str, import: &str) -> Result<String, String> {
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
