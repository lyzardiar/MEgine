use super::*;

#[test]
fn player_settings_apply_only_the_visible_file_and_keep_scene_history_clean() {
    use me_project::{frame_pacing::{FRAME_PACING_PATH, ProjectFramePacing}, player_settings::{PLAYER_SETTINGS_PATH, ProjectPlayerSettings, WindowMode}};
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let history = editor.history();
    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetTitle");
    editor.text("星港 · Play");
    editor.click("PlayerSetFixed");
    editor.click("PlayerSetWidth");
    editor.text("1600");
    editor.key(KeyCode::Tab);
    editor.text("900");
    editor.click("PlayerSetResizable");
    editor.click("PlayerSetMaximized");
    editor.click("PlayerSetPacing");
    editor.click("PlayerSetLimit");
    editor.click("PlayerSetVsync");
    editor.click("PlayerSetRate");
    editor.text("1001");
    editor.key(KeyCode::Enter);
    assert!(!root.join(FRAME_PACING_PATH).exists());
    editor.key(KeyCode::Escape);
    editor.click("PlayerSetRate");
    editor.text("144");
    editor.click("PlayerSetApply");
    assert_eq!(ProjectFramePacing::load(&root).unwrap(), ProjectFramePacing { target_frame_rate: Some(144), vsync: false, ..Default::default() });
    assert!(!root.join(PLAYER_SETTINGS_PATH).exists());
    editor.click("SettingsCat_Time");
    editor.click("SettingsCat_Player");
    editor.click("PlayerSetWindow");
    editor.size = [600.0, 335.0];
    let tree = editor.tree();
    for name in ["PlayerSetTitle", "PlayerSetWidth", "PlayerSetHeight", "PlayerSetBorderless", "PlayerSetRevert", "PlayerSetApply"] {
        hit(&tree, name, Some("SettingsPane"), 0.5);
    }
    editor.click("PlayerSetApply");
    let saved = ProjectPlayerSettings::load(&root).unwrap();
    assert_eq!(saved, ProjectPlayerSettings { title: "星港 · Play".into(), mode: WindowMode::Maximized, resolution: Some([1600, 900]), resizable: false, ..Default::default() });
    editor.click("PlayerSetWidth");
    editor.text("000000000011111");
    editor.click("PlayerSetApply");
    assert_eq!(ProjectPlayerSettings::load(&root).unwrap(), saved);
    editor.click("PlayerSetRevert");
    assert!(find_rect(&editor.tree(), "PlayerSetApply").is_none());
    assert_eq!(editor.history(), history);
}

#[test]
fn player_settings_identity_shares_the_window_draft_and_tracks_a_renamed_icon() {
    use me_asset::{AssetMeta, ImporterKind};
    use me_project::player_settings::{PLAYER_SETTINGS_PATH, ProjectPlayerSettings};
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let initial_history = editor.history();
    let path = root.join(PLAYER_SETTINGS_PATH);
    let source = root.join("assets/icon.png");
    let meta = AssetMeta::for_path("assets/icon.png", ImporterKind::TextureColor);
    image::RgbaImage::new(16, 16).save(&source).unwrap();
    meta.write(&source).unwrap();
    editor.state.refresh_assets();
    editor.state.selected_asset = Some(source.clone());
    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetTitle");
    editor.text("星港");
    editor.click("PlayerSetIdentity");
    editor.click("PlayerSetApplicationId");
    editor.text("com.studio.Star");
    editor.key(KeyCode::Tab);
    editor.text("1.0");
    editor.key(KeyCode::Enter);
    assert!(!path.exists());
    editor.key(KeyCode::Escape);
    editor.click("PlayerSetVersion");
    editor.text("1.0.0-rc.2");
    editor.click("PlayerSetUseIcon");
    editor.size = [600.0, 335.0];
    let tree = editor.tree();
    for id in ["PlayerSetWindow", "PlayerSetIdentity", "PlayerSetPacing", "PlayerSetApplicationId", "PlayerSetVersion",
        "PlayerSetUseIcon", "PlayerSetClearIcon", "PlayerSetApply", "PlayerSetRevert"] {
        hit(&tree, id, Some("SettingsPane"), 0.5);
    }
    assert!(!path.exists());
    let renamed = source.with_file_name("star.png");
    fs::rename(&source, &renamed).unwrap();
    fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&renamed)).unwrap();
    editor.state.refresh_assets();
    assert!(editor.tree().iter().any(|(_, node)| node.name == "Player::iconName" && matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text == "star.png")));
    editor.click("PlayerSetWindow");
    editor.click("PlayerSetApply");
    let saved = ProjectPlayerSettings::load(&root).unwrap();
    assert_eq!(saved, ProjectPlayerSettings {
        title: "星港".into(), application_id: Some("com.studio.Star".into()), version: Some("1.0.0-rc.2".into()), window_icon: Some(meta.guid),
        ..Default::default()
    });
    editor.click("PlayerSetResizable");
    editor.click("PlayerSetIdentity");
    editor.click("PlayerSetClearIcon");
    editor.click("PlayerSetRevert");
    assert!(find_rect(&editor.tree(), "PlayerSetApply").is_none());
    assert!(find_rect(&editor.tree(), "PlayerSetClearIcon").is_some());
    assert_eq!(ProjectPlayerSettings::load(&root).unwrap(), saved);
    assert_eq!(editor.history(), initial_history);
}

