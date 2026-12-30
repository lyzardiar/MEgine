use super::{CODE, Editor, EditorKeyInput, KeyCode, ModifiersState, NARROW, Path, Replay, Result, UiTree, WidgetKind, fs, has_rect, label, require, required_rect, thread};
use std::time::{Duration, Instant};

const PROVIDER: &str = "assets/scripts/a-provider.ts";
const CONSUMER: &str = "assets/scripts/z-consumer.ts";
const PROVIDER_DISK: &str = "export const diskOnly = 1;";
const PROVIDER_DRAFT: &str = "export const speed = 1;";
const CONSUMER_DISK: &str = "const broken: string = speed;\nimport { speed } from './a-provider';\n";
const SUMMARY: &str = "CodeTsSummary::label";
const DETAILS: &str = "CodeTsDetails::message";
const JUMP: &str = "CodeTsJump";
const CLOSE: &str = "CodeTsClose";
const NAME: &str = "CodeRenameInput";
const PREVIEW: &str = "CodeRenamePreview";
const APPLY: &str = "CodeRenameApply";
const PROVIDER_TAB: &str = "CodeTab_0";
const CONSUMER_TAB: &str = "CodeTab_1";

pub(super) fn prepare(root: &Path, trusted_lib: &Path) -> Result {
    let trusted_lib = trusted_lib.canonicalize()?;
    let compiler = trusted_lib.join("typescript.js");
    require(fs::symlink_metadata(&compiler)?.is_file(), "Expected a regular typescript.js in the trusted TypeScript lib directory")?;
    let lib = root.join("node_modules/typescript/lib");
    fs::create_dir_all(&lib)?;
    fs::copy(compiler, lib.join("typescript.js"))?;
    for entry in fs::read_dir(trusted_lib)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_str().is_some_and(|name| name.starts_with("lib.") && name.ends_with(".d.ts")) && entry.file_type()?.is_file() {
            fs::copy(entry.path(), lib.join(name))?;
        }
    }
    require(lib.join("lib.es2022.full.d.ts").is_file(), "The trusted TypeScript lib directory must include the ES2022 standard library")?;
    fs::write(root.join(PROVIDER), PROVIDER_DISK)?;
    fs::write(root.join(CONSUMER), CONSUMER_DISK)?;
    Ok(())
}

fn confirm_rename(editor: &mut Editor) -> Result {
    editor.click(APPLY)?;
    let deadline = Instant::now() + Duration::from_secs(65);
    loop {
        crate::code_editor::finish_rename(&mut editor.state);
        let tree = editor.tree();
        if label(&tree, SUMMARY).is_none_or(|text| !text.ends_with("Querying project…")) {
            crate::code_editor::finish_rename(&mut editor.state);
            return Ok(());
        }
        require(Instant::now() < deadline, "Timed out rechecking rename references")?;
        thread::sleep(Duration::from_millis(25));
    }
}

