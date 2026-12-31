//! Direct project dependencies for asset transfer. Never execute modules or touch the TS cache.
use super::{Path, is_ts, validate_project_path};

pub(super) fn relative_path(base: &str, name: &str) -> Result<String, String> {
    if !name.starts_with("./") && !name.starts_with("../") {
        return Err("only project-relative script module imports are supported".into());
    }
    let parent = base.rsplit_once('/').map_or("", |(parent, _)| parent);
    let mut parts: Vec<_> = parent.split('/').filter(|part| !part.is_empty()).collect();
    for part in name.split('/') {
        match part {
            "." => {}
            ".." if parts.pop().is_some() => {}
            ".." => return Err("import escapes project root".into()),
            _ => parts.push(part),
        }
    }
    validate_project_path(&parts.join("/")).map_err(|fault| fault.to_string())
}

/// Visit static imports and re-exports, including TypeScript source-only dependencies.
/// Dynamic expressions are outside this closure. The caller owns traversal and I/O limits.
pub fn visit_script_imports(path: &str, source: &str, mut visit: impl FnMut(&str) -> Result<(), String>) -> Result<(), String> {
    let mut parser = tree_sitter::Parser::new();
    let language = if is_ts(Path::new(path)) { tree_sitter_typescript::LANGUAGE_TYPESCRIPT } else { tree_sitter_javascript::LANGUAGE };
    parser.set_language(&language.into()).map_err(|error| error.to_string())?;
    let tree = parser.parse(source, None).ok_or("Could not parse script imports")?;
    let root = tree.root_node();
    let mut cursor = root.walk();
    for statement in root.named_children(&mut cursor) {
        if statement.is_error() { return Err(format!("Invalid script at line {}", statement.start_position().row + 1)); }
        if !matches!(statement.kind(), "import_statement" | "export_statement") { continue; }
        let Some(module) = statement.child_by_field_name("source") else {
            if statement.kind() == "import_statement" { return Err(format!("Unsupported import at line {}", statement.start_position().row + 1)); }
            continue;
        };
        let raw = &source[module.byte_range()];
        let line = module.start_position().row + 1;
        if module.has_error() || !matches!(raw.as_bytes(), [b'\'', .., b'\''] | [b'"', .., b'"']) {
            return Err(format!("Invalid script import at line {line}"));
        }
        let name = &raw[1..raw.len() - 1];
        if name == crate::BEHAVIOUR_SDK_MODULE { continue; }
        if name.contains('\\') { return Err(format!("Use an unescaped module path with '/' at line {line}")); }
        let relative = relative_path(path, name).map_err(|reason| format!("Import {name} at line {line} · {reason}"))?;
        visit(&relative)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_script_imports_keep_source_types_and_only_top_level_module_edges() {
        let mut found = Vec::new();
        let script = r#"import { Behaviour, component } from '@mengine/sdk';
            import type { Position } from './Types.ts';
            import '../Shared/Eager.mjs';
            export { move } from "./lib/../Move.ts";
            export * from '../Shared/Other.js';
            // import './comment.js';
            const example = "export * from './string.js'";
            @component export default class Actor extends Behaviour {
                onStart() { throw new Error("never execute this"); }
                later() { return import("./lazy.js"); }
            }"#;
        visit_script_imports("assets/Actors/Actor.ts", script, |path| { found.push(path.to_string()); Ok(()) }).unwrap();
        assert_eq!(found, ["assets/Actors/Types.ts", "assets/Shared/Eager.mjs", "assets/Actors/Move.ts", "assets/Shared/Other.js"]);
    }

    #[test]
    fn static_script_imports_reject_bad_paths_and_forward_missing_dependencies() {
        for statement in ["import '../../../Outside.js'", "export * from 'package'", "import './missing.js';", "import './a//b.js';"] {
            let err = visit_script_imports("assets/Main.mjs", statement, |path| Err(format!("Missing {path}"))).unwrap_err();
            assert!(!err.is_empty());
            if statement.contains("missing") { assert_eq!(err, "Missing assets/missing.js"); }
        }
    }
}
