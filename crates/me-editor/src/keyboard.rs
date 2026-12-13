//! Panel-aware keyboard & IME input routing:
//! - `Shift+Space`: Toggle Maximize on the focused Dock panel (Unity signature shortcut!)
//! - Panel-aware `F2` (Rename asset in Project vs GameObject in Hierarchy), `Delete` (Delete asset vs GameObject),
//!   `Ctrl+D` (Duplicate asset vs GameObject), `Ctrl+X/C/V` & `Ctrl+Shift+V` (Entity clipboard), `Ctrl+Alt+C` (Copy Asset Path).

use crate::control_actions::{set_view_mode, toggle_play};
use crate::controls::{ActiveDrag, EditorInputController};
use crate::inspector_actions::{commit_inspector_name, commit_inspector_number};
use crate::tool_state::{frame_debugger_actions as frame_debugger, frame_debugger_graph_actions as frame_debugger_graph};
use crate::panels::hierarchy_search;
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu, ViewportTab};
use me_app::App;
use me_render::{DebugViewMode, GizmoMode, SceneRenderer};
use winit::event::KeyEvent;
use winit::keyboard::{KeyCode, PhysicalKey};

#[derive(Clone, Copy)]
pub(crate) struct EditorKeyInput<'a> {
    pub code: Option<KeyCode>,
    pub pressed: bool,
    pub repeat: bool,
    pub text: Option<&'a str>,
}

pub fn push_text(state: &mut EditorState, s: &str) {
    if crate::state::snap_step::text(state, s) { return; }
    if state.active_modal == ActiveModal::SceneOpen { crate::scene_document::open_recent::insert(state, s); return; }
    if state.active_modal == ActiveModal::SceneSaveAs { crate::scene_document::save_as::insert(state, s); return; }
    if crate::modal_windows::blocks_workspace(state) { return; }
    if crate::physics_material_2d::asset::text(state, s) { return; }
    if crate::component_search::text(state, s) { return; }
    if crate::external_project_ui::text(state, s) { return; }
    if crate::inspector_2d::sprite_browser::insert(state, s) { return; }
    if crate::inspector_2d::adaptive::text(state, s) { return; }
    if crate::inspector_virtual_list::input::insert_template_text(state, s) { return; }
    if crate::localization_actions::insert_text(state, s) { return; }
    if crate::state::input_actions_editor::text(state, s) { return; }
    if crate::inspector_panel::nested_asset::insert_text(state, s) { return; }
    if crate::inspector_panel::trail::insert_text(state, s) { return; }
    if crate::inspector_panel::line_renderer_2d::insert_text(state, s) { return; }
    if crate::inspector_lod_group::text(state, s) { return; }
    if crate::inspector_image_fill::gradient::insert_text(state, s) { return; }
    if crate::inspector_graphic_effects::insert_text(state, s) { return; }
    if crate::inspector_font_ui::text(state, s) { return; }
    if crate::state::audio::input::text_input(state, s) || crate::inspector_2d::inspector_sprite_shape_2d::sprites::picker_text(state, s) || crate::sprite_importer::normal_map::picker_text(state, s) || crate::rule_tile_actions::text(state, s) || crate::tile_palette::text(state, s) || crate::inspector_image_fill_actions::insert_text(state, s) { return; }
    match state.focused_input {
        FocusedInput::InspectorScript => crate::inspector_panel::script_actions::input_text(state, s),
        FocusedInput::CameraStackSearch => { crate::inspector_camera_stack_2d::text(state, s); }
        FocusedInput::RenderTextureSearch => { crate::render_texture_actions::text(state, s); }
        FocusedInput::CameraFollowTargetSearch => { crate::inspector_camera_follow_2d::picker::text(state, s); }
        FocusedInput::ScriptMenuSearch => crate::inspector_panel::script_input::update_search(state, s),
        FocusedInput::PhysicsMaterialSearch => crate::physics_2d::material::picker::text(state, s),
        FocusedInput::PhysicsBodySearch => crate::physics_2d::connected_search_text(state, s),
        FocusedInput::AgentPrompt => state.agent_draft.push_str(s),
        FocusedInput::HierarchySearch => { state.hierarchy_search.push_str(s); hierarchy_search::reset_scroll(state); }
        FocusedInput::HierarchyRename => state.rename_draft.push_str(s),
        FocusedInput::ProjectRename => state.asset_rename_draft.push_str(s),
        FocusedInput::InspectorName => state.insp_name_draft.push_str(s),
        FocusedInput::InspectorCanvas => {
            if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); }
            state.numeric_draft.push_str(s);
        }
        FocusedInput::InspectorNumber => {
            if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); }
            for ch in s.chars() {
                if ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+') {
                    state.numeric_draft.push(ch);
                }
            }
        }
        FocusedInput::AssetSearch => state.asset_search.push_str(s),
        FocusedInput::ProjectSearch => { state.project_search.push_str(s); state.reset_project_scroll(); }
        FocusedInput::ConsoleSearch => {
            state.console_search.extend(s.chars().filter(|ch| !ch.is_control()));
            crate::console_panel::reset_scroll(state);
        }
        FocusedInput::FrameDebugSearch => state.tools.frame_dbg.insert_search(s),
        FocusedInput::FrameDebugGraphSearch => state.tools.frame_dbg.graph.insert_search(s),
        FocusedInput::None | FocusedInput::TilePaletteSearch | FocusedInput::TileCreateName | FocusedInput::RuleTileCreateName | FocusedInput::RuleTileMatchGroup | FocusedInput::RuleTileConditionGroup => {}
    }
}

impl EditorInputController {
    pub fn handle_key_event(
        &mut self,
        event: &KeyEvent,
        state: &mut EditorState,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        let code = match event.physical_key {
            PhysicalKey::Code(c) => Some(c),
            PhysicalKey::Unidentified(_) => None,
        };
        self.route_key(EditorKeyInput { code, pressed: event.state.is_pressed(), repeat: event.repeat, text: event.text.as_deref() }, state, app, renderer);
    }

