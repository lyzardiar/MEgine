use super::*;

fn settings_for(editor: &mut Workspace) -> StagingDir {
    let settings = StagingDir::new(editor.state.project_root.parent().unwrap()).unwrap();
    crate::extensions::use_directory(&mut editor.state, settings.path().to_path_buf());
    settings
}

fn open_extensions(editor: &mut Workspace) {
    editor.menu("Menu_Window", OpenMenu::Window);
    assert_eq!(row_label(&editor.tree(), PRIMARY, "ExtensionsBtn"), "Extensions...");
    editor.row(PRIMARY, "ExtensionsBtn");
    editor.modal(ActiveModal::Extensions, "Extensions");
    assert_eq!(editor.state.open_menu, OpenMenu::None);
}

fn assert_absent(tree: &UiTree, ids: &[&str]) {
    for id in ids {
        assert!(crate::workspace::find_rect(tree, id).is_none(), "unexpected {id}");
    }
}

#[test]
fn top_probe_extensions_modal_blocks_workspace_and_escape_closes() {
    let mut editor = Workspace::new(760.0);
    let settings = settings_for(&mut editor);
    let selected = editor.spawn();
    editor.state.focus_panel = FocusPanel::Hierarchy;
    let history = editor.history();
    let tree = editor.tree();
    let edit_menu = crate::workspace::find_rect(&tree, "Menu_Edit").unwrap();
    let edit_point = editor.point(&tree, edit_menu, "Menu_Edit", None);

    open_extensions(&mut editor);
    editor.key(KeyCode::Delete, NO_MODS);
    assert!(editor.app.world.get::<SceneName>(selected).is_some());
    assert_eq!(editor.history(), history);
    editor.key(KeyCode::Escape, NO_MODS);
    assert!(editor.state.active_modal == ActiveModal::None);

    open_extensions(&mut editor);
    let tree = editor.tree();
    assert_eq!(crate::controls_ctx::hover_name(&tree, edit_point[0], edit_point[1]), "ModalBackdrop");
    editor.press(&tree, edit_point, MouseButton::Left);
    assert!(editor.state.active_modal == ActiveModal::None);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert_eq!(editor.history(), history);
    drop(editor);
    drop(settings);
}

#[test]
fn top_probe_extensions_narrow_install_authorize_run_disable_and_remove() {
    let mut editor = Workspace::new(360.0);
    editor.size[1] = 320.0;
    let settings = settings_for(&mut editor);
    let selected = editor.spawn();
    let selected_name = editor.app.world.get::<SceneName>(selected).unwrap().0.clone();
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/selection-report").canonicalize().unwrap();

    open_extensions(&mut editor);
    let tree = editor.tree();
    assert_eq!(named_label(&tree, "ExtensionsEmptyTitle::text"), "No extensions installed");
    assert_eq!(named_label(&tree, "ExtensionInstall::lbl"), "Install Folder");
    assert_absent(&tree, &["ExtensionEnable", "ExtensionRun", "ExtensionRemove"]);
    editor.click("ExtensionInstall");
    crate::extensions::poll_with_picker(&mut editor.state, || Ok(Some(package.clone())));
    assert!(settings.path().join("editor-extensions.ron").is_file());
    let tree = editor.tree();
    assert_eq!(named_label(&tree, "ExtensionsName"), "Selection Report");
    assert_eq!(named_label(&tree, "ExtensionsStatus"), "Disabled");
    assert!(named_label(&tree, "ExtensionsResult::text").starts_with("Installed."));
    assert_absent(&tree, &["ExtensionRun", "ExtensionDisable", "ExtensionPrev", "ExtensionNext"]);
    editor.click("ExtensionDetails");
    let details = editor.tree();
    assert!(named_label(&details, "ExtensionsDetailsText").contains("studio.selection-report"));
    assert_absent(&details, &["ExtensionEnable", "ExtensionRun", "ExtensionRemove"]);
    editor.key(KeyCode::Escape, NO_MODS);
    assert_eq!(named_label(&editor.tree(), "ExtensionsStatus"), "Disabled");
    let enable = crate::workspace::find_rect(&tree, "ExtensionEnable").unwrap();
    let [x, y] = editor.point(&tree, enable, "ExtensionEnable", None);

    editor.click("ExtensionEnable");
    let confirm = editor.tree();
    assert_ne!(crate::controls_ctx::hover_name(&confirm, x, y), "ExtensionConfirm");
    assert_absent(&confirm, &["ExtensionInstall", "ExtensionEnable", "ExtensionRun", "ExtensionRemove"]);
    assert!(named_label(&confirm, "ExtensionsPermission::selection.read::text").contains("Read scene selection"));
    assert!(named_label(&confirm, "ExtensionsPermission::console.write::text").contains("Write to editor Console"));
    editor.key(KeyCode::Escape, NO_MODS);
    editor.modal(ActiveModal::Extensions, "Extensions");
    assert_absent(&editor.tree(), &["ExtensionConfirm", "ExtensionRun"]);

    editor.click("ExtensionEnable");
    editor.click("ExtensionConfirm");
    let log_prefix = "[studio.selection-report] ";
    assert!(!editor.state.console_logs.iter().any(|entry| entry.message.starts_with(log_prefix)));
    editor.click("ExtensionRun");
    let mut logs = editor.state.console_logs.iter().filter_map(|entry| entry.message.strip_prefix(log_prefix));
    let result = logs.next().expect("extension output in the Console");
    assert!(result.starts_with("1 selected") && result.contains(selected_name.as_str()), "{result}");
    assert!(logs.next().is_none());
    editor.click("ExtensionDisable");
    assert_eq!(named_label(&editor.tree(), "ExtensionsStatus"), "Disabled");
    assert_absent(&editor.tree(), &["ExtensionRun", "ExtensionDisable"]);

    editor.click("ExtensionRemove");
    editor.click("ExtensionCancel");
    assert_eq!(named_label(&editor.tree(), "ExtensionsName"), "Selection Report");
    editor.click("ExtensionRemove");
    editor.click("ExtensionConfirm");
    assert_eq!(named_label(&editor.tree(), "ExtensionsEmptyTitle::text"), "No extensions installed");
    assert!(package.join("extension.json").is_file() && package.join("main.js").is_file());
    editor.click("CloseModalBtn");
    assert!(editor.state.active_modal == ActiveModal::None);
    drop(editor);
    drop(settings);
}

