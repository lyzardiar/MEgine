use super::{assets::Inventory, project_file, record};
use crate::{script_imports::{ModuleImport, javascript_parser, literal_specifier, module_import, resolve_import}, web_manifest::slash};
use me_asset::{ImporterKind, is_script_asset};
use me_platform::vfs::{OsDirectoryMount, Vfs};
use me_project::{Project, relative_path};
use me_scene::SceneAsset;
use me_script::{ScriptSourceLoader, VfsScriptSourceLoader};
use std::{collections::BTreeSet, path::{Path, PathBuf}, sync::Arc};
use tree_sitter::Parser;

pub(super) fn check(project: &Project, files: &Inventory, scenes: &[(PathBuf, SceneAsset)], issues: &mut Vec<String>) -> usize {
    let mut pending: BTreeSet<_> = files.scripts.iter().map(|path| slash(path)).collect();
    let entry = &project.manifest.script_entry;
    if !entry.is_empty() {
        if let Some(path) = record(relative_path(Path::new(entry)), issues) { pending.insert(slash(&path)); }
    }
    for (scene_path, scene) in scenes {
        for entity in &scene.entities {
            for slot in &entity.scripts {
                match slot.script_guid {
                    Some(guid) if !guid.is_zero() => match files.guids.get(&guid) {
                        Some((path, ImporterKind::Script)) => { pending.insert(slash(path)); }
                        _ => issues.push(format!("{}: entity {} script slot {} cannot resolve Script GUID {guid} ({:?})",
                            scene_path.display(), entity.stable_id, slot.slot_id, slot.script_path)),
                    },
                    _ if !slot.script_path.is_empty() => {
                        if let Some(path) = record(relative_path(Path::new(&slot.script_path)), issues) { pending.insert(slash(&path)); }
                    }
                    _ => {}
                }
            }
        }
    }
    let mut vfs = Vfs::new();
    vfs.mount(0, Arc::new(OsDirectoryMount::new(&project.root)));
    // Asset identities have already been validated; this loader checks JS/TS without writing a transpile cache.
    let Some(loader) = record(VfsScriptSourceLoader::from_vfs(Arc::new(vfs), &[]), issues) else { return 0; };
    let Some(mut parser) = record(javascript_parser(), issues) else { return 0; };
    let mut seen = BTreeSet::new();
    let mut count = 0;
    while let Some(path) = pending.pop_first() {
        if !seen.insert(path.clone()) { continue; }
        if let Some(imports) = record(imports(project, &loader, &mut parser, &path), issues) {
            count += 1;
            for dependency in imports {
                if !seen.contains(&dependency) { pending.insert(dependency); }
            }
        }
    }
    count
}

fn imports(project: &Project, loader: &dyn ScriptSourceLoader, parser: &mut Parser, path: &str) -> Result<Vec<String>, String> {
    if !is_script_asset(Path::new(path)) { return Err(format!("{path}: expected a runnable JavaScript or TypeScript source")); }
    project_file(&project.root, Path::new(path))?;
    let source = loader.load(None, path).map_err(|error| format!("{path}: {error}"))?.executable_js;
    let tree = parser.parse(&source, None).ok_or_else(|| format!("{path}: script could not be parsed"))?;
    let root = tree.root_node();
    if root.has_error() {
        let mut node = root;
        while let Some(child) = node.children(&mut node.walk()).find(|child| child.has_error() || child.is_missing()) { node = child; }
        let position = node.start_position();
        return Err(format!("{path}:{}:{}: invalid script syntax", position.row + 1, position.column + 1));
    }
    let mut imports = Vec::new();
    let mut nodes = vec![root];
    while let Some(node) = nodes.pop() {
        let value = match module_import(node) {
            Some(ModuleImport::Static(value)) => Some(value),
            Some(ModuleImport::Dynamic(arguments)) => arguments.and_then(|args| args.named_child(0)).filter(|arg| arg.kind() == "string"),
            None => None,
        };
        if let Some(value) = value {
            let specifier = literal_specifier(&source[value.byte_range()]).map_err(|error| format!("{path}: {error}"))?;
            if let Some(dependency) = resolve_import(path, specifier)? {
                project_file(&project.root, Path::new(&dependency)).map_err(|error| format!("{path}: import {specifier:?}: {error}"))?;
                imports.push(dependency);
            }
        }
        nodes.extend(node.named_children(&mut node.walk()));
    }
    Ok(imports)
}