    pub(crate) fn route_key(&mut self, input: EditorKeyInput<'_>, state: &mut EditorState, app: &mut App, mut renderer: Option<&mut SceneRenderer>) {
        self.cancel_stale_canvas_picker(state, app);
        if let Some(code) = input.code {
            if !input.pressed {
                self.fly_keys.remove(&code);
                if matches!(code, KeyCode::ControlLeft | KeyCode::ControlRight) {
                    crate::project_panel::split::finish_wheel(state);
                }
                if code == KeyCode::Space { self.space_held = false; }
            }
            if input.repeat && self.fly_keys.contains(&code) { return; }
        }
        if crate::state::snap_step::key(state, input, self.modifiers) { return; }
        if crate::modal_windows::blocks_workspace(state) {
            crate::project_panel::marquee::cancel(state);
            state.input_actions.consume_owned_key(&input);
            self.finish_gizmo_drag(state, app, false);
            self.cancel_rect_drag(app);
            self.finish_transform_scrub(state, app, false);
            self.cancel_sprite_asset_drag(state);
            self.cancel_camera_fly();
            self.space_held = false;
            if !input.pressed && let Some(code) = input.code { self.editor_shortcut_keys.remove(&code); }
            if state.active_modal == ActiveModal::GameResolution {
                crate::game_input::resolution::key(input, self.modifiers, state, app);
            } else if state.active_modal == ActiveModal::SceneOpen {
                crate::scene_document::open_recent::key(input, self.modifiers, state, app, renderer);
            } else if state.active_modal == ActiveModal::SceneSaveAs {
                crate::scene_document::save_as::key(input, self.modifiers, state, app);
            } else if state.active_modal == ActiveModal::AssetDelete {
                if input.pressed && input.code == Some(KeyCode::Escape) { crate::asset_db::trash::cancel(state); }
            } else if !(input.code == Some(KeyCode::KeyS) && self.modifiers.shift_key()) {
                crate::scene_leave::key(input, self.modifiers, state, app, renderer);
            }
            return;
        }
        if crate::physics_2d::material::picker::key(state, app, input, self.modifiers) { return; }
        if crate::physics_material_2d::asset::key(input, self.modifiers, state, app) {
            if let Some(code) = input.code { self.editor_shortcut_keys.insert(code); }
            return;
        }
        if input.pressed && crate::project_panel::marquee::active(state) {
            if input.code == Some(KeyCode::Escape) {
                crate::project_panel::marquee::cancel(state);
                self.editor_shortcut_keys.insert(KeyCode::Escape);
            }
            return;
        }
        if input.pressed && matches!(self.active_drag, Some(ActiveDrag::Gizmo(_) | ActiveDrag::ScrubTransform(_) | ActiveDrag::Rect(crate::rect_tool::RectDrag::Sprite { .. })))
            && let Some(key) = input.code
            && !matches!(key, KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::ShiftLeft | KeyCode::ShiftRight
                | KeyCode::AltLeft | KeyCode::AltRight | KeyCode::SuperLeft | KeyCode::SuperRight)
        {
            if input.repeat { return; }
            // Saving, duplicating and changing tools must see the committed scene.
            self.finish_gizmo_drag(state, app, false);
            self.cancel_rect_drag(app);
            self.finish_transform_scrub(state, app, false);
            if key == KeyCode::Escape {
                self.editor_shortcut_keys.insert(key);
                return;
            }
        }
        if state.open_menu == OpenMenu::AddComponent && !state.ime_preedit.is_empty() { return; }
        if self.modifiers.is_empty() && let Some(code) = input.code
            && crate::menu_engine::navigation::key(state, app, code, input.pressed, input.repeat, renderer.as_deref_mut()) { return; }
        if state.open_menu == OpenMenu::DockTabContext && input.pressed
            && input.code == Some(KeyCode::KeyW) && self.modifiers == winit::keyboard::ModifiersState::CONTROL
        {
            self.editor_shortcut_keys.insert(KeyCode::KeyW);
            if !input.repeat && self.active_drag.is_none() && state.active_modal == ActiveModal::None {
                crate::control_actions::handle_unity_command("DockCtx_Close", state, app, renderer);
                if state.open_menu == OpenMenu::DockTabContext { state.close_menus(); }
            }
            return;
        }
        if state.open_menu == OpenMenu::SceneContext && input.pressed && let Some(code) = input.code {
            // Keep menu shortcuts scoped to the hit, even if Project had keyboard focus.
            if input.repeat { return; }
            let command = match code {
                KeyCode::Delete if self.modifiers.is_empty() => "SceneCtx_DeleteHit",
                KeyCode::KeyD if self.modifiers == winit::keyboard::ModifiersState::CONTROL => "SceneCtx_DuplicateHit",
                KeyCode::Escape => { state.close_menus(); return; }
                _ => return,
            };
            self.editor_shortcut_keys.insert(code);
            crate::control_actions::handle_unity_command(command, state, app, renderer);
            if state.open_menu == OpenMenu::SceneContext { state.close_menus(); }
            else { state.clear_scene_context(); }
            return;
        }
        if crate::external_project_ui::key(input, self.modifiers, state, app) {
            state.input_actions.consume_owned_key(&input);
            return;
        }
        let EditorKeyInput { code, pressed, repeat, text } = input;
        if pressed && state.project_split.dragging() {
            if code == Some(KeyCode::Escape) { self.cancel_project_split(state); }
            return;
        }
        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        if pressed && !repeat && alt && !ctrl && !shift && !self.modifiers.super_key()
            && self.active_drag.is_none() && let Some(key) = code
            && crate::project_panel::pathnav::shortcut(state, app, key)
        { return; }
        if pressed && ctrl && !shift && !alt && !self.modifiers.super_key() && code == Some(KeyCode::KeyO) && !state.game_capture_owned() {
            self.editor_shortcut_keys.insert(KeyCode::KeyO);
            if !repeat && self.active_drag.is_none() && crate::scene_document::open_recent::available(state) {
                self.cancel_camera_fly();
                self.space_held = false;
                crate::scene_document::open_recent::show(state, app, false);
            }
            return;
        }
        // Reserve the chord before panel-specific Ctrl+S handlers, even when Save As is disabled.
        if pressed && ctrl && shift && code == Some(KeyCode::KeyS) && !state.game_capture_owned() {
            self.editor_shortcut_keys.insert(KeyCode::KeyS);
            if !repeat && !alt && !self.modifiers.super_key() && self.active_drag.is_none()
                && crate::scene_document::save_as::available(state)
            {
                self.cancel_camera_fly();
                self.space_held = false;
                crate::scene_document::save_as::open(state, app);
            }
            return;
        }
        if state.open_menu == OpenMenu::AddComponent {
            if pressed && !(repeat && matches!(code, Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape))) {
                crate::component_search::key(code, text, ctrl || self.modifiers.super_key(), alt, shift, state, app, renderer.as_deref_mut());
            }
            return;
        }
        if state.active_modal == ActiveModal::UndoHistory && pressed && !repeat && !ctrl && !alt {
            let command = match code {
                Some(KeyCode::PageUp) => Some("UndoHistPagePrev"),
                Some(KeyCode::PageDown) => Some("UndoHistPageNext"),
                _ => None,
            };
            if let Some(command) = command {
                crate::control_actions::handle_unity_command(command, state, app, None);
                return;
            }
        }
        if pressed && !repeat && code == Some(KeyCode::KeyB) && ctrl && !shift && alt && !self.modifiers.super_key()
            && state.focus_panel == FocusPanel::Project && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
            && self.active_drag.is_none() && state.focused_input == FocusedInput::None
        { crate::project_panel::favorites::open_menu(state, app); return; }
        if pressed && let Some(key) = code
            && self.active_drag.is_none()
            && (!self.modifiers.super_key())
            && ((!ctrl && !alt) || state.focus_panel == FocusPanel::Project && state.focused_input == FocusedInput::None
                && (ctrl && !alt && key == KeyCode::KeyA || ctrl && alt && key == KeyCode::KeyC))
            && (!repeat || key != KeyCode::Enter)
            && crate::project_panel::rows::key(state, app, key, shift, ctrl, alt)
        { return; }
        if crate::inspector_2d::sprite_browser::key(state, app, input, self.modifiers, renderer.as_deref_mut()) { return; }
        if crate::color_picker::wheel::key(state, app, input, ctrl, shift) { return; }
        if pressed && let Some(key) = code && crate::build_scenes::key(state, key, ctrl, alt, shift) { return; }
        // An open particle curve or the focused emitter control owns traversal.
        // Other sections must not start a new Tab cycle over that focus.
        if pressed && !ctrl && !alt && !self.modifiers.super_key()
            && state.active_modal == ActiveModal::None && !state.game_capture_owned()
            && crate::inspector_particle_3d::curve_open(state)
            && let Some(key @ (KeyCode::Tab | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space | KeyCode::Escape)) = code
            && crate::inspector_particle_3d::key(key, ctrl, shift, alt, state, app) { return; }
        if pressed && !ctrl && !alt && !self.modifiers.super_key()
            && matches!(code, Some(KeyCode::Tab | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space))
            && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
            && state.focus_panel == FocusPanel::Inspector && !state.game_capture_owned()
            && (crate::inspector_particle_2d::curve_open(state) || crate::inspector_particle_2d::focused_control(state).is_some())
            && let Some(key) = code
            && crate::inspector_particle_2d::key(key, ctrl, shift, alt, state, app) { return; }
        if pressed && !repeat && let Some(key) = code && self.cancel_sprite_shape_key(state, app, key, ctrl) { return; }
        if pressed && crate::nav_actions::link::input::key(state, app, code, text, ctrl || self.modifiers.super_key(), shift, alt) {
            if let Some(key) = code { self.editor_shortcut_keys.insert(key); }
            return;
        }
        if pressed && let Some(key) = code && (key == KeyCode::Escape || ctrl && matches!(key, KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY))
            && (self.cancel_ik_inspector(state, app) | crate::scene_ik2d_overlay::finish(state, app, false)) { self.editor_shortcut_keys.insert(key); return; }
        if matches!(code, Some(KeyCode::ShiftLeft | KeyCode::ShiftRight)) {
            crate::inspector_panel::line_renderer_2d::scene::shift(state, pressed);
        }
        if pressed && (code == Some(KeyCode::Escape) || ctrl && matches!(code, Some(KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY)))
            && crate::state::audio::overlay::gizmos::finish(state, app, false) && code == Some(KeyCode::Escape) {
            self.editor_shortcut_keys.insert(KeyCode::Escape); return;
        }
        if crate::script_debug_ui::guard_key(state, &input, self.modifiers) { return; }
        if crate::inspector_panel::prefab::apply::key(code, pressed, repeat, [ctrl || self.modifiers.super_key(), shift, alt], state, app) { return; }
        if crate::inspector_panel::nested_asset::key(&input, [ctrl || self.modifiers.super_key(), shift, alt], state, app) { return; }
        if pressed && (code == Some(KeyCode::Escape) || ctrl && matches!(code, Some(KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY)))
            && matches!(self.active_drag, Some(crate::controls::ActiveDrag::LocalizationParam(_)))
            && let Some(crate::controls::ActiveDrag::LocalizationParam(drag)) = self.active_drag.take()
        {
            drag.finish(state, app, None);
            if code == Some(KeyCode::Escape) { self.editor_shortcut_keys.insert(KeyCode::Escape); return; }
        }
        if matches!(code, Some(KeyCode::AltLeft | KeyCode::AltRight)) { state.canvas_nav.alt = pressed && !state.game_capture_owned(); }
        let modifiers = me_platform::Modifiers { ctrl, shift, alt, super_key: self.modifiers.super_key() };
        if let Some(code) = code {
            // Capture ownership follows the physical key even if modifiers or panels change before release.
            if repeat && self.editor_shortcut_keys.contains(&code) { return; }
            if !repeat {
                let was_editor_key = self.editor_shortcut_keys.remove(&code);
                if !pressed && was_editor_key {
                    let event = me_ui_bridge::canvas_replay::CanvasEvent::Key { key: me_platform::KeyCode::from_winit(code),
                        phase: me_ui_bridge::canvas_replay::KeyPhase::Up, modifiers };
                    state.game_input.actions.event(&mut app.world, event, true, |_, _| Default::default());
                    return;
                }
            }
        }
        if pressed && code == Some(KeyCode::Escape) && matches!(self.active_drag, Some(crate::controls::ActiveDrag::Slider { ref id, .. }) if crate::audio_mixer_input::is_mixer_slider(id)) {
            state.mixer.finish_drag(true, app, state.is_playing);
            self.active_drag = None;
            return;
        }
        if pressed && code == Some(KeyCode::Escape)
            && crate::preview_lighting::finish(state, app, crate::preview_lighting::Gesture::Slider, false)
        {
            self.active_drag = None;
            self.editor_shortcut_keys.insert(KeyCode::Escape);
            return;
        }
        if pressed && code == Some(KeyCode::Escape) && crate::animator_override_layers::cancel_drag(state) {
            self.active_drag = None;
            return;
        }
        if !alt && !state.game_capture_owned() && crate::audio_mixer_input::key(input, ctrl, shift, state, app) { return; }
        if crate::state::audio::input::key(state, app, EditorKeyInput { code, pressed, repeat, text }, [ctrl, shift, alt]) { return; }
        if pressed && state.active_modal == ActiveModal::None && crate::inspector_ik2d::picker_key(state, app, code, text, ctrl, alt) { return; }
        if state.game_capture_owned() && state.input_actions.consume_owned_key(&input) { return; }
        if self.route_captured_game_key(EditorKeyInput { code, pressed, repeat, text }, modifiers, state, app) { return; }
        if pressed && code == Some(KeyCode::Escape) && matches!(self.active_drag, Some(ActiveDrag::HierReparent { .. })) {
            self.active_drag = None;
            crate::hierarchy_reparent::clear(state);
            return;
        }
        if pressed && !ctrl && !alt && let Some(code) = code && crate::inspector_sorting_group::actions::order_key(code, state, app, shift) { return; }
        if crate::state::input_actions_editor::key(&input, modifiers, state, app) { return; }
        if pressed && !repeat && ctrl && code == Some(KeyCode::KeyP)
            && (crate::physics_2d::buoyancy_draft_active(state) || crate::physics_2d::buoyancy_mask_open(state)) {
            crate::physics_2d::cancel_buoyancy_draft(state);
            state.close_menus();
            if self.handle_global_shortcut(KeyCode::KeyP, state, app) {
                self.editor_shortcut_keys.insert(KeyCode::KeyP);
                return;
            }
        }
        if crate::physics_2d::popup::area_popup_panel(state).is_some() {
            if pressed && let Some(code) = code {
                if !ctrl && !alt && !modifiers.super_key { crate::physics_2d::popup_key(code, shift, state, app); }
                if !repeat && crate::physics_2d::popup::area_popup_panel(state).is_none() { self.editor_shortcut_keys.insert(code); }
            }
            return;
        }
        if repeat && code == Some(KeyCode::Space) && state.focus_panel == FocusPanel::Inspector
            && matches!(state.physics_ui.keyboard_target.as_deref(), Some(crate::physics_2d::constant_force::ENABLE | crate::physics_2d::buoyancy_effector::ENABLE)) { return; }
        if crate::physics_2d::area_draft_active(state) {
            if !pressed { return; }
            match code {
                Some(KeyCode::KeyA) if ctrl || modifiers.super_key => state.canvas_replace_draft = true,
                Some(KeyCode::Backspace) if std::mem::take(&mut state.canvas_replace_draft) => state.numeric_draft.clear(),
                Some(KeyCode::Backspace) => { state.numeric_draft.pop(); }
                Some(KeyCode::Escape) => crate::physics_2d::cancel_draft(state),
                Some(KeyCode::Enter | KeyCode::NumpadEnter) => { crate::physics_2d::commit_field(state, app, true); }
                Some(KeyCode::Tab) if !ctrl && !alt && !modifiers.super_key => { crate::physics_2d::navigate_focus(KeyCode::Tab, shift, state, app); }
                _ => {
                    if !ctrl && !alt && !modifiers.super_key && let Some(text) = text {
                        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                        if !clean.is_empty() { push_text(state, &clean); }
                    }
                }
            }
            if !repeat && !crate::physics_2d::area_draft_active(state) && let Some(code) = code { self.editor_shortcut_keys.insert(code); }
            return;
        }
        if pressed && !ctrl && !alt && !modifiers.super_key && let Some(code) = code
            && crate::physics_2d::area_focus_active(state) && crate::physics_2d::navigate_focus(code, shift, state, app) { return; }
        if pressed && !repeat && !alt && let Some(code) = code
            && crate::inspector_skin2d::brush::key(state, app, code, ctrl || modifiers.super_key) {
            self.editor_shortcut_keys.insert(code);
            return;
        }
        if pressed && state.active_modal == ActiveModal::None {
            if !repeat && let Some(code @ (KeyCode::Escape | KeyCode::Enter)) = code
                && crate::inspector_raw_image::finish_tint(state, app, code == KeyCode::Enter) {
                if matches!(self.active_drag, Some(crate::controls::ActiveDrag::Slider { ref id, .. }) if id.starts_with("Slider_Color")) { self.active_drag = None; }
                self.editor_shortcut_keys.insert(code);
                return;
            }
            use crate::inspector_panel::line_renderer_2d as line;
            if let Some(code) = code && line::key(state, app, code, ctrl || modifiers.super_key, shift, alt, repeat) {
                self.editor_shortcut_keys.insert(code);
                return;
            }
            if !ctrl && !alt && !modifiers.super_key && let Some(text) = text {
                let clean: String = text.chars().filter(|ch| !ch.is_control()).collect();
                if !clean.is_empty() && line::insert_text(state, &clean) { return; }
            }
            use crate::inspector_panel::trail;
            if let Some(code) = code && trail::key(code, ctrl || modifiers.super_key, shift, alt, state, app) {
                if code == KeyCode::Escape && matches!(self.active_drag, Some(crate::controls::ActiveDrag::Slider { ref id, .. }) if id.starts_with("Slider_Color")) { self.active_drag = None; }
                return;
            }
            if !ctrl && !alt && !modifiers.super_key && let Some(text) = text {
                let clean: String = text.chars().filter(|ch| !ch.is_control()).collect();
                if !clean.is_empty() && trail::insert_keyboard_text(state, app, &clean) { return; }
            }
        }
        if pressed && let Some(code) = code && crate::inspector_particle_3d::key(code, ctrl, shift, alt, state, app) { return; }
        if pressed && let Some(code) = code && (crate::inspector_particle_2d::ring_menu_open(state)
            || code == KeyCode::Escape && crate::inspector_particle_2d::loop_range_can_cancel(state))
            && crate::inspector_particle_2d::key(code, ctrl, shift, alt, state, app) { return; }
        if pressed && let Some(code) = code && crate::inspector_particle_2d::curve_open(state)
            && crate::inspector_particle_2d::key(code, ctrl, shift, alt, state, app) { return; }
        if pressed && !ctrl && !alt && !modifiers.super_key && let Some(code) = code && (crate::canvas_binding_ui::key(code, repeat, state, app) || crate::inspector_2d::text_overflow::key(code, shift, state, app) || crate::inspector_tilemap::key(code, shift, state, app)) {
            self.editor_shortcut_keys.insert(code);
            return;
        }
        if pressed && !ctrl && !alt && !modifiers.super_key && let Some(code) = code && crate::canvas_layout_actions::aspect::key(code, state, app) { return; }
        if pressed && !ctrl && !alt && !modifiers.super_key {
            let handled = match code {
                Some(KeyCode::Escape) => !repeat && crate::polygon_vertices::cancel(state),
                Some(KeyCode::Delete) => crate::polygon_vertices::delete_selected(state, app, repeat),
                _ => false,
            };
            if handled { self.editor_shortcut_keys.insert(code.unwrap()); return; }
        }
        if pressed && let Some(code) = code && crate::viewport_tabs::canvas_image_mask_gizmos::shortcut(state, code, repeat, alt && !ctrl && !shift && !modifiers.super_key) {
            self.editor_shortcut_keys.insert(code);
            return;
        }
        if pressed && !ctrl && !alt && !modifiers.super_key && state.active_modal == ActiveModal::None && let Some(code) = code
            && crate::inspector_skin2d::swap::key(code, shift, state, app) { return; }
        if pressed && let Some(code) = code && crate::inspector_2d::adaptive::key(code, repeat, ctrl || modifiers.super_key, shift, alt, state, app) { return; }
        if pressed && crate::inspector_font_ui::key(state, app, code, text, ctrl, shift, alt) { return; }
        if pressed && crate::localization_actions::key(state, app, code, text, ctrl, shift, alt) { return; }
        // A focused particle control owns navigation before other Inspector sections offer their Tab stops.
        let particle_focus_key = code.filter(|code| matches!(code, KeyCode::Tab | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space));
        if pressed && let Some(code) = particle_focus_key && crate::inspector_particle_2d::key(code, ctrl, shift, alt, state, app) { return; }
        if pressed && !ctrl && !alt && let Some(code) = particle_focus_key && crate::inspector_skin2d::brush::inspector_key(code, shift, state, app) { return; }
        if pressed && state.lod_inspector.has_focus() && crate::inspector_lod_group::key(state, app, code, text, ctrl || modifiers.super_key, shift, alt) { return; }
        if pressed && crate::inspector_virtual_camera_2d::key(state, app, code, text, ctrl || modifiers.super_key, shift, alt) { return; }
        if pressed && crate::render_texture_actions::key(state, code, ctrl || modifiers.super_key) { return; }
        if pressed && crate::inspector_camera_stack_2d::key(state, app, code, text, ctrl || modifiers.super_key, shift, alt, repeat) { return; }
        if pressed && !state.lod_inspector.has_focus() && crate::inspector_lod_group::key(state, app, code, text, ctrl || modifiers.super_key, shift, alt) { return; }
        if pressed && crate::inspector_camera_follow_2d::input::key(state, app, code, text, ctrl, shift, alt) { return; }
        if pressed && (crate::inspector_2d::inspector_sprite_shape_2d::sprites::picker_key(state, code, text, ctrl, alt) || crate::sprite_importer::normal_map::picker_key(state, code, text, ctrl, alt)) { return; }
        if pressed && let Some(code) = code && crate::rule_tile_variant::picker_key(code, state, app) { return; }
        if pressed && state.rule_tile.create.is_some() && let Some(code) = code {
            if !crate::rule_tile_actions::key(code, ctrl, state, app) && !ctrl && !alt && let Some(text) = text { push_text(state, text); }
            return;
        }
        if pressed && !alt && let Some(code) = code && crate::rule_tile_variant::key(code, ctrl || modifiers.super_key, shift, state, app) { return; }
        if pressed && !ctrl && !alt && crate::inspector_components::physics_3d::joint_picker_key(code, text, shift, state, app) { return; }
        if pressed && !ctrl && !alt && let Some(code) = code && crate::inspector_components::physics_3d::popup_key(code, shift, state, app) { return; }
        if pressed && !ctrl && !alt && (state.open_menu == OpenMenu::Composite2DPicker || crate::physics_2d::interpolation::is_open(state)) && let Some(code) = code
            && crate::physics_2d::popup_key(code, shift, state, app) { return; }
        if pressed && let Some(code) = code && crate::inspector_panel::tile_inspector_actions::input::key(code, ctrl, shift, state, app) { return; }
        if pressed && !ctrl && !alt && code.is_some_and(|code| crate::nav_actions::key(state, app, code, shift)) { return; }
        if code == Some(KeyCode::Escape) && pressed && !repeat
            && (crate::inspector_sprite_mask::cancel_number(state) || crate::sprite_authoring_ui::escape(self, state) || self.dismiss_canvas_authoring_escape(state, app)) {
            self.editor_shortcut_keys.insert(KeyCode::Escape);
            return;
        }
        if pressed && let Some(code) = code && (crate::physics_2d::connected_search_key(code, shift, ctrl, state, app)
            || particle_focus_key.is_none() && crate::inspector_particle_2d::key(code, ctrl, shift, alt, state, app)) { return; }
        if crate::particle_preview::input::key(state, EditorKeyInput { code, pressed, repeat, text }, [ctrl, shift, alt]) { return; }
        if pressed && !ctrl && !alt && !self.modifiers.super_key() && let Some(code) = code
            && (code != KeyCode::Space || !shift) && crate::sprite_authoring_ui::key(code, shift, state, app) { return; }
        if crate::sprite_authoring_ui::editing(state) && (alt || self.modifiers.super_key() || ctrl && code != Some(KeyCode::KeyA)) { return; }
        if state.sprite_ui.leave.is_some() { return; }
        if pressed && ctrl && code == Some(KeyCode::KeyZ) && (self.image_fill_drag(state) || self.mask_softness_drag()) {
            self.cancel_canvas_field_drag(state, app);
            self.editor_shortcut_keys.insert(KeyCode::KeyZ);
            return;
        }
        if pressed && (code.is_some_and(|code| crate::inspector_image_fill::gradient::key(code, ctrl, shift, alt, state, app))
            || !ctrl && !alt && text.filter(|text| !text.chars().any(char::is_control)).is_some_and(|text| crate::inspector_image_fill::gradient::insert_text(state, text))) { return; }
        if pressed && let Some(code) = code && crate::inspector_graphic_effects::key(code, ctrl, shift, alt, state, app) {
            if code == KeyCode::Escape && matches!(self.active_drag, Some(crate::controls::ActiveDrag::Slider { ref id, .. }) if id.starts_with("Slider_Color")) { self.active_drag = None; }
            return;
        }
        if pressed && let Some(code) = code && crate::inspector_image_fill_actions::key(code, ctrl, shift, alt, state, app) { return; }
        if pressed && ctrl && matches!(code, Some(KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY | KeyCode::KeyP)) {
            if matches!(code, Some(KeyCode::KeyZ | KeyCode::KeyY)) && crate::inspector_particle_2d::loop_range_editing(state) {
                crate::inspector_particle_2d::cancel_ring_input(state);
            }
            if matches!(code, Some(KeyCode::KeyZ | KeyCode::KeyY)) && crate::inspector_particle_2d::limit_draft_active(state) {
                crate::inspector_particle_2d::cancel_limit_input(state);
            }
            self.cancel_bone_drag(state);
            if crate::legacy_animation::cancel_drag(state) {
                self.active_drag = None;
                if matches!(code, Some(KeyCode::KeyZ | KeyCode::KeyY)) { return; }
            }
            if self.cancel_joint_drag_for_history(code.unwrap(), state, app) { return; }
            self.cancel_one_way_drag(state, app);
            if crate::skinning_3d::finish_slider(state, app, None, false) { self.active_drag = None; }
            self.cancel_canvas_field_drag(state, app);
            // Ctrl+S serializes committed bounds while the polygon drag stays in the draft.
            self.cancel_scene_handles(state, app, code == Some(KeyCode::KeyS));
        }
        if pressed && !ctrl && !alt && !self.modifiers.super_key() && let Some(code) = code
            && crate::inspector_standard_control_actions::scrollbar_picker_key(code, state, app) { return; }
        if pressed && !repeat && !ctrl && !alt && !shift && !self.modifiers.super_key() && matches!(code, Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space))
            && state.focus_panel == FocusPanel::Inspector && state.focused_input == FocusedInput::None && state.open_menu == OpenMenu::None
            && let Some(id) = state.canvas_controls.focus.clone().filter(|id| crate::inspector_event_trigger::tab_control(id) || crate::inspector_raw_image::tab_control(id))
            && (crate::inspector_event_trigger::command(&id, state, app)
                || crate::inspector_raw_image::tab_control(&id) && (crate::inspector_2d_actions::handle_command(&id, state, app)
                    || crate::inspector_actions::handle_inspector_command(&id, state, app, None))) { return; }
        // A row revert moves focus to its neighbour. A held key must not revert that row too.
        if pressed && repeat && state.focus_panel == FocusPanel::Inspector && state.focused_input == FocusedInput::None
            && matches!(state.open_menu, OpenMenu::PrefabOverrides | OpenMenu::PrefabFieldContext | OpenMenu::PrefabRevertAll)
            && matches!(code, Some(KeyCode::Delete | KeyCode::Backspace | KeyCode::Enter | KeyCode::Space))
        { return; }
        if pressed && !ctrl && !alt && !self.modifiers.super_key() && !(shift && code == Some(KeyCode::Space))
            && state.active_modal == ActiveModal::None && let Some(code) = code
            && (crate::inspector_panel::prefab::variant_asset::key(code, shift, repeat, state, app)
                || crate::inspector_panel::prefab::prefab_ops::key(code, shift, state, app)) { return; }
        if pressed && !repeat && !ctrl && !alt && !shift && !self.modifiers.super_key() && matches!(code, Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space))
            && state.focus_panel == FocusPanel::Inspector && state.focused_input == FocusedInput::None && state.open_menu == OpenMenu::None
            && let Some(id) = state.canvas_controls.focus.clone().filter(|id| crate::insp_widgets::shared_tab_control(id))
        {
            if let Some(axis) = id.strip_prefix("Scrub_") {
                crate::inspector_actions::begin_transform_edit(state, app, axis);
                return;
            }
            if crate::inspector_2d_actions::handle_command(&id, state, app) || crate::inspector_actions::handle_inspector_command(&id, state, app, None) { return; }
        }
        if pressed && let Some(code) = code && crate::console_panel::key(state, code, ctrl || modifiers.super_key, shift, alt, repeat) {
            return;
        }
        if pressed && !repeat && let Some(code) = code && self.handle_global_shortcut(code, state, app) {
            self.editor_shortcut_keys.insert(code);
            return;
        }

        if pressed && !state.tile_brush.captured() && let Some(code) = code && crate::rule_tile_actions::key(code, ctrl, state, app) { return; }
        if pressed && let Some(code) = code && crate::tile_palette::key(code, ctrl, shift, alt, state, app) { return; }
        if pressed && let Some(code) = code && crate::inspector_panel::script_input::key(state, app, code, ctrl, shift, alt) { return; }

        if pressed && !ctrl && !alt && let Some(code) = code && crate::inspector_canvas_sprite_swap::key(code, shift, state, app) { return; }
        if pressed && code == Some(KeyCode::Tab) && self.mask_softness_drag() { self.cancel_canvas_field_drag(state, app); }
        if pressed && !ctrl && !alt && let Some(code) = code
            && (crate::inspector_particle_2d::collision::popup::key(code, shift, state, app) || crate::inspector_components::physics_3d::navigate(code, shift, state, app) || crate::physics_2d::popup_key(code, shift, state, app) || crate::physics_2d::navigate_focus(code, shift, state, app)) { return; }

        if pressed && !ctrl && !alt && let Some(code) = code
            && (crate::animator_override_layers::key(code, state, app) || crate::inspector_anim2d::blend::navigate(state, app, code, shift)) { return; }
        if code == Some(KeyCode::Tab) && pressed && !ctrl && !alt && !modifiers.super_key
            && state.open_menu == OpenMenu::None && state.active_modal == ActiveModal::None
            && crate::inspector_actions::material::tab_uv(state, app, shift) { return; }
        if code == Some(KeyCode::Tab) && pressed && !ctrl && !alt && crate::inspector_skin2d::tab(state, app, shift) { return; }
        if code == Some(KeyCode::Tab) && pressed && !ctrl && !alt && state.open_menu == OpenMenu::None
            && (state.focus_panel == FocusPanel::Inspector || state.active_modal == ActiveModal::ProjectSettings)
            && (matches!(state.focused_input, FocusedInput::None | FocusedInput::InspectorCanvas)
                || state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref().is_some_and(crate::insp_widgets::is_transform_axis))
            && crate::inspector_2d_actions::tab_field(state, app, shift)
        { return; }

        if state.focused_input != FocusedInput::None {
            if !pressed {
                return;
            }
            if !ctrl && !alt && !modifiers.super_key && code.is_some_and(|code| crate::inspector_virtual_list::input::template_key(state, code)) { return; }
            if state.focused_input == FocusedInput::FrameDebugGraphSearch && frame_debugger_graph::search_key(code, state) { return; }
            if state.focused_input == FocusedInput::FrameDebugSearch && frame_debugger::search_key(code, state) { return; }
            if ctrl && code == Some(KeyCode::KeyS) && crate::timeline_2d_actions::events::has_field_focus(state) {
                crate::inspector_2d_actions::commit_field(state, app);
                crate::timeline_2d_actions::command("Btn_Tl2dSave", state, app);
                return;
            }
            match code {
                Some(key @ (KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Enter | KeyCode::NumpadEnter))
                    if state.focused_input == FocusedInput::HierarchySearch && state.active_modal == ActiveModal::None
                        && state.open_menu == OpenMenu::None && !ctrl && !alt && !modifiers.super_key => {
                    if state.ime_preedit.is_empty() { hierarchy_search::navigate(state, app, key); }
                    return;
                }
                Some(KeyCode::Escape) if state.numeric_field.as_deref().is_some_and(|field| crate::insp_widgets::is_transform_axis(field) || crate::inspector_actions::material::uv_field(field) || field == "OrderInLayer") => {
                    self.dismiss_editor_escape(state, app);
                    return;
                }
                Some(KeyCode::KeyA) if ctrl && matches!(state.focused_input, FocusedInput::InspectorCanvas | FocusedInput::InspectorNumber) => {
                    state.canvas_replace_draft = true;
                    return;
                }
                Some(KeyCode::Backspace) => {
                    match state.focused_input {
                        FocusedInput::AgentPrompt => { state.agent_draft.pop(); }
                        FocusedInput::HierarchySearch => { state.hierarchy_search.pop(); hierarchy_search::reset_scroll(state); }
                        FocusedInput::HierarchyRename => { state.rename_draft.pop(); }
                        FocusedInput::ProjectRename => { state.asset_rename_draft.pop(); }
                        FocusedInput::InspectorName => { state.insp_name_draft.pop(); }
                        FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas if std::mem::take(&mut state.canvas_replace_draft) => state.numeric_draft.clear(),
                        FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas => { state.numeric_draft.pop(); }
                        FocusedInput::AssetSearch => { state.asset_search.pop(); state.assets_scroll = 0.0; }
                        FocusedInput::ProjectSearch => { state.project_search.pop(); state.reset_project_scroll(); }
                        FocusedInput::ConsoleSearch => { state.console_search.pop(); crate::console_panel::reset_scroll(state); }
                        FocusedInput::None | FocusedInput::FrameDebugSearch | FocusedInput::FrameDebugGraphSearch | FocusedInput::TilePaletteSearch | FocusedInput::TileCreateName | FocusedInput::RuleTileCreateName | FocusedInput::RuleTileMatchGroup | FocusedInput::RuleTileConditionGroup | FocusedInput::InspectorScript | FocusedInput::ScriptMenuSearch | FocusedInput::CameraFollowTargetSearch | FocusedInput::CameraStackSearch | FocusedInput::PhysicsBodySearch | FocusedInput::PhysicsMaterialSearch | FocusedInput::RenderTextureSearch => {}
                    }
                    crate::inspector_ik2d::preview_field(state, app);
                    return;
                }
                Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                    match state.focused_input {
                        FocusedInput::AgentPrompt => {
                            if !repeat && state.ime_preedit.is_empty() { state.send_agent_draft(app, renderer); }
                        }
                        FocusedInput::HierarchyRename => state.commit_rename(app),
                        FocusedInput::ProjectRename => commit_project_rename(state, app),
                        FocusedInput::InspectorName => commit_inspector_name(state, app),
                        FocusedInput::InspectorNumber => commit_inspector_number(state, app),
                        FocusedInput::InspectorCanvas => { if !crate::inspector_2d::inspector_sprite_shape_2d::fields::blocks_submit(state) && !crate::nav_actions::finish_field(state, app, true) { crate::inspector_2d_actions::commit_field(state, app); } }
                        _ => state.focused_input = FocusedInput::None,
                    }
                    return;
                }
                _ => {}
            }
            if !ctrl
                && let Some(text) = text
            {
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                if !clean.is_empty() {
                    push_text(state, &clean);
                    if state.focused_input == FocusedInput::ConsoleSearch { return; }
                    if state.focused_input == FocusedInput::HierarchySearch { return; }
                    if state.focused_input == FocusedInput::ProjectSearch { return; }
                    crate::inspector_ik2d::preview_field(state, app);
                    state.hier_scroll = 0.0;
                    state.assets_scroll = 0.0;
                    state.project_scroll = 0.0;
                }
            }
            return;
        }

        if state.focus_panel == FocusPanel::Profiler && state.focused_input == FocusedInput::None && state.dock.is_tab_active("profiler")
            && !ctrl && !alt && !self.modifiers.super_key() && let Some(code) = code
            && (pressed && crate::gpu_profiler_ui::key(code, state, app, shift) || !pressed && self.editor_shortcut_keys.contains(&code)) {
            if pressed { self.editor_shortcut_keys.insert(code); } else { self.editor_shortcut_keys.remove(&code); }
            return;
        }
        let Some(code) = code else { return };
        if matches!(code, KeyCode::KeyZ | KeyCode::KeyY) && ctrl && pressed && state.tile_brush.captured() {
            state.tile_brush.cancel(if code == KeyCode::KeyZ { "Undo" } else { "Redo" });
            self.tile_brush_pointer_left(state);
            self.editor_shortcut_keys.insert(code);
            return;
        }
        if state.focus_panel == FocusPanel::TilePalette && !ctrl && !alt { return; }
        let fd_key = !self.modifiers.super_key() || matches!(code, KeyCode::Escape | KeyCode::Delete);
        if state.focus_panel == FocusPanel::FrameDebugger && (pressed && fd_key && frame_debugger::key(code, state, ctrl, shift, alt) || !ctrl && !alt) {
            if pressed && code == KeyCode::F5 { state.sync_game_lifecycle(app); }
            self.cancel_camera_fly();
            self.space_held = false;
            return;
        }
        if pressed && crate::animator_sub_state_machine::key(code, ctrl, alt, state, app) { return; }
        if pressed && !alt && (crate::timeline_2d_actions::key(code, ctrl, state, app) || crate::inspector_anim2d::key(code, ctrl, state, app)) { return; }
        if pressed && ctrl && matches!(code, KeyCode::KeyZ | KeyCode::KeyY) {
            let redo = code == KeyCode::KeyY;
            if crate::sprite_importer::normal_map::history(state, redo) || crate::sprite_atlas_ui::history(state, redo) { return; }
        }
        let in_project = matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets);
        let scene_shortcuts = !in_project && state.focus_panel != FocusPanel::Game && state.open_menu == OpenMenu::None;
        if pressed && scene_shortcuts && state.multi_selected()
            && (matches!(code, KeyCode::Delete | KeyCode::Backspace | KeyCode::F2)
                || ctrl && (matches!(code, KeyCode::KeyX | KeyCode::KeyD | KeyCode::KeyV)
                    || code == KeyCode::KeyC && !alt && !shift || code == KeyCode::KeyF && (alt || shift))
                || alt && (matches!(code, KeyCode::ArrowUp | KeyCode::ArrowDown)
                    || shift && matches!(code, KeyCode::KeyA | KeyCode::KeyN)))
        {
            state.block_single_entity_action();
            return;
        }

        if pressed && !alt && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets)
            && state.focused_input == FocusedInput::None
            && (crate::project_panel::selection::is_multi(state)
                || state.focus_panel == FocusPanel::Project && crate::project_panel::selection::has_foreign_target(state))
            && (matches!(code, KeyCode::Delete | KeyCode::Backspace | KeyCode::F2)
                || ctrl && code == KeyCode::KeyD)
        {
            crate::project_panel::selection::block_single_action(state, "This command");
            return;
        }

        match code {
            KeyCode::KeyB if pressed && ctrl && shift => crate::build_scenes::open(state, ActiveModal::BuildSettings),
            KeyCode::KeyZ if pressed && ctrl && !state.is_playing => { let _ = state.undo(app); }
            KeyCode::KeyY if pressed && ctrl && !state.is_playing => { let _ = state.redo(app); }
            KeyCode::KeyX if pressed && ctrl && scene_shortcuts => state.cut_selected_entity(app),
            KeyCode::KeyC if pressed && ctrl && alt => {
                crate::control_actions::handle_unity_command("AssetCopyPathBtn", state, app, None);
            }
            KeyCode::KeyC if pressed && ctrl && shift => state.open_dock_panel("console", "Console", &["project", "profiler"]),
            KeyCode::KeyC if pressed && ctrl && scene_shortcuts => state.copy_selected_entity(app),
            KeyCode::KeyV if pressed && ctrl && shift && scene_shortcuts => state.paste_entity(true, app),
            KeyCode::KeyV if pressed && ctrl && scene_shortcuts => state.paste_entity(false, app),
            KeyCode::KeyD if pressed && ctrl => {
                if in_project {
                    state.duplicate_selected_asset_live(app);
                } else if scene_shortcuts {
                    state.duplicate_selected(app);
                }
            }
            KeyCode::KeyN if pressed && ctrl && shift => { if scene_shortcuts { state.spawn_gameobject("empty", None, app); } }
            KeyCode::KeyN if pressed && alt && shift => { if scene_shortcuts { state.spawn_gameobject("child", state.selected, app); } }
            KeyCode::KeyN if pressed && !repeat && ctrl && alt => crate::scene_leave::request(crate::scene_leave::Action::New2d, state, app, None),
            KeyCode::KeyN if pressed && !repeat && ctrl => crate::scene_leave::request(crate::scene_leave::Action::New, state, app, None),
            KeyCode::KeyF if pressed && ctrl && shift && scene_shortcuts => state.align_selected_with_view(app),
            KeyCode::KeyF if pressed && ctrl && alt && scene_shortcuts => state.move_selected_to_view(app),
            KeyCode::KeyR if pressed && ctrl && !repeat => {
                state.request_asset_refresh(app);
            }
            KeyCode::KeyP if pressed && !repeat && alt && !ctrl && !shift && in_project && state.selected_asset.is_some() => {
                state.open_dock_panel("inspector", "Inspector", &["lighting", "copilot"]);
                state.focus_panel = FocusPanel::Inspector;
            }
            KeyCode::Digit6 if pressed && ctrl => focus_panel(state, app, FocusPanel::Timeline, "timeline", "Timeline", &["console", "project"]),
            KeyCode::Digit7 if pressed && ctrl => focus_panel(state, app, FocusPanel::Profiler, "profiler", "Profiler", &["console", "project"]),
            KeyCode::Digit9 if pressed && ctrl => focus_panel(state, app, FocusPanel::Animator, "animator", "Animator", &["scene_view", "timeline"]),
            KeyCode::F2 if pressed => {
                if in_project {
                    state.begin_rename_selected_asset();
                } else if scene_shortcuts {
                    state.begin_rename_selected(app);
                }
            }
            KeyCode::KeyA if pressed && alt && shift && scene_shortcuts => state.toggle_active_selected(app),
            KeyCode::ArrowUp if pressed && alt && !shift && ctrl && state.focus_panel == FocusPanel::Hierarchy => crate::hierarchy_reparent::select_group(state, app),
            KeyCode::ArrowUp if pressed && alt && !ctrl && !shift && state.focus_panel == FocusPanel::Scene => { crate::sorting_group_gizmos::shortcut(state, app, ctrl, shift); }
            KeyCode::ArrowDown if pressed && alt && !ctrl && !shift && state.focus_panel == FocusPanel::Hierarchy => state.move_sibling(app, 1),
            KeyCode::ArrowUp if pressed && alt && !ctrl && !shift && state.focus_panel == FocusPanel::Hierarchy => state.move_sibling(app, -1),
            KeyCode::ArrowDown | KeyCode::ArrowUp if pressed && shift && !alt && !ctrl && scene_shortcuts
                && state.focus_panel == FocusPanel::Hierarchy => state.extend_hierarchy_step(code == KeyCode::ArrowDown, app),
            KeyCode::ArrowDown if pressed && state.focus_panel == FocusPanel::Hierarchy => state.step_hierarchy_selection(1, app),
            KeyCode::ArrowUp if pressed && state.focus_panel == FocusPanel::Hierarchy => state.step_hierarchy_selection(-1, app),
            KeyCode::ArrowLeft if pressed && state.focus_panel == FocusPanel::Hierarchy && state.hierarchy_search.trim().is_empty() => {
                if let Some(e) = state.selected {
                    state.collapsed_nodes.insert(e.to_bits());
                }
            }
            KeyCode::ArrowRight if pressed && state.focus_panel == FocusPanel::Hierarchy && state.hierarchy_search.trim().is_empty() => {
                if let Some(e) = state.selected {
                    state.collapsed_nodes.remove(&e.to_bits());
                }
            }
            KeyCode::Delete | KeyCode::Backspace if pressed && scene_shortcuts && self.delete_sprite_shape_point(state, app) => {}
            KeyCode::Delete | KeyCode::Backspace if pressed && (scene_shortcuts || in_project) && (code == KeyCode::Delete || state.focus_panel == FocusPanel::Timeline) => {
                if scene_shortcuts && code == KeyCode::Delete && crate::lighting_2d_gizmos::delete_vertex(state, app) { return; }
                if state.focus_panel == FocusPanel::Timeline {
                    if !state.is_playing && let Some(sk) = state.tools.tl_selected_key.take() {
                        crate::legacy_animation::edit_timeline(state, app, "Delete Timeline key", |tl| tl.delete_key(sk.track, sk.index));
                    }
                } else if state.focus_panel == FocusPanel::Animator {
                    let _ = crate::tool_actions::handle_tool_command("AnimDelStateBtn", state, app);
                } else if in_project {
                    if !repeat && self.active_drag.is_none() { state.delete_selected_asset(); }
                } else if let Some(entity) = state.selected.filter(|&entity| crate::inspector_panel::prefab::prefab_ops::child_locked(app, entity)) {
                    crate::inspector_panel::prefab::prefab_ops::topology_feedback(state, entity);
                } else {
                    state.delete_selected(app);
                }
            }
            _ if !scene_shortcuts => {}
            KeyCode::KeyF if pressed && !ctrl => state.focus_selected(app),
            KeyCode::KeyW | KeyCode::KeyA | KeyCode::KeyS | KeyCode::KeyD | KeyCode::KeyQ | KeyCode::KeyE
                if pressed && !ctrl && !alt && !modifiers.super_key && matches!(self.active_drag, Some(ActiveDrag::SceneRmbFly { .. })) => {
                    if !repeat && !state.scene_is_2d && state.focus_panel == FocusPanel::Scene { self.fly_keys.insert(code); }
                }
            KeyCode::KeyW if pressed && !ctrl && !alt => {
                state.skin2d.brush.exit();
                crate::tile_palette::deactivate_tool(state, "Tool changed");
                state.set_rect_tool(false);
                crate::inspector_components::physics_3d::joint_tool::cancel(state, app); state.gizmo_mode = GizmoMode::Translate;
            }
            KeyCode::KeyQ if pressed && !ctrl && !alt => {
                state.skin2d.brush.exit();
                crate::tile_palette::deactivate_tool(state, "Tool changed");
                state.set_rect_tool(false);
                state.gizmo_mode = GizmoMode::View;
            }
            KeyCode::KeyE | KeyCode::KeyR if pressed && !ctrl && !alt
                && crate::gizmo_drag::block_multi_transform_tool(state) => {}
            KeyCode::KeyE if pressed && !ctrl && !alt => {
                state.skin2d.brush.exit();
                crate::tile_palette::deactivate_tool(state, "Tool changed");
                state.set_rect_tool(false);
                crate::inspector_components::physics_3d::joint_tool::cancel(state, app); state.gizmo_mode = GizmoMode::Rotate;
            }
            KeyCode::KeyR if pressed && !ctrl && !alt => { state.skin2d.brush.exit(); crate::tile_palette::deactivate_tool(state, "Tool changed"); crate::inspector_components::physics_3d::joint_tool::cancel(state, app); state.set_rect_tool(false); state.gizmo_mode = GizmoMode::Scale; }
            KeyCode::KeyT if pressed && !ctrl && !alt => state.select_scene_rect_tool(),
            KeyCode::KeyX if pressed && !ctrl && !alt => {
                state.handle_space = match state.handle_space {
                    crate::state::HandleSpace::Global => crate::state::HandleSpace::Local,
                    crate::state::HandleSpace::Local => crate::state::HandleSpace::Global,
                };
            }
            KeyCode::KeyZ if pressed && !ctrl && !alt => {
                state.handle_pivot = match state.handle_pivot {
                    crate::state::HandlePivot::Pivot => crate::state::HandlePivot::Center,
                    crate::state::HandlePivot::Center => crate::state::HandlePivot::Pivot,
                };
            }
            KeyCode::Space if !shift => {
                self.space_held = pressed;
                if pressed { state.tile_brush.pointer_left(); state.skin2d.brush.cancel(); }
            }
            KeyCode::Digit1 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Lit),
            KeyCode::Digit2 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Normal),
            KeyCode::Digit3 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Albedo),
            KeyCode::Digit4 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Wireframe),
            KeyCode::Digit5 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Depth),
            KeyCode::Digit6 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Overdraw),
            KeyCode::Digit7 if pressed && !ctrl => set_view_mode(app, DebugViewMode::ShadedWireframe),
            _ => {}
        }
    }

    pub(crate) fn handle_global_shortcut(&mut self, code: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        if matches!(code, KeyCode::Enter | KeyCode::Space) && self.modifiers.is_empty()
            && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
            && state.focused_input == FocusedInput::None && state.canvas_controls.focus.as_deref() == Some("PlayButton")
        {
            return crate::control_actions::handle_unity_command("PlayButton", state, app, None);
        }
        if ctrl && state.focus_panel == FocusPanel::Inspector && crate::inspector_skin2d::selected(state) && matches!(code, KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY) {
            if code == KeyCode::KeyS { finish_text_focus(state, app); }
            else if state.focused_input != FocusedInput::None { return false; }
            return crate::inspector_skin2d::shortcut(code, state);
        }
        match code {
            KeyCode::KeyF if ctrl && !shift && !self.modifiers.alt_key() && !self.modifiers.super_key()
                && state.focus_panel == FocusPanel::Hierarchy && state.open_menu == OpenMenu::None
                && state.active_modal == ActiveModal::None && matches!(state.focused_input, FocusedInput::None | FocusedInput::HierarchySearch) => {
                state.fold_hierarchy = false;
                state.focused_input = FocusedInput::HierarchySearch;
            }
            KeyCode::KeyP if playback_shortcut(code, me_platform::Modifiers { ctrl, shift, alt: self.modifiers.alt_key(), super_key: self.modifiers.super_key() }) => {
                if self.modifiers.alt_key() {
                    crate::control_actions::handle_unity_command("StepButton", state, app, None);
                } else {
                    crate::inspector_panel::script_actions::prepare_play(state, app);
                    if shift {
                        state.toggle_audio_pause(app);
                    } else {
                        self.cancel_ik_inspector(state, app);
                        crate::inspector_particle_2d::prepare_for_play(state);
                        finish_text_focus(state, app);
                        toggle_play(state, app);
                    }
                }
            }
            KeyCode::KeyS if ctrl => {
                crate::inspector_panel::script_actions::prepare_play(state, app);
                if state.focus_panel == FocusPanel::Timeline { finish_text_focus(state, app); }
                crate::inspector_components::physics_3d::commit_field(state, app, false);
                if !crate::timeline_2d_actions::key(code, ctrl, state, app) && !crate::inspector_anim2d::key(code, ctrl, state, app) {
                    crate::scene_leave::finish_scene_text(state, app);
                    state.save_current_scene(app);
                }
            }
            KeyCode::KeyW if self.modifiers == winit::keyboard::ModifiersState::CONTROL
                && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
                && state.dock.maximized.is_none() && self.active_drag.is_none() && !state.game_capture_owned()
                && (state.focused_input == FocusedInput::None || state.focus_panel == FocusPanel::SpriteEditor) => {
                if let Some((path, index)) = focused_close_target(state) {
                    if state.focus_panel == FocusPanel::SpriteEditor {
                        finish_text_focus(state, app);
                        crate::sprite_authoring_ui::leave::request(state, crate::sprite_authoring_ui::leave::Leave::Close);
                    } else {
                        let command = format!("DockClose_{path}_{index}");
                        crate::control_actions::handle_unity_command(&command, state, app, None);
                    }
                }
            }
            KeyCode::Space if shift && state.focused_input == FocusedInput::None => state.toggle_maximize_focused_panel(),
            KeyCode::Escape => { if !self.dismiss_editor_escape(state, app) && state.game_input.captured { state.release_game_input(); } }
            KeyCode::KeyC if ctrl && shift => focus_panel(state, app, FocusPanel::Console, "console", "Console", &["project", "profiler"]),
            KeyCode::Digit1 if ctrl => focus_panel(state, app, FocusPanel::Scene, "scene_view", "Scene", &["game_view"]),
            KeyCode::Digit2 if ctrl => focus_panel(state, app, FocusPanel::Game, "game_view", "Game", &["scene_view"]),
            KeyCode::Digit3 if ctrl => focus_panel(state, app, FocusPanel::Inspector, "inspector", "Inspector", &["lighting"]),
            KeyCode::Digit4 if ctrl => focus_panel(state, app, FocusPanel::Hierarchy, "hierarchy", "Hierarchy", &["scene_view"]),
            KeyCode::Digit5 if ctrl => focus_panel(state, app, FocusPanel::Project, "project", "Project", &["console"]),
            KeyCode::Digit8 if ctrl => { finish_text_focus(state, app); self.cancel_camera_fly(); self.space_held = false; state.open_frame_debugger(); }
            _ => return false,
        }
        if state.focus_panel != FocusPanel::Scene { self.cancel_camera_fly(); }
        true
    }

    fn dismiss_canvas_authoring_escape(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        if crate::prefab_input::finish(app, state, false) || crate::color_picker::cancel_linked_color_drag(app, state) {
            self.active_drag = None;
            state.close_menus();
            return true;
        }
        if self.cancel_rect_drag(app) || self.cancel_bone_drag(state) { return true; }
        let softness = crate::inspector_canvas_control_actions::cancel_softness_draft(state);
        if crate::inspector_components::physics_3d::joint_tool::finish(state, app, false) || crate::physics_2d::joints_gizmo::finish(state, app, false) || self.cancel_one_way_drag(state, app) || self.cancel_canvas_field_drag(state, app) || softness { return true; }
        if crate::canvas_nav_actions::active_pick(state, &app.world).is_some() {
            state.canvas_nav.pick = None;
            return true;
        }
        if self.cancel_sprite_preview_drag(state) { return true; }
        if state.canvas_nav.focus_color.is_some() {
            crate::color_picker::finish_input_color_drag(app, state, true);
            state.close_menus();
            self.active_drag = None;
            return true;
        }
        false
    }

    pub(crate) fn dismiss_editor_escape(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        if crate::animator_override_layers::key(KeyCode::Escape, state, app) || crate::animator_override_preview::cancel_draft(state) { return true; }
        if crate::skinning_3d::finish_slider(state, app, None, false) { self.active_drag = None; return true; }
        if crate::legacy_animation::cancel_drag(state) { self.active_drag = None; return true; }
        if state.focus_panel == FocusPanel::Timeline && crate::legacy_animation::clear_preview(state) { return true; }
        if crate::inspector_anim2d::blend::escape(state) { return true; }
        if state.open_menu == OpenMenu::None
            && crate::animator_sub_state_machine::key(KeyCode::Escape, self.modifiers.control_key(), self.modifiers.alt_key(), state, app) { return true; }
        if state.open_menu == OpenMenu::None && crate::timeline_2d_actions::events::escape(state) { return true; }
        if self.dismiss_canvas_authoring_escape(state, app) { return true; }
        if state.sprite_normal_preview.drag.take().is_some() { return true; }
        if self.cancel_scene_handles(state, app, false) { return true; }
        if crate::tile_palette::escape(state) { return true; }
        if crate::inspector_panel::script_input::cancel(state, app) { return true; }
        if state.focused_input == FocusedInput::FrameDebugGraphSearch { return frame_debugger_graph::search_key(Some(KeyCode::Escape), state); }
        if state.focused_input == FocusedInput::FrameDebugSearch { return frame_debugger::search_key(Some(KeyCode::Escape), state); }
        if state.focus_panel == FocusPanel::FrameDebugger && frame_debugger::key(KeyCode::Escape, state, self.modifiers.control_key(), self.modifiers.shift_key(), self.modifiers.alt_key()) { return true; }
        if state.focus_panel == FocusPanel::Profiler && state.focused_input == FocusedInput::None
            && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
            && state.dock.is_tab_active("profiler") && !self.modifiers.control_key() && !self.modifiers.alt_key() && !self.modifiers.super_key()
            && crate::gpu_profiler_ui::key(KeyCode::Escape, state, app, self.modifiers.shift_key())
        {
            return true;
        }
        if crate::inspector_raw_image::cancel(state) { return true; }
        if self.cancel_sprite_asset_drag(state) { return true; }
        if state.focus_panel == FocusPanel::Hierarchy && state.open_menu == OpenMenu::None
            && state.active_modal == ActiveModal::None && matches!(state.focused_input, FocusedInput::None | FocusedInput::HierarchySearch)
            && !state.hierarchy_search.is_empty() {
            hierarchy_search::clear(state);
            return true;
        }
        if state.focused_input != FocusedInput::None {
            crate::inspector_components::physics_3d::cancel_field(state);
            crate::physics_2d::cancel_draft(state);
            state.focused_input = FocusedInput::None;
            state.rename_entity = None;
            state.rename_asset_path = None;
            state.rename_asset_source = None;
            state.numeric_field = None;
            state.numeric_draft.clear();
            state.canvas_replace_draft = false;
            state.ime_preedit.clear();
        } else if state.open_menu != OpenMenu::None || state.tile_brush.menu_open {
            state.close_menus();
        } else if state.active_modal == ActiveModal::SpriteDraftLeave {
            crate::sprite_draft_leave::stay(state);
        } else if state.active_modal != ActiveModal::None {
            state.active_modal = ActiveModal::None;
        } else if state.tile_brush.captured() {
            state.tile_brush.cancel("");
            self.tile_brush_pointer_left(state);
        } else if state.tile_brush.mode().is_some() {
            crate::tile_palette::deactivate_tool(state, "");
        } else if crate::lighting_2d_input::exit_polygon(state) {
        } else if state.dock_drag.is_some() {
            state.dock_drag = None;
            self.active_drag = None;
        } else if state.anim2d.slice_picker_anchor.is_some() {
            state.anim2d.slice_picker_anchor = None;
        } else if state.multi_selected() {
            state.select_entity(None, app);
            state.status_message = "Selection cleared".into();
        } else {
            return false;
        }
        true
    }

    pub fn handle_ime_commit(&self, text: &str, state: &mut EditorState) { handle_ime_commit(state, text); }
}