#[test]
fn top_probe_extension_details_pages_keep_unicode_output_and_session_grants() {
    let mut editor = Workspace::new(360.0);
    editor.size[1] = 320.0;
    let settings = settings_for(&mut editor);
    let package = StagingDir::new(settings.path().parent().unwrap()).unwrap();
    let id = format!("studio.{}-end", "x".repeat(110));
    let manifest = serde_json::json!({"api":1, "id":id, "name":"Details", "version":"1.0.0", "command":"Read", "permissions":[]});
    fs::write(package.path().join("extension.json"), manifest.to_string()).unwrap();
    let message = "角色 e\u{301} 🐾 ".repeat(115);
    fs::write(package.path().join("main.js"), format!("function run() {{ return '{message}'; }}")).unwrap();
    open_extensions(&mut editor);
    editor.click("ExtensionInstall");
    crate::extensions::poll_with_picker(&mut editor.state, || Ok(Some(package.path().to_owned())));
    editor.click("ExtensionEnable");
    editor.click("ExtensionConfirm");
    editor.click("ExtensionRun");
    editor.click("ExtensionDetails");
    let first = named_label(&editor.tree(), "ExtensionsDetailsText").to_owned();
    editor.key(KeyCode::PageDown, NO_MODS);
    editor.click("ExtensionPrev");
    assert_eq!(named_label(&editor.tree(), "ExtensionsDetailsText"), first);
    let mut output = String::new();
    for _ in 0..24 {
        let tree = editor.tree();
        let text = named_label(&tree, "ExtensionsDetailsText");
        let rect = crate::workspace::find_rect(&tree, "ExtensionsDetailsText").unwrap();
        assert!(crate::kit::wrapped_text_height(text, 12.0, me_ui::FontKind::Sans, rect.width) <= rect.height);
        output.push_str(text);
        assert_absent(&tree, &["ExtensionRun", "ExtensionDisable", "ExtensionConfirm"]);
        if crate::workspace::find_rect(&tree, "ExtensionNext").is_none() { break; }
        editor.click("ExtensionNext");
    }
    assert_eq!(output, format!("{message}\n\nDetails\nID  {id}\nVersion  1.0.0\nCommand  Read"));
    editor.click("ExtensionBack");
    assert_eq!(named_label(&editor.tree(), "ExtensionsStatus"), "Enabled this session");
    editor.click("CloseModalBtn");
}
