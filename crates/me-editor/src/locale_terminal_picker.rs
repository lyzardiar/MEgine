use super::*;
use crate::state::{ActiveModal, SettingsCategory};
use me_project::localization_settings::PROJECT_LOCALIZATION_REL_PATH;
use std::{fs, time::{SystemTime, UNIX_EPOCH}};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn checked(state: &EditorState) -> Vec<String> {
    entries(state).into_iter().filter_map(|entry| match entry {
        MenuEntry::Item { id, checked: true, .. } => Some(id),
        _ => None,
    }).collect()
}

#[test]
fn locale_menu_follows_project_default_preserves_edit_override_and_opens_read_only_play_settings() {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/locale-picker-{}-{stamp}", std::process::id()));
    fs::create_dir_all(root.join("assets")).unwrap();
    let project = Project(root.canonicalize().unwrap());
    let config = ProjectLocalizationSettings {
        supported_locales: vec!["en-US".into(), "fr-FR".into()],
        fallback_chains: [("fr-FR".into(), vec!["en-US".into()])].into(),
        ..Default::default()
    };
    config.save(&project.0).unwrap();
    let file = project.0.join(PROJECT_LOCALIZATION_REL_PATH);
    let bytes = fs::read(&file).unwrap();
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::for_project(project.0.clone(), project.0.join("assets"));

    assert!(click(SCENE, &mut state, &mut app));
    assert_eq!(state.context_anchor_id, SCENE);
    assert_eq!(checked(&state), ["Btn_LocalePick_Default"]);
    assert!(entries(&state).iter().any(|entry| matches!(entry,
        MenuEntry::Item { id, label, enabled: true, .. } if id == "Btn_LocalePick_1" && label.contains("fr-FR") && label.contains("en-US"))));
    assert!(click("Btn_LocalePick_1", &mut state, &mut app));
    assert_eq!(app.world.resource::<LocalizationRuntime>().active_locale(), "fr-FR");
    assert_eq!(state.open_menu, OpenMenu::None);
    assert!(click(GAME, &mut state, &mut app));
    assert_eq!(checked(&state), ["Btn_LocalePick_1"]);
    assert!(click("Btn_LocalePick_8", &mut state, &mut app));
    assert_eq!(app.world.resource::<LocalizationRuntime>().active_locale(), "fr-FR");
    assert!(click("Btn_LocalePick_Default", &mut state, &mut app));
    assert_eq!(app.world.resource::<LocalizationRuntime>().active_locale(), "en-US");
    assert!(state.tools.localization.preview_locale.is_none());
    assert!(click(SCENE, &mut state, &mut app));
    assert!(click("Btn_LocaleOpenProjSettings", &mut state, &mut app));
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!((state.active_modal, state.settings_category), (ActiveModal::ProjectSettings, SettingsCategory::Localization));
    assert_eq!(fs::read(&file).unwrap(), bytes);
    state.active_modal = ActiveModal::None;
    assert!(click(SCENE, &mut state, &mut app));
    assert!(click("Btn_LocalePick_1", &mut state, &mut app));
    state.enter_play_mode(&mut app);
    assert!(state.is_playing);
    assert!(click(GAME, &mut state, &mut app));
    assert_eq!(checked(&state), ["Btn_LocalePick_0"]);
    assert!(click("Btn_LocalePick_1", &mut state, &mut app));
    assert_eq!(app.world.resource::<LocalizationRuntime>().active_locale(), "fr-FR");
    assert!(click(GAME, &mut state, &mut app));
    assert!(click("Btn_LocalePick_Default", &mut state, &mut app));
    assert_eq!(app.world.resource::<LocalizationRuntime>().active_locale(), "en-US");
    assert_eq!(checked(&state), ["Btn_LocalePick_0"]);
    assert!(click(GAME, &mut state, &mut app));
    assert!(click("Btn_LocaleOpenProjSettings", &mut state, &mut app));
    assert_eq!((state.active_modal, state.settings_category), (ActiveModal::ProjectSettings, SettingsCategory::Localization));
    assert!(crate::localization_settings_ui::command("Drop_ProjLocDefault", &mut state, &mut app));
    assert_eq!(fs::read(&file).unwrap(), bytes);
    state.active_modal = ActiveModal::None;
    state.exit_play_mode(&mut app);
    assert_eq!(app.world.resource::<LocalizationRuntime>().active_locale(), "fr-FR");
    assert_eq!(state.tools.localization.preview_locale.as_deref(), Some("fr-FR"));
    assert_eq!(checked(&state), ["Btn_LocalePick_1"]);
}