pub(crate) fn playback_shortcut(code: KeyCode, modifiers: me_platform::Modifiers) -> bool {
    code == KeyCode::KeyP && modifiers.ctrl && !modifiers.super_key && !(modifiers.shift && modifiers.alt)
}

pub(crate) fn handle_ime_commit(state: &mut EditorState, text: &str) {
    if state.game_captured() {
        state.game_input.platform.ime.committed.push_str(text);
    } else {
        state.ime_preedit.clear();
        push_text(state, text);
    }
}

fn focused_close_target(state: &EditorState) -> Option<(String, usize)> {
    fn find(node: &me_ui::DockNode, path: &str, id: &str) -> Option<(String, usize)> {
        match node {
            me_ui::DockNode::Tabs { tabs, active } => {
                (tabs.get(*active)?.id == id).then(|| (path.to_owned(), *active))
            }
            me_ui::DockNode::Split { first, second, .. } => find(first, &format!("{path}0"), id)
                .or_else(|| find(second, &format!("{path}1"), id)),
        }
    }
    let id = state.focused_dock_panel().0;
    find(&state.dock.main, "r", id).or_else(|| state.dock.floating.iter().find_map(|window|
        find(&window.root, &format!("f{}_r", window.window_id), id)))
        .filter(|(path, index)| state.dock.can_close_tab(path, *index))
}

