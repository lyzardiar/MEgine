use super::*;
use crate::inspector_components::build_asset_inspector;
use std::fs;

fn fixture() -> (me_project::StagingDir, EditorState) {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/speedtext");
    fs::create_dir_all(&scratch).unwrap();
    let stage = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let project = stage.path().to_owned();
    let assets = project.join("assets");
    fs::create_dir(&assets).unwrap();
    (stage, EditorState::for_project(project, assets))
}

fn build(state: &EditorState, path: &Path) -> UiTree {
    let mut tree = UiTree::new();
    let body = build_asset_inspector(&mut tree, state, path, 200.0, 480.0);
    tree.set_root(body);
    tree.compute_layout(200.0, 480.0);
    tree
}

fn label<'a>(tree: &'a UiTree, name: &str) -> Option<&'a str> {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == name => Some(text.as_str()),
        _ => None,
    })
}

fn ready(state: &EditorState, path: &Path) -> UiTree {
    let started = Instant::now();
    loop {
        let tree = build(state, path);
        if label(&tree, "AssetCodePreview::h") != Some("Loading source…") { return tree; }
        assert!(started.elapsed() < Duration::from_secs(5), "source worker timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn txt_preview_virtualizes_narrow_inspector_and_scrolls_to_last_line() {
    let (_stage, mut state) = fixture();
    let path = state.assets_root.join("Notes.TXT");
    let lines = (1..=2000).map(|i| format!("line {i}")).collect::<Vec<_>>();
    fs::write(&path, lines.join("\r\n")).unwrap();
    let tree = ready(&state, &path);
    assert_eq!(label(&tree, "AssetCode::n0"), Some("1"));
    assert_eq!(label(&tree, "AssetCode::l0"), Some("line 1"));
    assert_eq!(label(&tree, "AssetCode::l1999"), None);
    let content = crate::workspace::find_rect(&tree, "InspectorContent").unwrap();
    assert!(content.height >= 2000.0 * ROW);
    crate::panels::set_scroll_max(&state, 3, content.height - 480.0 + 16.0);
    crate::controls_ctx::route_wheel_scroll([75.0, 350.0],
        winit::event::MouseScrollDelta::LineDelta(0.0, -1000.0),
        Some(&tree), &mut state, &mut me_app::App::new());
    assert!(state.insp_scroll > 1900.0 * ROW);
    let last = build(&state, &path);
    assert_eq!(label(&last, "AssetCode::l0"), None);
    assert_eq!(label(&last, "AssetCode::n1999"), Some("2000"));
    assert_eq!(label(&last, "AssetCode::l1999"), Some("line 2000"));
    for view in [&tree, &last] {
        let rows = view.iter().filter(|(_, node)| node.name.starts_with("AssetCode::l")).collect::<Vec<_>>();
        assert!(rows.len() <= 28);
        for (_, node) in rows {
            let rect = node.computed_rect;
            assert!(rect.y < 480.0 && rect.y + rect.height > 0.0);
            assert!(rect.x >= GUTTER && rect.x + rect.width <= 200.0);
        }
    }
    fs::write(&path, "short").unwrap();
    let short = ready(&state, &path);
    assert_eq!(label(&short, "AssetCode::l0"), Some("short"));
    assert_eq!(crate::workspace::find_rect(&short, "InspectorContent").unwrap().y, 0.0);
}

#[test]
fn source_preview_preserves_script_actions_and_skips_specialized_viewers() {
    let (_stage, state) = fixture();
    let script = state.assets_root.join("Behaviour.ts");
    fs::write(&script, "// source").unwrap();
    let tree = ready(&state, &script);
    for id in ["AssetOpenScriptExternalBtn", "AssetReloadSchemaBtn", "DbgRebuildCacheBtn"] {
        let action = crate::workspace::find_rect(&tree, id).unwrap();
        let source = crate::workspace::find_rect(&tree, "AssetCodePreview").unwrap();
        assert!(action.y + action.height <= source.y);
    }
    assert_eq!(label(&tree, "AssetCode::l0"), Some("// source"));
    for filename in ["Demo.mat.ron", "Demo.prefab.ron", "Demo.mscene.ron"] {
        let path = state.assets_root.join(filename);
        fs::write(&path, "private document").unwrap();
        assert!(crate::workspace::find_rect(&build(&state, &path), "AssetCodePreview").is_none());
    }
}

#[test]
fn source_preview_discards_stale_replies_and_same_size_replacements() {
    let (_stage, state) = fixture();
    let a = state.assets_root.join("a.md");
    let b = state.assets_root.join("b.md");
    fs::write(&a, "old").unwrap();
    fs::write(&b, "new").unwrap();
    let old_time = a.metadata().unwrap().modified().unwrap();
    fs::File::options().write(true).open(&b).unwrap().set_modified(old_time).unwrap();

    let first = build(&state, &a);
    assert_eq!(label(&first, "AssetCodePreview::h"), Some("Loading source…"));
    let next = build(&state, &b);
    assert_eq!(label(&next, "AssetCode::l0"), None);
    let tree = ready(&state, &a);
    assert_eq!(label(&tree, "AssetCode::l0"), Some("old"));
    fs::rename(&b, &a).unwrap();
    let replacement = build(&state, &a);
    assert_eq!(label(&replacement, "AssetCode::l0"), None);
    let tree = ready(&state, &a);
    assert_eq!(label(&tree, "AssetCode::l0"), Some("new"));
    fs::remove_file(&a).unwrap();
    let missing = build(&state, &a);
    assert_eq!(label(&missing, "AssetCodePreview::h"), Some(UNAVAILABLE));
    assert_eq!(label(&missing, "AssetCode::l0"), None);
}

#[test]
fn source_preview_reuses_wrapped_rows_only_for_matching_bytes_and_width() {
    let (_stage, state) = fixture();
    let path = state.assets_root.join("large.ron");
    fs::write(&path, "a".repeat(256 * 1024)).unwrap();
    let key = || Key {
        project: state.project_root.clone(), path: path.clone(),
        stamp: FileStamp::observe(&path).unwrap(), columns: 64,
    };
    let mut reuse = None;
    let view = source::load(&key(), &mut reuse).unwrap();
    assert_eq!(view.title, "Source · truncated");
    assert_eq!(view.rows.iter().map(|row| row.text.len()).sum::<usize>(), 128 * 1024);
    assert!(Arc::ptr_eq(&view, &source::load(&key(), &mut reuse).unwrap()));
    let narrow = source::load(&Key { columns: 32, ..key() }, &mut reuse).unwrap();
    assert_eq!(narrow.rows.len(), 2 * view.rows.len());
    fs::write(&path, "b".repeat(256 * 1024)).unwrap();
    let changed = source::load(&Key { columns: 32, ..key() }, &mut reuse).unwrap();
    assert_eq!(changed.rows[0].text, "b".repeat(32));
}

#[test]
fn source_preview_blocks_external_paths_and_redirected_asset_directories() {
    let (_stage, mut state) = fixture();
    let outside = state.project_root.join("outside.ts");
    fs::write(&outside, "private").unwrap();
    for path in [&outside, &state.assets_root.join("..").join("outside.ts")] {
        let tree = build(&state, path);
        assert_eq!(label(&tree, "AssetCodePreview::h"), Some(BLOCKED));
        assert!(crate::workspace::find_rect(&tree, "ScriptSchemaCard").is_none());
    }
    let real = state.assets_root.join("real");
    let alias = state.assets_root.join("alias");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("note.txt"), "internal").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real, &alias).unwrap();
    #[cfg(windows)]
    {
        // A junction exercises the reparse-point guard without Developer Mode.
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J", "alias", "real"])
            .current_dir(me_project::cache_paths::to_display_path(&state.assets_root))
            .creation_flags(0x0800_0000).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
    let linked = alias.join("note.txt");
    assert_eq!(metadata(&state, &linked).err(), Some(BLOCKED));
    state.assets_root = alias;
    assert_eq!(metadata(&state, &linked).err(), Some(BLOCKED));
    let key = Key { project: state.project_root.clone(), path: linked.clone(),
        stamp: FileStamp::observe(&linked).unwrap(), columns: 32 };
    assert_eq!(source::load(&key, &mut None).err(), Some(BLOCKED));
}

#[test]
fn source_capture_waits_only_for_current_visible_request_and_renders_error_state() {
    let (_stage, state) = fixture();
    let old = state.assets_root.join("old.txt");
    let current = state.assets_root.join("current.txt");
    let bad = state.assets_root.join("bad.txt");
    fs::write(&old, "old").unwrap();
    fs::write(&current, "visible").unwrap();
    fs::write(&bad, b"invalid\0binary").unwrap();

    let old_tree = build(&state, &old);
    assert_eq!(label(&old_tree, "AssetCodePreview::h"), Some("Loading source…"));
    let pending = build(&state, &current);
    assert!(!settle_for_capture(&UiTree::new(), Duration::ZERO));
    assert!(settle_for_capture(&pending, Duration::from_secs(5)));
    let tree = build(&state, &current);
    assert_eq!(label(&tree, "AssetCode::l0"), Some("visible"));
    assert!(!settle_for_capture(&tree, Duration::ZERO));
    assert!(settle_for_capture(&build(&state, &bad), Duration::from_secs(5)));
    let tree = build(&state, &bad);
    assert_eq!(label(&tree, "AssetCodePreview::h"), Some("Binary or non-UTF-8"));
    assert_eq!(label(&tree, "AssetCode::l0"), None);
}
