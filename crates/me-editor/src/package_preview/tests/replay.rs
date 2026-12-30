use super::*;
use crate::headless_lighting_2d::Editor;
use me_asset::{AssetMeta, ImporterKind, packages::apply};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use serde_json::{Value, json};
use winit::keyboard::ModifiersState;

const WIDE: [u32; 2] = [1100, 820];
const NARROW: [u32; 2] = [320, 288];
const LIGHTING: &str = "demo.lighting";
const SURFACE: &str = "demo.surface";
const REPORT: &str = "AssetPackagesReportText";
const ACTIONS: &[&str] = &[
    "AssetPackagesStatus", "AssetPackagesPlanInstall", "AssetPackagesPlanOffline", "AssetPackagesPlanUpdate",
    "AssetPackagesPlanRollback", "AssetPackagesRefresh", "AssetPackagesPrev", "AssetPackagesNext", "CloseModalBtn",
];

#[test]
#[ignore = "requires a GPU for native Editor screenshot readback"]
fn native_asset_packages_read_only_screenshot_replay() {
    let requested = std::env::var_os("MENGINE_ASSET_PACKAGES_REPLAY_DIR").expect("set MENGINE_ASSET_PACKAGES_REPLAY_DIR to a new directory");
    let requested = std::path::absolute(requested).unwrap();
    let parent = requested.parent().unwrap().canonicalize().unwrap();
    let _parent = me_project::pin_plain_directory(&parent).unwrap();
    let output = parent.join(requested.file_name().unwrap());
    fs::create_dir(&output).unwrap();
    let _output = me_project::pin_plain_directory(&output).unwrap();
    std::thread::Builder::new().name("asset-packages-replay".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || replay(&output)).unwrap().join().unwrap();
}

fn replay(output: &Path) {
    let project = project(Some(r#"{"schema":1,"dependencies":{"demo.lighting":"^1.0","demo.surface":"^1.0"}}"#));
    let root = project.path();
    source(root, LIGHTING, "1.0.0", b"lighting before");
    source(root, SURFACE, "1.0.0", b"surface");
    assert!(apply(root, Action::Install { offline: false }).unwrap().changed);
    source(root, LIGHTING, "1.1.0", b"lighting after");
    let before = package_files(root);
    assert!(before.contains_key(Path::new("Packages/packages-lock.json")));
    assert!(before.contains_key(Path::new("assets/Packages/.mengine-packages.json")));

    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let adapter = crate::gpu_label(&gpu);
    let mut editor = Editor::new_isolated(root, gpu);
    let mut frames = Vec::new();
    editor.resize(WIDE);
    editor.click("Menu_Window").unwrap();
    editor.click(OPEN).unwrap();
    assert_eq!(editor.state.active_modal, ActiveModal::AssetPackages);
    assert_eq!(scan(&mut editor.state).summary, "Status ready");
    let tree = editor.tree();
    shot(&mut editor, &tree, WIDE, output, "00-status", &mut frames);
    for row in ["Root requirements", "Locked versions", "Installed versions", "demo.lighting  ^1.0", "demo.lighting  1.0.0", "demo.surface  1.0.0"] {
        assert!(label(&tree, REPORT).contains(row), "status row {row}");
    }

    editor.click("AssetPackagesPlanUpdate").unwrap();
    assert_eq!(scan(&mut editor.state).summary, "Plan ready · Changes available");
    let tree = editor.tree();
    shot(&mut editor, &tree, WIDE, output, "01-update", &mut frames);
    let expected = editor.state.package_preview.session.as_ref().unwrap().output.as_ref().unwrap().text.clone();
    for row in ["Planned versions", "demo.lighting  1.1.0", "demo.surface  1.0.0", "Installed differences", "demo.lighting  1.0.0 → 1.1.0"] {
        assert!(label(&tree, REPORT).contains(row), "update row {row}");
    }

    editor.resize(NARROW);
    let tree = editor.tree();
    let first = label(&tree, REPORT).to_owned();
    shot(&mut editor, &tree, NARROW, output, "02-update-narrow", &mut frames);
    editor.click("AssetPackagesNext").unwrap();
    let tree = editor.tree();
    assert_eq!(label(&tree, "AssetPackagesPage"), "Page 2");
    shot(&mut editor, &tree, NARROW, output, "03-update-narrow-next", &mut frames);
    editor.key(KeyCode::PageUp, ModifiersState::empty());
    assert_eq!(label(&editor.tree(), REPORT), first);
    let mut rendered = String::new();
    let mut pages = 0;
    loop {
        let tree = editor.tree();
        rendered.push_str(label(&tree, REPORT));
        pages += 1;
        if find_rect(&tree, "AssetPackagesNext").is_none() { break; }
        assert!(pages < 32, "pagination did not terminate");
        editor.click("AssetPackagesNext").unwrap();
    }
    assert_eq!(rendered, expected);

    editor.click("AssetPackagesPlanRollback").unwrap();
    assert!(scan(&mut editor.state).blocked);
    let tree = editor.tree();
    shot(&mut editor, &tree, NARROW, output, "04-rollback-blocked", &mut frames);
    assert_eq!(label(&tree, "AssetPackagesSummary"), "Read-only · Preview blocked");
    assert!(label(&tree, REPORT).contains("no previous package installation"));
    assert!(crate::modal_windows::blocks_workspace(&editor.state));
    for id in ["AssetPackagesApply", "AssetPackagesInstall", "BuildRunBtn", "ExtensionRun"] {
        crate::control_actions::handle_unity_command(id, &mut editor.state, &mut editor.app, None);
    }
    assert_eq!(editor.state.active_modal, ActiveModal::AssetPackages);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert!(editor.state.package_preview.session.is_none());
    assert_eq!(package_files(root), before, "package files or directories changed");
    for path in ["assets/.mengine-packages.pending", "assets/.mengine-packages-backup"] { assert!(!root.join(path).exists(), "{path}"); }
    let summary = json!({"passed": true, "adapter": adapter, "narrow_pages": pages, "package_paths_unchanged": before.len(), "frames": frames});
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&summary).unwrap()).unwrap();
    println!("Asset Packages native replay passed ({})", output.display());
}

