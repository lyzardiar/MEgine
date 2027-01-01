//! Wave 8 Project Settings sections (Splash Screen, Per-Stage Script Order,
//! Quality Transparency Mode & Platform Overrides) and Undo History Persist toggle.

use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::urp_settings::EditorQualityPresets;
use me_app::App;
use me_project::quality_settings::{
    ProjectQualitySettings, ProjectTransparencyMode, QualityPlatform,
};
use me_project::script_order::ScriptLifecycleStage;
use me_ui::{FontKind, UiNodeId, UiTree};

fn row(tree: &mut UiTree, parent: UiNodeId, name: &str) -> UiNodeId {
    let line = kit::row(tree, name, 22.0, 5.0, [0.0, 0.0]);
    tree.add_child(parent, line);
    line
}

fn btn(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, label: &str, active: bool) {
    let node = kit::text_btn(
        tree,
        state,
        id,
        None,
        label,
        false,
        20.0,
        true,
        active,
        if active { pk::PINK } else { pk::TEXT },
    );
    tree.add_child(parent, node);
}

fn caption(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4]) {
    let label = kit::text(tree, id, value, 11.5, color, FontKind::Sans, None);
    tree.add_child(parent, label);
}

/// Appended inside `SettingsCategory::Player` below the existing Player tabs without shifting them.
pub(super) fn build_player_extras(tree: &mut UiTree, pane: UiNodeId, state: &EditorState, h: f32) {
    if h < 300.0 {
        return;
    }
    let ui = &state.player_settings;
    if ui.is_identity_tab() {
        build_splash_section(tree, pane, state);
    } else if ui.is_scripts_tab() && ui.has_current_script() {
        build_script_stage_section(tree, pane, state);
    }
}

fn build_splash_section(tree: &mut UiTree, pane: UiNodeId, state: &EditorState) {
    let ui = &state.player_settings;
    let editable = crate::state::player_settings::is_writable(state);
    let line = kit::hline(tree, "PlayerSplash::line");
    tree.add_child(pane, line);

    let hdr = row(tree, pane, "PlayerSplash::hdr");
    caption(tree, hdr, "PlayerSplash::title", "Splash Screen", pk::HI);
    btn(
        tree,
        hdr,
        state,
        "PlayerSetSplashToggle",
        if ui.splash_enabled() { "Enabled" } else { "Disabled" },
        ui.splash_enabled(),
    );

    let timings = row(tree, pane, "PlayerSplash::timings");
    caption(tree, timings, "PlayerSplash::durLbl", "Duration (s)", pk::TEXT);
    let dur = kit::search_box(
        tree,
        "PlayerSetSplashDuration",
        ui.splash_text(0),
        "1.5",
        ui.splash_focused(0) && editable,
        &state.ime_preedit,
    );
    tree.add_child(timings, dur);
    caption(tree, timings, "PlayerSplash::fadeLbl", "Fade (s)", pk::TEXT);
    let fade = kit::search_box(
        tree,
        "PlayerSetSplashFadeOut",
        ui.splash_text(1),
        "0.4",
        ui.splash_focused(1) && editable,
        &state.ime_preedit,
    );
    tree.add_child(timings, fade);

    let bg = row(tree, pane, "PlayerSplash::bg");
    caption(tree, bg, "PlayerSplash::bgLbl", "BG", pk::TEXT);
    for (idx, (id, hint)) in [
        ("PlayerSetSplashBgR", "R"),
        ("PlayerSetSplashBgG", "G"),
        ("PlayerSetSplashBgB", "B"),
    ]
    .into_iter()
    .enumerate()
    {
        let input = kit::search_box(
            tree,
            id,
            ui.splash_text(idx + 2),
            hint,
            ui.splash_focused(idx + 2) && editable,
            &state.ime_preedit,
        );
        tree.add_child(bg, input);
    }
    btn(tree, bg, state, "PlayerSetSplashBg_Dark", "Dark", false);
    btn(tree, bg, state, "PlayerSetSplashBg_Slate", "Slate", false);
    btn(tree, bg, state, "PlayerSetSplashBg_Light", "Light", false);

    let logo = row(tree, pane, "PlayerSplash::logo");
    caption(tree, logo, "PlayerSplash::logoLbl", "Logo", pk::TEXT);
    let (name, color) = match ui.splash_logo() {
        None => ("None", pk::MUTED),
        Some(guid) => state
            .asset_refresh
            .preview_paths
            .get(&guid)
            .and_then(Option::as_deref)
            .and_then(|path| path.file_name()?.to_str())
            .map_or(("Missing or duplicate", pk::ERR), |name| (name, pk::TEXT)),
    };
    let value = kit::text_grow(tree, "PlayerSplash::logoName", name, 11.5, color, FontKind::Sans);
    tree.add_child(logo, value);
    btn(tree, logo, state, "PlayerSetSplashUseLogo", "Use selected", false);
    if ui.splash_logo().is_some() {
        btn(tree, logo, state, "PlayerSetSplashClearLogo", "Clear", false);
    }
}