impl Replay<'_> {
    pub(super) fn language(&mut self, editor: &mut Editor, root: &Path) -> Result {
        editor.click("Menu_Window")?;
        editor.click("Win_Code")?;
        editor.click("CodeExplorerDir_assets")?;
        editor.click("CodeExplorerDir_assets/scripts")?;
        editor.click(&format!("CodeExplorerFile_{PROVIDER}"))?;
        editor.click(CODE)?;
        editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
        type_text(editor, PROVIDER_DRAFT);
        check_rows(editor, PROVIDER_TAB, PROVIDER_DRAFT, true)?;
        editor.click(&format!("CodeExplorerFile_{CONSUMER}"))?;
        check_rows(editor, CONSUMER_TAB, CONSUMER_DISK, false)?;
        editor.click(CODE)?;
        place_on_symbol(editor, CONSUMER_DISK, "speed");

        editor.key(KeyCode::F12, ModifiersState::empty());
        self.language_query(editor, "definition", "Definition · 1/1 · F12 to open")?;
        check_jump(&editor.tree(), PROVIDER, "1:14")?;
        self.frame(editor, "01-definition", &[CODE, SUMMARY, DETAILS, JUMP])?;
        editor.key(KeyCode::F12, ModifiersState::empty());
        check_rows(editor, PROVIDER_TAB, PROVIDER_DRAFT, true)?;
        check_label(&editor.tree(), "CodeStatus::position", "Ln 1, Col 14")?;

        editor.click(CONSUMER_TAB)?;
        editor.key(KeyCode::F12, ModifiersState::SHIFT);
        self.language_query(editor, "references", "References · 1/3")?;
        check_jump(&editor.tree(), CONSUMER, "1:24")?;
        editor.click("CodeTsNext")?;
        check_jump(&editor.tree(), CONSUMER, "2:10")?;
        editor.click("CodeTsNext")?;
        check_jump(&editor.tree(), PROVIDER, "1:14")?;
        self.frame(editor, "02-references", &[CODE, SUMMARY, DETAILS, JUMP, "CodeTsPrev", CLOSE])?;
        editor.click(CLOSE)?;
        editor.click(PROVIDER_TAB)?;

        self.size = NARROW;
        editor.resize(NARROW);
        require(!has_rect(&editor.tree(), super::EXPLORER), "The narrow Code workspace left Explorer over the editor")?;
        editor.key(KeyCode::F2, ModifiersState::empty());
        self.frame(editor, "03-narrow-rename-input", &[CODE, NAME, PREVIEW, "CodeRenameCancel"])?;
        editor.click(NAME)?;
        type_text(editor, "velocity");
        editor.click(PREVIEW)?;
        self.language_query(editor, "rename", "Rename · 1/3 · 2 files")?;
        check_rows(editor, PROVIDER_TAB, PROVIDER_DRAFT, true)?;
        require(!has_rect(&editor.tree(), "CodeTab_1::dirty"), "Rename preview edited the consumer before confirmation")?;
        check_label(&editor.tree(), DETAILS, "speed → velocity")?;
        self.frame(editor, "04-narrow-rename-preview", &[CODE, SUMMARY, DETAILS, APPLY, CLOSE])?;
        let added = root.join("assets/scripts/new-reference.ts");
        fs::write(&added, "import { speed } from './a-provider'; console.log(speed);\n")?;
        confirm_rename(editor)?;
        check_label(&editor.tree(), SUMMARY, "Source changed · Run the query again")?;
        check_rows(editor, PROVIDER_TAB, PROVIDER_DRAFT, true)?;
        require(!has_rect(&editor.tree(), "CodeTab_1::dirty"), "A new reference did not block the entire rename")?;
        fs::remove_file(added)?;
        self.report["new_reference_rejected"] = true.into();
        place_on_symbol(editor, PROVIDER_DRAFT, "speed");
        editor.key(KeyCode::F2, ModifiersState::empty());
        type_text(editor, "velocity");
        editor.key(KeyCode::Enter, ModifiersState::empty());
        self.language_query(editor, "retry", "Rename · 1/3 · 2 files")?;
        confirm_rename(editor)?;
        check_label(&editor.tree(), "CodeStatus::message", "Renamed 3 occurrences in 2 unsaved tabs · Save each tab to publish")?;
        let provider = PROVIDER_DRAFT.replace("speed", "velocity");
        let consumer = CONSUMER_DISK.replace("speed", "velocity");
        check_rows(editor, PROVIDER_TAB, &provider, true)?;
        editor.click(CONSUMER_TAB)?;
        check_rows(editor, CONSUMER_TAB, &consumer, true)?;
        check_disk(root, CONSUMER_DISK)?;
        self.frame(editor, "05-renamed-drafts", &[CODE, "CodeTab_0::dirty", "CodeTab_1::dirty"])?;

        editor.key(KeyCode::KeyM, ModifiersState::CONTROL | ModifiersState::SHIFT);
        self.language_query(editor, "diagnostics", "JS/TS · 1 errors · 1/1")?;
        check_jump(&editor.tree(), CONSUMER, "1:7")?;
        check_label(&editor.tree(), DETAILS, "TS2322 · Type 'number' is not assignable to type 'string'.")?;
        self.frame(editor, "06-narrow-diagnostics", &[CODE, SUMMARY, DETAILS, JUMP, CLOSE])?;
        editor.click(JUMP)?;
        check_label(&editor.tree(), "CodeStatus::position", "Ln 1, Col 7")?;
        editor.click(CLOSE)?;

        editor.click(PROVIDER_TAB)?;
        place_on_symbol(editor, &provider, "velocity");
        editor.key(KeyCode::F2, ModifiersState::empty());
        type_text(editor, "tempo");
        editor.key(KeyCode::Enter, ModifiersState::empty());
        self.language_query(editor, "conflict_preview", "Rename · 1/3 · 2 files")?;
        let external = format!("{CONSUMER_DISK}// external change\n");
        fs::write(root.join(CONSUMER), &external)?;
        confirm_rename(editor)?;
        let tree = editor.tree();
        let conflict = "File or parent directory changed on disk. Reload to review the current copy.";
        check_label(&tree, SUMMARY, conflict)?;
        require(!has_rect(&tree, APPLY), "The stale rename preview still offered Apply")?;
        self.report["conflict"] = serde_json::json!(conflict);
        self.frame(editor, "07-conflict-rejected", &[CODE, SUMMARY, CLOSE, "CodeTab_0::dirty", "CodeTab_1::dirty"])?;
        check_rows(editor, PROVIDER_TAB, &provider, true)?;
        editor.click(CONSUMER_TAB)?;
        check_rows(editor, CONSUMER_TAB, &consumer, true)?;
        check_disk(root, &external)
    }

    fn language_query(&mut self, editor: &mut Editor, action: &str, expected: &str) -> Result {
        let deadline = Instant::now() + Duration::from_secs(65);
        loop {
            let tree = editor.tree();
            let status = label(&tree, SUMMARY).ok_or("The TypeScript results panel did not open")?;
            if !status.ends_with("Querying project…") {
                check_label(&tree, SUMMARY, expected)?;
                self.report["queries"][action] = serde_json::json!(status);
                return Ok(());
            }
            require(Instant::now() < deadline, format!("Timed out waiting for the {action} TypeScript query"))?;
            thread::sleep(Duration::from_millis(25));
        }
    }
}

