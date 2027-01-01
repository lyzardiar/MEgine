use super::*;
use me_asset::{AssetMeta, ImporterKind, ScriptExecutionOrder};
use me_project::script_order::{ProjectScriptOrder, SCRIPT_ORDER_PATH, ScriptOrderEntry};

fn script(root: &Path, name: &str) -> me_base::AssetGuid {
    let path = root.join(name);
    fs::write(&path, "export default {};").unwrap();
    let meta = AssetMeta::for_path(name, ImporterKind::Script);
    meta.write(&path).unwrap();
    meta.guid
}

#[test]
fn project_script_order_uses_selection_filters_edits_multiple_scripts_and_tracks_a_move() {
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let first = script(&root, "assets/A.js");
    let last = script(&root, "assets/Z.ts");
    script(&root, "assets/OnlyTypes.d.ts");
    let original = root.join("assets/Z.ts");
    let original_bytes = fs::read(AssetMeta::sidecar_path(&original)).unwrap();
    let history = editor.history();
    editor.state.selected_asset = Some(original.clone());
    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetTitle");
    editor.text("Unapplied");
    editor.click("PlayerSetScripts");
    editor.click("PlayerSetPriority");
    editor.text("-90");
    editor.key(KeyCode::Escape);
    assert!(find_rect(&editor.tree(), "PlayerSetApply").is_none());
    editor.click("PlayerSetPriority");
    editor.text("-21");
    editor.click("PlayerSetScriptNext");
    editor.click("PlayerSetPriority");
    editor.text("35");
    editor.click("PlayerSetScriptSearch");
    editor.text("onlytypes");
    assert!(find_rect(&editor.tree(), "PlayerSetPriority").is_none());
    editor.click("PlayerSetScriptSearch");
    editor.text("Z.TS");
    editor.key(KeyCode::Tab);
    editor.text("-80");
    editor.key(KeyCode::Enter);
    let saved = ProjectScriptOrder::load(&root).unwrap();
    assert_eq!(saved.entries, [
        ScriptOrderEntry { guid: last, priority: -80, stage_priorities: Default::default() },
        ScriptOrderEntry { guid: first, priority: 35, stage_priorities: Default::default() },
    ]);
    assert!(!root.join(me_project::player_settings::PLAYER_SETTINGS_PATH).exists());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&original)).unwrap(), original_bytes);
    let moved = root.join("assets/Renamed.ts");
    fs::rename(&original, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&original), AssetMeta::sidecar_path(&moved)).unwrap();
    editor.click("PlayerSetRevert");
    editor.click("PlayerSetScriptSearch");
    editor.text("renamed");
    editor.click("PlayerSetPriority");
    editor.text("-2147483648");
    editor.click("PlayerSetApply");
    assert_eq!(ScriptExecutionOrder::load(&root).unwrap().priority(None, "assets/Renamed.ts", 0), i32::MIN);
    assert_eq!(editor.history(), history);
}

#[test]
fn project_script_order_guards_external_edits_missing_scripts_and_invalid_values() {
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let guid = script(&root, "assets/Test.js");
    let config = root.join(SCRIPT_ORDER_PATH);
    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetScripts");
    for bad in ["-2147483649", "2147483648", "0000000000009876", "1.5", "2e4", "no"] {
        editor.click("PlayerSetPriority");
        editor.text(bad);
        editor.key(KeyCode::Enter);
        assert!(!config.exists(), "{bad}");
        editor.key(KeyCode::Escape);
    }
    editor.click("PlayerSetPriority");
    editor.text("-2");
    editor.size = [420.0, 280.0];
    let tree = editor.tree();
    for name in ["PlayerSetWindow", "PlayerSetPacing", "PlayerSetScripts", "PlayerSetScriptSearch", "PlayerSetPriority",
        "PlayerSetScriptReset", "PlayerSetRevert", "PlayerSetApply"] {
        hit(&tree, name, Some("SettingsPane"), 0.5);
    }
    editor.click("PlayerSetApply");
    let saved = fs::read(&config).unwrap();
    assert_eq!(ProjectScriptOrder::load(&root).unwrap().entries, [ScriptOrderEntry { guid, priority: -2, stage_priorities: Default::default() }]);
    editor.click("PlayerSetPriority");
    editor.text("7");
    let external = [saved.as_slice(), b"\n"].concat();
    fs::write(&config, &external).unwrap();
    editor.click("PlayerSetApply");
    assert_eq!(fs::read(&config).unwrap(), external);
    editor.click("PlayerSetRevert");
    editor.click("PlayerSetPriority");
    editor.text("25");
    fs::remove_file(root.join("assets/Test.js")).unwrap();
    editor.click("PlayerSetApply");
    assert_eq!(fs::read(&config).unwrap(), external);
    editor.click("PlayerSetRevert");
    editor.click("PlayerSetScriptReset");
    editor.click("PlayerSetApply");
    assert_eq!(ProjectScriptOrder::load(&root).unwrap(), ProjectScriptOrder::default());
    fs::write(&config, "malformed").unwrap();
    editor.click("PlayerSetRevert");
    editor.key(KeyCode::Enter);
    assert_eq!(fs::read_to_string(config).unwrap(), "malformed");
}

#[test]
fn project_script_order_cancel_restores_selection_and_reset_removes_an_explicit_zero() {
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let first = script(&root, "assets/A.js");
    let last = script(&root, "assets/Z.js");
    let mut order = ProjectScriptOrder::default();
    order.entries.push(ScriptOrderEntry { guid: first, priority: 0, stage_priorities: Default::default() });
    let config = root.join(SCRIPT_ORDER_PATH);
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, ron::to_string(&order).unwrap()).unwrap();
    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetScripts");
    editor.click("PlayerSetPriority");
    editor.text("7");
    editor.key(KeyCode::Escape);
    assert!(find_rect(&editor.tree(), "PlayerSetApply").is_none());
    editor.click("PlayerSetScriptReset");
    editor.click("PlayerSetScriptNext");
    editor.click("PlayerSetScriptSearch");
    editor.text("A.js");
    editor.key(KeyCode::Escape);
    editor.click("PlayerSetPriority");
    editor.text("9");
    editor.click("PlayerSetApply");
    assert_eq!(ProjectScriptOrder::load(&root).unwrap().entries, [ScriptOrderEntry { guid: last, priority: 9, stage_priorities: Default::default() }]);
}

#[test]
fn project_script_order_edits_per_stage_lifecycle_priorities() {
    use me_project::script_order::ScriptLifecycleStage;
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let guid = script(&root, "assets/Stage.ts");
    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetScripts");
    editor.click("PlayerSetPriority");
    editor.text("10");
    editor.click("PlayerSetScriptStage_FixedUpdate");
    editor.click("PlayerSetPriority");
    editor.text("-25");
    editor.click("PlayerSetScriptStage_Awake");
    editor.click("PlayerSetPriority");
    editor.text("-5");
    editor.click("PlayerSetApply");

    let saved = ProjectScriptOrder::load(&root).unwrap();
    assert_eq!(saved.priority_for_stage(guid, ScriptLifecycleStage::Update), 10);
    assert_eq!(saved.priority_for_stage(guid, ScriptLifecycleStage::FixedUpdate), -25);
    assert_eq!(saved.priority_for_stage(guid, ScriptLifecycleStage::Awake), -5);
}
