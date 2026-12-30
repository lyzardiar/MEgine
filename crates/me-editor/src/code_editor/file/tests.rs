use super::*;
use std::fs;

fn stage() -> me_project::StagingDir {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/editor-code/file-tests");
    fs::create_dir_all(&parent).unwrap();
    me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap()
}

fn editor(stage: &me_project::StagingDir) -> EditorState {
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    EditorState::for_project(stage.path().to_owned(), assets)
}

#[test]
fn material_graph_saves_preserve_bom_crlf_and_metadata_and_refresh_the_text_tab() {
    let stage = stage();
    let mut state = editor(&stage);
    let path = state.assets_root.join("Tint.wgsl");
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    fs::write(&sidecar, b"same guid").unwrap();
    fs::write(&path, "\u{feff}old\r\n").unwrap();
    let tab = Document::load(&state, &path).unwrap();
    state.code.docs.push(tab);
    let mut source = ShaderSource::load(&state, &path).unwrap();
    for text in ["one", "two"] {
        source.save(&mut state, &format!("{text}\n")).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("\u{feff}{text}\r\n"));
        assert_eq!(fs::read(&sidecar).unwrap(), b"same guid");
        assert_eq!(state.code.docs[0].buffer.text, format!("{text}\r\n"));
        assert!(!state.code.docs[0].dirty());
    }
    state.code.docs[0].buffer.caret = 2;
    source.save(&mut state, "two\n").unwrap();
    assert_eq!(state.code.docs[0].buffer.caret, 2);
    assert!(source.save(&mut state, &"x".repeat(me_asset::surface_shader::MAX_BYTES)).is_err());
    assert_eq!(source.text(), "two\r\n");
}

#[test]
fn material_graph_protects_dirty_tabs_and_source_and_sidecar_revisions() {
    let stage = stage();
    let mut state = editor(&stage);
    let path = state.assets_root.join("Tint.wgsl");
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    fs::write(&path, "original").unwrap();
    let mut source = ShaderSource::load(&state, &path).unwrap();
    let mut tab = Document::load(&state, &path).unwrap();
    tab.buffer.insert("// draft");
    state.code.docs.push(tab);
    assert!(ShaderSource::load(&state, &path).is_err());
    assert!(source.save(&mut state, "local").is_err());
    assert!(state.code.docs[0].dirty());
    state.code.docs.clear();
    fs::write(&sidecar, "added").unwrap();
    assert!(source.save(&mut state, "local").is_err());
    let mut source = ShaderSource::load(&state, &path).unwrap();
    fs::write(&sidecar, "newer").unwrap();
    assert!(source.save(&mut state, "local").is_err());
    assert_eq!(source.text(), "original");
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    let mut source = ShaderSource::load(&state, &path).unwrap();
    fs::write(&path, "external").unwrap();
    assert!(source.save(&mut state, "local").is_err());
    assert!(source.save(&mut state, "original").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "external");
    assert_eq!(fs::read_to_string(&sidecar).unwrap(), "newer");
}

#[test]
fn opens_saves_and_reloads_unicode_text_with_bom_and_crlf() {
    let stage = stage();
    let state = editor(&stage);
    let path = state.assets_root.join("片段.JS");
    let original = "\u{feff}// 世界\r\nlet x = 1;\r\n";
    fs::write(&path, original).unwrap();
    let mut doc = Document::load(&state, &path).unwrap();
    assert_eq!(doc.name, "片段.JS");
    assert_eq!(doc.relative, "assets/片段.JS");
    assert_eq!(doc.ext, "js");
    assert_eq!(doc.buffer.text, "// 世界\r\nlet x = 1;\r\n");
    assert!(!doc.dirty());

    doc.buffer.insert("// new");
    doc.buffer.newline();
    assert!(doc.dirty());
    doc.buffer.undo();
    doc.buffer.undo();
    assert!(!doc.dirty());
    doc.buffer.redo();
    doc.buffer.redo();
    doc.save(&state.project_root, &state.assets_root).unwrap();
    assert!(!doc.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("\u{feff}// new\r\n{}", &original[BOM.len()..]));

    doc.buffer.undo();
    assert!(doc.dirty());
    doc.save(&state.project_root, &state.assets_root).unwrap();
    let reloaded = Document::load(&state, &doc.path).unwrap();
    assert_eq!(reloaded.buffer.text, doc.buffer.text);
    assert!(!reloaded.dirty());
}

