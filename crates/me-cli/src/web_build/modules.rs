use crate::{build_cmd::copy_script_with_meta, script_imports::{ModuleImport, javascript_parser, literal_specifier, module_import, resolve_import}, web_manifest::slash};
use me_platform::vfs::{OsDirectoryMount, Vfs};
use me_script::{ScriptSourceLoader, VfsScriptSourceLoader};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}, sync::Arc};
use tree_sitter::{Node, Parser};

pub(super) fn stage_scripts(root: &Path, stage: &Path, scripts: &[(String, PathBuf)], single: bool) -> Result<BTreeMap<String, String>, String> {
    let known: BTreeSet<_> = scripts.iter().map(|(path, _)| path.as_str()).collect();
    let mut paths = BTreeMap::new();
    let mut outputs = BTreeSet::new();
    for &relative in &known {
        let name = if Path::new(relative).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ts")) {
            paths.entry(relative.to_owned()).or_insert_with(|| format!("{relative}.js")).as_str()
        } else { relative };
        if !outputs.insert(name.to_ascii_lowercase()) { return Err(format!("conflicting Web script output: {name}")); }
    }
    if !single && paths.is_empty() {
        for (relative, source) in scripts { copy_script_with_meta(root, source, &stage.join(relative))?; }
        return Ok(paths);
    }
    let mut vfs = Vfs::new();
    vfs.mount(0, Arc::new(OsDirectoryMount::new(root)));
    let loader = VfsScriptSourceLoader::from_vfs(Arc::new(vfs), &[]).map_err(|error| error.to_string())?;
    let mut parser = javascript_parser()?;
    for (relative, file) in scripts {
        let invalid = || format!("{relative}: expected a normalized packaged script path");
        let path = me_project::relative_path(Path::new(relative)).map_err(|_| invalid())?;
        if slash(&path) != *relative || !me_asset::is_script_asset(&path) { return Err(invalid()); }
        let output = stage.join(paths.get(relative).unwrap_or(relative));
        let mut source = loader.load(None, relative).map_err(|error| format!("{relative}: {error}"))?.executable_js;
        let changed = rewrite(&mut parser, relative, &mut source, &known, &paths, single)?;
        let compiled = (changed || paths.contains_key(relative)).then_some(source.as_str());
        crate::build_cmd::stage_script_with_meta(root, file, &output, compiled)?;
    }
    Ok(paths)
}

fn rewrite(parser: &mut Parser, relative: &str, source: &mut String, known: &BTreeSet<&str>, paths: &BTreeMap<String, String>, single: bool) -> Result<bool, String> {
    let tree = parser.parse(source.as_str(), None).ok_or_else(|| format!("{relative}: could not parse JavaScript source"))?;
    if tree.root_node().has_error() { return Err(format!("{relative}: invalid JavaScript source")); }

    let mut replacements = Vec::new();
    let mut nodes = vec![tree.root_node()];
    while let Some(node) = nodes.pop() {
        let mut cursor = node.walk();
        nodes.extend(node.named_children(&mut cursor));
        let Some(import) = module_import(node) else { continue; };
        let value = match import {
            ModuleImport::Static(value) => value,
            ModuleImport::Dynamic(arguments) => arguments.and_then(literal_argument).ok_or_else(|| {
                format!("{relative}:{}: dynamic import requires a literal module path", node.start_position().row + 1)
            })?,
        };
        let range = value.byte_range();
        let specifier = literal_specifier(&source[range.clone()]).map_err(|error| format!("{relative}: {error}"))?;
        let target = resolve_import(relative, specifier)?;
        if !known.contains(target.as_str()) { return Err(format!("{relative}: missing packaged module {target:?} for import {specifier:?}")); }
        let name = if single { format!("@mengine/{}", paths.get(&target).unwrap_or(&target)) }
            else if paths.contains_key(&target) { format!("{specifier}.js") }
            else { continue };
        replacements.push((range, serde_json::to_string(&name).map_err(|error| format!("{relative}: {error}"))?));
    }

    let changed = !replacements.is_empty();
    replacements.sort_unstable_by_key(|(range, _)| range.start);
    for (range, bare) in replacements.into_iter().rev() { source.replace_range(range, &bare); }
    Ok(changed)
}