fn build_script_stage_section(tree: &mut UiTree, pane: UiNodeId, state: &EditorState) {
    let ui = &state.player_settings;
    let active_stage = ui.script_stage();
    let line = kit::hline(tree, "PlayerScriptStage::line");
    tree.add_child(pane, line);

    let hdr = row(tree, pane, "PlayerScriptStage::hdr");
    caption(tree, hdr, "PlayerScriptStage::title", "Lifecycle Stage", pk::HI);
    let hint = match active_stage {
        None => "Editing Default (All stages)".to_owned(),
        Some(stage) => format!("Editing {stage:?} (empty = inherit {})", ui.current_script_default_priority()),
    };
    caption(tree, hdr, "PlayerScriptStage::hint", &hint, pk::MUTED);

    let row1 = row(tree, pane, "PlayerScriptStage::row1");
    for (id, label, stage) in [
        ("PlayerSetScriptStage_All", "Default (All)", None),
        ("PlayerSetScriptStage_Awake", "Awake", Some(ScriptLifecycleStage::Awake)),
        ("PlayerSetScriptStage_OnEnable", "OnEnable", Some(ScriptLifecycleStage::OnEnable)),
        ("PlayerSetScriptStage_Start", "Start", Some(ScriptLifecycleStage::Start)),
    ] {
        btn(tree, row1, state, id, label, active_stage == stage);
    }
    let row2 = row(tree, pane, "PlayerScriptStage::row2");
    for (id, label, stage) in [
        ("PlayerSetScriptStage_FixedUpdate", "FixedUpdate", Some(ScriptLifecycleStage::FixedUpdate)),
        ("PlayerSetScriptStage_Update", "Update", Some(ScriptLifecycleStage::Update)),
        ("PlayerSetScriptStage_LateUpdate", "LateUpdate", Some(ScriptLifecycleStage::LateUpdate)),
    ] {
        btn(tree, row2, state, id, label, active_stage == stage);
    }
}

fn current_quality_settings(app: &App, state: &EditorState) -> ProjectQualitySettings {
    if let Some(cached) = app.world.get_resource::<EditorQualityPresets>()
        && cached.root == state.project_root
    {
        return cached.settings.clone();
    }
    ProjectQualitySettings::load(&state.project_root).unwrap_or_default()
}

