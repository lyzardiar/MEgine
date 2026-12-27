use crate::{font_pack::regular_source, script_imports::{ModuleImport, javascript_parser, literal_specifier, module_import, resolve_import}, web_manifest::slash};
use std::{collections::BTreeSet, fs, path::Path};
use tree_sitter::{Node, Parser};

pub(super) fn relink(stage: &Path, scripts: &[String]) -> Result<(), String> {
    let known: BTreeSet<_> = scripts.iter().map(String::as_str).collect();
    let mut parser = javascript_parser()?;
    for &relative in &known {
        let invalid = || format!("{relative}: expected a normalized packaged script path");
        let path = me_project::relative_path(Path::new(relative)).map_err(|_| invalid())?;
        if slash(&path) != relative || !matches!(path.extension().and_then(|ext| ext.to_str()), Some("js" | "mjs")) { return Err(invalid()); }
        let path = regular_source(stage, &path)?.ok_or_else(|| format!("{relative}: missing packaged script"))?;
        let mut source = fs::read_to_string(&path).map_err(|error| format!("{relative}: {error}"))?;
        if rewrite(&mut parser, relative, &mut source, &known)? {
            fs::write(path, source).map_err(|error| format!("{relative}: {error}"))?;
        }
    }
    Ok(())
}

fn rewrite(parser: &mut Parser, relative: &str, source: &mut String, known: &BTreeSet<&str>) -> Result<bool, String> {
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
        let bare = serde_json::to_string(&format!("@mengine/{target}")).map_err(|error| format!("{relative}: {error}"))?;
        replacements.push((range, bare));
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

        relink(stage.path(), &[main.into(), peer.into()]).unwrap();

        let rewritten = fs::read_to_string(stage.path().join(main)).unwrap();
        assert!(rewritten.starts_with("// import '../bad.js';\nconst text = \"import './bad.js'\";"));
        assert_eq!(rewritten.matches("\"@mengine/scripts/辅助 脚本.js\"").count(), 3);
        assert!(rewritten.contains("import(/* keep */ \"@mengine/scripts/辅助 脚本.js\")"));
        let rewritten = fs::read_to_string(stage.path().join(peer)).unwrap();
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
            let error = rewrite(&mut parser, "scripts/Main.mjs", &mut text, &known).unwrap_err();
            assert!(error.starts_with("scripts/Main.mjs:"), "{error}");
            assert!(error.contains(expected), "{error}");
            assert_eq!(text, source);
        }
    }
}
