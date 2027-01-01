use super::{EditorKeyInput, push_text};
use crate::external_project_ui::Shortcut;
use crate::control_actions::set_view_mode;
use crate::controls::{ActiveDrag, EditorInputController};
use crate::inspector_actions::commit_inspector_number;
use crate::panels::hierarchy_search;
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::tool_state::{frame_debugger_actions as frame_debugger, frame_debugger_graph_actions as frame_debugger_graph};
use me_app::App;
use me_render::{DebugViewMode, GizmoMode, SceneRenderer};
use winit::keyboard::{KeyCode, ModifiersState};

const SAVE_AS_MODIFIERS: ModifiersState = ModifiersState::CONTROL.union(ModifiersState::SHIFT);
const COPY_PATH_MODIFIERS: ModifiersState = ModifiersState::CONTROL.union(ModifiersState::ALT);

impl EditorInputController {
    pub(crate) fn route_key(&mut self, input: EditorKeyInput<'_>, state: &mut EditorState, app: &mut App, mut renderer: Option<&mut SceneRenderer>) {
        crate::agent_panel::approval_keys::clear_unavailable(state);
        if input.pressed && input.code == Some(KeyCode::Escape) && self.cancel_dock_tab(state) {
            self.editor_shortcut_keys.insert(KeyCode::Escape);
            return;
        }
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
        if crate::surface_preview::graph::active(state) {
            state.input_actions.consume_owned_key(&input);
            crate::surface_preview::graph::input::key(input, self.modifiers, state);
            return;
        }
        if crate::state::snap_step::key(state, input, self.modifiers) { return; }
        if crate::player_build::windows::key(state, input, self.modifiers) { return; }
        if crate::modal_windows::blocks_workspace(state) {
            crate::project_panel::marquee::cancel(state);
            state.input_actions.consume_owned_key(&input);
            self.finish_gizmo_drag(state, app, false);
            self.cancel_rect_drag(state, app);
            self.finish_transform_scrub(state, app, false);
            self.finish_value_scrub(state, app, false);
            self.cancel_sprite_asset_drag(state);
            self.cancel_camera_fly();
            self.space_held = false;
            if !input.pressed && let Some(code) = input.code { self.editor_shortcut_keys.remove(&code); }
            if state.active_modal == ActiveModal::LayoutProfiles {
                crate::state::game_layout::profiles::key(input, self.modifiers, state, app);
            } else if state.active_modal == ActiveModal::AssetPackages {
                if input.pressed && let Some(code) = input.code { crate::package_preview::key(code, state); }
            } else if state.active_modal == ActiveModal::AssetTransfer {
                crate::asset_db::transfer::key(input, self.modifiers, state);
            } else if state.active_modal == ActiveModal::Extensions {
                if input.pressed && let Some(code) = input.code { crate::extensions::key(code, state, app); }
            } else if state.active_modal == ActiveModal::GameResolution {
                crate::game_input::resolution::key(input, self.modifiers, state, app);
            } else if state.active_modal == ActiveModal::GameSafeArea {
                crate::game_input::safe_area::key(input, self.modifiers, state, app);
            } else if state.active_modal == ActiveModal::QuickSearch {
                crate::quick_search::key(input, self.modifiers, state, app, renderer);
            } else if state.active_modal == ActiveModal::SceneOpen {
                crate::scene_document::open_recent::key(input, self.modifiers, state, app, renderer);
            } else if state.active_modal == ActiveModal::SceneSaveAs {
                crate::scene_document::save_as::key(input, self.modifiers, state, app);
            } else if state.active_modal == ActiveModal::SceneRecovery {
                crate::scene_recovery::key(input, state, app, renderer);
            } else if state.active_modal == ActiveModal::AssetReferences {
                if input.pressed {
                    let id = match input.code {
                        Some(KeyCode::Escape) => "ProjectRefsClose",
                        Some(KeyCode::ArrowLeft | KeyCode::PageUp) => "ProjectRefsPrev",
                        Some(KeyCode::ArrowRight | KeyCode::PageDown) => "ProjectRefsNext",
                        _ => return,
                    };
                    crate::asset_db::project_refs::command(id, state, app);
                }
            } else if state.active_modal == ActiveModal::AssetDelete {
                if input.pressed && input.code == Some(KeyCode::Escape) { crate::asset_db::trash::cancel(state); }
            } else if !(input.code == Some(KeyCode::KeyS) && self.modifiers == SAVE_AS_MODIFIERS) {
                crate::scene_leave::key(input, self.modifiers, state, app, renderer);
            }
            return;
        }
        if crate::state::tag_layers::key(state, input, self.modifiers) { return; }
        if crate::state::player_settings::key(state, input, self.modifiers) { return; }
        if crate::physics_2d::material::picker::key(state, app, input, self.modifiers) { return; }
        if crate::inspector_panel::data_asset::key(input, self.modifiers, state, app) || crate::physics_material_2d::asset::key(input, self.modifiers, state, app) {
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
        if input.pressed && input.code == Some(KeyCode::Escape) && !self.value_scrub_dragging {
            state.inspector_pro.value_scrub = None;
        }
        if input.pressed && (self.value_scrub_dragging || matches!(self.active_drag, Some(ActiveDrag::Gizmo(_) | ActiveDrag::ScrubTransform(_) | ActiveDrag::Rect(crate::rect_tool::RectDrag::Sprite { .. }))))
            && let Some(key) = input.code
            && !matches!(key, KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::ShiftLeft | KeyCode::ShiftRight
                | KeyCode::AltLeft | KeyCode::AltRight | KeyCode::SuperLeft | KeyCode::SuperRight)
        {
            if input.repeat { return; }
            // Saving, duplicating and changing tools must see the committed scene.
            let was_value_scrub = self.value_scrub_dragging;
            self.finish_gizmo_drag(state, app, false);
            self.cancel_rect_drag(state, app);
            self.finish_transform_scrub(state, app, false);
            if was_value_scrub {
                self.finish_value_scrub(state, app, false);
                self.ignore_left_release();
            }
            if key == KeyCode::Escape {
                self.editor_shortcut_keys.insert(key);
                return;
            }
        }
        if state.open_menu == OpenMenu::AddComponent && !state.ime_preedit.is_empty() { return; }
        if self.modifiers.is_empty() && let Some(code) = input.code
            && crate::menu_engine::navigation::key(state, app, code, input.pressed, input.repeat, renderer.as_deref_mut()) { return; }
        if state.open_menu == OpenMenu::DockTabContext && input.pressed && let Some(code) = input.code
            && state.external_projects.preferences.shortcut(code, self.modifiers) == Some(Shortcut::ClosePanel)
        {
            self.editor_shortcut_keys.insert(code);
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
        if input.pressed && self.modifiers.control_key() && let Some(key @ (KeyCode::KeyZ | KeyCode::KeyY)) = input.code
            && self.cancel_canvas_history_drag(state, app) {
            self.editor_shortcut_keys.insert(key);
            return;
        }
        let workspace_input = state.open_menu == OpenMenu::None && state.active_modal == ActiveModal::None && !state.game_capture_owned();
        if workspace_input && crate::name_edit::number_key(state, app, input, self.modifiers) {
            state.input_actions.consume_owned_key(&input);
            if let Some(code) = input.code { self.editor_shortcut_keys.insert(code); }
            return;
        }
        if workspace_input && crate::name_edit::id(state.focused_input).is_some() {
            state.input_actions.consume_owned_key(&input);
            let shortcut = input.pressed && !input.repeat && state.ime_preedit.is_empty() && state.focused_input != FocusedInput::ProjectRename
                && input.code.is_some_and(|code| self.scene_name_shortcut(code, state, app));
            if !shortcut { crate::name_edit::key(state, app, input, self.modifiers); }
            if let Some(code) = input.code {
                if !input.pressed { self.editor_shortcut_keys.remove(&code); }
                else if crate::name_edit::id(state.focused_input).is_none() { self.editor_shortcut_keys.insert(code); }
            }
            return;
        }
        let EditorKeyInput { code, pressed, repeat, text } = input;
        if pressed && let Some(crate::controls::ActiveDrag::HierarchyScroll(drag)) = self.active_drag {
            if code == Some(KeyCode::Escape) {
                drag.cancel(state);
                self.active_drag = None;
            }
            return;
        }
        if pressed && state.project_split.dragging() {
            if code == Some(KeyCode::Escape) { self.cancel_project_split(state); }
            return;
        }
        let shortcut = code.and_then(|key| state.external_projects.preferences.shortcut(key, self.modifiers));
        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        if pressed && code == Some(KeyCode::Escape) && !repeat && state.ime_preedit.is_empty() && crate::agent_panel::dismiss(state) {
            self.editor_shortcut_keys.insert(KeyCode::Escape);
            return;
        }
        if self.active_drag.is_none() && crate::agent_panel::approval_keys::route(state, app, renderer.as_deref_mut(), input, self.modifiers) {
            state.input_actions.consume_owned_key(&input);
            if let Some(code) = code { self.editor_shortcut_keys.insert(code); }
            return;
        }
        if pressed && state.open_menu == OpenMenu::None && state.active_modal == ActiveModal::None && !state.game_capture_owned()
            && crate::code_editor::key(state, input, self.modifiers) {
            if let Some(code) = code { self.editor_shortcut_keys.insert(code); }
            return;
        }
        if pressed && state.open_menu == OpenMenu::None && state.active_modal == ActiveModal::None
            && crate::inspector_2d::text_edit::key(state, app, input, self.modifiers) { return; }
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
        if pressed && self.modifiers == SAVE_AS_MODIFIERS && code == Some(KeyCode::KeyS) && shortcut.is_none() && !state.game_capture_owned() {
            self.editor_shortcut_keys.insert(KeyCode::KeyS);
            if !repeat && self.active_drag.is_none()
                && crate::scene_document::save_as::available(state)
            {
                self.cancel_camera_fly();
                self.space_held = false;
                crate::scene_document::save_as::open(state, app);
            }
            return;
        }
        if crate::component_search::active(state.open_menu) {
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
        if !pressed && let Some(key) = code && self.active_drag.is_none() {
            crate::project_panel::selection::release(state, app, key);
        }
        if pressed && let Some(key) = code
            && self.active_drag.is_none()
            && (!self.modifiers.super_key())
            && ((!ctrl && !alt) || state.focus_panel == FocusPanel::Project && state.focused_input == FocusedInput::None
                 && (ctrl && !alt && key == KeyCode::KeyA || self.modifiers == COPY_PATH_MODIFIERS && key == KeyCode::KeyC))
            && (!repeat || key != KeyCode::Enter)
            && !crate::state::audio::input::claims_project_key(state, key)
            && crate::project_panel::rows::key(state, app, key, shift, ctrl, alt, repeat)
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
        if pressed && !repeat && matches!(shortcut, Some(Shortcut::Play | Shortcut::Pause | Shortcut::Step))
            && (crate::physics_2d::buoyancy_draft_active(state) || crate::physics_2d::buoyancy_mask_open(state)) {
            crate::physics_2d::cancel_buoyancy_draft(state);
            state.close_menus();
            if self.handle_global_shortcut(code.unwrap(), state, app) {
                self.editor_shortcut_keys.insert(code.unwrap());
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
        if pressed && (code.is_some_and(|code| crate::inspector_image_fill::gradient::key(code, ctrl, shift, alt, state, app))
            || !ctrl && !alt && text.filter(|text| !text.chars().any(char::is_control)).is_some_and(|text| crate::inspector_image_fill::gradient::insert_text(state, text))) { return; }
        if pressed && let Some(code) = code && crate::inspector_graphic_effects::key(code, ctrl, shift, alt, state, app) {
            if code == KeyCode::Escape && matches!(self.active_drag, Some(crate::controls::ActiveDrag::Slider { ref id, .. }) if id.starts_with("Slider_Color")) { self.active_drag = None; }
            return;
        }
        if pressed && let Some(code) = code && crate::inspector_image_fill_actions::key(code, ctrl, shift, alt, state, app) { return; }
        if pressed && (matches!(shortcut, Some(Shortcut::Save | Shortcut::Play | Shortcut::Pause | Shortcut::Step)) || ctrl && matches!(code, Some(KeyCode::KeyZ | KeyCode::KeyY))) {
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
            self.cancel_scene_handles(state, app, shortcut == Some(Shortcut::Save));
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
                || state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref().is_some_and(|field| {
                    crate::insp_widgets::is_transform_axis(field) || !modifiers.super_key && state.ime_preedit.is_empty()
                        && state.canvas_tab_order.borrow().1.iter().any(|(id, _)| crate::insp_widgets::number_control(id) == Some(field))
                }))
            && crate::inspector_2d_actions::tab_field(state, app, shift)
        { return; }

        if state.focused_input != FocusedInput::None {
            if !pressed {
                return;
            }
            if !ctrl && !alt && !modifiers.super_key && code.is_some_and(|code| crate::inspector_virtual_list::input::template_key(state, code)) { return; }
            if state.focused_input == FocusedInput::FrameDebugGraphSearch && frame_debugger_graph::search_key(code, state) { return; }
            if state.focused_input == FocusedInput::FrameDebugSearch && frame_debugger::search_key(code, state) { return; }
            if state.focused_input == FocusedInput::ProfRemoteAddr && crate::tool_state::remote_profiler_client::addr_key(code, ctrl, state) { return; }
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
                Some(KeyCode::Escape) if state.focused_input == FocusedInput::InspectorSearch => {
                    let tab = state.inspector_pro.active_tab.clone();
                    let q = state.inspector_pro.search_query_mut(&tab);
                    if !q.is_empty() {
                        q.clear();
                        state.inspector_pro.search_match_count.set(None);
                    } else {
                        state.focused_input = FocusedInput::None;
                    }
                    state.inspector_pro.bump_cache();
                    return;
                }
                Some(KeyCode::Escape) if crate::lighting_panel::probe::clear_field(state) => { crate::name_edit::clear(state); return; }
                Some(KeyCode::Escape) if state.numeric_field.as_deref().is_some_and(|field| crate::insp_widgets::is_transform_axis(field) || crate::inspector_actions::material::uv_field(field) || field == "OrderInLayer") => {
                    self.dismiss_editor_escape(state, app);
                    return;
                }
                Some(KeyCode::KeyA) if ctrl && state.focused_input == FocusedInput::InspectorCanvas => {
                    state.canvas_replace_draft = true;
                    return;
                }
                Some(KeyCode::Backspace) => {
                    match state.focused_input {
                        FocusedInput::CodeEditor => {}
                        FocusedInput::AgentPrompt => {}
                        FocusedInput::HierarchySearch => { state.hierarchy_search.pop(); hierarchy_search::reset_scroll(state); }
                        FocusedInput::HierarchyRename | FocusedInput::ProjectRename | FocusedInput::InspectorName | FocusedInput::InspectorNumber => {}
                        FocusedInput::InspectorCanvas if std::mem::take(&mut state.canvas_replace_draft) => state.numeric_draft.clear(),
                        FocusedInput::InspectorCanvas => { state.numeric_draft.pop(); }
                        FocusedInput::AssetSearch => { state.asset_search.pop(); state.assets_scroll = 0.0; }
                        FocusedInput::ProjectSearch => { state.project_search.pop(); state.reset_project_scroll(); }
                        FocusedInput::ConsolePath => { state.console_io.path.pop(); }
                        FocusedInput::GitCommitMessage => { state.git_vcs.commit_message.pop(); }
                        FocusedInput::ConsoleSearch => { state.console_search.pop(); crate::console_panel::reset_scroll(state); }
                        FocusedInput::InspectorSearch => {
                            let tab = state.inspector_pro.active_tab.clone();
                            state.inspector_pro.search_query_mut(&tab).pop();
                            state.inspector_pro.bump_cache();
                        }
                        FocusedInput::None | FocusedInput::FrameDebugSearch | FocusedInput::FrameDebugGraphSearch | FocusedInput::ProfRemoteAddr | FocusedInput::TilePaletteSearch | FocusedInput::TileCreateName | FocusedInput::RuleTileCreateName | FocusedInput::RuleTileMatchGroup | FocusedInput::RuleTileConditionGroup | FocusedInput::InspectorScript | FocusedInput::ScriptMenuSearch | FocusedInput::CameraFollowTargetSearch | FocusedInput::CameraStackSearch | FocusedInput::PhysicsBodySearch | FocusedInput::PhysicsMaterialSearch | FocusedInput::RenderTextureSearch => {}
                    }
                    crate::inspector_ik2d::preview_field(state, app);
                    return;
                }
                Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                    match state.focused_input {
                        FocusedInput::AgentPrompt => {
                            if !repeat && !shift && !ctrl && !alt && !modifiers.super_key && state.ime_preedit.is_empty() && state.dock.is_tab_active("copilot") { state.send_agent_draft(app, renderer); }
                        }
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
                    if matches!(state.focused_input, FocusedInput::ConsoleSearch | FocusedInput::ConsolePath | FocusedInput::GitCommitMessage | FocusedInput::ProfRemoteAddr) { return; }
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
        let fd_key = (!self.modifiers.super_key() || matches!(code, KeyCode::Escape | KeyCode::Delete))
            && (code != KeyCode::F5 || !repeat && state.dock.is_tab_active(frame_debugger::PANEL));
        if state.focus_panel == FocusPanel::FrameDebugger {
            let handled = pressed && fd_key && frame_debugger::key(code, state, ctrl, shift, alt);
            if handled && code == KeyCode::F5 {
                self.editor_shortcut_keys.insert(code);
                state.sync_game_lifecycle(app);
            }
            if handled || !ctrl && !alt {
                self.cancel_camera_fly();
                self.space_held = false;
                return;
            }
        }
        if pressed && self.modifiers.is_empty() && self.active_drag.is_none() && state.open_menu == OpenMenu::None
            && crate::timeline_panel::preview::key(code, repeat, state, app) { return; }
        if pressed && crate::animator_sub_state_machine::key(code, ctrl, alt, state, app) { return; }
        if pressed && !alt && (crate::timeline_2d_actions::key(code, ctrl, state, app) || crate::inspector_anim2d::key(code, ctrl, state, app)) { return; }
        if pressed && ctrl && matches!(code, KeyCode::KeyZ | KeyCode::KeyY) {
            let redo = code == KeyCode::KeyY;
            if crate::sprite_slice_editor::history(state, redo) || crate::sprite_importer::normal_map::history(state, redo) || crate::sprite_atlas_ui::history(state, redo) { return; }
        }
        if pressed && !alt && state.focus_panel == FocusPanel::Timeline && state.open_menu == OpenMenu::None
            && matches!(code, KeyCode::Delete | KeyCode::Backspace) && !crate::timeline_2d_actions::uses_panel(state, app)
        {
            if self.active_drag.is_none() && state.focused_input == FocusedInput::None { crate::legacy_animation::delete_selection(state, app); }
            return;
        }
        let in_project = matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets);
        let scene_shortcuts = !in_project && state.focus_panel != FocusPanel::Game && state.open_menu == OpenMenu::None;
        if pressed && scene_shortcuts && state.multi_selected() && matches!(code, KeyCode::Backspace | KeyCode::F2) {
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

        let tool_key = pressed && !repeat && self.modifiers.is_empty() && self.active_drag.is_none();
        let shading_key = tool_key && state.focus_panel == FocusPanel::Scene;
        match code {
            KeyCode::KeyB if pressed && ctrl && shift => crate::player_build::open(state),
            KeyCode::KeyZ if pressed && ctrl && !state.is_playing => { let _ = state.undo(app); }
            KeyCode::KeyY if pressed && ctrl && !state.is_playing => { let _ = state.redo(app); }
            KeyCode::KeyX if pressed && ctrl && scene_shortcuts => state.cut_selected_entity(app),
            KeyCode::KeyC if pressed && self.modifiers == COPY_PATH_MODIFIERS => {
                crate::control_actions::handle_unity_command("AssetCopyPathBtn", state, app, None);
            }
            KeyCode::KeyC if pressed && self.modifiers == ModifiersState::CONTROL && scene_shortcuts => state.copy_selected_entity(app),
            KeyCode::KeyV if pressed && ctrl && shift && scene_shortcuts => state.paste_entity(true, app),
            KeyCode::KeyV if pressed && ctrl && scene_shortcuts => state.paste_entity(false, app),
            KeyCode::KeyD if pressed && ctrl => {
                if in_project {
                    state.duplicate_selected_asset_live(app);
                } else if scene_shortcuts {
                    state.duplicate_selected(app);
                }
            }
            KeyCode::KeyG if pressed && ctrl && shift && !alt && !repeat && !in_project => state.create_empty_parent_selected(app),
            KeyCode::KeyN if pressed && ctrl && shift => { if scene_shortcuts { state.spawn_gameobject("empty", None, app); } }
            KeyCode::KeyN if pressed && alt && shift => { if scene_shortcuts { crate::control_actions::handle_unity_command("CreateChildBtn", state, app, renderer); } }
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
            KeyCode::F2 if pressed => {
                if in_project {
                    state.begin_rename_selected_asset();
                } else if scene_shortcuts {
                    state.begin_rename_selected(app);
                }
            }
            KeyCode::KeyA if pressed && alt && shift && scene_shortcuts => state.toggle_active_selected(app),
            KeyCode::KeyA if pressed && ctrl && !alt && state.focus_panel == FocusPanel::Hierarchy => state.select_visible(app),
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
                if state.focus_panel == FocusPanel::Timeline { return; }
                if state.focus_panel == FocusPanel::Animator {
                    if self.active_drag.is_none() { let _ = crate::tool_actions::handle_tool_command("AnimDelStateBtn", state, app); }
                } else if in_project {
                    if !repeat && self.active_drag.is_none() { state.delete_selected_asset(app); }
                } else {
                    state.delete_selected(app);
                }
            }
            _ if !scene_shortcuts => {}
            KeyCode::KeyF if pressed && !ctrl => state.focus_selected(app),
            KeyCode::KeyW | KeyCode::KeyA | KeyCode::KeyS | KeyCode::KeyD | KeyCode::KeyQ | KeyCode::KeyE
                if pressed && !ctrl && !alt && !modifiers.super_key && matches!(self.active_drag, Some(ActiveDrag::SceneRmbFly { .. })) => {
                    if !repeat && !state.scene_is_2d && state.focus_panel == FocusPanel::Scene {
                        self.fly_keys.insert(code);
                        self.editor_shortcut_keys.insert(code);
                        if let Some(ActiveDrag::SceneRmbFly { moved, .. }) = self.active_drag.as_mut() { *moved = true; }
                    }
                }
            KeyCode::KeyW if tool_key => state.select_scene_gizmo(GizmoMode::Translate, app),
            KeyCode::KeyQ if tool_key => state.select_scene_gizmo(GizmoMode::View, app),
            KeyCode::KeyE if tool_key => state.select_scene_gizmo(GizmoMode::Rotate, app),
            KeyCode::KeyR if tool_key => state.select_scene_gizmo(GizmoMode::Scale, app),
            KeyCode::KeyT if tool_key => state.select_scene_rect_tool(),
            KeyCode::KeyX if tool_key && !(state.scene_is_2d && state.multi_selected()) => {
                state.handle_space = match state.handle_space {
                    crate::state::HandleSpace::Global => crate::state::HandleSpace::Local,
                    crate::state::HandleSpace::Local => crate::state::HandleSpace::Global,
                };
            }
            KeyCode::KeyZ if tool_key => {
                state.handle_pivot = match state.handle_pivot {
                    crate::state::HandlePivot::Pivot => crate::state::HandlePivot::Center,
                    crate::state::HandlePivot::Center => crate::state::HandlePivot::Pivot,
                };
            }
            KeyCode::Space if !shift => {
                self.space_held = pressed;
                if pressed { state.tile_brush.pointer_left(); state.skin2d.brush.cancel(); }
            }
            KeyCode::Digit1 if shading_key => set_view_mode(app, DebugViewMode::Lit),
            KeyCode::Digit2 if shading_key => set_view_mode(app, DebugViewMode::Normal),
            KeyCode::Digit3 if shading_key => set_view_mode(app, DebugViewMode::Albedo),
            KeyCode::Digit4 if shading_key => set_view_mode(app, DebugViewMode::Wireframe),
            KeyCode::Digit5 if shading_key => set_view_mode(app, DebugViewMode::Depth),
            KeyCode::Digit6 if shading_key => set_view_mode(app, DebugViewMode::Overdraw),
            KeyCode::Digit7 if shading_key => set_view_mode(app, DebugViewMode::ShadedWireframe),
            _ => {}
        }
    }
}
