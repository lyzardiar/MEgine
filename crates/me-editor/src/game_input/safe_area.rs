//! Game preview insets stay in session memory and never enter scene transactions.

use crate::{keyboard::EditorKeyInput, kit, menu_engine::{MenuEntry, item_ex, submenu}, state::{ActiveModal, EditorState, FocusedInput}, theme_ext::pk};
use me_app::App;
use me_ecs::{World, bevy_ecs};
use me_scene::{CanvasRenderMode, UiCanvas};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, text_edit::{TextEdit, TextMove}};
use me_ui_bridge::{CanvasView, SafeAreaInsets, ScreenOrientation as Orientation};
use std::cell::Cell;
use winit::keyboard::{KeyCode, ModifiersState};

#[derive(me_ecs::Resource, Clone, Copy, Debug, Default, PartialEq)]
struct Preview {
    preset: usize,
    orientation: Option<Orientation>,
    custom: [f32; 4],
    guides: bool,
}

#[derive(me_ecs::Resource, Default)]
struct Draft {
    field: usize,
    text: String,
    edit: TextEdit,
}

const CUSTOM: usize = PRESETS.len();
const FIELDS: [(&str, &str); 4] = [("Edit_SafeInsetL", "Left"), ("Edit_SafeInsetT", "Top"), ("Edit_SafeInsetR", "Right"), ("Edit_SafeInsetB", "Bottom")];

const PRESETS: [(&str, f32, f32); 4] = [
    ("Desktop (None)", 0.0, 0.0), ("Phone Notch (96 / 48 px)", 96.0, 48.0),
    ("Phone Island (132 / 68 px)", 132.0, 68.0), ("Tablet Gesture (0 / 36 px)", 0.0, 36.0),
];
const ORIENTATIONS: [(&str, Option<Orientation>); 5] = [
    ("Auto (From Slot)", None), ("Portrait", Some(Orientation::Portrait)),
    ("Landscape Left", Some(Orientation::LandscapeLeft)), ("Landscape Right", Some(Orientation::LandscapeRight)),
    ("Portrait Upside Down", Some(Orientation::PortraitUpsideDown)),
];

pub(crate) fn menu(world: &World) -> MenuEntry {
    let preview = world.get_resource::<Preview>().copied().unwrap_or_default();
    let mut entries: Vec<_> = PRESETS.into_iter().enumerate().map(|(index, (label, _, _))| {
        item_ex(&format!("GameSafeAreaPreset{index}"), None, label, "", true, index == preview.preset)
    }).collect();
    entries.push(item_ex("GameSafeAreaCustom", None, "Custom Insets (px)…", "", true, preview.preset == CUSTOM));
    entries.push(MenuEntry::Separator);
    entries.extend(ORIENTATIONS.into_iter().enumerate().map(|(index, (label, orientation))| {
        item_ex(&format!("GameSafeAreaOrientation{index}"), None, label, "", true, orientation == preview.orientation)
    }));
    entries.push(MenuEntry::Separator);
    entries.push(item_ex("Chk_GameSafeAreaGuides", None, "Show Safe Area Guides", "", true, preview.guides));
    entries.push(item_ex("Btn_GameSafeAreaReset", None, "Reset Safe Area Preview", "", preview != Preview::default(), false));
    submenu("game-safe-area", Some(me_ui::icons::lucide::MAXIMIZE_2), "Safe Area Preview", entries)
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let mut preview = app.world.get_resource::<Preview>().copied().unwrap_or_default();
    let index = |prefix| id.strip_prefix(prefix).and_then(|value| value.parse::<usize>().ok());
    if let Some(index) = index("GameSafeAreaPreset").filter(|&index| index < PRESETS.len()) { preview.select(index); }
    else if let Some((_, direction)) = index("GameSafeAreaOrientation").and_then(|index| ORIENTATIONS.get(index)) { preview.orientation = *direction; }
    else {
        match id {
            "GameSafeAreaCustom" => {
                preview.select(CUSTOM);
                if state.game_capture_owned() {
                    state.release_game_input();
                    state.flush_game_pointer(app);
                }
                app.world.insert_resource(Draft::new(0, preview.custom[0]));
                state.focused_input = FocusedInput::None;
                state.ime_preedit.clear();
                state.active_modal = ActiveModal::GameSafeArea;
            }
            "Chk_GameSafeAreaGuides" => preview.guides = !preview.guides,
            "Btn_GameSafeAreaReset" => preview = Preview::default(),
            _ => return false,
        }
    }
    app.world.insert_resource(preview);
    state.close_menus();
    state.refresh_canvas_reference(app);
    true
}

