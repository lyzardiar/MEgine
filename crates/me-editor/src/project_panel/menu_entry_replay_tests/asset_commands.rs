use super::*;
use crate::{
    asset_db::file_actions::FILE_MANAGER_COMMANDS,
    inspector_panel::script_console::TEST_CLIPBOARD_WRITE,
    state::{ActiveModal, FocusedInput},
};
use me_scene::TransactionLog;
use std::ffi::OsStr;

fn assert_revealed(target: &Path) {
    let requests = FILE_MANAGER_COMMANDS.take();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    let args = request.get_args().collect::<Vec<_>>();
    #[cfg(windows)]
    {
        let display = me_project::cache_paths::to_display_path(target);
        assert!(!display.to_string_lossy().starts_with(r"\\?\"));
        assert_eq!(request.get_program(), OsStr::new("explorer.exe"));
        assert_eq!(args, [OsStr::new("/select,"), display.as_os_str()]);
    }
    #[cfg(target_os = "macos")]
    {
        assert_eq!(request.get_program(), OsStr::new("open"));
        assert_eq!(args, [OsStr::new("-R"), target.as_os_str()]);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        assert_eq!(request.get_program(), OsStr::new("xdg-open"));
        let folder = if target.is_dir() {
            target
        } else {
            target.parent().unwrap()
        };
        assert_eq!(args, [folder.as_os_str()]);
    }
}

#[test]
fn project_reference_dialog_opens_from_assets_and_context_and_keeps_selection() {
    let mut ui = Project::new();
    let asset = ui.state.current_dir.join("Doors.prefab.ron");
    fs::write(&asset, "invalid but never rewritten").unwrap();
    ui.state.refresh_assets();
    ui.context(&asset);
    ui.click("AssetFindProjectRefsBtn");
    assert_eq!(ui.state.active_modal, ActiveModal::AssetReferences);
    ui.click("ProjectRefsClose");
    ui.click("Menu_Assets");
    ui.click("AssetFindProjectRefsBtn");
    assert_eq!(ui.state.active_modal, ActiveModal::AssetReferences);
    ui.click("CloseModalBtn");
    assert!(ui.state.project_refs.is_none());
    assert_eq!(ui.state.selected_asset.as_ref(), Some(&asset));
    assert_eq!(fs::read_to_string(&asset).unwrap(), "invalid but never rewritten");
    assert!(!AssetMeta::sidecar_path(&asset).exists());
}

#[test]
fn project_reveal_top_and_context_use_one_existing_selected_path() {
    let mut ui = Project::new();
    let _ = FILE_MANAGER_COMMANDS.take();
    let before = ui.app.world.resource::<TransactionLog>().undo_len();
    let root = ui.state.current_dir.clone();
    ui.click("Menu_Assets");
    ui.click("AssetRevealBtn");
    assert_revealed(&root);

    let selected = root.join("贴图 草稿,7.js");
    fs::write(&selected, "export const value = 7;").unwrap();
    ui.state.refresh_assets();
    ui.context(&selected);
    ui.click("AssetRevealBtn");
    assert_revealed(&selected);
    ui.click("Menu_Assets");
    ui.click("AssetRevealBtn");
    assert_revealed(&selected);

    ui.context(&selected);
    fs::rename(&selected, root.join("moved.js")).unwrap();
    ui.click("AssetRevealBtn");
    assert!(FILE_MANAGER_COMMANDS.take().is_empty());
    assert!(
        ui.state.status_message.contains("Missing asset"),
        "{}",
        ui.state.status_message
    );
    assert_eq!(ui.state.current_dir, root);
    assert_eq!(ui.app.world.resource::<TransactionLog>().undo_len(), before);
}

#[test]
fn project_rename_f2_replaces_the_stem_and_preserves_the_asset_pair() {
    use crate::{inspector_2d::text_edit::TEST_PASTE, keyboard::EditorKeyInput, state::FocusPanel};
    use winit::keyboard::{KeyCode, ModifiersState};

    let mut ui = Project::new();
    let path = ui.create("AssetCreate_Material", "NewMaterial.mat.ron", ImporterKind::Material);
    let original = ui.pair("NewMaterial.mat.ron", ImporterKind::Material).1;
    ui.state.focus_panel = FocusPanel::Project;
    let key = |ui: &mut Project, code, modifiers| {
        ui.input.modifiers = modifiers;
        for pressed in [true, false] {
            ui.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut ui.state, &mut ui.app, None);
        }
        ui.input.modifiers = ModifiersState::empty();
    };

    key(&mut ui, KeyCode::F2, ModifiersState::empty());
    assert_eq!(ui.state.focused_input, FocusedInput::ProjectRename);
    assert!(find_rect(&ui.tree(), "ProjRenameInput::selection").is_some());
    TEST_PASTE.set(Some("石材"));
    key(&mut ui, KeyCode::KeyV, ModifiersState::CONTROL);
    TEST_PASTE.set(None);
    assert_eq!(ui.state.asset_rename_draft, "石材");
    key(&mut ui, KeyCode::Enter, ModifiersState::empty());
    let (_, moved) = ui.pair("石材.mat.ron", ImporterKind::Material);
    assert_eq!(moved.guid, original.guid);
    assert!(!path.exists() && !AssetMeta::sidecar_path(&path).exists());
}

#[test]
fn project_assets_top_actions_preserve_the_pair_and_refresh_the_real_index() {
    let mut ui = Project::new();
    let path = ui.create(
        "AssetCreate_Material",
        "NewMaterial.mat.ron",
        ImporterKind::Material,
    );
    let data = fs::read(&path).unwrap();
    let sidecar = AssetMeta::sidecar_path(&path);
    let meta = fs::read(&sidecar).unwrap();
    ui.click("Menu_Assets");
    ui.click("AssetRenameBtn");
    assert_eq!(ui.state.rename_asset_path.as_ref(), Some(&path));
    assert_eq!(ui.state.focused_input, FocusedInput::ProjectRename);
    ui.escape();
    assert!(ui.state.rename_asset_path.is_none());

    TEST_CLIPBOARD_WRITE.set(Some(|_| true));
    ui.click("Menu_Assets");
    ui.click("AssetCopyPathBtn");
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(ui.state.clipboard_text, ui.state.asset_rel(&path));

    let added = path.with_file_name("Draft.js");
    fs::write(&added, "export const value = 2;").unwrap();
    assert!(ui.state.asset_index.iter().all(|file| file.path != added));
    ui.click("Menu_Assets");
    ui.click("AssetReimportBtn");
    assert!(ui.state.asset_index.iter().any(|file| file.path == added));

    ui.click("Menu_Assets");
    ui.click("AssetDelBtn");
    assert_eq!(ui.state.active_modal, ActiveModal::AssetDelete);
    ui.click("AssetDeleteCancel");
    assert_eq!(ui.state.active_modal, ActiveModal::None);
    assert_eq!(fs::read(&path).unwrap(), data);
    assert_eq!(fs::read(&sidecar).unwrap(), meta);

    let folder = path.with_file_name("子目录");
    fs::create_dir(&folder).unwrap();
    ui.click("Menu_Assets");
    ui.click("AssetRefreshBtn");
    assert!(
        ui.state
            .project_items()
            .iter()
            .any(|item| item.path == folder)
    );
    ui.context(&folder);
    ui.escape();
    ui.click("Menu_Assets");
    ui.click("AssetOpenSelectedBtn");
    assert_eq!(ui.state.current_dir, folder);
}

#[test]
fn console_and_animator_context_menus_follow_the_right_clicked_panel() {
    use crate::state::FocusPanel;
    let mut ui = Project::new();
    ui.state.dock.main = DockNode::Tabs {
        tabs: vec![DockTab::new("console", "Console", true)],
        active: 0,
    };
    ui.state.console_logs.clear();
    ui.state.log("INFO", "First");
    ui.state.log("WARN", "Second");
    ui.press("ConsoleRow_1", MouseButton::Right);
    assert_eq!(ui.state.focus_panel, FocusPanel::Console);
    assert_eq!(ui.state.open_menu, OpenMenu::ConsoleContext);
    assert_eq!(ui.state.console_selected, Some(1));
    TEST_CLIPBOARD_WRITE.set(Some(|value| value == "Second"));
    ui.click("ConsoleCopyMsgBtn");
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(ui.state.clipboard_text, "Second");
    assert_eq!(ui.state.open_menu, OpenMenu::None);

    let entity = ui
        .app
        .world
        .spawn((
            me_ecs::LocalTransform::IDENTITY,
            me_anim::AnimatorController::default_locomotion(),
        ))
        .id();
    ui.state.select_entity(Some(entity), &ui.app);
    ui.state.dock.main = DockNode::Tabs {
        tabs: vec![DockTab::new("animator", "Animator", true)],
        active: 0,
    };
    ui.state.tools.anim_pan = [-920.0, -720.0];
    ui.press("AnimatorCanvas", MouseButton::Right);
    assert_eq!(ui.state.focus_panel, FocusPanel::Animator);
    assert_eq!(ui.state.open_menu, OpenMenu::AnimatorContext);
    ui.click("AnimResetViewBtn");
    assert_eq!(ui.state.tools.anim_pan, [16.0, 14.0]);
    assert_eq!(ui.state.open_menu, OpenMenu::None);
    assert_eq!(ui.state.selected, Some(entity));
}
