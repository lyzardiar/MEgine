use super::*;
use std::{fs, path::Path};

const A: &str = "assets/a.ts";
const B: &str = "assets/b.js";
const DRAFT: &str = "// draft\r\nexport const speed = 1;\r\n";
const SAVED: &str = "const icon = '🚀'; speed + speed;\r\n";

fn project() -> (me_project::StagingDir, EditorState) {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/code-language");
    fs::create_dir_all(&parent).unwrap();
    let stage = me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    fs::write(root.join(A), "export const speed = 1;\r\n").unwrap();
    fs::write(root.join(B), format!("\u{feff}{SAVED}")).unwrap();
    let mut state = EditorState::for_project(root, assets);
    let mut doc = Document::load(&state, &state.project_root.join(A)).unwrap();
    doc.buffer.insert("// draft\r\n");
    state.code.docs.push(doc);
    (stage, state)
}

fn preview(state: &mut EditorState) {
    let edit = |path: &str, line, column| Diagnostic {
        path: Some(path.into()), line: Some(line), column: Some(column), old: Some("speed".into()), replacement: Some("速度".into()), ..Diagnostic::default()
    };
    let report = Report {
        total: 3, diagnostics: vec![edit(A, 2, 14), edit(B, 1, 28), edit(B, 1, 20)],
        versions: [(A.into(), edits::version(DRAFT)), (B.into(), edits::version(SAVED))].into(), limited: None,
    };
    let tabs = state.code.docs.iter().map(|doc| (doc.relative.clone(), (doc.buffer.revision, doc.saved_stamp()))).collect();
    *state.code.diagnostics.get_mut() = Check { shown: true, action: Action::Rename, tabs, result: Some(Ok(report)), ..Check::default() };
}

fn confirm_matching_preview(state: &mut EditorState) {
    let check = state.code.diagnostics.get_mut();
    check.approval = check.report().cloned();
    finish_rename(state);
}

#[test]
fn project_rename_revalidates_the_entire_reference_set_before_changing_any_tab() {
    let (_stage, mut state) = project();
    preview(&mut state);
    let check = state.code.diagnostics.get_mut();
    check.approval = check.report().cloned();
    let updated = check.result.as_mut().unwrap().as_mut().unwrap();
    updated.total += 1;
    updated.diagnostics.push(Diagnostic { path: Some("assets/new.ts".into()), ..Diagnostic::default() });
    finish_rename(&mut state);
    assert!(state.code.diagnostics.get_mut().changed);
    assert_eq!(state.code.docs.len(), 1);
    assert_eq!(state.code.docs[0].buffer.text, DRAFT);
}

#[test]
fn project_rename_requires_visible_confirmation_and_undo_preserves_previous_drafts() {
    let (_stage, mut state) = project();
    preview(&mut state);
    command(&mut state, "CodeTsClose");
    command(&mut state, "CodeRenameApply");
    assert_eq!(state.code.docs.len(), 1);
    assert_eq!(state.code.docs[0].buffer.text, DRAFT);
    preview(&mut state);
    confirm_matching_preview(&mut state);
    assert_eq!(state.code.docs.len(), 2);
    assert_eq!(state.code.docs[0].buffer.text, DRAFT.replace("speed", "速度"));
    assert_eq!(state.code.docs[1].buffer.text, SAVED.replace("speed", "速度"));
    assert!(state.code.docs.iter().all(Document::dirty));
    assert_eq!(fs::read_to_string(state.project_root.join(B)).unwrap(), format!("\u{feff}{SAVED}"));
    for doc in &mut state.code.docs { doc.buffer.undo(); }
    assert_eq!(state.code.docs[0].buffer.text, DRAFT);
    assert_eq!(state.code.docs[1].buffer.text, SAVED);
    assert!(!state.code.docs[1].dirty());
}