impl Preview {
    fn select(&mut self, preset: usize) {
        if self.preset == 0 && preset != 0 { self.guides = true; }
        self.preset = preset;
    }

    fn resolve(self, view: CanvasView) -> CanvasView {
        let slot = view.viewport.window_slot;
        let direction = self.orientation.unwrap_or(if slot.width >= slot.height { Orientation::LandscapeLeft } else { Orientation::Portrait });
        let insets = if self.preset == CUSTOM {
            let [left, top, right, bottom] = self.custom;
            SafeAreaInsets { left, top, right, bottom }
        } else {
            let (_, cutout, gesture) = PRESETS[self.preset];
            let mut insets = SafeAreaInsets { top: cutout, ..SafeAreaInsets::ZERO }.rotate_cutout_from_portrait(direction);
            insets.bottom = insets.bottom.max(gesture);
            insets
        };
        view.with_safe_area(insets, direction)
    }
}

pub(crate) fn apply(world: &World, view: CanvasView) -> CanvasView {
    world.get_resource::<Preview>().copied().unwrap_or_default().resolve(view)
}

impl Draft {
    fn new(field: usize, value: f32) -> Self {
        let text = value.to_string();
        let mut edit = TextEdit::default();
        edit.select_all(&text);
        Self { field, text, edit }
    }

    fn value(&self) -> Option<f32> { self.text.trim().parse::<f32>().ok().filter(|value| value.is_finite()) }
}

pub(crate) fn modal_command(id: &str, state: &mut EditorState, app: &mut App) {
    let preview = app.world.get_resource::<Preview>().copied().unwrap_or_default();
    if let Some(field) = FIELDS.iter().position(|(field_id, _)| *field_id == id) {
        app.world.insert_resource(Draft::new(field, preview.custom[field]));
    } else {
        match id {
            "GameSafeAreaDone" | "CloseModalBtn" | "ModalBackdrop" => state.active_modal = ActiveModal::None,
            "Btn_GameSafeAreaSwapLR" => {
                let mut preview = preview;
                preview.custom.swap(0, 2);
                let field = app.world.resource::<Draft>().field;
                app.world.insert_resource(Draft::new(field, preview.custom[field]));
                app.world.insert_resource(preview);
                state.refresh_canvas_reference(app);
            }
            _ => {}
        }
    }
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App) {
    if !input.pressed { return; }
    let ctrl = mods.control_key() || mods.super_key();
    let draft = app.world.resource::<Draft>();
    match input.code {
        Some(KeyCode::Escape) if draft.value().is_none() => return modal_command(FIELDS[draft.field].0, state, app),
        Some(KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter) if !input.repeat => return modal_command("GameSafeAreaDone", state, app),
        Some(KeyCode::Tab) if !input.repeat => return modal_command(FIELDS[(draft.field + if mods.shift_key() { 3 } else { 1 }) % FIELDS.len()].0, state, app),
        _ => {}
    }
    let (field, value) = {
        let mut draft = app.world.resource_mut::<Draft>();
        let Draft { field, text, edit, .. } = &mut *draft;
        match input.code {
            Some(KeyCode::KeyA) if ctrl => edit.select_all(text),
            Some(KeyCode::KeyV) if ctrl && !input.repeat => {
                if let Some(input) = crate::inspector_panel::script_console::paste_text() { edit.insert(text, input.trim(), Default::default()); }
            }
            Some(KeyCode::Backspace | KeyCode::Delete) => { edit.delete(text, input.code == Some(KeyCode::Backspace), Default::default()); }
            Some(key @ (KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)) => {
                let movement = match key { KeyCode::Home => TextMove::Home, KeyCode::End => TextMove::End, KeyCode::ArrowLeft => TextMove::Left, _ => TextMove::Right };
                edit.move_caret(text, movement, mods.shift_key());
            }
            _ if !ctrl && !mods.alt_key() => {
                if let Some(input) = input.text.filter(|value| !value.chars().any(char::is_control)) { edit.insert(text, input, Default::default()); }
            }
            _ => {}
        }
        (*field, draft.value())
    };
    if let Some(value) = value {
        let mut preview = *app.world.resource::<Preview>();
        if preview.custom[field] != value {
            preview.custom[field] = value;
            app.world.insert_resource(preview);
            state.refresh_canvas_reference(app);
        }
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, app: &App, width: f32) {
    let draft = app.world.resource::<Draft>();
    let preview = app.world.resource::<Preview>();
    for (index, (id, label)) in FIELDS.into_iter().enumerate() {
        let row = kit::row(tree, format!("{id}Row"), 29.0, 6.0, [12.0; 2]);
        let label_node = kit::text(tree, format!("{id}Label"), label, 12.0, pk::TEXT, FontKind::Sans, Some(75.0));
        tree.add_child(row, label_node);
        let focused = index == draft.field;
        let valid = !focused || draft.value().is_some();
        let value = if focused { draft.text.clone() } else { preview.custom[index].to_string() };
        let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            direction: me_ui::FlexDir::Row, pad: Some([6.0, 0.0, 6.0, 0.0]), width: Some((width - 117.0).max(40.0)), height: Some(24.0),
            fill_color: pk::INPUT, border_width: 1.0, border_color: if !valid { pk::ERR } else if focused { pk::PINK } else { pk::INPUT_BORDER }, ..Default::default()
        });
        let idle = TextEdit::default();
        let edit = if focused { &draft.edit } else { &idle };
        let display = edit.display(&value, Default::default(), true);
        let line = kit::editable_line(tree, id, label, &display, (width - 129.0).max(30.0), &Cell::default(), focused);
        tree.get_mut(button).unwrap().accessible_label = Some(format!("{label}, {value}"));
        tree.add_child(button, line);
        tree.add_child(row, button);
        tree.add_child(parent, row);
    }
    let valid = draft.value().is_some();
    let view = app.world.get_resource::<me_ui_bridge::CanvasRuntime>().and_then(|canvas| canvas.frame().view()).filter(|view| view.id == 2);
    let message = if !valid { "Enter a finite number in pixels.".into() }
        else if let Some(view) = view {
            let SafeAreaInsets { left, top, right, bottom } = apply(&app.world, view).safe_insets;
            format!("Active (L/T/R/B)  {left:.1} / {top:.1} / {right:.1} / {bottom:.1} px")
        } else { "Physical pixels · Current session".into() };
    let hint = kit::text(tree, "GameSafeAreaMessage", &message, 12.0, if valid { pk::MUTED } else { pk::ERR }, FontKind::Sans, Some(width - 24.0));
    tree.add_child(parent, hint);
    let row = kit::row(tree, "GameSafeAreaButtons", 34.0, 8.0, [12.0; 2]);
    for (id, label) in [("Btn_GameSafeAreaSwapLR", "Swap Left and Right"), ("GameSafeAreaDone", "Done")] {
        let button = kit::text_btn(tree, state, id, None, label, false, 24.0, true, id == "GameSafeAreaDone", pk::TEXT);
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
}