#[test]
fn player_settings_icon_rechecks_changed_images_and_allows_clearing_a_missing_asset() {
    use me_asset::{AssetMeta, ImporterKind};
    use me_project::player_settings::{PLAYER_SETTINGS_PATH, ProjectPlayerSettings};
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let path = root.join(PLAYER_SETTINGS_PATH);
    let source = root.join("assets/icon.png");
    let alias = source.with_file_name("copy.png");
    let meta = AssetMeta::for_path("assets/icon.png", ImporterKind::TextureColor);
    image::RgbaImage::new(32, 32).save(&source).unwrap();
    meta.write(&source).unwrap();
    fs::copy(&source, &alias).unwrap();
    meta.write(&alias).unwrap();
    editor.state.refresh_assets();
    editor.state.selected_asset = Some(source.clone());
    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetIdentity");
    editor.click("PlayerSetUseIcon");
    assert!(find_rect(&editor.tree(), "PlayerSetClearIcon").is_none());
    fs::remove_file(&alias).unwrap();
    fs::remove_file(AssetMeta::sidecar_path(&alias)).unwrap();
    editor.state.refresh_assets();
    editor.state.selected_asset = Some(source.clone());
    editor.click("PlayerSetUseIcon");
    fs::write(&source, b"corrupt").unwrap();
    editor.click("PlayerSetApply");
    assert!(!path.exists());
    image::RgbaImage::new(16, 16).save(&source).unwrap();
    editor.click("PlayerSetApply");
    assert_eq!(ProjectPlayerSettings::load(&root).unwrap().window_icon, Some(meta.guid));
    fs::remove_file(&source).unwrap();
    editor.state.refresh_assets();
    editor.click("PlayerSetVersion");
    editor.text("1.0.0");
    editor.click("PlayerSetApply");
    assert!(ProjectPlayerSettings::load(&root).unwrap().version.is_none());
    editor.click("PlayerSetClearIcon");
    editor.click("PlayerSetApply");
    let saved = ProjectPlayerSettings::load(&root).unwrap();
    assert_eq!(saved.window_icon, None);
    assert_eq!(saved.version.as_deref(), Some("1.0.0"));
}

#[test]
fn player_settings_protect_external_changes_invalid_files_and_play_mode() {
    use me_project::player_settings::{PLAYER_SETTINGS_PATH, ProjectPlayerSettings};
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let path = root.join(PLAYER_SETTINGS_PATH);
    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetTitle");
    editor.text("Local draft");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, r#"(title:"External")"#).unwrap();
    editor.click("PlayerSetApply");
    assert_eq!(ProjectPlayerSettings::load(&root).unwrap().title, "External");
    assert!(find_rect(&editor.tree(), "PlayerSetApply").is_some());
    editor.click("PlayerSetRevert");
    assert!(find_rect(&editor.tree(), "PlayerSetApply").is_none());
    editor.state.is_playing = true;
    editor.click("PlayerSetBorderless");
    assert!(find_rect(&editor.tree(), "PlayerSetApply").is_none());
    editor.state.is_playing = false;
    fs::write(&path, "malformed").unwrap();
    editor.click("PlayerSetRevert");
    editor.click("PlayerSetTitle");
    editor.text("Discarded");
    editor.key(KeyCode::Enter);
    assert_eq!(fs::read_to_string(&path).unwrap(), "malformed");
    fs::write(&path, r#"(title:"Restored")"#).unwrap();
    editor.click("PlayerSetRevert");
    editor.click("PlayerSetResizable");
    editor.click("PlayerSetApply");
    let saved = ProjectPlayerSettings::load(&root).unwrap();
    assert_eq!(saved.title, "Restored");
    assert!(!saved.resizable);
}

#[test]
fn player_settings_splash_screen_round_trips_and_validates() {
    use me_asset::{AssetMeta, ImporterKind};
    use me_project::player_settings::{PLAYER_SETTINGS_PATH, ProjectPlayerSettings};
    let mut editor = Editor::new([1000.0, 700.0]);
    let root = editor.state.project_root.clone();
    let logo = root.join("assets/logo.png");
    let meta = AssetMeta::for_path("assets/logo.png", ImporterKind::TextureColor);
    image::RgbaImage::new(32, 32).save(&logo).unwrap();
    meta.write(&logo).unwrap();
    editor.state.refresh_assets();
    editor.state.selected_asset = Some(logo);

    editor.settings("SettingsCat_Player");
    editor.click("PlayerSetIdentity");
    editor.click("PlayerSetSplashToggle");
    editor.click("PlayerSetSplashDuration");
    editor.text("2.5");
    editor.click("PlayerSetSplashFadeOut");
    editor.text("0.75");
    editor.click("PlayerSetSplashBg_Slate");
    editor.click("PlayerSetSplashUseLogo");
    editor.click("PlayerSetApply");

    assert!(root.join(PLAYER_SETTINGS_PATH).is_file());
    let saved = ProjectPlayerSettings::load(&root).unwrap();
    assert!(saved.splash.enabled);
    assert_eq!(saved.splash.logo_guid, Some(meta.guid));
    assert_eq!(saved.splash.duration_seconds, 2.5);
    assert_eq!(saved.splash.fade_out_seconds, 0.75);
    assert_eq!(saved.splash.background_color, [0.14, 0.16, 0.2, 1.0]);
}