fn literal_argument(arguments: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = arguments.walk();
    let value = arguments.named_children(&mut cursor).find(|arg| !arg.is_extra())?;
    match value.kind() {
        "string" => Some(value),
        "template_string" => {
            let mut cursor = value.walk();
            let has_substitution = value.named_children(&mut cursor).any(|part| part.kind() == "template_substitution");
            (!has_substitution).then_some(value)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn web_typescript_preserves_identity_and_links_both_package_formats() {
        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = &project.path().canonicalize().unwrap();
        fs::create_dir(root.join("scripts")).unwrap();
        let main = "scripts/Game.ts";
        fs::write(root.join(main), "import { flag } from './Flags.ts'; export const ready: boolean = !!flag;").unwrap();
        fs::write(root.join("scripts/Game.ts.meta"), "identity").unwrap();
        fs::write(root.join("scripts/Flags.ts"), "export const flag: boolean = true;").unwrap();
        fs::write(root.join("scripts/Entry.js"), "export const start = () => import('./Game.ts');").unwrap();
        let scripts = super::super::scripts(root, main).unwrap();
        for single in [false, true] {
            let output = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
            let stage = output.path();
            let paths = stage_scripts(root, stage, &scripts, single).unwrap();
            assert_eq!(paths[main], "scripts/Game.ts.js");
            assert!(!stage.join(main).exists());
            assert_eq!(fs::read_to_string(stage.join("scripts/Game.ts.js.meta")).unwrap(), "identity");
            let js = fs::read_to_string(stage.join(&paths[main])).unwrap();
            assert!(js.contains("!!flag") && !js.contains("boolean"), "{js}");
            let prefix = if single { "@mengine/scripts/" } else { "./" };
            assert!(js.contains(&format!("{prefix}Flags.ts.js")));
            assert!(fs::read_to_string(stage.join("scripts/Entry.js")).unwrap().contains(&format!("{prefix}Game.ts.js")));
        }
        fs::write(root.join("scripts/Game.ts.js"), "").unwrap();
        let output = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        assert!(stage_scripts(root, output.path(), &super::super::scripts(root, main).unwrap(), false).unwrap_err().contains("conflicting"));
    }

    #[test]
    fn single_file_modules_relink_static_dynamic_and_cyclic_imports() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let main = "scripts/nested/Main.mjs";
        let peer = "scripts/辅助 脚本.js";
        let source = r#"// import '../bad.js';
const text = "import './bad.js'";
import { peer } from '../nested/../辅助 脚本.js';
export { peer } from '../辅助 脚本.js';
export const main = () => import(/* keep */ `../辅助 脚本.js`);
"#;
        fs::create_dir_all(stage.path().join("scripts/nested")).unwrap();
        fs::write(stage.path().join(main), source).unwrap();
        fs::write(stage.path().join(peer), "import { main } from './nested/Main.mjs'; export const peer = () => main;").unwrap();

        let output = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        stage_scripts(stage.path(), output.path(), &super::super::scripts(stage.path(), main).unwrap(), true).unwrap();

        let rewritten = fs::read_to_string(output.path().join(main)).unwrap();
        assert!(rewritten.starts_with("// import '../bad.js';\nconst text = \"import './bad.js'\";"));
        assert_eq!(rewritten.matches("\"@mengine/scripts/辅助 脚本.js\"").count(), 3);
        assert!(rewritten.contains("import(/* keep */ \"@mengine/scripts/辅助 脚本.js\")"));
        let rewritten = fs::read_to_string(output.path().join(peer)).unwrap();
        assert!(rewritten.contains("import { main } from \"@mengine/scripts/nested/Main.mjs\";"));
    }

    #[test]
    fn single_file_modules_reject_missing_external_escaping_and_computed_imports() {
        let mut parser = javascript_parser().unwrap();
        let known = BTreeSet::from(["scripts/Main.mjs"]);
        for (source, expected) in [
            ("export * from './Missing.js';", "missing packaged module \"scripts/Missing.js\""),
            ("import '../outside/../../Escape.js';", "invalid relative import"),
            ("import '//example.com/Main.js';", "expected a relative module import"),
            ("import('/Root.js');", "expected a relative module import"),
            ("import('https://example.com/Main.js');", "unsupported script module specifier"),
            ("import '@mengine/scripts/Main.mjs';", "expected a relative module import"),
            ("import('./folder\\\\Main.js');", "unsupported script module specifier"),
            ("const main = () => import(path);", "dynamic import requires a literal module path"),
            ("const main = () => import(`./${path}.js`);", "dynamic import requires a literal module path"),
        ] {
            let mut text = source.to_owned();
            let error = rewrite(&mut parser, "scripts/Main.mjs", &mut text, &known, &BTreeMap::new(), true).unwrap_err();
            assert!(error.starts_with("scripts/Main.mjs:"), "{error}");
            assert!(error.contains(expected), "{error}");
            assert_eq!(text, source);
        }
    }
}