fn commit_project_rename(state: &mut EditorState, app: &mut App) {
    let source = state.rename_asset_path.clone();
    if state.commit_asset_rename() && let Some((source, path)) = source.zip(state.selected_asset.clone()) {
        crate::asset_db::relocation::refresh_live(state, app, &source, &path, path.is_dir());
    }
}

pub(crate) fn finish_text_focus(state: &mut EditorState, app: &mut App) {
    crate::nav_actions::link::input::finish_draft(state, app, false, false);
    if crate::inspector_2d::adaptive::finish_text(state, app, false) { return; }
    if crate::nav_actions::finish_field(state, app, true) { return; }
    if crate::animator_override_layers::cancel_draft(state) || crate::animator_override_preview::cancel_draft(state) { return; }
    if crate::localization_actions::finish_field(state, app) { return; }
    if crate::canvas_layout_actions::aspect::cancel_ratio(state) { return; }
    if crate::inspector_canvas_control_actions::cancel_softness_draft(state) { return; }
    if crate::inspector_sprite_mask::cancel_number(state) { return; }
    if crate::inspector_panel::trail::finish_text(state, app) { return; }
    if crate::inspector_panel::line_renderer_2d::finish_text(state, app) { return; }
    if crate::inspector_graphic_effects::finish_text(state, app) { return; }
    if crate::inspector_image_fill_actions::finish_draft(state, app, false) { return; }
    crate::state::audio::input::finish_number(state, app, false);
    if crate::inspector_panel::tile_inspector_actions::input::commit_text(state) || crate::rule_tile_actions::commit_text(state) { return; }
    if crate::inspector_particle_2d::fields::finish(state, app, false) { return; }
    if crate::inspector_particle_3d::finish(state, app, false) { return; }
    if crate::inspector_components::physics_3d::commit_field(state, app, false) { return; }
    if crate::physics_2d::commit_field(state, app, false) { return; }
    match state.focused_input {
        FocusedInput::HierarchyRename => state.commit_rename(app),
        FocusedInput::ProjectRename => commit_project_rename(state, app),
        FocusedInput::InspectorName => commit_inspector_name(state, app),
        FocusedInput::InspectorNumber => commit_inspector_number(state, app),
        FocusedInput::InspectorCanvas => crate::inspector_2d_actions::commit_field(state, app),
        FocusedInput::InspectorScript => crate::inspector_panel::script_actions::commit_draft(state, app),
        _ => {}
    }
    if matches!(state.focused_input, FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas)
        && (state.numeric_field.as_deref().is_some_and(crate::insp_widgets::is_transform_axis) || crate::inspector_2d::shared_order_invalid(state))
    {
        state.numeric_field = None;
        state.numeric_draft.clear();
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
    }
    state.focused_input = FocusedInput::None;
}

