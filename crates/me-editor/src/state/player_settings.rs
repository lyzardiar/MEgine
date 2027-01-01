//! Window and Identity share one draft. Pacing and script order each have a separate file.
mod scripts;
pub(crate) mod storage;
mod view;
pub(crate) use view::build;

use super::{ActiveModal, EditorState, SettingsCategory};
use crate::keyboard::EditorKeyInput;
use me_base::AssetGuid;
use me_project::{
    frame_pacing::{FRAME_PACING_PATH, MAX_TARGET_FRAME_RATE, ProjectFramePacing},
    player_settings::{
        MAX_APPLICATION_ID_BYTES, MAX_SPLASH_DURATION_SECONDS, MAX_SPLASH_FADE_OUT_SECONDS,
        MAX_TITLE_CHARS, MAX_VERSION_BYTES, MAX_WINDOW_DIMENSION, PLAYER_SETTINGS_PATH,
        ProjectPlayerSettings, SplashSettings, WindowMode,
    },
};
use std::path::PathBuf;
use storage::FileState;
use winit::keyboard::{KeyCode, ModifiersState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab { #[default] Window, Identity, Pacing, Scripts }

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Title, Width, Height, Rate, ApplicationId, Version, Search, Priority,
    SplashDuration, SplashFadeOut, SplashBgR, SplashBgG, SplashBgB,
}

impl Field {
    fn id(self) -> &'static str {
        match self {
            Self::Title => "PlayerSetTitle", Self::Width => "PlayerSetWidth", Self::Height => "PlayerSetHeight",
            Self::Rate => "PlayerSetRate", Self::ApplicationId => "PlayerSetApplicationId", Self::Version => "PlayerSetVersion",
            Self::Search => "PlayerSetScriptSearch", Self::Priority => "PlayerSetPriority",
            Self::SplashDuration => "PlayerSetSplashDuration", Self::SplashFadeOut => "PlayerSetSplashFadeOut",
            Self::SplashBgR => "PlayerSetSplashBgR", Self::SplashBgG => "PlayerSetSplashBgG", Self::SplashBgB => "PlayerSetSplashBgB",
        }
    }
}

#[derive(Default)]
pub(crate) struct Settings {
    root: PathBuf,
    tab: Tab,
    window: FileState<ProjectPlayerSettings>,
    pacing: FileState<ProjectFramePacing>,
    scripts: scripts::Scripts,
    text: [String; 13],
    window_icon: Option<AssetGuid>,
    splash_enabled: bool,
    splash_logo: Option<AssetGuid>,
    splash_alpha: f32,
    mode: WindowMode,
    fixed_size: bool,
    resizable: bool,
    limited: bool,
    vsync: bool,
    focus: Option<Field>,
    initial: String,
    replace: bool,
    feedback: Option<Result<(), String>>,
}

impl Settings {
    fn reload(&mut self, tab: Tab) {
        self.feedback = None;
        self.focus = None;
        match tab {
            Tab::Window | Tab::Identity => {
                self.window = FileState::load(&self.root, PLAYER_SETTINGS_PATH, ProjectPlayerSettings::from_ron);
                let saved = &self.window.saved;
                self.mode = saved.mode;
                self.fixed_size = saved.resolution.is_some();
                self.resizable = saved.resizable;
                self.text[Field::Title as usize] = saved.title.clone();
                self.text[Field::ApplicationId as usize] = saved.application_id.clone().unwrap_or_default();
                self.text[Field::Version as usize] = saved.version.clone().unwrap_or_default();
                self.window_icon = saved.window_icon;
                self.splash_enabled = saved.splash.enabled;
                self.splash_logo = saved.splash.logo_guid;
                self.splash_alpha = saved.splash.background_color[3];
                self.text[Field::SplashDuration as usize] = format_float(saved.splash.duration_seconds);
                self.text[Field::SplashFadeOut as usize] = format_float(saved.splash.fade_out_seconds);
                self.text[Field::SplashBgR as usize] = format_float(saved.splash.background_color[0]);
                self.text[Field::SplashBgG as usize] = format_float(saved.splash.background_color[1]);
                self.text[Field::SplashBgB as usize] = format_float(saved.splash.background_color[2]);
                let [w, h] = saved.resolution.unwrap_or([1280, 720]);
                self.text[Field::Width as usize] = w.to_string();
                self.text[Field::Height as usize] = h.to_string();
            }
            Tab::Pacing => {
                self.pacing = FileState::load(&self.root, FRAME_PACING_PATH, ProjectFramePacing::from_ron);
                let saved = self.pacing.saved;
                self.limited = saved.target_frame_rate.is_some();
                self.vsync = saved.vsync;
                self.text[Field::Rate as usize] = saved.target_frame_rate.unwrap_or(60).to_string();
            }
            Tab::Scripts => self.load_scripts(None),
        }
    }