#[test]
fn project_rename_rejects_stale_tabs_disk_changes_and_invalid_spans_without_partial_edits() {
    for case in ["revision", "disk", "closed", "overlap", "path", "partial"] {
        let (_stage, mut state) = project();
        preview(&mut state);
        let report = state.code.diagnostics.get_mut().result.as_mut().unwrap().as_mut().unwrap();
        match case {
            "revision" => {
                state.code.docs[0].buffer.insert("x");
                state.code.docs[0].buffer.undo();
            }
            "disk" => fs::write(state.project_root.join(A), "external").unwrap(),
            "closed" => fs::write(state.project_root.join(B), SAVED.replace("icon", "note")).unwrap(),
            "overlap" => report.diagnostics[1].column = Some(20),
            "path" => {
                report.versions.remove(B);
                report.versions.insert("../b.js".into(), edits::version(SAVED));
                for item in &mut report.diagnostics[1..] { item.path = Some("../b.js".into()); }
            }
            "partial" => report.total += 1,
            _ => unreachable!(),
        }
        confirm_matching_preview(&mut state);
        assert_eq!(state.code.docs.len(), 1, "{case}");
        assert_eq!(state.code.docs[0].buffer.text, DRAFT, "{case}");
    }
}

#[test]
fn project_locations_navigate_dirty_and_closed_tabs_with_utf16_columns() {
    let (_stage, mut state) = project();
    preview(&mut state);
    command(&mut state, "CodeTsJump");
    assert_eq!(state.code.docs[0].buffer.caret, DRAFT.find("speed").unwrap());
    command(&mut state, "CodeTsNext");
    command(&mut state, "CodeTsJump");
    assert_eq!(state.code.active, 1);
    assert_eq!(state.code.docs[1].buffer.caret, SAVED.rfind("speed").unwrap());
    assert_eq!(state.code.docs[0].buffer.text, DRAFT);
}

#[test]
fn project_cancel_releases_pending_query_and_ignores_late_previews() {
    let (_stage, mut state) = project();
    preview(&mut state);
    let check = state.code.diagnostics.get_mut();
    let lifetime = Arc::downgrade(&check.lifetime);
    let (tx, rx) = mpsc::channel();
    let pending = check.result.take().unwrap();
    check.request = Some(rx);
    command(&mut state, "CodeTsClose");
    assert!(lifetime.upgrade().is_none());
    assert!(tx.send(pending).is_err());
    command(&mut state, "CodeRenameApply");
    assert_eq!(state.code.docs[0].buffer.text, DRAFT);
    assert_eq!(state.code.docs.len(), 1);
}

#[test]
fn project_edit_releases_an_obsolete_worker_before_retry() {
    let (_stage, mut state) = project();
    preview(&mut state);
    let check = state.code.diagnostics.get_mut();
    let lifetime = Arc::downgrade(&check.lifetime);
    let (tx, rx) = mpsc::channel();
    let pending = check.result.take().unwrap();
    check.request = Some(rx);
    state.code.docs[0].buffer.insert("x");
    check.poll(&state.code.docs);
    assert!(check.changed && check.request.is_none() && !check.can_apply());
    assert!(lifetime.upgrade().is_none());
    assert!(tx.send(pending).is_err());
}

#[test]
fn typescript_check_without_compiler_reports_original_syntax_location() {
    let (stage, _) = project();
    let path = "assets/malformed.ts";
    let file = stage.path().join(path);
    let owner = Arc::new(());
    let run = |dirty| {
        let request = worker::Request { action: Action::Diagnostics, entry: path.into(), assets: "assets".into(), caret: 0, rename: String::new(), overlays: Vec::new(), dirty };
        worker::run(stage.path(), Arc::new(request), Arc::downgrade(&owner)).unwrap()
    };
    fs::write(&file, "export const x: = 1;").unwrap();
    let report = run(false);
    assert_eq!(report.limited.as_deref(), Some("Syntax only · Project TypeScript compiler unavailable"));
    assert_eq!(report.total, 1);
    let diagnostic = &report.diagnostics[0];
    assert_eq!((diagnostic.path.as_deref(), diagnostic.line, diagnostic.column), (Some(path), Some(1), Some(17)));
    let draft = run(true);
    assert!(draft.limited.unwrap().contains("Only saved TypeScript"));
    assert_eq!(draft.total, 0);
    fs::write(&file, "export const x: number = 1;").unwrap();
    assert_eq!(run(false).total, 0);
    assert!(!stage.path().join("Library").exists());
}
