use super::Document;
use crate::{kit, state::EditorState, theme_ext::pk};
use me_script::{RawJsSourceLoader, ScriptError};
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};
use std::{io::Read, path::{Path, PathBuf}, process::{Command, Stdio}, sync::mpsc, thread, time::{Duration, Instant}};

pub(super) const HEIGHT: f32 = 44.0;

#[derive(serde::Deserialize)]
struct Diagnostic {
    code: Option<u32>,
    message: String,
    path: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
}

#[derive(serde::Deserialize)]
struct Report {
    total: usize,
    diagnostics: Vec<Diagnostic>,
    #[serde(skip)]
    limited: Option<String>,
}

#[derive(Default)]
pub(super) struct Check {
    request: Option<mpsc::Receiver<Result<Report, String>>>,
    result: Option<Result<Report, String>>,
    shown: bool,
    changed: bool,
    selected: usize,
}

impl Check {
    pub(super) fn visible(&self) -> bool { self.shown }

    pub(super) fn invalidate(&mut self) { self.changed = true; }

    fn poll(&mut self) {
        self.result = Some(match self.request.as_ref().map(mpsc::Receiver::try_recv) {
            Some(Ok(result)) => result,
            Some(Err(mpsc::TryRecvError::Disconnected)) => Err("TypeScript check did not complete".into()),
            _ => return,
        });
        self.request = None;
    }

    fn stale(&self, docs: &[Document]) -> bool {
        self.changed || docs.iter().any(|doc| doc.ext == "ts" && doc.dirty())
    }
}

pub(super) fn command(state: &mut EditorState, name: &str) -> bool {
    let code = &mut state.code;
    let check = code.diagnostics.get_mut();
    match name {
        "CodeTypeScriptCheck" => {
            let Some(doc) = code.docs.get(code.active).filter(|doc| doc.ext == "ts") else { return true; };
            check.poll();
            if check.request.is_some() { check.shown = true; return true; }
            if code.docs.iter().any(|doc| doc.ext == "ts" && doc.dirty()) { code.status = "Save TypeScript edits before checking".into(); return true; }
            code.status.clear();
            let source = doc.path.clone();
            let root = state.project_root.clone();
            let relative = doc.relative.clone();
            let redraw = code.diagnostics_redraw.clone();
            let (tx, rx) = mpsc::channel();
            *check = Check { shown: true, ..Check::default() };
            match thread::Builder::new().name("me-editor-ts-check".into()).spawn(move || {
                if tx.send(run(&root, &source, &relative)).is_ok() && let Some(redraw) = redraw { redraw(); }
            }) {
                Ok(_) => check.request = Some(rx),
                Err(error) => check.result = Some(Err(format!("Could not start TypeScript check · {error}"))),
            }
        }
        "CodeTsClose" => check.shown = false,
        "CodeTsPrev" | "CodeTsNext" | "CodeTsJump" => {
            check.poll();
            if check.stale(&code.docs) { return true; }
            let Some(Ok(report)) = &check.result else { return true; };
            match name {
                "CodeTsPrev" => check.selected = check.selected.saturating_sub(1),
                "CodeTsNext" => check.selected = (check.selected + 1).min(report.diagnostics.len().saturating_sub(1)),
                _ => if let Some(diagnostic) = report.diagnostics.get(check.selected) && let (Some(path), Some(line)) = (&diagnostic.path, diagnostic.line) {
                    let path = state.project_root.join(path);
                    let column = diagnostic.column.unwrap_or(1);
                    super::jump(state, &path, line, column);
                },
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let mut check = state.code.diagnostics.borrow_mut();
    check.poll();
    let row = kit::row(tree, "CodeTsSummary", 22.0, 4.0, [6.0; 2]);
    let (summary, tint, current, count) = if check.stale(&state.code.docs) { ("TypeScript inputs changed · run the check again".into(), pk::WARN, None, 0) }
        else if check.request.is_some() { ("Checking saved TypeScript…".into(), pk::MUTED, None, 0) }
        else if let Some(Ok(report)) = &check.result {
            let errors = report.total;
            let current = report.diagnostics.get(check.selected);
            let count = report.diagnostics.len();
            let position = if count == 0 { String::new() } else { format!(" · {}/{}", check.selected + 1, count) };
            let (summary, tint) = if let Some(reason) = &report.limited { (format!("{reason}{position}"), pk::WARN) }
                else { (format!("TypeScript · {errors} errors{position}"), if errors == 0 { pk::OK } else { pk::ERR }) };
            (summary, tint, current, count)
        } else if let Some(Err(error)) = &check.result { (error.clone(), pk::ERR, None, 0) }
        else { ("Checking saved TypeScript…".into(), pk::MUTED, None, 0) };
    let label = kit::text_grow(tree, "CodeTsSummary::label", &summary, 11.0, tint, FontKind::SansSemibold);
    tree.add_child(row, label);
    for (id, glyph, hint, enabled) in [
        ("CodeTsPrev", ic::CHEVRON_UP, "Previous diagnostic", count > 0 && check.selected > 0),
        ("CodeTsNext", ic::CHEVRON_DOWN, "Next diagnostic", check.selected + 1 < count),
        ("CodeTsClose", ic::X, "Close TypeScript diagnostics", true),
    ] {
        let button = kit::icon_btn(tree, state, id, glyph, 20.0, 12.0, false, if enabled { pk::HI } else { pk::MUTED });
        tree.get_mut(button).unwrap().accessible_label = Some(hint.into());
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
    let details = kit::row(tree, "CodeTsDetails", 22.0, 4.0, [6.0; 2]);
    if let Some(diagnostic) = current {
        if let (Some(path), Some(line)) = (&diagnostic.path, diagnostic.line)
            && crate::asset_db::file_actions::text_path(state, &state.project_root.join(path)).is_some() {
            let file = Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(path);
            let button = kit::text_btn(tree, state, "CodeTsJump", None, &format!("{file}:{line}"), false, 20.0, false, false, pk::INFO);
            tree.get_mut(button).unwrap().accessible_label = Some(format!("Jump to {path}:{line}"));
            tree.add_child(details, button);
        }
        let text = diagnostic.code.map_or_else(|| diagnostic.message.clone(), |code| format!("TS{code} · {}", diagnostic.message));
        let label = kit::text_grow(tree, "CodeTsDetails::message", &text, 11.0, pk::ERR, FontKind::Sans);
        tree.add_child(details, label);
    }
    tree.add_child(parent, details);
}

fn run(root: &Path, source: &Path, relative: &str) -> Result<Report, String> {
    let root = root.canonicalize().map_err(|error| format!("TypeScript project unavailable · {error}"))?;
    let source = source.canonicalize().map_err(|error| format!("TypeScript source unavailable · {error}"))?;
    if !source.starts_with(&root) { return Err("TypeScript source is outside the project".into()); }
    let compiler = root.join("node_modules/typescript/lib/typescript.js").canonicalize().ok().filter(|path| path.starts_with(&root) && path.is_file());
    match (compiler, node_path(&root)) {
        (Some(compiler), Some(node)) => type_check(&node, &compiler, &root, &source),
        (None, _) => Ok(syntax_check(&root, relative, "Project TypeScript compiler unavailable")),
        (_, None) => Ok(syntax_check(&root, relative, "Node.js unavailable")),
    }
}

fn node_path(root: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "node.exe" } else { "node" };
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|path| path.is_absolute())
        .find_map(|path| path.join(name).canonicalize().ok().filter(|path| !path.starts_with(root) && path.is_file()))
}

fn type_check(node: &Path, compiler: &Path, root: &Path, source: &Path) -> Result<Report, String> {
    let mut command = Command::new(node);
    command.current_dir(root).arg("-e").arg(include_str!("diagnostics.cjs")).arg("--").arg(compiler).arg(root).arg(source)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    for key in ["NODE_OPTIONS", "NODE_PATH", "NODE_V8_COVERAGE", "NODE_COMPILE_CACHE", "NODE_REDIRECT_WARNINGS"] { command.env_remove(key); }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|error| format!("Could not start the TypeScript compiler · {error}"))?;
    let stdout = child.stdout.take().expect("piped TypeScript output");
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(2 * 1024 * 1024).read_to_end(&mut bytes).map(|_| bytes)
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => return Err(format!("TypeScript compiler process failed · {status}")),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("TypeScript check did not finish within 60 seconds".into());
            }
        }
    }
    let bytes = reader.join().map_err(|_| "Could not read TypeScript output")?.map_err(|error| error.to_string())?;
    serde_json::from_slice(&bytes).map_err(|error| format!("Invalid TypeScript diagnostics · {error}"))
}