/// Appended inside `SettingsQualityContent` below `urp_settings::build_urp_project_settings`.
pub(super) fn build_quality_extras(tree: &mut UiTree, content: UiNodeId, app: &App, state: &EditorState) {
    let settings = current_quality_settings(app, state);
    let line = kit::hline(tree, "UrpWave8::line");
    tree.add_child(content, line);

    let transparency = settings.active_preset().transparency_mode;
    let trow = row(tree, content, "UrpRow_Transparency");
    caption(tree, trow, "UrpRow_Transparency::lbl", "Transparency Mode", pk::HI);
    btn(
        tree,
        trow,
        state,
        "UrpTransparency_Sorted",
        "Sorted Alpha",
        transparency == ProjectTransparencyMode::SortedAlpha,
    );
    btn(
        tree,
        trow,
        state,
        "UrpTransparency_Oit",
        "Weighted Blended OIT",
        transparency == ProjectTransparencyMode::WeightedBlendedOit,
    );

    let phdr = kit::text(
        tree,
        "UrpPlatOverrides::heading",
        "Platform Quality Overrides",
        12.0,
        pk::HI,
        FontKind::SansSemibold,
        None,
    );
    tree.add_child(content, phdr);

    for (platform, key, label) in [
        (QualityPlatform::Desktop, "Desktop", "Desktop"),
        (QualityPlatform::Web, "Web", "Web"),
        (QualityPlatform::Android, "Android", "Android"),
        (QualityPlatform::Ios, "Ios", "iOS"),
    ] {
        let prow = row(tree, content, &format!("UrpPlatRow_{key}"));
        let lbl = kit::text(tree, format!("UrpPlatRow_{key}::lbl"), label, 11.5, pk::TEXT, FontKind::Sans, Some(68.0));
        tree.add_child(prow, lbl);
        let current = settings.platform_overrides.get(&platform).copied();
        btn(
            tree,
            prow,
            state,
            &format!("UrpPlatOverride_{key}_Default"),
            "Default",
            current.is_none(),
        );
        for (index, preset) in settings.presets.iter().enumerate().take(4) {
            let short: String = preset.name.chars().take(6).collect();
            btn(
                tree,
                prow,
                state,
                &format!("UrpPlatOverride_{key}_{index}"),
                &short,
                current == Some(index),
            );
        }
    }
    caption(
        tree,
        content,
        "UrpPlatOverrides::note",
        "Saved to ProjectSettings/QualitySettings.ron via Save Presets.",
        pk::MUTED,
    );
}

fn parse_platform(key: &str) -> Option<QualityPlatform> {
    match key {
        "Desktop" => Some(QualityPlatform::Desktop),
        "Web" => Some(QualityPlatform::Web),
        "Android" => Some(QualityPlatform::Android),
        "Ios" => Some(QualityPlatform::Ios),
        _ => None,
    }
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        "UndoHistPersistToggle" => {
            state.persist_editor_history = !state.persist_editor_history;
            if state.persist_editor_history {
                crate::unified_history::save_persistent_history_if_enabled(state, app);
            }
            return true;
        }
        "UrpTransparency_Sorted" | "UrpTransparency_Oit" => {
            let mut settings = current_quality_settings(app, state);
            let mode = if name == "UrpTransparency_Oit" {
                ProjectTransparencyMode::WeightedBlendedOit
            } else {
                ProjectTransparencyMode::SortedAlpha
            };
            settings.active_preset_mut().transparency_mode = mode;
            app.world.insert_resource(EditorQualityPresets {
                root: state.project_root.clone(),
                settings,
            });
            state.status_message = format!("Transparency mode: {mode:?}");
            return true;
        }
        _ => {}
    }
    if let Some(rest) = name.strip_prefix("UrpPlatOverride_")
        && let Some((plat_key, value)) = rest.split_once('_')
        && let Some(platform) = parse_platform(plat_key)
    {
        let mut settings = current_quality_settings(app, state);
        let level = if value == "Default" {
            None
        } else {
            let Ok(index) = value.parse::<usize>() else { return true; };
            Some(index)
        };
        if let Err(err) = settings.set_platform_override(platform, level) {
            state.log("WARN", err);
            return true;
        }
        app.world.insert_resource(EditorQualityPresets {
            root: state.project_root.clone(),
            settings,
        });
        state.status_message = format!("{platform:?} quality override updated");
        return true;
    }
    false
}