    fn read_error(&self) -> Option<&str> {
        match self.tab {
            Tab::Window | Tab::Identity => self.window.error.as_deref(), Tab::Pacing => self.pacing.error.as_deref(),
            Tab::Scripts => self.scripts.file.error.as_deref(),
        }
    }

    fn number(&self, field: Field, max: u32, label: &str) -> Result<u32, String> {
        let text = &self.text[field as usize];
        text.parse::<u32>().ok().filter(|n| text.len() <= 10 && text.bytes().all(|c| c.is_ascii_digit()) && (1..=max).contains(n))
            .ok_or_else(|| format!("{label} must be a whole number from 1 to {max}."))
    }

    fn splash_value(&self) -> Result<SplashSettings, String> {
        let parse_range = |field: Field, max: f32, label: &str| -> Result<f32, String> {
            let text = self.text[field as usize].trim();
            text.parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && (0.0..=max).contains(v))
                .ok_or_else(|| format!("{label} must be a number from 0 to {max}."))
        };
        let duration_seconds = parse_range(Field::SplashDuration, MAX_SPLASH_DURATION_SECONDS, "Splash duration")?;
        let fade_out_seconds = parse_range(Field::SplashFadeOut, MAX_SPLASH_FADE_OUT_SECONDS, "Splash fade out")?;
        let r = parse_range(Field::SplashBgR, 1.0, "Splash background R")?;
        let g = parse_range(Field::SplashBgG, 1.0, "Splash background G")?;
        let b = parse_range(Field::SplashBgB, 1.0, "Splash background B")?;
        let a = if self.splash_alpha.is_finite() { self.splash_alpha.clamp(0.0, 1.0) } else { 1.0 };
        Ok(SplashSettings {
            enabled: self.splash_enabled,
            logo_guid: self.splash_logo,
            background_color: [r, g, b, a],
            duration_seconds,
            fade_out_seconds,
        })
    }

    fn window_value(&self) -> Result<ProjectPlayerSettings, String> {
        let resolution = if self.fixed_size {
            Some([self.number(Field::Width, MAX_WINDOW_DIMENSION, "Width")?, self.number(Field::Height, MAX_WINDOW_DIMENSION, "Height")?])
        } else { None };
        let optional = |field: Field| {
            let draft = &self.text[field as usize];
            (!draft.is_empty()).then(|| draft.clone())
        };
        let value = ProjectPlayerSettings {
            title: self.text[Field::Title as usize].clone(), mode: self.mode, resizable: self.resizable, resolution,
            application_id: optional(Field::ApplicationId), version: optional(Field::Version), window_icon: self.window_icon,
            splash: self.splash_value()?,
            schema_version: self.window.saved.schema_version,
        };
        value.validate().map_err(|e| e.message)?;
        Ok(value)
    }

    fn pacing_value(&self) -> Result<ProjectFramePacing, String> {
        let target_frame_rate = if self.limited { Some(self.number(Field::Rate, MAX_TARGET_FRAME_RATE, "Frame rate")?) } else { None };
        Ok(ProjectFramePacing { target_frame_rate, vsync: self.vsync, ..Default::default() })
    }

    fn dirty(&self, tab: Tab) -> bool {
        match tab {
            Tab::Window | Tab::Identity => self.window_value().as_ref() != Ok(&self.window.saved),
            Tab::Pacing => self.pacing_value().as_ref() != Ok(&self.pacing.saved),
            Tab::Scripts => self.scripts.dirty(),
        }
    }

    fn apply(&mut self) -> Result<(), String> {
        match self.tab {
            Tab::Window | Tab::Identity => {
                let next = self.window_value()?;
                if let Some(guid) = next.window_icon {
                    me_asset::window_icon::from_project(&self.root, guid).map_err(|e| format!("Check the icon or clear it. {e}"))?;
                }
                if let Some(guid) = next.splash.logo_guid {
                    me_asset::window_icon::from_project(&self.root, guid).map_err(|e| format!("Check the splash logo or clear it. {e}"))?;
                }
                self.window.apply(&self.root, PLAYER_SETTINGS_PATH, next)?;
            }
            Tab::Pacing => {
                let next = self.pacing_value()?;
                self.pacing.apply(&self.root, FRAME_PACING_PATH, next)?;
            }
            Tab::Scripts => self.save_scripts()?,
        }
        self.focus = None;
        Ok(())
    }

    fn fields(&self) -> &'static [Field] {
        match self.tab {
            Tab::Window if self.fixed_size => &[Field::Title, Field::Width, Field::Height],
            Tab::Window => &[Field::Title],
            Tab::Identity => &[
                Field::ApplicationId, Field::Version,
                Field::SplashDuration, Field::SplashFadeOut,
                Field::SplashBgR, Field::SplashBgG, Field::SplashBgB,
            ],
            Tab::Pacing if self.limited => &[Field::Rate],
            Tab::Pacing => &[],
            Tab::Scripts if self.scripts.current().is_some() => &[Field::Search, Field::Priority],
            Tab::Scripts => &[Field::Search],
        }
    }

    pub(crate) fn is_identity_tab(&self) -> bool { self.tab == Tab::Identity }
    pub(crate) fn is_scripts_tab(&self) -> bool { self.tab == Tab::Scripts }
    pub(crate) fn splash_enabled(&self) -> bool { self.splash_enabled }
    pub(crate) fn splash_logo(&self) -> Option<AssetGuid> { self.splash_logo }
    pub(crate) fn splash_text(&self, index: usize) -> &str {
        match index {
            0 => &self.text[Field::SplashDuration as usize],
            1 => &self.text[Field::SplashFadeOut as usize],
            2 => &self.text[Field::SplashBgR as usize],
            3 => &self.text[Field::SplashBgG as usize],
            _ => &self.text[Field::SplashBgB as usize],
        }
    }
    pub(crate) fn splash_focused(&self, index: usize) -> bool {
        let target = match index {
            0 => Field::SplashDuration,
            1 => Field::SplashFadeOut,
            2 => Field::SplashBgR,
            3 => Field::SplashBgG,
            _ => Field::SplashBgB,
        };
        self.focus == Some(target)
    }
    pub(crate) fn script_stage(&self) -> Option<me_project::script_order::ScriptLifecycleStage> {
        self.scripts.stage
    }
    pub(crate) fn has_current_script(&self) -> bool {
        self.scripts.current().is_some()
    }
    pub(crate) fn current_script_default_priority(&self) -> i32 {
        self.scripts.current().and_then(|c| c.original).unwrap_or(0)
    }

    fn focus(&mut self, field: Field) {
        if self.focus != Some(field) {
            self.initial.clone_from(&self.text[field as usize]);
            self.begin_script_edit(field);
        }
        self.focus = Some(field);
        self.replace = true;
        self.feedback = None;
    }
}