pub(crate) fn draw_game_guides(tree: &mut UiTree, parent: UiNodeId, app: &mut App, slot: UiRect) {
    if !app.world.get_resource::<Preview>().is_some_and(|preview| preview.guides) { return; }
    let Some(viewport) = super::game_slot_viewport(&app.world, slot) else { return; };
    let view = apply(&app.world, CanvasView::from(viewport));
    let Some(safe) = view.safe_insets.target_rect(viewport) else { return; };
    let [width, height] = viewport.target_size.map(|side| side as f32);
    let [sx, sy] = [slot.width / width, slot.height / height];
    let [left, top, right, bottom] = [safe.x * sx, safe.y * sy, (safe.x + safe.width) * sx, (safe.y + safe.height) * sy];
    let amber = [0.96, 0.65, 0.14, 0.16];
    for (id, rect) in [
        ("game_view::safe_area_band_top", [0.0, 0.0, slot.width, top]),
        ("game_view::safe_area_band_bottom", [0.0, bottom, slot.width, slot.height - bottom]),
        ("game_view::safe_area_band_left", [0.0, top, left, bottom - top]),
        ("game_view::safe_area_band_right", [right, top, slot.width - right, bottom - top]),
    ] {
        if rect[2] > 0.0 && rect[3] > 0.0 { guide_panel(tree, parent, id, rect, amber, 0.0); }
    }
    guide_panel(tree, parent, "game_view::safe_area_rect_overlay", [left, top, right - left, bottom - top], [0.22, 0.74, 0.97, 0.90], 1.0);
    let camera_canvas = app.world.query::<(me_ecs::Entity, &UiCanvas)>().iter(&app.world).any(|(entity, canvas)| {
        canvas.render_mode == CanvasRenderMode::ScreenSpaceCamera && EditorState::is_entity_active(app, entity)
    });
    if !camera_canvas { return; }
    let scene = app.world.resource::<me_render::ExtractedScene>();
    let cached = app.world.get_resource::<me_ui_bridge::CanvasRuntime>().and_then(|canvas| canvas.frame().view())
        .is_some_and(|view| view.id == 2 && view.viewport.target_size == viewport.target_size);
    let camera = app.world.get_resource::<super::GameCameraFrame>().filter(|_| cached).and_then(|frame| frame.frame)
        .or_else(|| scene.frame_camera(viewport.target_size, super::game_viewport_metrics(&app.world).texture_limit));
    let Some(camera) = camera else { return; };
    let [x, y, w, h] = camera.visible_rect.map(|side| side as f32);
    if w <= 0.0 || h <= 0.0 || [x, y, w, h] == [0.0, 0.0, width, height] { return; }
    let clip = [(safe.x.clamp(x, x + w)) * sx, (safe.y.clamp(y, y + h)) * sy,
        ((safe.x + safe.width).clamp(x, x + w)) * sx, ((safe.y + safe.height).clamp(y, y + h)) * sy];
    if clip != [left, top, right, bottom] {
        let [left, top, right, bottom] = clip;
        guide_panel(tree, parent, "game_view::safe_area_rect_camera", [left, top, right - left, bottom - top], [0.18, 0.75, 0.44, 0.92], 1.0);
    }
}