#[test]
fn protects_edits_from_external_write_replacement_and_deletion() {
    let stage = stage();
    let state = editor(&stage);
    let path = state.assets_root.join("entry.js");
    fs::write(&path, "old").unwrap();
    let mut doc = Document::load(&state, &path).unwrap();
    doc.buffer.insert("local");

    fs::write(&path, "alt").unwrap();
    assert_eq!(doc.save(&state.project_root, &state.assets_root).unwrap_err(), CONFLICT);
    assert_eq!(fs::read_to_string(&path).unwrap(), "alt");

    let mut doc = Document::load(&state, &path).unwrap();
    doc.buffer.insert("local");
    fs::rename(&path, state.assets_root.join("other.js")).unwrap();
    fs::write(&path, "alt").unwrap();
    assert_eq!(doc.save(&state.project_root, &state.assets_root).unwrap_err(), CONFLICT);
    assert_eq!(fs::read_to_string(&path).unwrap(), "alt");

    fs::remove_file(&path).unwrap();
    assert_eq!(doc.save(&state.project_root, &state.assets_root).unwrap_err(), CONFLICT);
    assert!(!path.exists());
    assert_eq!(doc.buffer.text, "localalt");
    assert!(doc.dirty());
}

#[test]
fn rejects_unsupported_unmounted_protected_and_binary_files() {
    let stage = stage();
    let state = editor(&stage);
    for path in [state.project_root.join("outside.js"), state.assets_root.join("image.png"), state.assets_root.join(".hidden.ron")] {
        fs::write(&path, "test").unwrap();
    }
    assert!(Document::load(&state, &state.project_root.join("outside.js")).is_err());
    assert!(Document::load(&state, &state.assets_root.join("image.png")).is_err());
    assert!(Document::load(&state, &state.assets_root.join(".hidden.ron")).is_err());
    let project = EditorState::for_project(state.project_root.clone(), state.project_root.clone());
    fs::write(project.project_root.join(me_project::PROJECT_FILE), "test").unwrap();
    assert!(Document::load(&project, &project.project_root.join(me_project::PROJECT_FILE)).is_err());
    let path = state.assets_root.join("binary.txt");
    for bytes in [b"\0".as_slice(), b"\xff"] {
        fs::write(&path, bytes).unwrap();
        assert_eq!(Document::load(&state, &path).err().unwrap(), BINARY);
    }
    let file = File::create(&path).unwrap();
    file.set_len(MAX_BYTES as u64 + 1).unwrap();
    drop(file);
    assert_eq!(Document::load(&state, &path).err().unwrap(), TOO_LARGE);
    fs::write(&path, "source").unwrap();
    let mut doc = Document::load(&state, &path).unwrap();
    doc.buffer.insert(&"A".repeat(MAX_BYTES));
    assert_eq!(doc.save(&state.project_root, &state.assets_root).unwrap_err(), TOO_LARGE);
    assert_eq!(fs::read_to_string(&path).unwrap(), "source");
}

#[test]
fn rejects_swapped_parent_and_internal_directory_or_file_links() {
    #[cfg(unix)]
    use std::os::unix::fs::{symlink as symlink_dir, symlink as symlink_file};
    #[cfg(windows)]
    use std::os::windows::fs::{symlink_dir, symlink_file};

    let stage = stage();
    let state = editor(&stage);
    let folder = state.assets_root.join("folder");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("entry.js");
    fs::write(&path, "original").unwrap();
    let mut doc = Document::load(&state, &path).unwrap();
    doc.buffer.insert("local");
    let displaced = state.assets_root.join("displaced");
    fs::rename(&folder, &displaced).unwrap();
    fs::create_dir(&folder).unwrap();
    fs::write(&path, "original").unwrap();
    assert_eq!(doc.save(&state.project_root, &state.assets_root).unwrap_err(), CONFLICT);
    fs::remove_file(&path).unwrap();
    fs::remove_dir(&folder).unwrap();

    if let Err(error) = symlink_dir(&displaced, &folder) {
        #[cfg(windows)]
        if error.raw_os_error() == Some(1314) { return; }
        panic!("{error}");
    }
    assert!(Document::load(&state, &path).is_err());
    assert!(doc.save(&state.project_root, &state.assets_root).is_err());
    let real = displaced.join("entry.js");
    assert_eq!(fs::read_to_string(&real).unwrap(), "original");
    let alias = state.assets_root.join("alias.js");
    symlink_file(real, &alias).unwrap();
    assert!(Document::load(&state, &alias).is_err());
}