pub(crate) fn active(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Player
}

fn writable(state: &EditorState) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && state.project_root == state.player_settings.root && state.player_settings.read_error().is_none()
}

pub(crate) fn is_writable(state: &EditorState) -> bool { writable(state) }

fn format_float(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.into() }
}

fn select_image_guid<'a>(
    root: &std::path::Path,
    selected: Option<&std::path::Path>,
    lookup: impl FnOnce(&AssetGuid) -> Option<&'a std::path::Path>,
) -> Result<AssetGuid, String> {
    let relative = selected.and_then(|path| path.strip_prefix(root).ok())
        .ok_or("Select a square color image in Project first.")?;
    let guid = me_asset::window_icon::validate_selected(root, relative)?;
    if lookup(&guid) != Some(relative) {
        return Err("Image GUID is missing or duplicated. Refresh Project and check the image.".to_owned());
    }
    Ok(guid)
}

pub(crate) fn open(state: &mut EditorState) {
    state.close_menus();
    let ui = &mut state.player_settings;
    let changed_root = ui.root != state.project_root;
    if changed_root { *ui = Settings { root: state.project_root.clone(), ..Default::default() }; }
    for tab in [Tab::Window, Tab::Pacing] {
        if changed_root || !ui.dirty(tab) { ui.reload(tab); }
    }
    if ui.tab == Tab::Scripts && !ui.scripts.dirty() { ui.load_scripts(state.selected_asset.as_deref()); }
    ui.focus = None;
    state.ime_preedit.clear();
    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::Player;
}