fn source(root: &Path, name: &str, version: &str, contents: &[u8]) {
    let edition = root.join("Packages/registry").join(name).join(version);
    fs::create_dir_all(edition.join("assets")).unwrap();
    fs::write(edition.join("package.json"), serde_json::to_vec(&json!({"name": name, "version": version})).unwrap()).unwrap();
    let payload = edition.join("assets/payload.txt");
    fs::write(&payload, contents).unwrap();
    AssetMeta::for_path(&format!("{name}/payload.txt"), ImporterKind::Raw).write(&payload).unwrap();
}

fn package_files(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn collect(root: &Path, relative: &Path, files: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        let path = root.join(relative);
        if path.is_dir() {
            files.insert(relative.to_owned(), None);
            for entry in fs::read_dir(path).unwrap() { collect(root, &relative.join(entry.unwrap().file_name()), files); }
        } else {
            files.insert(relative.to_owned(), Some(fs::read(path).unwrap()));
        }
    }
    let mut files = BTreeMap::new();
    for path in ["Packages", "assets/Packages", "Library/Packages"] { collect(root, Path::new(path), &mut files); }
    files
}

fn label<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    let (_, node) = tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("Missing {id}"));
    let WidgetKind::Label { text, .. } = &node.kind else { panic!("Expected label {id}"); };
    text
}

fn shot(editor: &mut Editor, tree: &UiTree, size: [u32; 2], output: &Path, phase: &str, frames: &mut Vec<Value>) {
    let bounds = find_rect(tree, "ModalDialog").unwrap();
    assert!(bounds.x >= 0.0 && bounds.y >= 0.0 && bounds.x + bounds.width <= size[0] as f32 && bounds.y + bounds.height <= size[1] as f32);
    for (_, node) in tree.iter().filter(|(_, node)| (node.name.starts_with("AssetPackages") || node.name == "CloseModalBtn") && matches!(&node.kind, WidgetKind::Button { .. })) {
        let id = node.name.as_str();
        if id == OPEN { continue; }
        assert!(ACTIONS.contains(&id), "unexpected package action {id}");
        let rect = node.computed_rect;
        assert!(rect.width >= 20.0 && rect.height >= 20.0, "{id} is too small");
        for (x, y) in [(2.0, 2.0), (rect.width - 2.0, 2.0), (rect.width * 0.5, rect.height * 0.5), (2.0, rect.height - 2.0), (rect.width - 2.0, rect.height - 2.0)] {
            assert!(bounds.contains(rect.x + x, rect.y + y), "{id} is outside the dialog");
            assert_eq!(crate::controls_ctx::hover_name(tree, rect.x + x, rect.y + y), id);
        }
    }
    let text = label(tree, REPORT);
    assert!(!text.starts_with('\n') && text.trim_end().lines().last().is_some_and(|line| line.starts_with("  ")), "{phase} splits a report section: {text:?}");
    let rect = find_rect(tree, REPORT).unwrap();
    assert!(crate::kit::wrapped_text_height(text, 12.0, FontKind::Sans, rect.width) <= rect.height);
    let image = format!("{phase}.png");
    editor.render(tree, size).unwrap().save(output.join(&image)).unwrap();
    frames.push(json!({"image": image, "size": size, "summary": label(tree, "AssetPackagesSummary"), "page": label(tree, "AssetPackagesPage"), "text": text}));
}