fn type_text(editor: &mut Editor, text: &str) {
    editor.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) });
}

fn place_on_symbol(editor: &mut Editor, source: &str, symbol: &str) {
    editor.key(KeyCode::Home, ModifiersState::CONTROL);
    for _ in 0..=source.find(symbol).expect("symbol in the replay fixture") { editor.key(KeyCode::ArrowRight, ModifiersState::empty()); }
}

fn check_label(tree: &UiTree, id: &str, expected: &str) -> Result {
    let actual = label(tree, id);
    require(actual == Some(expected), format!("{id} showed {actual:?}, expected {expected:?}"))
}

fn check_jump(tree: &UiTree, path: &str, position: &str) -> Result {
    let actual = tree.iter().find_map(|(_, node)| (node.name == JUMP).then_some(node.accessible_label.as_deref()).flatten());
    require(actual == Some(format!("Jump to {path}:{position}").as_str()), format!("Unexpected language result target {actual:?}; expected {path}:{position}"))
}

fn check_rows(editor: &mut Editor, tab: &str, expected: &str, dirty: bool) -> Result {
    let tree = editor.tree();
    required_rect(&tree, &format!("{tab}::active"))?;
    require(has_rect(&tree, &format!("{tab}::dirty")) == dirty, format!("{tab} has incorrect unsaved indicator"))?;
    for (row, expected) in expected.lines().enumerate() {
        let prefix = format!("CodeBody::row_{row}_");
        let mut segments = tree.iter().filter_map(|(_, node)| {
            let WidgetKind::Label { text, .. } = &node.kind else { return None; };
            Some((node.name.strip_prefix(&prefix)?.parse::<usize>().ok()?, text.as_str()))
        }).collect::<Vec<_>>();
        segments.sort_unstable_by_key(|segment| segment.0);
        let mut actual = String::new();
        for (column, text) in segments {
            actual.extend(std::iter::repeat_n(' ', column.saturating_sub(actual.len())));
            actual.push_str(text);
        }
        require(actual == expected, format!("{tab} line {} showed {actual:?}, expected {expected:?}", row + 1))?;
    }
    Ok(())
}

fn check_disk(root: &Path, consumer: &str) -> Result {
    require(fs::read_to_string(root.join(PROVIDER))? == PROVIDER_DISK && fs::read_to_string(root.join(CONSUMER))? == consumer,
        "Language actions changed a file on disk")
}