fn guide_panel(tree: &mut UiTree, parent: UiNodeId, id: &str, [x, y, w, h]: [f32; 4], color: [f32; 4], border: f32) {
    let panel = tree.spawn(id, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w.max(border)), height: Some(h.max(border)), overlay: true, hit_test_transparent: true,
        fill_color: if border == 0.0 { color } else { [0.0; 4] }, border_color: color, border_width: border, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(parent, panel);
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ui_bridge::CanvasViewport;

    #[test]
    fn safe_area_auto_follows_slot_and_custom_is_not_rotated() {
        let viewport = CanvasViewport { window_slot: UiRect { width: 200.0, height: 400.0, ..Default::default() }, target_size: [800, 400], dpi_scale: 1.0 };
        let view = CanvasView::from(viewport);
        let preset = Preview { preset: 1, ..Default::default() };
        assert_eq!(preset.resolve(view).orientation, Orientation::Portrait);
        assert_eq!(preset.resolve(view).safe_insets, SafeAreaInsets { top: 96.0, bottom: 48.0, ..SafeAreaInsets::ZERO });
        let custom = Preview { preset: CUSTOM, orientation: Some(Orientation::LandscapeRight), custom: [300.0, -10.0, 100.0, 20.0], ..Default::default() };
        assert_eq!(custom.resolve(view).safe_insets, SafeAreaInsets { left: 150.0, top: 0.0, right: 50.0, bottom: 20.0 });
    }

    #[test]
    fn safe_area_custom_and_reset_are_session_only() {
        let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/particles-3d");
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::for_project(project.clone(), project.join("assets"));
        let depth = app.world.resource::<me_scene::TransactionLog>().undo_len();
        let dirty = state.scene_dirty;
        let run = |id, state: &mut EditorState, app: &mut App| assert!(crate::control_actions::handle_unity_command(id, state, app, None));
        let press = |code, text, state: &mut EditorState, app: &mut App| key(EditorKeyInput { code, text, pressed: true, repeat: false }, ModifiersState::empty(), state, app);
        run("GameSafeAreaCustom", &mut state, &mut app);
        assert_eq!(state.active_modal, ActiveModal::GameSafeArea);
        assert!(app.world.resource::<Preview>().guides);
        press(None, Some("37"), &mut state, &mut app);
        press(None, Some("x"), &mut state, &mut app);
        assert!(app.world.resource::<Draft>().value().is_none());
        press(Some(KeyCode::Escape), None, &mut state, &mut app);
        assert_eq!(app.world.resource::<Draft>().value(), Some(37.0));
        press(Some(KeyCode::Tab), None, &mut state, &mut app);
        press(None, Some("25"), &mut state, &mut app);
        modal_command("GameSafeAreaDone", &mut state, &mut app);
        run("Chk_GameSafeAreaGuides", &mut state, &mut app);
        assert_eq!(app.world.resource::<Preview>().custom, [37.0, 25.0, 0.0, 0.0]);
        assert!(!app.world.resource::<Preview>().guides);
        run("Btn_GameSafeAreaReset", &mut state, &mut app);
        assert_eq!(*app.world.resource::<Preview>(), Preview::default());
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), depth);
        assert_eq!(state.scene_dirty, dirty);
    }
}