pub(crate) fn command(state: &mut EditorState, name: &str) -> bool {
    if !name.starts_with("PlayerSet") { return false; }
    if !active(state) || !state.ime_preedit.is_empty() { return true; }
    let can_edit = writable(state);
    let ui = &mut state.player_settings;
    if ui.root != state.project_root { return true; }
    match name {
        "PlayerSetWindow" | "PlayerSetIdentity" | "PlayerSetPacing" | "PlayerSetScripts" => {
            ui.tab = match name { "PlayerSetWindow" => Tab::Window, "PlayerSetIdentity" => Tab::Identity, "PlayerSetPacing" => Tab::Pacing, _ => Tab::Scripts };
            if ui.tab == Tab::Scripts && !ui.scripts.dirty() { ui.load_scripts(state.selected_asset.as_deref()); }
            ui.focus = None;
            ui.feedback = None;
        }
        "PlayerSetRevert" => ui.reload(ui.tab),
        "PlayerSetScriptPrev" | "PlayerSetScriptNext" if ui.tab == Tab::Scripts => {
            ui.step_script(name == "PlayerSetScriptNext");
            ui.focus = None;
            ui.feedback = None;
        }
        _ if !can_edit => {}
        "PlayerSetApply" => {
            if ui.dirty(ui.tab) { ui.feedback = Some(ui.apply()); }
        }
        "PlayerSetUseIcon" if ui.tab == Tab::Identity => {
            ui.focus = None;
            let result = select_image_guid(
                &ui.root,
                state.selected_asset.as_deref(),
                |guid| state.asset_refresh.preview_paths.get(guid).and_then(Option::as_deref),
            );
            match result {
                Ok(guid) => { ui.window_icon = Some(guid); ui.feedback = None; }
                Err(error) => ui.feedback = Some(Err(error)),
            }
        }
        "PlayerSetSplashUseLogo" if ui.tab == Tab::Identity => {
            ui.focus = None;
            let result = select_image_guid(
                &ui.root,
                state.selected_asset.as_deref(),
                |guid| state.asset_refresh.preview_paths.get(guid).and_then(Option::as_deref),
            );
            match result {
                Ok(guid) => { ui.splash_logo = Some(guid); ui.feedback = None; }
                Err(error) => ui.feedback = Some(Err(error)),
            }
        }
        _ if ui.tab == Tab::Scripts && name.starts_with("PlayerSetScriptStage_") => {
            ui.set_script_stage(name.strip_prefix("PlayerSetScriptStage_").unwrap_or("All"));
            ui.focus = None;
            ui.feedback = None;
        }
        _ if let Some(field) = ui.fields().iter().find(|f| f.id() == name) => ui.focus(*field),
        _ => {
            match (ui.tab, name) {
                (Tab::Window, "PlayerSetWindowed") => ui.mode = WindowMode::Windowed,
                (Tab::Window, "PlayerSetMaximized") => ui.mode = WindowMode::Maximized,
                (Tab::Window, "PlayerSetBorderless") => ui.mode = WindowMode::Borderless,
                (Tab::Window, "PlayerSetFixed") => ui.fixed_size = !ui.fixed_size,
                (Tab::Window, "PlayerSetResizable") => ui.resizable = !ui.resizable,
                (Tab::Identity, "PlayerSetClearIcon") => ui.window_icon = None,
                (Tab::Identity, "PlayerSetSplashToggle") => ui.splash_enabled = !ui.splash_enabled,
                (Tab::Identity, "PlayerSetSplashClearLogo") => ui.splash_logo = None,
                (Tab::Identity, "PlayerSetSplashBg_Dark") => {
                    ui.text[Field::SplashBgR as usize] = "0.06".into();
                    ui.text[Field::SplashBgG as usize] = "0.07".into();
                    ui.text[Field::SplashBgB as usize] = "0.09".into();
                }
                (Tab::Identity, "PlayerSetSplashBg_Slate") => {
                    ui.text[Field::SplashBgR as usize] = "0.14".into();
                    ui.text[Field::SplashBgG as usize] = "0.16".into();
                    ui.text[Field::SplashBgB as usize] = "0.2".into();
                }
                (Tab::Identity, "PlayerSetSplashBg_Light") => {
                    ui.text[Field::SplashBgR as usize] = "0.95".into();
                    ui.text[Field::SplashBgG as usize] = "0.95".into();
                    ui.text[Field::SplashBgB as usize] = "0.96".into();
                }
                (Tab::Pacing, "PlayerSetLimit") => ui.limited = !ui.limited,
                (Tab::Pacing, "PlayerSetVsync") => ui.vsync = !ui.vsync,
                (Tab::Scripts, "PlayerSetScriptReset") => ui.reset_script_priority(),
                _ => return true,
            }
            ui.focus = None;
            ui.feedback = None;
        }
    }
    true
}

