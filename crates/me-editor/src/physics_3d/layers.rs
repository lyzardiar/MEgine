//! Project collision filters use a separate draft and take effect at the next Play.
use crate::{kit, state::{ActiveModal, EditorState, SettingsCategory, player_settings::storage::FileState}, theme_ext::pk};
use me_project::physics_layers::{PHYSICS_LAYERS_PATH, ProjectPhysicsLayers};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::PathBuf;

const PREFIX: &str = "PhysicsLayers";
const GROUP_SIZE: u8 = 8;
const GROUPS: u8 = 4;
const GAP: f32 = 4.0;
const CHOICE_COLUMNS_MIN_WIDTH: f32 = 2.0 * 96.0 + GAP;

#[derive(Default)]
pub(super) struct Settings {
    root: Option<PathBuf>,
    file: FileState<ProjectPhysicsLayers>,
    draft: ProjectPhysicsLayers,
    is_3d: bool,
    source: u8,
    source_group: u8,
    target_group: u8,
    feedback: Option<Result<(), String>>,
}

impl Settings {
    fn dirty(&self) -> bool { self.file.saved != self.draft }

    fn reload(&mut self) {
        let Some(root) = &self.root else { return; };
        self.file = FileState::load(root, PHYSICS_LAYERS_PATH, ProjectPhysicsLayers::from_ron);
        self.draft = self.file.saved;
        self.feedback = None;
    }

    fn can_reset(&self) -> bool {
        let rows = if self.is_3d { &self.draft.layers_3d } else { &self.draft.layers_2d };
        rows.iter().any(|&row| row != u32::MAX)
    }

    fn pair_id(&self, target: u8) -> String {
        format!("PhysicsLayersPair_{}_{}_{target}", u8::from(self.is_3d), self.source)
    }
}

fn active(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Physics
}

fn in_play(state: &EditorState) -> bool { state.is_playing || state.is_paused || state.code.debugger.paused.is_some() }

pub(crate) fn open(state: &mut EditorState) {
    state.close_menus();
    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::Physics;
    state.physics_ui.settings_scroll = 0.0;
    state.physics_3d_ui.keyboard_target = None;
    let ui = &mut state.physics_3d_ui.layers;
    if ui.root.as_ref() != Some(&state.project_root) {
        *ui = Settings { root: Some(state.project_root.clone()), ..Default::default() };
    }
    if !ui.dirty() { ui.reload(); }
}

pub(super) fn is_button(name: &str) -> bool { name.starts_with(PREFIX) && !name.contains("::") }

pub(crate) fn command(name: &str, state: &mut EditorState) -> bool {
    if !is_button(name) { return false; }
    if !active(state) || !state.ime_preedit.is_empty() { return true; }
    let editing = !in_play(state);
    let ui = &mut state.physics_3d_ui.layers;
    let Some(root) = ui.root.as_ref().filter(|root| *root == &state.project_root) else { return true; };
    match name {
        "PhysicsLayers2D" => ui.is_3d = false,
        "PhysicsLayers3D" => ui.is_3d = true,
        _ if let Some(group) = index(name, "PhysicsLayersSourceGroup_", GROUPS) => ui.source_group = group,
        _ if let Some(group) = index(name, "PhysicsLayersTargetGroup_", GROUPS) => ui.target_group = group,
        _ if let Some(slot) = index(name, "PhysicsLayersSource_", GROUP_SIZE * GROUPS) => {
            if slot / GROUP_SIZE == ui.source_group { ui.source = slot; }
        }
        _ if !editing => {}
        "PhysicsLayersRevert" => ui.reload(),
        _ if ui.file.error.is_some() => {}
        "PhysicsLayersApply" => {
            if ui.dirty() { ui.feedback = Some(ui.file.apply(root, PHYSICS_LAYERS_PATH, ui.draft)); }
        }
        "PhysicsLayersReset" => {
            if ui.can_reset() {
                let rows = if ui.is_3d { &mut ui.draft.layers_3d } else { &mut ui.draft.layers_2d };
                *rows = [u32::MAX; 32];
                ui.feedback = None;
            }
        }
        _ => {
            let Some(target) = name.rsplit_once('_').and_then(|(_, target)| target.parse::<u8>().ok())
                .filter(|&target| target / GROUP_SIZE == ui.target_group && name == ui.pair_id(target)) else { return true; };
            let enabled = !ui.draft.allows(ui.is_3d, ui.source, target);
            ui.draft.set_pair(ui.is_3d, ui.source, target, enabled);
            ui.feedback = None;
        }
    }
    true
}

