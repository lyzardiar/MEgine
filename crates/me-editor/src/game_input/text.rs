//! Native text ownership in the shared Editor window.

use crate::state::{EditorState, FocusedInput};
use me_app::App;
use me_ecs::Entity;
use me_platform::text_input::{ImeSession, logical_candidate_area, set_ime_cursor_area};
use me_platform::KeyCode;
use me_ui_bridge::{CanvasImeRequest, CanvasNavInput, CanvasRuntime};
use winit::event::Ime;
use winit::window::Window;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextOwner {
    ProjectName(u8),
    PlayerSetting(&'static str),
    QuickSearch,
    SceneOpen,
    SceneSaveAs,
    AssetTransfer,
    LayoutProfile,
    WindowsBuildName,
    ComponentSearch,
    SpriteSearch(Entity),
    DataAsset(u64),
    Editor(FocusedInput),
    FontPanel(&'static str),
    ExternalPath,
    MaterialGraph(u32, usize),
    ColorPicker(usize),
    Game(Entity),
}

type Preedit = (String, Option<(usize, usize)>);

#[derive(Default)]
pub(super) struct GameTextInput {
    native_window: Option<winit::window::WindowId>,
    window_focused: Option<bool>,
    owner: Option<TextOwner>,
    ime: ImeSession<TextOwner>,
    caret: Option<([f64; 2], [f64; 2])>,
    last_ime_anchor: Option<[f32; 4]>,
    preedit: Option<Preedit>,
    typed_before_preedit: Option<usize>,
    preedit_cleared: bool,
    disabled: bool,
}

impl super::GameInput {
    pub(super) fn window_accepts_input(&self) -> bool { self.text.window_focused != Some(false) }

    pub(crate) fn clear_pending_text(&mut self) {
        self.text.preedit = None;
        self.text.typed_before_preedit = None;
        self.text.preedit_cleared = false;
        self.text.disabled = false;
        self.platform.ime = Default::default();
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn replay_ime(&mut self, event: me_ui_bridge::canvas_replay::ImeEvent) {
        use me_ui_bridge::canvas_replay::ImeEvent;
        match event {
            ImeEvent::Preedit(text, cursor) => {
                self.text.typed_before_preedit.get_or_insert(self.platform.typed_chars.len());
                self.text.preedit = Some((text, cursor));
            }
            ImeEvent::Commit(text) => {
                self.text.preedit_cleared = true;
                self.platform.ime.committed.push_str(&text);
            }
            ImeEvent::Disabled => { self.text.preedit_cleared = true; self.text.disabled = true; }
        }
    }

    pub(crate) fn take_game_ime(&mut self, input: &mut CanvasNavInput) {
        let escape = input.keys_just_pressed.contains(&KeyCode::Escape);
        let preedit = self.text.preedit.take();
        input.typed_before_preedit = self.text.typed_before_preedit.take().unwrap_or_default();
        // Retain the composition boundary until Canvas processes its commit or Escape.
        input.ime_preedit = if self.text.preedit_cleared && !(preedit.is_some() && (escape || !input.ime_committed.is_empty())) {
            Some((String::new(), None))
        } else { preedit };
        input.ime_disabled = self.text.disabled;
        if !input.ime_committed.is_empty() {
            input.keys_just_pressed.retain(|&key| key == KeyCode::Escape);
        }
    }
}

impl EditorState {
    fn text_owner(&self, app: &App, request: CanvasImeRequest) -> Option<TextOwner> {
        if crate::scene_leave::blocking(self) || self.game_input.text.window_focused != Some(true) { return None; }
        if crate::surface_preview::graph::active(self) {
            return crate::surface_preview::graph::ime_field(self).map(|(id, axis)| TextOwner::MaterialGraph(id, axis));
        }
        if self.active_modal == crate::state::ActiveModal::GameResolution { return None; } // ASCII pixel dimensions
        if self.active_modal == crate::state::ActiveModal::LayoutProfiles { return Some(TextOwner::LayoutProfile); }
        if self.active_modal == crate::state::ActiveModal::QuickSearch { return Some(TextOwner::QuickSearch); }
        if self.active_modal == crate::state::ActiveModal::SceneOpen { return Some(TextOwner::SceneOpen); }
        if self.active_modal == crate::state::ActiveModal::SceneSaveAs { return Some(TextOwner::SceneSaveAs); }
        if self.active_modal == crate::state::ActiveModal::AssetTransfer { return crate::asset_db::transfer::editing(self).then_some(TextOwner::AssetTransfer); }
        if crate::player_build::windows::editing(self) { return Some(TextOwner::WindowsBuildName); }
        if crate::state::tag_layers::active(self) { return crate::state::tag_layers::ime_owner(self).map(TextOwner::ProjectName); }
        if crate::state::player_settings::active(self) { return crate::state::player_settings::ime_owner(self).map(TextOwner::PlayerSetting); }
        if self.external_projects.routed() { return self.external_projects.ime_active().then_some(TextOwner::ExternalPath); }
        if let Some(channel) = crate::color_picker::wheel::ime_field(self) { return Some(TextOwner::ColorPicker(channel)); }
        if self.game_captured() {
            return request.allowed.then(|| app.world.resource::<CanvasRuntime>().focused_input()).flatten().map(TextOwner::Game);
        }
        if crate::inspector_2d::sprite_browser::active(self) {
            return crate::inspector_2d::sprite_browser::search_owner(self).map(TextOwner::SpriteSearch);
        }
        if crate::component_search::active(self.open_menu) { return Some(TextOwner::ComponentSearch); }
        crate::inspector_panel::data_asset::ime_owner(self).map(TextOwner::DataAsset)
            .or_else(|| crate::inspector_font_ui::ime_field(self).map(TextOwner::FontPanel))
            .or_else(|| (self.focused_input != FocusedInput::None).then_some(TextOwner::Editor(self.focused_input)))
    }

    pub(crate) fn game_window_focus(&mut self, app: &mut App, focused: bool) {
        self.game_input.text.window_focused = Some(focused);
        use me_ui_bridge::{canvas_replay::CanvasEvent, input_actions::CanvasActionFeedback};
        let event = if focused { CanvasEvent::FocusGained } else { CanvasEvent::FocusLost };
        self.game_input.actions.event(&mut app.world, event, false, |_, _| CanvasActionFeedback::default());
        if !focused {
            self.game_input.actions.modifiers = Default::default();
            crate::inspector_panel::tile_inspector_actions::input::suspend(self);
            crate::inspector_panel::data_asset::cancel(self);
            self.ime_preedit.clear();
            self.game_input.held_keys.clear();
            self.release_game_input();
            self.flush_game_pointer(app);
        }
    }

    pub(crate) fn route_native_ime(&mut self, app: &mut App, event: Ime) {
        if self.game_input.actions.listening(&app.world) { return; }
        let owner = self.text_owner(app, app.world.resource::<CanvasRuntime>().nav_ime_request(&app.world));
        if event == Ime::Enabled {
            self.game_input.text.caret = None;
            self.game_input.text.last_ime_anchor = None;
        }
        if owner != self.game_input.text.owner || !self.game_input.text.ime.accepts(owner, &event) { return; }
        match owner {
            Some(TextOwner::Game(_)) => {
                let input = &mut self.game_input;
                match event {
                    Ime::Preedit(text, cursor) if !text.is_empty() => {
                        input.text.typed_before_preedit.get_or_insert(input.platform.typed_chars.len());
                        input.text.preedit = Some((text, cursor));
                        input.text.preedit_cleared = false;
                        input.text.disabled = false;
                    }
                    Ime::Preedit(_, _) => input.text.preedit_cleared = true,
                    Ime::Commit(text) => {
                        input.text.preedit_cleared = true;
                        crate::keyboard::handle_ime_commit(self, &text);
                    }
                    Ime::Disabled => {
                        input.text.preedit_cleared = true;
                        input.text.disabled = true;
                    }
                    Ime::Enabled => unreachable!(),
                }
            }
            Some(TextOwner::ProjectName(_) | TextOwner::PlayerSetting(_)) => match event {
                Ime::Preedit(text, _) => self.ime_preedit = text,
                Ime::Commit(text) => {
                    self.ime_preedit.clear();
                    if !crate::state::player_settings::insert(self, &text) { crate::state::tag_layers::insert(self, &text); }
                }
                Ime::Disabled => self.ime_preedit.clear(),
                Ime::Enabled => unreachable!(),
            },
            Some(TextOwner::QuickSearch | TextOwner::SceneOpen | TextOwner::SceneSaveAs | TextOwner::LayoutProfile | TextOwner::AssetTransfer) => match event {
                Ime::Preedit(text, cursor) => {
                    crate::asset_db::transfer::preedit(self, cursor);
                    if let Some(manager) = &mut self.tools.layout_profiles { manager.preedit_cursor = cursor; }
                    if let Some(draft) = &mut self.scene_document.scene_save_as { draft.preedit_cursor = cursor; }
                    self.ime_preedit = text;
                }
                Ime::Commit(text) => crate::keyboard::handle_ime_commit(self, &text),
                Ime::Disabled => self.ime_preedit.clear(),
                Ime::Enabled => unreachable!(),
            },
            Some(TextOwner::WindowsBuildName) => match event {
                Ime::Preedit(text, cursor) => crate::player_build::windows::preedit(self, text, cursor),
                Ime::Commit(text) => crate::keyboard::handle_ime_commit(self, &text),
                Ime::Disabled => crate::player_build::windows::preedit(self, String::new(), None),
                Ime::Enabled => unreachable!(),
            },
            Some(TextOwner::DataAsset(owner)) => crate::inspector_panel::data_asset::route_ime(self, owner, event),
            Some(TextOwner::ComponentSearch | TextOwner::Editor(_) | TextOwner::FontPanel(_)) => match event {
                Ime::Preedit(text, cursor) => {
                    if !text.is_empty() { crate::agent_panel::approval_keys::clear(self); }
                    if self.open_menu == crate::state::OpenMenu::AddComponent { self.component_search.preedit_cursor = cursor; }
                    else {
                        crate::name_edit::preedit_cursor(self, cursor);
                        crate::inspector_2d::text_edit::preedit_cursor(self, cursor);
                    }
                    self.ime_preedit = text;
                }
                Ime::Commit(text) => {
                    crate::keyboard::handle_ime_commit(self, &text);
                    if self.open_menu != crate::state::OpenMenu::AddComponent { crate::inspector_ik2d::preview_field(self, app); }
                }
                Ime::Disabled => self.ime_preedit.clear(),
                Ime::Enabled => unreachable!(),
            },
            Some(TextOwner::SpriteSearch(_)) => match event {
                Ime::Preedit(text, cursor) => {
                    self.sprite_browser.preedit_cursor = cursor;
                    self.ime_preedit = text;
                }
                Ime::Commit(text) => crate::keyboard::handle_ime_commit(self, &text),
                Ime::Disabled => self.ime_preedit.clear(),
                Ime::Enabled => unreachable!(),
            },
            Some(TextOwner::MaterialGraph(..)) => match event {
                Ime::Preedit(text, _) => self.ime_preedit = text,
                Ime::Commit(text) => { self.ime_preedit.clear(); crate::surface_preview::graph::input::text(self, &text); }
                Ime::Disabled => self.ime_preedit.clear(),
                Ime::Enabled => unreachable!(),
            },
            Some(TextOwner::ExternalPath) => match event {
                Ime::Preedit(text, _) => self.external_projects.set_preedit(text),
                Ime::Commit(text) => { crate::external_project_ui::text(self, &text); }
                Ime::Disabled => self.external_projects.set_preedit(String::new()),
                Ime::Enabled => unreachable!(),
            },
            Some(TextOwner::ColorPicker(_)) => match event {
                Ime::Preedit(text, cursor) => self.color_wheel.set_ime_preedit(text, cursor),
                Ime::Commit(text) => self.color_wheel.commit_ime(&text),
                Ime::Disabled => self.color_wheel.clear_ime(),
                Ime::Enabled => unreachable!(),
            },
            None => {}
        }
    }

    fn sync_text_owner(&mut self, app: &App, request: CanvasImeRequest) -> (Option<TextOwner>, Option<TextOwner>) {
        let owner = self.text_owner(app, request);
        let previous = std::mem::replace(&mut self.game_input.text.owner, owner);
        if previous != owner {
            self.game_input.clear_pending_text();
            let input = &mut self.game_input.text;
            input.ime = ImeSession::default();
            input.caret = None;
            input.last_ime_anchor = None;
            self.ime_preedit.clear();
            if matches!(previous, Some(TextOwner::ColorPicker(_))) {
                self.color_wheel.clear_ime();
            }
            if matches!(previous, Some(TextOwner::DataAsset(_))) && !matches!(owner, Some(TextOwner::DataAsset(_))) {
                crate::inspector_panel::data_asset::cancel(self);
            }
        }
        (previous, owner)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn sync_replay_ime(&mut self, app: &mut App) {
        let request = app.world.resource::<CanvasRuntime>().nav_ime_request(&app.world);
        let (previous, owner) = self.sync_text_owner(app, request);
        if previous != owner && owner.is_some() { self.route_native_ime(app, Ime::Enabled); }
    }

    pub(crate) fn sync_game_text_window(&mut self, window: &Window, app: &App, cursor: [f32; 2], request: CanvasImeRequest, editor_anchor: Option<[f32; 4]>) {
        let (previous, owner) = self.sync_text_owner(app, request);
        let input = &mut self.game_input.text;
        let switched = input.native_window.replace(window.id()) != Some(window.id());
        if switched {
            input.caret = None;
            input.last_ime_anchor = None;
        }
        let changed = previous != owner || switched;
        if changed {
            if previous.is_some() { window.set_ime_allowed(false); }
            if owner.is_some() { window.set_ime_allowed(true); }
        }
        let (physical, anchor_changed) = match owner {
            Some(TextOwner::Game(_)) => {
                input.last_ime_anchor = None;
                (request.cursor_area_px, false)
            }
            Some(_) => {
                let anchor_changed = editor_anchor != input.last_ime_anchor;
                input.last_ime_anchor = editor_anchor;
                (editor_anchor.or_else(|| changed.then_some([cursor[0], cursor[1], 0.0, 0.0])), anchor_changed)
            }
            None => {
                input.last_ime_anchor = None;
                return;
            }
        };
        let caret = physical.map(|area| logical_candidate_area(area, window.scale_factor()));
        let input = &mut self.game_input.text;
        if caret != input.caret || ((changed || anchor_changed) && caret.is_some()) {
            input.caret = caret;
            if let Some(area) = caret { set_ime_cursor_area(window, area); }
        }
    }
}

#[cfg(any(test, feature = "qa-harness"))]
#[allow(dead_code, unused_imports)]
mod tests;
#[cfg(test)]
mod ime_anchor_tests;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use tests::reverse_tab_fixed_steps_and_lifecycle_replay;