fn focus_panel(state: &mut EditorState, app: &mut App, panel: FocusPanel, id: &str, title: &str, siblings: &[&str]) {
    finish_text_focus(state, app);
    if matches!(panel, FocusPanel::Scene | FocusPanel::Game) && crate::sprite_authoring_ui::leave::request_switch_to(state, id) { return; }
    match panel {
        FocusPanel::Scene => state.viewport_tab = ViewportTab::Scene,
        FocusPanel::Game => state.viewport_tab = ViewportTab::Game,
        _ => {}
    }
    if panel != FocusPanel::Game && state.game_input.captured { state.release_game_input(); }
    if panel != FocusPanel::Scene { crate::inspector_panel::line_renderer_2d::scene::blur(state); }
    state.focus_panel = panel;
    state.open_dock_panel(id, title, siblings);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_input::GameInputState;
    use me_platform::KeyCode as GameKey;
    use me_ui::{UiStyle, UiTree, WidgetKind};
    use winit::event::{ElementState, MouseButton};
    use winit::keyboard::ModifiersState;

    include!("keyboard_focus_tests.rs");

    struct Editor {
        controls: EditorInputController,
        state: EditorState,
        app: App,
        game_view: UiTree,
    }

    impl Editor {
        fn edit() -> Self {
            let mut game_view = UiTree::new();
            let slot = game_view.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() }, UiStyle { width: Some(400.0), height: Some(280.0), ..Default::default() });
            game_view.set_root(slot);
            game_view.compute_layout(400.0, 280.0);
            Self { controls: EditorInputController::default(), state: EditorState::default(), app: crate::build_editor_app(true), game_view }
        }

        fn new() -> Self {
            let mut editor = Self::edit();
            editor.state.enter_play_mode(&mut editor.app);
            editor
        }

        fn click_game(&mut self) {
            self.controls.cursor_px = [120.0, 100.0];
            for edge in [ElementState::Pressed, ElementState::Released] {
                self.controls.handle_mouse_button(MouseButton::Left, edge, &self.game_view, &mut self.state, &mut self.app, None);
            }
        }

        fn key(&mut self, code: KeyCode, pressed: bool, repeat: bool) {
            let text = match code { KeyCode::Space => Some(" "), KeyCode::KeyW => Some("w"), _ => None };
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat, text }, &mut self.state, &mut self.app, None);
        }

        fn tap(&mut self, code: KeyCode, mods: ModifiersState) {
            self.controls.modifiers = mods;
            self.key(code, true, false);
            self.controls.modifiers = ModifiersState::empty();
            self.key(code, false, false);
        }
    }

    #[test]
    fn game_capture_maximize_consumes_shortcut_edges_but_preserves_game_input() {
        let mut editor = Editor::new();
        editor.state.focused_input = FocusedInput::ProjectSearch;
        editor.click_game();
        assert_eq!(editor.state.focused_input, FocusedInput::None);
        assert!(editor.state.game_input.captured);
        let mode = editor.state.gizmo_mode;

        editor.key(KeyCode::KeyW, true, false);
        editor.controls.modifiers = ModifiersState::SHIFT;
        editor.key(KeyCode::Space, true, false);
        editor.controls.modifiers = ModifiersState::empty();
        editor.key(KeyCode::Space, true, true);
        editor.key(KeyCode::Space, false, false);
        assert_eq!(editor.state.dock.maximized.as_ref().map(|tab| tab.id.as_str()), Some("game_view"));
        assert!(!editor.controls.space_held);
        assert!(editor.state.game_input.captured);
        editor.state.flush_game_input(&mut editor.app);
        let game = &editor.app.world.resource::<GameInputState>().0;
        assert!(game.is_key_down(GameKey::W));
        assert!(!game.is_key_down(GameKey::Space));
        assert!(!game.is_key_just_pressed(GameKey::Space));
        assert_eq!(game.typed_chars, "w");
        assert_eq!(editor.state.gizmo_mode, mode);

        editor.key(KeyCode::KeyW, false, false);
        assert!(!editor.state.game_input.platform.is_key_down(GameKey::W));
        editor.tap(KeyCode::Space, ModifiersState::SHIFT);
        assert!(editor.state.dock.maximized.is_none());
        editor.key(KeyCode::Space, true, false);
        assert!(editor.state.game_input.platform.is_key_down(GameKey::Space));
        editor.key(KeyCode::Space, false, false);
        assert!(!editor.state.game_input.platform.is_key_down(GameKey::Space));
    }

    #[test]
    fn game_capture_panel_shortcuts_focus_each_tab_and_reset_when_leaving_game() {
        let mut editor = Editor::new();
        for (code, game_key, panel, id) in [
            (KeyCode::Digit1, GameKey::Digit1, FocusPanel::Scene, "scene_view"),
            (KeyCode::Digit2, GameKey::Digit2, FocusPanel::Game, "game_view"),
            (KeyCode::Digit3, GameKey::Digit3, FocusPanel::Inspector, "inspector"),
            (KeyCode::Digit4, GameKey::Digit4, FocusPanel::Hierarchy, "hierarchy"),
            (KeyCode::Digit5, GameKey::Digit5, FocusPanel::Project, "project"),
            (KeyCode::Digit8, GameKey::Digit8, FocusPanel::FrameDebugger, "frame_debugger"),
        ] {
            if !editor.state.dock.is_tab_active("game_view") { editor.tap(KeyCode::Digit2, ModifiersState::CONTROL); }
            editor.click_game();
            assert!(editor.state.game_input.captured);
            editor.key(KeyCode::KeyW, true, false);
            editor.controls.modifiers = ModifiersState::CONTROL;
            editor.key(code, true, false);
            editor.controls.modifiers = ModifiersState::empty();
            editor.key(code, true, true);
            editor.key(code, false, false);
            assert_eq!(editor.state.focus_panel, panel);
            assert!(editor.state.dock.is_tab_active(id));
            assert_eq!(editor.state.game_input.captured, panel == FocusPanel::Game);
            assert_eq!(editor.state.game_input.platform.is_key_down(GameKey::W), panel == FocusPanel::Game);
            assert!(!editor.state.game_input.platform.is_key_just_pressed(game_key));
        }
        editor.tap(KeyCode::Digit2, ModifiersState::CONTROL);
        assert_eq!(editor.state.focus_panel, FocusPanel::Game);
        assert!(!editor.state.game_input.captured, "focusing the tab is not a click in the Game image");
    }

    #[test]
    fn game_capture_escape_pause_and_stop_discard_pending_input_and_hold_repeats() {
        let mut editor = Editor::new();
        editor.click_game();
        editor.state.open_menu = OpenMenu::File;
        editor.state.focused_input = FocusedInput::ProjectSearch;
        editor.key(KeyCode::Escape, true, false);
        editor.key(KeyCode::Escape, true, true);
        assert_eq!(editor.state.focused_input, FocusedInput::None);
        assert_eq!(editor.state.open_menu, OpenMenu::File);
        assert!(editor.state.game_input.captured);
        editor.key(KeyCode::Escape, false, false);
        editor.tap(KeyCode::Escape, ModifiersState::empty());
        assert_eq!(editor.state.open_menu, OpenMenu::None);
        assert!(editor.state.game_input.captured);
        editor.tap(KeyCode::Escape, ModifiersState::empty());
        editor.state.flush_game_input(&mut editor.app);
        assert!(!editor.state.game_input.captured);
        assert!(editor.state.is_playing);
        assert!(editor.state.game_input.pointer.is_empty());

        editor.click_game();
        editor.key(KeyCode::KeyW, true, false);
        editor.tap(KeyCode::KeyP, ModifiersState::CONTROL | ModifiersState::SHIFT);
        assert!(editor.state.is_paused);
        editor.state.flush_game_input(&mut editor.app);
        assert!(!editor.state.game_captured());
        assert!(editor.state.game_input.captured);
        editor.key(KeyCode::KeyW, false, false);
        editor.tap(KeyCode::KeyP, ModifiersState::CONTROL | ModifiersState::SHIFT);
        editor.click_game();
        editor.key(KeyCode::KeyW, true, true);
        assert!(!editor.state.game_input.platform.is_key_down(GameKey::W));
        editor.key(KeyCode::KeyW, false, false);
        editor.controls.modifiers = ModifiersState::CONTROL;
        editor.key(KeyCode::KeyP, true, false);
        editor.key(KeyCode::KeyP, true, true);
        editor.controls.modifiers = ModifiersState::empty();
        editor.key(KeyCode::KeyP, false, false);
        assert!(!editor.state.is_playing);
        assert!(!editor.state.game_input.captured);
        assert!(!editor.state.game_input.platform.is_key_down(GameKey::P));
    }
}