fn index(name: &str, prefix: &str, limit: u8) -> Option<u8> {
    name.strip_prefix(prefix)?.parse().ok().filter(|&slot| slot < limit)
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let ui = &state.physics_3d_ui.layers;
    let playing = in_play(state);
    let ready = ui.root.as_ref() == Some(&state.project_root);
    let writable = ready && !playing && ui.file.error.is_none();
    let status = if playing { ("Read-only in Play. Draft preserved.", pk::MUTED) }
        else if !ready { ("Select Physics to load project collision layers.", pk::MUTED) }
        else if let Some(error) = &ui.file.error { (error.as_str(), pk::ERR) }
        else if let Some(Err(error)) = &ui.feedback { (error.as_str(), pk::ERR) }
        else if ui.dirty() { ("Unapplied changes. Applies next Play.", pk::MUTED) }
        else if matches!(ui.feedback, Some(Ok(()))) { ("Applied. Takes effect next Play.", pk::MUTED) }
        else { ("Applies next Play.", pk::MUTED) };
    let separator = kit::hline(tree, "PhysicsLayers::separator");
    tree.add_child(parent, separator);
    label(tree, parent, "PhysicsLayers::title", "Layer Collision Matrix", 13.0, pk::HI, width);
    let dimensions = kit::row(tree, "PhysicsLayers::dimensions", 24.0, GAP, [0.0; 2]);
    for (is_3d, id, text) in [(false, "PhysicsLayers2D", "2D"), (true, "PhysicsLayers3D", "3D")] {
        button(tree, dimensions, state, id, text, 46.0, true, is_3d == ui.is_3d);
    }
    tree.add_child(parent, dimensions);
    label(tree, parent, "PhysicsLayers::status", status.0, 11.5, status.1, width);
    let actions = kit::row(tree, "PhysicsLayers::actions", 24.0, GAP, [0.0; 2]);
    let action_width = ((width - 2.0 * GAP) / 3.0).min(78.0);
    for (id, text, enabled) in [
        ("PhysicsLayersReset", "Reset", writable && ui.can_reset()),
        ("PhysicsLayersRevert", "Revert", ready && !playing),
        ("PhysicsLayersApply", "Apply", writable && ui.dirty()),
    ] {
        button(tree, actions, state, id, text, action_width, enabled, false);
    }
    tree.add_child(parent, actions);

    let source_label = crate::state::tag_layers::layer_label(state, ui.source);
    let choice_label = |slot| {
        let label = crate::state::tag_layers::layer_label(state, slot);
        if (CHOICE_COLUMNS_MIN_WIDTH..296.0).contains(&width) && let Some(name) = label.strip_suffix(&format!(" ({slot})")) {
            format!("{slot} · {name}")
        } else { label }
    };
    label(tree, parent, "PhysicsLayers::source", &format!("Source · {source_label}"), 12.0, pk::HI, width);
    groups(tree, parent, state, "PhysicsLayersSourceGroup", ui.source_group, width);
    choices(tree, parent, state, "PhysicsLayers::sources", ui.source_group, width, |slot| {
        (format!("PhysicsLayersSource_{slot}"), choice_label(slot), true, slot == ui.source)
    });
    label(tree, parent, "PhysicsLayers::target", "Collides with", 12.0, pk::HI, width);
    groups(tree, parent, state, "PhysicsLayersTargetGroup", ui.target_group, width);
    choices(tree, parent, state, "PhysicsLayers::targets", ui.target_group, width, |slot| {
        let allowed = ui.draft.allows(ui.is_3d, ui.source, slot);
        let slot_label = choice_label(slot);
        (ui.pair_id(slot), format!("{} {slot_label}", if allowed { "On ·" } else { "Off ·" }), writable, allowed)
    });
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, size: f32, color: [f32; 4], width: f32) {
    let node = kit::text(tree, id, text, size, color, FontKind::Sans, Some(width));
    tree.add_child(parent, node);
}

fn groups(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, prefix: &str, group: u8, width: f32) {
    let row = kit::row(tree, format!("{prefix}::ranges"), 24.0, GAP, [0.0; 2]);
    let width = ((width - 3.0 * GAP) / f32::from(GROUPS)).min(62.0);
    for index in 0..GROUPS {
        let first = index * GROUP_SIZE;
        button(tree, row, state, &format!("{prefix}_{index}"), &format!("{first}–{}", first + GROUP_SIZE - 1), width, true, index == group);
    }
    tree.add_child(parent, row);
}

fn choices(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, group: u8, width: f32,
    choice: impl Fn(u8) -> (String, String, bool, bool),
) {
    let columns = if width >= CHOICE_COLUMNS_MIN_WIDTH { 2 } else { 1 };
    let item_width = (width - f32::from(columns - 1) * GAP) / f32::from(columns);
    for row in 0..GROUP_SIZE / columns {
        let items = kit::row(tree, format!("{id}::row{row}"), 24.0, GAP, [0.0; 2]);
        for column in 0..columns {
            let slot = group * GROUP_SIZE + row * columns + column;
            let (id, label, enabled, selected) = choice(slot);
            button(tree, items, state, &id, &label, item_width, enabled, selected);
        }
        tree.add_child(parent, items);
    }
}

fn button(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, text: &str, width: f32, enabled: bool, selected: bool) {
    let node = tree.spawn(id, WidgetKind::Button { label: text.into(), hovered: false, pressed: false }, UiStyle {
        width: Some(width), height: Some(24.0), flex_shrink: 0.0, font_size: 11.0, ellipsis: true,
        text_align_left: true, pad: Some([5.0, 0.0, 5.0, 0.0]), corner_radius: 3.0,
        text_color: if !enabled { pk::MUTED } else if selected { pk::WHITE } else { pk::TEXT },
        fill_color: if selected { pk::SEL } else if enabled && state.hovered == id { pk::BTN_HOVER } else { pk::BTN },
        border_width: 1.0, border_color: if selected { pk::SEL_BORDER } else { pk::BTN_BORDER },
        hit_test_transparent: !enabled, ..Default::default()
    });
    tree.add_child(parent, node);
}