fn syntax_check(root: &Path, path: &str, reason: &str) -> Report {
    if !me_asset::is_script_asset(Path::new(path)) {
        return Report { total: 0, diagnostics: Vec::new(), limited: Some(format!("Type checking unavailable · {reason}")) };
    }
    let result = RawJsSourceLoader::new(root).and_then(|loader| loader.check_typescript_syntax(path));
    let diagnostics: Vec<_> = result.err().map(|error| {
        let location = if let ScriptError::Fault(fault) = &error { fault.location.as_ref() } else { None };
        Diagnostic { code: None, message: error.to_string(), path: Some(location.map_or(path, |loc| &loc.script_path).into()), line: location.map(|loc| loc.line), column: location.map(|loc| loc.col) }
    }).into_iter().collect();
    Report { total: diagnostics.len(), diagnostics, limited: Some(format!("Syntax only · {reason}")) }
}

#[cfg(test)]
#[test]
fn typescript_check_without_compiler_reports_original_syntax_location() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/engine-roadmap/typescript-test");
    std::fs::create_dir_all(&root).unwrap();
    let stage = me_project::StagingDir::new(&root).unwrap();
    let path = "assets/malformed.ts";
    let file = stage.path().join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "export const x: = 1;").unwrap();
    let report = run(stage.path(), &file, path).unwrap();
    assert_eq!(report.limited.as_deref(), Some("Syntax only · Project TypeScript compiler unavailable"));
    assert_eq!(report.total, 1);
    let diagnostic = &report.diagnostics[0];
    assert_eq!((diagnostic.path.as_deref(), diagnostic.line, diagnostic.column), (Some(path), Some(1), Some(17)));
    std::fs::write(&file, "export const x: number = 1;").unwrap();
    assert_eq!(run(stage.path(), &file, path).unwrap().total, 0);
    assert!(!stage.path().join("Library").exists());
}