pub(crate) fn ime_owner(state: &EditorState) -> Option<&'static str> {
    if active(state) && writable(state) { state.player_settings.focus.map(Field::id) } else { None }
}

pub(crate) fn insert(state: &mut EditorState, text: &str) -> bool {
    if !active(state) { return false; }
    if !text.is_empty() && writable(state) && let Some(field) = state.player_settings.focus {
        let ui = &mut state.player_settings;
        let draft = &mut ui.text[field as usize];
        if std::mem::take(&mut ui.replace) { draft.clear(); }
        // Preserve one overflow character so an oversized paste cannot become a valid value.
        let max = match field {
            Field::Title => MAX_TITLE_CHARS, Field::ApplicationId => MAX_APPLICATION_ID_BYTES, Field::Version => MAX_VERSION_BYTES,
            Field::Search => 256, Field::Priority => 11, _ => 10,
        };
        draft.extend(text.chars().take((max + 1).saturating_sub(draft.chars().count())));
        ui.edit_script_field(field);
        ui.feedback = None;
    }
    true
}

pub(crate) fn key(state: &mut EditorState, input: EditorKeyInput<'_>, mods: ModifiersState) -> bool {
    if !active(state) { return false; }
    if !input.pressed || !state.ime_preedit.is_empty() { return true; }
    let can_edit = writable(state);
    let ui = &mut state.player_settings;
    match input.code {
        Some(KeyCode::Escape) if !input.repeat => {
            if let Some(field) = ui.focus.take() {
                ui.text[field as usize] = std::mem::take(&mut ui.initial);
                ui.cancel_script_edit(field);
                ui.feedback = None;
            } else { state.active_modal = ActiveModal::None; }
        }
        _ if !can_edit => {}
        Some(KeyCode::KeyA) if mods.control_key() || mods.super_key() => ui.replace = true,
        Some(KeyCode::KeyV) if !input.repeat && ui.focus.is_some() && (mods.control_key() || mods.super_key()) => {
            let text = crate::inspector_panel::script_console::paste_text().unwrap_or_else(|| state.clipboard_text.clone());
            insert(state, &text);
        }
        Some(KeyCode::Tab) if !ui.fields().is_empty() => {
            let fields = ui.fields();
            let index = fields.iter().position(|field| Some(*field) == ui.focus);
            let next = if mods.shift_key() { index.unwrap_or(0) + fields.len() - 1 } else { index.map_or(0, |i| i + 1) };
            ui.focus(fields[next % fields.len()]);
        }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if let Some(field) = ui.focus {
                let text = &mut ui.text[field as usize];
                if std::mem::take(&mut ui.replace) { text.clear(); } else { text.pop(); }
                ui.edit_script_field(field);
                ui.feedback = None;
            }
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !input.repeat => { command(state, "PlayerSetApply"); }
        _ if !mods.control_key() && !mods.alt_key() && !mods.super_key() => {
            if let Some(text) = input.text.filter(|value| !value.chars().any(char::is_control)) { insert(state, text); }
        }
        _ => {}
    }
    true
}
