use super::*;
use crate::script_debug_ui::{jump_command_with, tests::Fixture};
use me_script::ScriptLogOrigin;
use std::fs;

const ENTRY: &str = "CreatorScripts/assets/角色/Pair Page.ts";
const HELPER: &str = "CreatorScripts/shared/Helper.ts";
const BUNDLE: &str = "assets/scripts/creator/PairPage.js";

fn write(root: &Path, relative: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "// fixture").unwrap();
}

#[test]
fn creator_console_source_exception_and_stack_keep_individual_ts_files_and_positions() {
    let project = Fixture::new();
    let mut state = project.state();
    for path in [ENTRY, HELPER, BUNDLE] { write(&project.0, path); }
    let origin = ScriptLogOrigin {
        script_path: BUNDLE.into(),
        source_location: Some(SourceLocation { script_path: ENTRY.into(), line: 12, col: 7 }),
        stack_trace: format!("at helper ({HELPER}:8:3)\nat caller ({ENTRY}:4:0)"),
        ..Default::default()
    };
    // Project can still reveal the imported asset even though IDE navigation goes to TypeScript.
    assert_eq!(crate::inspector_panel::script_console::locatable_script(&state, &origin), Some(BUNDLE));
    state.clear_console();
    state.push_console("ERR", "mapped exception".into(), Some(origin), false);
    for (id, alt_double, file, line, col) in [
        ("ConsoleOpenIdeBtn", false, ENTRY, 12, 7),
        ("ConsoleRow_0", true, ENTRY, 12, 7),
        ("ConsoleStackRow_0", false, HELPER, 8, 3),
        ("ConsoleStackRow_1", false, ENTRY, 4, 1),
    ] {
        let mut opened = false;
        assert!(jump_command_with(&mut state, id, alt_double, |state, location| {
            open_source_with(state, location, |args| {
                assert_eq!(args[0], "--reuse-window");
                assert_eq!(args[1], "--goto");
                let expected = display_path(project.0.join(file).canonicalize().unwrap());
                assert_eq!(args[2].to_string_lossy(), format!("{}:{line}:{col}", expected.display()));
                opened = true;
                Ok(())
            }, |_| panic!("unexpected association"), |_| panic!("unexpected clipboard write"));
        }));
        assert!(opened, "{id}");
    }
    let source = SourceLocation { script_path: ENTRY.into(), line: 19, col: 0 };
    open_source_with(&mut state, &source, |_| Err(io::ErrorKind::NotFound.into()),
        |path| path.ends_with(ENTRY), |text| text == format!("{ENTRY}:19 (col ?)"));
    assert_eq!(state.clipboard_text, format!("{ENTRY}:19 (col ?)"));
    fs::remove_file(project.0.join(HELPER)).unwrap();
    assert!(jump_command_with(&mut state, "ConsoleStackRow_0", false, |state, location| {
        open_source_with(state, location, |_| panic!("deleted source"), |_| panic!("association"), |_| panic!("clipboard"));
    }));
    assert!(state.status_message.contains(HELPER));
    assert!(navigable_source(&state, BUNDLE).is_some());
}

#[test]
fn creator_console_source_rejects_invalid_paths_sizes_and_aliases_on_both_asset_mounts() {
    let project = Fixture::new();
    let mut state = project.state();
    for path in [ENTRY, "CreatorScripts/types.d.ts", "CreatorScripts/v.D.ts", "CreatorScripts/native.js",
        "CreatorScripts/.private.ts", "other.ts", "assets/native.ts"] { write(&project.0, path); }
    fs::hard_link(project.0.join("other.ts"), project.0.join("CreatorScripts/hard.ts")).unwrap();
    let large = project.0.join("CreatorScripts/Large.ts");
    let file = fs::File::create(&large).unwrap();
    file.set_len(4 * 1024 * 1024).unwrap();
    assert!(navigable_source(&state, "CreatorScripts/Large.ts").is_some());
    file.set_len(4 * 1024 * 1024 + 1).unwrap();
    drop(file);
    for mount in [project.0.join("assets"), project.0.clone()] {
        state.assets_root = mount;
        for path in ["CreatorScripts/types.d.ts", "CreatorScripts/v.D.ts", "CreatorScripts/native.js",
            "CreatorScripts/.private.ts", "CreatorScripts/../other.ts", "CreatorScripts//hard.ts", "CreatorScripts/hard.ts",
            "CreatorScripts/Large.ts", "CreatorScripts/missing.ts", "CreatorScripts/file.ts:stream", "CreatorScripts/file\n.ts",
            "./CreatorScripts/types.d.ts", r"CreatorScripts\hard.ts"] {
            assert!(navigable_source(&state, path).is_none(), "{path:?}");
        }
        assert!(navigable_source(&state, large.to_str().unwrap()).is_none());
        assert!(navigable_source(&state, "assets/native.ts").is_some());
    }
}

#[test]
fn creator_console_source_rejects_linked_directories_even_inside_the_project() {
    let project = Fixture::new();
    let state = project.state();
    let sources = project.0.join("CreatorScripts");
    write(&sources, "real/Source.ts");
    #[cfg(unix)]
    std::os::unix::fs::symlink(sources.join("real"), sources.join("alias")).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let result = Command::new("cmd.exe").args(["/d", "/c", "mklink", "/J", "alias", "real"])
            .current_dir(me_project::cache_paths::to_display_path(&sources)).creation_flags(0x0800_0000).output().unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    }
    assert!(navigable_source(&state, "CreatorScripts/real/Source.ts").is_some());
    assert!(navigable_source(&state, "CreatorScripts/alias/Source.ts").is_none());
    write(&sources.join("real"), "CreatorScripts/Nested.ts");
    let linked_root = sources.join("alias");
    let linked = EditorState::for_project(linked_root.clone(), linked_root.join("assets"));
    assert!(navigable_source(&linked, "CreatorScripts/Nested.ts").is_none());
}
