//! Particle Inspector routing and authoring drafts.

#[path = "inspector_particle_2d_collision.rs"]
pub(crate) mod collision;
#[path = "inspector_particle_2d_curve.rs"]
pub(crate) mod curve;
#[path = "inspector_particle_2d_fields.rs"]
pub(crate) mod fields;
#[path = "inspector_particle_2d_flipbook.rs"] mod flipbook;
#[path = "inspector_particle_2d_flipbook_actions.rs"] pub(crate) mod flipbook_actions;
#[path = "inspector_particle_2d_sub_emitters.rs"]
mod sub_emitters;
#[path = "inspector_particle_2d_trails.rs"]
pub(crate) mod trails;
#[path = "inspector_particle_2d_ui.rs"]
pub(crate) mod ui;
#[cfg(test)]
#[path = "inspector_particle_2d_tests.rs"]
mod tests;

use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::particle_2d_ops;
use crate::state::{ActiveModal, ColorTarget, EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use crate::workspace::find_rect;
use curve::Curve;
use me_app::App;
use me_ecs::Entity;
use me_render::sprite_assets::SpriteReference;
use me_scene::transaction::ParticleEdit;
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleLightMode2D, ParticleRingBuffer2D, ParticleSeed, ParticleShape, ParticleSimulationBackend2D, ParticleSimulationSpace, ParticleSortMode, ParticleSystem2D, ParticleValidationError};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use ui::{button, field_group, note};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

const MENU: &str = "Particle2DComponentMenu";
const SPRITE: &str = "Particle2DSprite";
const COLOR: &str = "Particle2DStartColor";
const GRADIENT: &str = "Particle2DGradientColor";
const LIGHT_MODE_LIT: &str = "Particle2DLightMode_Lit";
const LIGHT_MODE_UNLIT: &str = "Particle2DLightMode_Unlit";
pub(crate) const RING_MODE: &str = "Particle2DRingBufferMode";
const RING_CHOICES: &[&str] = &["Disabled", "Pause Until Replaced", "Loop Until Replaced"];
const FOLDS: [&str; 11] = ["Component", "Main", "Emission", "Shape", "LimitVelocity", "Appearance", "Flipbook", "Collision", "Rendering", "SubEmitters", "Noise"];
const LIMIT_TOGGLE: &str = "Toggle Particle Limit Velocity";
const LIMIT_FOLD: &str = "Particle2DFoldLimitVelocity";
const LIMIT_ENABLED: &str = "Particle2DLimitVelocityEnabled";
const LIMIT_EDIT: &str = "Edit Particle Limit Velocity";

pub(crate) use sub_emitters::page_command as sub_emitter_page_command;
pub(crate) use ui::build;

pub(crate) struct Inspector {
    folds: [bool; FOLDS.len()],
    collision: collision::State,
    flipbook: flipbook_actions::State,
    trails_open: bool,
    pub(crate) frame_assets: flipbook_actions::FrameAssets,
    pub(crate) prefab: crate::particle_prefab::State,
    repair: Option<ParticleSystem2D>,
    text: fields::Draft,
    limit_errors: [Option<String>; 2],
    loop_draft: fields::LoopDraft,
    ring_menu_index: usize,
    pub(crate) ring_menu_scroll: f32,
    pub(crate) ring_menu_scroll_max: Cell<f32>,
    curve: Option<Curve>,
    color: Option<[f32; 4]>,
    issue: Option<Issue>,
    focus: Option<String>,
    order: RefCell<Vec<(String, UiRect)>>,
    focus_layout_dirty: Cell<bool>,
    focus_layout_size: Cell<Option<[f32; 2]>>,
    inspector_bounds: Cell<UiRect>,
    curve_bounds: Cell<UiRect>,
    scroll_max: Cell<f32>,
    reported: HashMap<Entity, Issue>,
    pub(crate) sprite_diagnostic: Option<(SpriteReference, crate::canvas_preview::SpriteAssetProblem)>,
    pub(crate) gpu_preview: crate::particle_gpu_preview::Selection,
}

impl Inspector {
    pub(crate) fn fold_bits(&self) -> u64 {
        self.folds.iter().enumerate().fold(u64::from(self.trails_open) << 63, |acc, (i, &open)| acc | (u64::from(open) << i))
    }

    pub(crate) fn is_active(&self) -> bool {
        self.focus.is_some() || self.curve.is_some() || self.color.is_some() || self.issue.is_some() || self.limit_errors.iter().any(Option::is_some)
    }
}

impl Default for Inspector {
    fn default() -> Self {
        Self {
            folds: [true, true, true, false, false, false, false, false, false, false, false], collision: Default::default(), flipbook: Default::default(), frame_assets: Default::default(), prefab: Default::default(), repair: None, text: Default::default(), curve: None, color: None,
            trails_open: false, issue: None, limit_errors: Default::default(), focus: None,
            order: Default::default(), inspector_bounds: Default::default(), curve_bounds: Default::default(),
            focus_layout_dirty: Cell::new(false), focus_layout_size: Cell::new(None),
            loop_draft: Default::default(), ring_menu_index: 0, ring_menu_scroll: 0.0, ring_menu_scroll_max: Cell::new(0.0),
            scroll_max: Cell::new(0.0), reported: HashMap::new(), sprite_diagnostic: None, gpu_preview: Default::default(),
        }
    }
}

impl Inspector {
    pub(crate) fn set_component_open(&mut self, open: bool) { self.folds[0] = open; }
    pub(crate) fn expand(&mut self) { self.set_component_open(true); }

    pub(crate) fn reveal_collision(&mut self) {
        self.expand();
        self.folds[FOLDS.iter().position(|&name| name == "Collision").unwrap()] = true;
        self.focus_layout_dirty.set(true);
    }

    fn set_limit_error(&mut self, index: usize, error: Option<String>) {
        if self.limit_errors[index] != error {
            self.limit_errors[index] = error;
            self.focus_layout_dirty.set(true);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Issue {
    pub(crate) field: String,
    pub(crate) reason: String,
}

impl Issue {
    pub(crate) fn new(field: impl Into<String>, reason: impl Into<String>) -> Self { Self { field: field.into(), reason: reason.into() } }
    pub(crate) fn description(&self) -> String { format!("{} · {}", self.field, self.reason) }
    fn curve(&self) -> bool { self.field.starts_with("key.") || self.field.starts_with("size_curve") || self.field.starts_with("color_gradient") || self.field.starts_with(trails::GRADIENT) }
}

impl From<ParticleValidationError> for Issue {
    fn from(error: ParticleValidationError) -> Self { Self::new(error.field, error.reason.to_string()) }
}

fn authored<'a>(state: &EditorState, app: &'a App) -> Option<&'a ParticleSystem2D> {
    app.world.get::<ParticleSystem2D>(state.inspected_entity()?)
}

fn settings<'a>(state: &'a EditorState, app: &'a App) -> Option<&'a ParticleSystem2D> {
    state.particle_inspector.repair.as_ref().or_else(|| authored(state, app))
}

fn owner_writable(state: &EditorState) -> bool {
    state.inspected_entity().is_some_and(|entity| particle_2d_ops::writable(state, entity))
}

fn editable(state: &EditorState, app: &App) -> bool {
    owner_writable(state) && (state.particle_inspector.repair.is_some() || authored(state, app).is_some_and(|value| value.validate().is_ok()))
}

fn commit(state: &mut EditorState, app: &mut App, value: ParticleSystem2D, label: &str) -> Result<(), Issue> {
    value.validate().map_err(Issue::from)?;
    let entity = state.inspected_entity().ok_or_else(|| Issue::new("Particle settings", "select an emitter"))?;
    if !particle_2d_ops::edit(state, app, entity, label, ParticleEdit::Replace(Box::new(value))) {
        return Err(Issue::new("Particle settings", "scene transaction failed"));
    }
    state.particle_inspector.issue = None;
    Ok(())
}

fn apply_fields(state: &mut EditorState, app: &mut App, value: ParticleSystem2D, label: &str) -> Result<(), Issue> {
    if !owner_writable(state) { return Err(Issue::new("Particle settings", "author fields are locked")); }
    if let Some(repair) = &mut state.particle_inspector.repair {
        state.particle_inspector.issue = value.validate().err().map(Issue::from);
        *repair = value;
        Ok(())
    } else { commit(state, app, value, label) }
}

fn show_result(state: &mut EditorState, result: Result<(), Issue>) {
    if let Err(issue) = result {
        state.status_message = issue.description();
        state.particle_inspector.issue = Some(issue);
    }
}

fn change(state: &mut EditorState, app: &mut App, label: &str, edit: impl FnOnce(&mut ParticleSystem2D)) {
    if let Some(mut value) = settings(state, app).cloned() {
        edit(&mut value);
        let result = apply_fields(state, app, value, label);
        show_result(state, result);
    }
}

pub(crate) fn cancel_limit_input(state: &mut EditorState) {
    if fields::current(state).and_then(fields::limit_field).is_some() { fields::cancel(state); }
    if state.particle_inspector.limit_errors.iter().any(Option::is_some) {
        state.particle_inspector.limit_errors = Default::default();
        state.particle_inspector.focus_layout_dirty.set(true);
    }
}

pub(crate) fn finish_limit_focus(state: &mut EditorState, app: &mut App) {
    if limit_draft_active(state) { fields::finish(state, app, false); }
}

pub(crate) fn limit_draft_active(state: &EditorState) -> bool { fields::current(state).and_then(fields::limit_field).is_some() }

pub(crate) fn prepare_for_play(state: &mut EditorState) {
    cancel_ring_input(state);
    let focus = state.particle_inspector.focus.as_deref();
    if focus == Some(LIMIT_ENABLED) || focus.and_then(|id| id.strip_prefix(fields::PREFIX)).and_then(fields::limit_field).is_some() {
        state.particle_inspector.focus = Some(LIMIT_FOLD.into());
    }
    cancel_limit_input(state);
}

pub(crate) fn discard(state: &mut EditorState) {
    cancel_module_drafts(state);
    collision::discard(state);
    sub_emitters::dismiss_picker(state);
    fields::cancel(state);
    clear_color(state);
    let inspector = &mut state.particle_inspector;
    (inspector.repair, inspector.flipbook) = (None, Default::default());
    inspector.curve = None;
    inspector.issue = None;
    inspector.focus = None;
}

pub(crate) fn on_selection(state: &mut EditorState) {
    discard(state);
    state.particle_inspector.expand();
}

pub(crate) fn discard_for_play(state: &mut EditorState) {
    let limit_focus = state.particle_inspector.focus.as_deref() == Some(LIMIT_FOLD);
    discard(state);
    if limit_focus {
        state.particle_inspector.focus = Some(LIMIT_FOLD.into());
        state.particle_inspector.focus_layout_dirty.set(true);
    }
}

pub(crate) fn ring_menu_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(RING_MODE)
}

fn ring_index(mode: ParticleRingBuffer2D) -> usize {
    match mode { ParticleRingBuffer2D::Disabled => 0, ParticleRingBuffer2D::PauseUntilReplaced => 1, ParticleRingBuffer2D::LoopUntilReplaced { .. } => 2 }
}

pub(crate) fn ring_menu_focused(state: &EditorState, id: &str) -> bool {
    ring_menu_open(state) && id == format!("CanvasPick_{RING_MODE}_{}", state.particle_inspector.ring_menu_index)
}

pub(crate) fn cancel_ring_input(state: &mut EditorState) {
    if ring_menu_open(state) { state.close_menus(); }
    fields::cancel_loop(state);
}

pub(crate) fn cancel_module_drafts(state: &mut EditorState) {
    cancel_limit_input(state);
    cancel_ring_input(state);
}

pub(crate) fn loop_range_editing(state: &EditorState) -> bool { fields::current(state).and_then(fields::loop_field).is_some() }

pub(crate) fn loop_range_can_cancel(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::None && state.focus_panel == FocusPanel::Inspector
        && (loop_range_editing(state) || state.focused_input == FocusedInput::None && state.particle_inspector.loop_draft.invalid.contains(&true))
}

pub(crate) fn focused_control(state: &EditorState) -> Option<&str> { state.particle_inspector.focus.as_deref() }

pub(crate) fn focus_component(state: &mut EditorState) { state.particle_inspector.focus = Some("Particle2DFoldComponent".into()); }

pub(crate) fn discard_for_history(state: &mut EditorState, app: &mut App, label: &str) {
    if matches!(label, LIMIT_TOGGLE | LIMIT_EDIT | "Toggle Loop" | "Add Particle Burst" | "Remove Particle Burst") {
        state.particle_inspector.focus_layout_dirty.set(true);
    }
    let ring_focus = state.particle_inspector.focus.as_deref().is_some_and(|id| id == RING_MODE
        || id.strip_prefix(fields::PREFIX).and_then(fields::loop_field).is_some());
    let limit_focus = state.particle_inspector.focus.as_deref().is_some_and(|id| id == "Particle2DLimitVelocityEnabled"
        || id.strip_prefix(fields::PREFIX).and_then(fields::limit_field).is_some());
    let prewarm_focus = state.particle_inspector.focus.as_deref() == Some("Particle2DPrewarm");
    let trail_focus = state.particle_inspector.focus.as_deref().filter(|id| {
        matches!(*id, trails::FOLD | trails::ENABLED | trails::EDIT_GRADIENT)
            || id.strip_prefix(fields::PREFIX).is_some_and(trails::numeric)
    }).map(str::to_owned);
    discard(state);
    if prewarm_focus && let Some(value) = authored(state, app) {
        state.particle_inspector.focus = Some(if value.looping && !value.trigger_only { "Particle2DPrewarm" } else { "Particle2DLoop" }.into());
    }
    if limit_focus && authored(state, app).is_some() { state.particle_inspector.focus = Some("Particle2DLimitVelocityEnabled".into()); }
    if ring_focus && authored(state, app).is_some() { state.particle_inspector.focus = Some(RING_MODE.into()); }
    if let Some(focus) = trail_focus && let Some(value) = authored(state, app) {
        let target = if focus == trails::FOLD || value.validate().is_err() { trails::FOLD }
            else if value.trails.is_none() || !trails::expanded(state) { trails::ENABLED } else { &focus };
        state.particle_inspector.focus = Some(target.into());
    }
}

pub(crate) fn report_invalid(state: &mut EditorState, app: &App) {
    state.particle_inspector.reported.retain(|&entity, _| app.world.get::<ParticleSystem2D>(entity).is_some_and(|value| value.validate().is_err()));
    let Some(entity) = state.inspected_entity() else { return; };
    let Some(issue) = authored(state, app).and_then(|value| value.validate().err()).map(Issue::from) else { return; };
    if state.particle_inspector.reported.get(&entity) == Some(&issue) { return; }
    let name = app.world.get::<me_scene::SceneName>(entity).map_or(particle_2d_ops::TITLE, |name| &name.0);
    state.log("WARN", format!("{name} [{entity:?}] · Invalid particle settings · {}", issue.description()));
    state.particle_inspector.reported.insert(entity, issue);
}

pub(crate) fn sprite_ref(value: &ParticleSystem2D) -> SpriteReference {
    SpriteReference { guid: value.sprite_guid, path: value.sprite_path.clone(), slice_id: value.sprite_slice_id }
}

fn author_snapshot<'a>(state: &'a EditorState, entity: Entity, live: &'a ParticleSystem2D) -> &'a ParticleSystem2D {
    state.tools.play_backup.as_ref().filter(|_| state.is_playing)
        .and_then(|backup| backup.particles.iter().find(|(bits, _)| *bits == entity.to_bits()))
        .map_or(live, |(_, config)| config)
}

pub(crate) fn inspected_sprite(state: &EditorState, app: &App) -> Option<SpriteReference> {
    let value = if state.is_playing {
        author_snapshot(state, state.inspected_entity()?, authored(state, app)?)
    } else { settings(state, app)? };
    let reference = sprite_ref(value);
    (!reference.is_empty()).then_some(reference)
}

fn choices(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        RING_MODE => RING_CHOICES,
        "Particle2DSpace" => &["Local", "World"],
        "Particle2DSeedMode" => &["Fixed", "Random On Play"],
        "Particle2DShape" => &["Point", "Box", "Disk"],
        "Particle2DLayer" => &crate::canvas_ops::SORTING_LAYERS,
        "Particle2DSort" => &["Oldest First", "Youngest First"],
        "Particle2DBlend" => &["Alpha", "Additive"],
        "Particle2DSimBackend" => &["CPU", "Auto", "GPU"],
        _ => return None,
    })
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    if let Some(entries) = sub_emitters::picker_entries(state, app, id) { return Some(entries); }
    if id == MENU {
        return Some(vec![item_ex("Particle2DReset", None, "Reset", "", owner_writable(state), false),
            item_ex("Particle2DRemove", None, "Remove Component", "", owner_writable(state), false)]);
    }
    if id == SPRITE { return Some(crate::inspector_2d_actions::sprite_picker_entries(state, SPRITE)); }
    if id.starts_with(flipbook_actions::PREFIX) { return flipbook_actions::picker_entries(state, id); }
    if id == crate::particle_prefab::PICKER { return Some(state.particle_inspector.prefab.entries()); }
    if id == RING_MODE {
        let current = settings(state, app).map_or(0, |value| ring_index(value.ring_buffer));
        return Some(RING_CHOICES.iter().enumerate().map(|(index, value)| item_ex(format!("CanvasPick_{id}_{index}"), None, *value, "", true, index == current)).collect());
    }
    Some(choices(id)?.iter().enumerate().map(|(index, value)| item(format!("CanvasPick_{id}_{index}"), None, *value, "")).collect())
}

fn select_option(state: &mut EditorState, app: &mut App, field: &str, value: &str) {
    if field == SPRITE {
        let reference = if value == "none" { Some((None, String::new(), 0)) } else {
            let (index, slice) = value.split_once('-').unwrap_or((value, "0"));
            index.parse::<usize>().ok().zip(slice.parse::<u32>().ok()).and_then(|(index, slice)| {
                let asset = state.asset_index.get(index)?;
                let meta = crate::canvas_preview::asset_meta(&asset.path).filter(|meta| meta.importer == me_asset::ImporterKind::Sprite)?;
                if slice != 0 && !meta.sprite.slices.iter().any(|part| part.id == slice) { return None; }
                Some((Some(meta.guid), state.rel_path(&asset.path), slice))
            })
        };
        if let Some((guid, path, slice)) = reference {
            change(state, app, "Change Particle Sprite", |settings| {
                settings.sprite_guid = guid;
                settings.sprite_path = path;
                settings.sprite_slice_id = slice;
            });
        }
        return;
    }
    let Some(index) = value.parse::<usize>().ok().filter(|&i| choices(field).is_some_and(|choices| i < choices.len())) else { return; };
    if field == RING_MODE {
        cancel_ring_input(state);
        state.particle_inspector.focus = Some(RING_MODE.into());
        change(state, app, "Change Particle Ring Buffer Mode", |settings| {
            if index == ring_index(settings.ring_buffer) { return; }
            settings.ring_buffer = [ParticleRingBuffer2D::Disabled, ParticleRingBuffer2D::PauseUntilReplaced, ParticleRingBuffer2D::LoopUntilReplaced { start: 0.0, end: 1.0 }][index];
        });
        return;
    }
    let label = choices(field).unwrap()[index];
    change(state, app, "Edit Particle Settings", |settings| match field {
        "Particle2DSpace" => settings.simulation_space = [ParticleSimulationSpace::Local, ParticleSimulationSpace::World][index],
        "Particle2DSeedMode" if index == 0 && settings.seed == ParticleSeed::RandomOnPlay => settings.seed = ParticleSeed::default(),
        "Particle2DSeedMode" if index == 1 => settings.seed = ParticleSeed::RandomOnPlay,
        "Particle2DShape" => {
            if matches!((index, settings.shape), (0, ParticleShape::Point) | (1, ParticleShape::Box { .. }) | (2, ParticleShape::Disk { .. })) { return; }
            settings.shape = [ParticleShape::Point, ParticleShape::Box { half_extents: [0.5; 2] }, ParticleShape::Disk { inner_radius: 0.0, radius: 0.5 }][index];
        }
        "Particle2DLayer" => settings.sorting_layer = label.into(),
        "Particle2DSort" => settings.sort_mode = [ParticleSortMode::OldestFirst, ParticleSortMode::YoungestFirst][index],
        "Particle2DBlend" => settings.blend_mode = [ParticleBlendMode::Alpha, ParticleBlendMode::Additive][index],
        "Particle2DSimBackend" => settings.simulation_backend = [ParticleSimulationBackend2D::Cpu, ParticleSimulationBackend2D::Auto, ParticleSimulationBackend2D::Gpu][index],
        _ => {}
    });
    if matches!(field, "Particle2DSort" | "Particle2DBlend" | "Particle2DSimBackend") { state.status_message = label.into(); }
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if sub_emitter_page_command(name, state, app) || particle_2d_ops::handle(name, state, app) { return true; }
    let pick = name.strip_prefix("CanvasPick_Particle2D").and_then(|_| name.strip_prefix("CanvasPick_")?.rsplit_once('_'));
    if let Some((field, value)) = pick {
        if sub_emitters::select(state, app, field, value) { return true; }
        if editable(state, app) { if field == crate::particle_prefab::PICKER { crate::particle_prefab::select(state, app, value); } else if field.starts_with(flipbook_actions::PREFIX) { flipbook_actions::select(state, app, field, value); } else { select_option(state, app, field, value); } }
        return true;
    }
    let Some(command) = name.strip_prefix("Particle2D") else { return false; };
    let Some(entity) = state.inspected_entity() else { return true; };
    if authored(state, app).is_none() { return true; }
    if command == "Prewarm" && !settings(state, app).is_some_and(|value| value.looping && !value.trigger_only) { return true; }
    state.focus_panel = FocusPanel::Inspector;
    state.particle_inspector.focus = Some(name.into());
    if name == trails::FOLD { trails::toggle_fold(state); return true; }
    if let Some(fold) = command.strip_prefix("Fold").and_then(|fold| FOLDS.iter().position(|&group| group == fold)) {
        if fold == 0 && state.particle_inspector.folds[0] {
            trails::cancel_hidden(state);
            state.particle_inspector.focus = Some(name.into());
        }
        if fold <= 1 { cancel_ring_input(state); }
        if matches!(FOLDS[fold], "Component" | "LimitVelocity") { cancel_limit_input(state); }
        if matches!(FOLDS[fold], "Component" | "LimitVelocity") { state.particle_inspector.focus_layout_dirty.set(true); }
        if state.particle_inspector.folds[fold] && let Some(field) = fields::current(state)
            && (fold == 0 || ui::group_of(field) == fold - 1)
        {
            fields::cancel(state);
            state.particle_inspector.issue = None;
        }
        state.particle_inspector.folds[fold] ^= true;
        return true;
    }
    if command == "Ping" {
        ui::ping_sprite(state, app);
        return true;
    }
    if name.starts_with(flipbook_actions::PREFIX) { flipbook_actions::command(state, app, name); return true; }
    if state.is_playing { return true; }
    if !owner_writable(state) && !matches!(command, "GpuPreview" | "RepairCancel") { return true; }
    match command {
        "GpuPreview" => {
            let selected = state.particle_inspector.gpu_preview.is_selected(entity);
            if selected || settings(state, app).is_some_and(|config| config.validate().is_ok() && me_vfx::gpu_mirror_block_reason(config).is_none()) {
                state.particle_inspector.gpu_preview.toggle(entity);
                state.particle_inspector.gpu_preview.status.clear();
            }
        }
        "ComponentMenu" | "PrefabOverrides" if command == "ComponentMenu" || crate::particle_prefab::open(state, app, entity) => open_picker(state, name),
        "Reset" | "Remove" => {
            discard(state);
            let (label, edit) = if command == "Reset" { ("Reset Particle System 2D", ParticleEdit::Replace(Box::default())) }
                else { ("Remove Particle System 2D", ParticleEdit::Remove) };
            particle_2d_ops::edit(state, app, entity, label, edit);
        }
        "Repair" if authored(state, app).is_some_and(|value| value.validate().is_err()) => {
            state.particle_inspector.repair = authored(state, app).cloned();
        }
        "RepairCancel" => discard(state),
        "RepairApply" => {
            if fields::finish(state, app, true) && fields::current(state).is_some() { return true; }
            if let Some(repair) = state.particle_inspector.repair.clone() {
                match commit(state, app, repair, "Repair Particle Parameters") {
                    Ok(()) => discard(state),
                    Err(issue) => show_result(state, Err(issue)),
                }
            }
        }
        _ if editable(state, app) => author_command(name, command, state, app),
        _ => {}
    }
    true
}

fn open_picker(state: &mut EditorState, name: &str) {
    state.canvas_picker = Some(name.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

fn author_command(name: &str, command: &str, state: &mut EditorState, app: &mut App) {
    if trails::command(name, state, app) || collision::command(name, state, app) || sub_emitters::command(name, state, app) { return; }
    if let Some(field) = name.strip_prefix(fields::PREFIX) {
        fields::begin(field, state, app);
    } else if let Some(index) = command.strip_prefix("CurveKey_").and_then(|index| index.parse::<usize>().ok()) {
        if let Some(curve) = &mut state.particle_inspector.curve && curve.trails() && index < curve.len() {
            curve.selected = Some(index);
            state.particle_inspector.issue = None;
        }
    } else if name == RING_MODE {
        cancel_ring_input(state);
        let index = settings(state, app).map_or(0, |value| ring_index(value.ring_buffer));
        state.particle_inspector.ring_menu_index = index;
        state.particle_inspector.ring_menu_scroll = index as f32 * 25.0;
        open_picker(state, name);
    } else if choices(name).is_some() || name == SPRITE {
        open_picker(state, name);
    } else if matches!(name, LIGHT_MODE_LIT | LIGHT_MODE_UNLIT) {
        change(state, app, "Edit Particle Light Mode", |value| {
            value.light_mode = if name == LIGHT_MODE_LIT { ParticleLightMode2D::Lit } else { ParticleLightMode2D::Unlit };
        });
    } else if let Some(index) = command.strip_prefix("DeleteBurst_").and_then(|i| i.parse::<usize>().ok()) {
        if settings(state, app).is_some_and(|value| index < value.bursts.len()) {
            change(state, app, "Remove Particle Burst", |value| { value.bursts.remove(index); });
            if settings(state, app).is_some_and(|value| index == value.bursts.len()) {
                state.particle_inspector.focus = Some("Particle2DAddBurst".into());
            }
            state.particle_inspector.focus_layout_dirty.set(true);
        }
    } else {
        match command {
            "Enabled" => change(state, app, "Toggle Particle System 2D", |value| value.enabled ^= true),
            "LimitVelocityEnabled" => {
                cancel_limit_input(state);
                change(state, app, LIMIT_TOGGLE, |value| value.limit_velocity.enabled ^= true);
                state.particle_inspector.focus_layout_dirty.set(true);
            }
            "NoiseEnabled" => change(state, app, "Toggle Particle Noise", |value| value.noise.enabled ^= true),
            "Awake" => change(state, app, "Toggle Play On Awake", |value| value.play_on_awake ^= true),
            "Prewarm" => change(state, app, "Toggle Particle Prewarm", |value| value.prewarm ^= true),
            "Loop" => {
                change(state, app, "Toggle Loop", |value| value.looping ^= true);
                state.particle_inspector.focus_layout_dirty.set(true);
            }
            "AddBurst" if settings(state, app).is_some_and(|value| value.bursts.len() < 64) => {
                change(state, app, "Add Particle Burst", |value| value.bursts.push(ParticleBurst::default()));
                state.particle_inspector.focus_layout_dirty.set(true);
            }
            "SizeCurve" | "ColorCurve" => {
                state.particle_inspector.curve = settings(state, app).map(|value| Curve::new(value, command == "ColorCurve"));
                state.particle_inspector.issue = None;
                state.particle_inspector.focus = Some("Particle2DCurveCancel".into());
            }
            "CurveApply" => apply_curve(state, app),
            "CurveCancel" | "CurveClose" => close_curve(state),
            "CurveInsert" | "CurveDelete" | "CurvePrevious" | "CurveNext" => {
                if let Some(curve) = &mut state.particle_inspector.curve {
                    if curve.trails() && command == "CurveInsert" {
                        let result = curve.insert_trail_key();
                        state.particle_inspector.issue = None;
                        show_result(state, result);
                        return;
                    }
                    match command {
                        "CurveInsert" if curve.len() < 32 => curve.insert ^= true,
                        "CurveDelete" => curve.delete_key(),
                        "CurvePrevious" => curve.step_key(false),
                        "CurveNext" => curve.step_key(true),
                        _ => {}
                    }
                    state.particle_inspector.issue = None;
                }
            }
            "StartColor" | "GradientColor" => {
                state.particle_inspector.color = if name == GRADIENT {
                    state.particle_inspector.curve.as_ref().and_then(Curve::rgba)
                } else { settings(state, app).map(|value| value.start_color) };
                if state.particle_inspector.color.is_some() {
                    state.color_target = Some(if name == GRADIENT { ColorTarget::ParticleGradient } else { ColorTarget::ParticleStart });
                    state.open_menu = OpenMenu::ColorPicker;
                }
            }
            "ColorApply" => finish_color(state, app),
            "ColorCancel" => clear_color(state),
            _ => {}
        }
    }
}

fn apply_curve(state: &mut EditorState, app: &mut App) {
    if fields::finish(state, app, true) && fields::current(state).is_some() {
        if state.particle_inspector.curve.as_ref().is_some_and(Curve::trails) {
            state.particle_inspector.focus.clone_from(&state.numeric_field);
        }
        return;
    }
    let Some(curve) = state.particle_inspector.curve.clone() else { return; };
    let result = curve.validate().and_then(|()| {
        let Some(mut value) = settings(state, app).cloned() else { return Ok(()); };
        let label = if curve.trails() {
            let Some(trails) = value.trails.as_mut() else { return Ok(()); };
            curve.write_to_trails(trails);
            "Edit Particle Trail Gradient"
        } else {
            curve.write_to(&mut value);
            if curve.color() { "Edit Particle Color Gradient" } else { "Edit Particle Size Curve" }
        };
        apply_fields(state, app, value, label)
    });
    match result {
        Ok(()) => close_curve(state),
        Err(issue) => show_result(state, Err(issue)),
    }
}

fn close_curve(state: &mut EditorState) {
    fields::cancel(state);
    clear_color(state);
    let inspector = &mut state.particle_inspector;
    if let Some(curve) = inspector.curve.take() {
        inspector.focus = Some(if curve.trails() { trails::EDIT_GRADIENT } else if curve.color() { "Particle2DColorCurve" } else { "Particle2DSizeCurve" }.into());
    }
    if inspector.issue.as_ref().is_some_and(Issue::curve) { inspector.issue = None; }
}

pub(crate) fn keep_text_focus(state: &EditorState, name: &str) -> bool {
    fields::same_group(state, name)
        || limit_draft_active(state) && (matches!(name, "Menu_Edit" | "Menu_File" | "SaveSceneBtn" | "UndoButton" | "RedoButton"
            | "ResetDefaultSceneBtn" | "New2DSceneBtn" | "scene_view") || name.starts_with("Load") && state.open_menu == OpenMenu::File)
        || name == "Menu_Edit" && fields::current(state).and_then(fields::loop_field).is_some()
        || fields::current(state).is_some_and(trails::numeric) && matches!(name, trails::FOLD | trails::ENABLED | "Particle2DFoldComponent")
        || fields::current(state).is_some() && matches!(name,
        "Particle2DCurveApply" | "Particle2DCurveCancel" | "Particle2DCurveClose" | "Particle2DRepairApply" | "Particle2DRepairCancel")
}

pub(crate) fn color_actions(tree: &mut UiTree, state: &EditorState, parent: UiNodeId) {
    let row = crate::kit::row(tree, "Particle2DColor::actions", 24.0, 6.0, [0.0, 0.0]);
    button(tree, state, row, "Particle2DColorCancel", "Cancel", true);
    button(tree, state, row, "Particle2DColorApply", "Apply", true);
    tree.add_child(parent, row);
}

pub(crate) fn color_target(state: &EditorState) -> bool {
    matches!(state.color_target, Some(ColorTarget::ParticleStart | ColorTarget::ParticleGradient))
}

pub(crate) fn picker_color(state: &EditorState) -> [f32; 4] { state.particle_inspector.color.unwrap_or([1.0; 4]) }
pub(crate) fn stage_color(state: &mut EditorState, value: [f32; 4]) { if !state.is_playing { state.particle_inspector.color = Some(value); } }

fn finish_color(state: &mut EditorState, app: &mut App) {
    if let Some(value) = state.particle_inspector.color.take() {
        if state.color_target == Some(ColorTarget::ParticleGradient) {
            if let Some(curve) = &mut state.particle_inspector.curve { curve.set_rgba(value); }
        } else { change(state, app, "Edit Particle Start Color", |settings| settings.start_color = value); }
    }
    clear_color(state);
}

pub(crate) fn clear_color(state: &mut EditorState) {
    if color_target(state) {
        state.particle_inspector.color = None;
        state.color_target = None;
        if state.open_menu == OpenMenu::ColorPicker { state.open_menu = OpenMenu::None; }
    }
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, size: [f32; 2]) -> bool {
    curve::attach(tree, root, state, size)
}

pub(crate) fn start_color_changed(state: &EditorState, app: &App) -> bool {
    state.particle_inspector.color.is_some_and(|color| settings(state, app).is_none_or(|value| value.start_color != color))
}

pub(crate) fn curve_changed(state: &EditorState) -> bool {
    let Some(curve) = &state.particle_inspector.curve else { return false; };
    let picker_changed = state.color_target == Some(ColorTarget::ParticleGradient)
        && state.particle_inspector.color != curve.rgba();
    picker_changed || curve.changed(state, fields::display)
}

pub(crate) fn finish_curve_drag(state: &mut EditorState) {
    if let Some(curve) = &mut state.particle_inspector.curve { curve.finish_drag(false); }
}

pub(crate) fn curve_open(state: &EditorState) -> bool { state.particle_inspector.curve.is_some() }

fn curve_focus_section(name: &str) -> u8 {
    match name {
        "Particle2DCurveClose" => 0,
        "Particle2DCurveCancel" | "Particle2DCurveApply" => 2,
        _ => 1,
    }
}

#[cfg(test)]
fn register_focus(tree: &mut UiTree, state: &EditorState) {
    let controls = crate::workspace::final_controls::FinalControls::collect(tree);
    register_published_focus(tree, state, &controls);
}

pub(crate) fn register_published_focus(tree: &mut UiTree, state: &EditorState, controls: &crate::workspace::final_controls::FinalControls) {
    let inspector = &state.particle_inspector;
    inspector.focus_layout_dirty.set(false);
    inspector.focus_layout_size.set(controls.root.map(|root| [root.width, root.height]));
    let mut order = inspector.order.borrow_mut();
    order.clear();
    inspector.inspector_bounds.set(controls.inspector.unwrap_or_default());
    inspector.curve_bounds.set(controls.particle_2d.rect(tree, curve::SCROLL).unwrap_or_default());
    let scroll_max = controls.particle_2d.rect(tree, "Particle2DCurveContent").map_or(0.0, |content| (content.height - inspector.curve_bounds.get().height).max(0.0));
    inspector.scroll_max.set(scroll_max);
    let color_open = color_target(state) && state.open_menu == OpenMenu::ColorPicker;
    let curve = inspector.curve.as_ref().filter(|_| !color_open);
    let mut highlight = None;
    for (id, node) in controls.particle_2d.iter(tree) {
        let name = node.name.as_str();
        if !name.starts_with("Particle2D") || name.contains("::") || !matches!(node.kind, WidgetKind::Button { .. }) { continue; }
        let eligible = if color_open { matches!(name, "Particle2DColorApply" | "Particle2DColorCancel") }
            else if curve.is_some() { name.starts_with("Particle2DCurve") || matches!(name, GRADIENT | curve::PLOT) || name.starts_with("Particle2DField_key.") }
            else { true };
        if eligible {
            let mut rect = node.computed_rect;
            if let Some(curve) = curve.filter(|_| curve_focus_section(name) == 1) { rect.y += curve.scroll; }
            order.push((name.into(), rect));
            if inspector.focus.as_deref() == Some(name) { highlight = Some((id, node.style)); }
        }
    }
    if curve.is_some() {
        order.sort_by(|a, b| curve_focus_section(&a.0).cmp(&curve_focus_section(&b.0)).then(a.1.y.total_cmp(&b.1.y)).then(a.1.x.total_cmp(&b.1.x)));
    } else {
        crate::insp_widgets::sort_tab_rows(&mut order);
    }
    if let Some((id, style)) = highlight {
        let flipbook = inspector.focus.as_deref().is_some_and(|name| name.starts_with(flipbook_actions::PREFIX) || name.starts_with("Particle2DField_flipbook.") || name == "Particle2DFoldFlipbook");
        let border_color = if style.border_color == pk::ERR && !flipbook { pk::ERR } else { pk::PINK };
        let border_width = if matches!(inspector.focus.as_deref(), Some("Particle2DPrewarm" | "Particle2DLoop" | "Particle2DAwake")) { 2.0 } else { 1.0 };
        tree.set_style(id, UiStyle { border_width, border_color, ..style });
    }
}

pub(crate) fn pointer_button(button: MouseButton, event: ElementState, tree: &UiTree, cursor: [f32; 2], state: &mut EditorState, app: &mut App) -> bool {
    if button != MouseButton::Left { return false; }
    if !event.is_pressed() { return collision::end_drag(state, app, false) || fields::end_scrub(state, app, false) || pointer_end(state, false); }
    if state.open_menu == OpenMenu::None && state.particle_inspector.curve.is_none() {
        let hit = crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]);
        if collision::begin_drag(state, app, tree, &hit, cursor[0]) || fields::begin_scrub(state, app, &hit, cursor[0]) { return true; }
    }
    if state.particle_inspector.focus.is_none() && state.particle_inspector.curve.is_none() && !color_target(state) && !limit_draft_active(state) { return false; }
    if color_target(state) && (state.open_menu != OpenMenu::ColorPicker
        || crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &["ColorPickerPopover"]).is_none()) {
        clear_color(state);
    }
    let name = crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]);
    if name == RING_MODE && ring_menu_open(state) { state.close_menus(); return true; }
    let selects_other = name.strip_prefix("EntityRow_").and_then(|bits| bits.parse::<u64>().ok())
        .is_some_and(|bits| state.inspected_entity().is_none_or(|entity| entity.to_bits() != bits));
    if (selects_other && !state.inspector_locked) || name.starts_with("ProjItem_") || name.starts_with("SceneTab_")
        || name.starts_with("CanvasPick_Particle2DPrefabOverrides_")
        || matches!(name.as_str(), "Particle2DFoldLimitVelocity" | "Particle2DLimitVelocityEnabled" | "Particle2DFoldComponent" | "PrefabOverridesBtn"
            | "Particle2DPrefabOverrides" | "Particle2DComponentMenu" | "Particle2DReset" | "PlayButton" | "UndoButton" | "RedoButton"
            | "HierSceneRoot" | "InspLockBtn") {
        if name == "PlayButton" { prepare_for_play(state); } else { cancel_limit_input(state); }
    }
    if selects_other || matches!(name.as_str(), RING_MODE | "PlayButton" | "UndoButton" | "RedoButton" | "Particle2DFoldMain" | "Particle2DFoldComponent") {
        cancel_ring_input(state);
    } else if name.is_empty() && fields::current(state).is_some_and(|field| fields::loop_field(field).is_some() || trails::numeric(field)) {
        fields::finish(state, app, false);
    }
    let restore_fold_for_play = name == "PlayButton" && focused_control(state) == Some("Particle2DFoldLimitVelocity");
    if !restore_fold_for_play && !name.starts_with("Particle2D") && state.particle_inspector.curve.is_none() && !color_target(state) {
        state.particle_inspector.focus = None;
    }
    if state.open_menu != OpenMenu::None || name != curve::PLOT { return false; }
    let Some(rect) = find_rect(tree, curve::PLOT) else { return false; };
    fields::finish(state, app, false);
    if let Some(curve) = &mut state.particle_inspector.curve {
        let result = curve.press(rect, cursor);
        state.particle_inspector.focus = Some(curve::PLOT.into());
        show_result(state, result);
    }
    true
}

pub(crate) fn pointer_move(cursor: [f32; 2], state: &mut EditorState) -> bool {
    if collision::drag_to(state, cursor[0]) { return true; }
    let Some(curve) = state.particle_inspector.curve.as_mut().filter(|curve| curve.drag.is_some()) else { return fields::move_scrub(state, cursor[0]); };
    curve.move_pointer(cursor);
    state.particle_inspector.issue = None;
    true
}

fn pointer_end(state: &mut EditorState, cancel: bool) -> bool {
    let Some(curve) = &mut state.particle_inspector.curve else { return false; };
    let Some((_, initial)) = curve.drag.take() else { return false; };
    if cancel { curve.keys = initial; }
    true
}

pub(crate) fn window_unfocus(state: &mut EditorState, app: &mut App) {
    collision::end_drag(state, app, true);
    collision::popup::dismiss(state);
    sub_emitters::dismiss_picker(state);
    if !fields::end_scrub(state, app, true) { pointer_end(state, true); }
    fields::finish(state, app, false);
}

pub(crate) fn scroll(state: &mut EditorState, tree: &UiTree, cursor: [f32; 2], delta: f32) -> bool {
    if ring_menu_open(state) && crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &["ActivePopoverMenu"]).is_some() {
        let inspector = &mut state.particle_inspector;
        let max = inspector.ring_menu_scroll_max.get();
        inspector.ring_menu_scroll = (inspector.ring_menu_scroll.min(max) - delta * 25.0).clamp(0.0, max);
        return true;
    }
    if collision::popup::scroll(state, tree, cursor, delta) { return true; }
    if crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &[curve::POPUP]).is_none() { return false; }
    let max = state.particle_inspector.scroll_max.get();
    if let Some(curve) = &mut state.particle_inspector.curve { curve.scroll = (curve.scroll - delta * 24.0).clamp(0.0, max); }
    true
}

pub(crate) fn key(key: KeyCode, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if ring_menu_open(state) && !ctrl && !alt && state.active_modal == ActiveModal::None {
        let index = state.particle_inspector.ring_menu_index;
        let next = match key {
            KeyCode::ArrowDown => (index + 1) % RING_CHOICES.len(),
            KeyCode::ArrowUp => (index + RING_CHOICES.len() - 1) % RING_CHOICES.len(),
            KeyCode::Escape => { state.close_menus(); return true; }
            KeyCode::Enter | KeyCode::NumpadEnter => { select_option(state, app, RING_MODE, &index.to_string()); return true; }
            _ => return false,
        };
        state.particle_inspector.ring_menu_index = next;
        state.particle_inspector.ring_menu_scroll = next as f32 * 25.0;
        return true;
    }
    if key == KeyCode::Escape {
        if collision::end_drag(state, app, true) { return true; }
        if color_target(state) && state.open_menu == OpenMenu::ColorPicker { clear_color(state); return true; }
        if state.open_menu != OpenMenu::None { return false; }
        if loop_range_can_cancel(state) { fields::cancel_loop(state); return true; }
        if let Some(index) = fields::current(state).and_then(fields::limit_field) {
            fields::cancel(state);
            state.particle_inspector.set_limit_error(index, None);
            return true;
        }
        if fields::end_scrub(state, app, true) || fields::current(state).is_some() {
            fields::cancel(state);
            state.particle_inspector.issue = None;
            return true;
        }
        if pointer_end(state, true) { return true; }
        if state.particle_inspector.curve.is_some() { close_curve(state); return true; }
        if state.particle_inspector.repair.is_some() { discard(state); return true; }
    }
    if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter) && fields::finish(state, app, true) { return true; }
    if ctrl || alt || state.active_modal != ActiveModal::None || state.focus_panel != FocusPanel::Inspector
        || !matches!(state.focused_input, FocusedInput::None | FocusedInput::InspectorCanvas)
        || state.open_menu != OpenMenu::None && !color_target(state) { return false; }
    if !state.is_playing && state.particle_inspector.focus.as_deref() == Some("Particle2DPrewarm")
        && settings(state, app).is_some_and(|value| !value.looping || value.trigger_only) {
        state.particle_inspector.focus = Some(if key == KeyCode::Tab && shift { "Particle2DAwake" } else { "Particle2DLoop" }.into());
        if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) { return true; }
    }
    if key == KeyCode::Tab && (state.particle_inspector.focus.is_some() || state.particle_inspector.curve.is_some()) {
        return tab(state, app, shift);
    }
    if matches!(key, KeyCode::ArrowLeft | KeyCode::ArrowRight) && state.particle_inspector.curve.is_some() && !color_target(state) {
        let at_time = fields::current(state) == Some("key.t");
        if at_time || state.focused_input == FocusedInput::None {
            if at_time && fields::finish(state, app, true) && fields::current(state).is_some() { return true; }
            if let Some(curve) = &mut state.particle_inspector.curve { curve.step_key(key == KeyCode::ArrowRight); }
            state.particle_inspector.issue = None;
            if at_time { fields::begin("key.t", state, app); }
            return true;
        }
    }
    if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) && state.focused_input == FocusedInput::None {
        refresh_focus_layout(state, app);
        if let Some(target) = state.particle_inspector.focus.clone()
            && state.particle_inspector.order.borrow().iter().any(|(name, _)| *name == target)
        {
            if matches!((target.as_str(), key), (trails::FOLD, KeyCode::Space) | (trails::ENABLED, KeyCode::Enter | KeyCode::NumpadEnter)) { return true; }
            if key == KeyCode::NumpadEnter && !matches!(target.as_str(), trails::FOLD | trails::EDIT_GRADIENT) && !curve_open(state) { return false; }
            return handle(&target, state, app);
        }
    }
    false
}

fn refresh_focus_layout(state: &EditorState, app: &mut App) -> bool {
    // Input can arrive before the redraw that publishes updated fields and validation notes.
    if state.particle_inspector.focus_layout_dirty.get() && let Some([width, height]) = state.particle_inspector.focus_layout_size.get() {
        crate::workspace::layout_published_workspace(app, state, width, height);
        return true;
    }
    false
}

fn tab(state: &mut EditorState, app: &mut App, reverse: bool) -> bool {
    refresh_focus_layout(state, app);
    let inspector = &state.particle_inspector;
    let at_edge = if reverse { inspector.order.borrow().first().cloned() } else { inspector.order.borrow().last().cloned() };
    if inspector.curve.is_none() && !color_target(state) && at_edge.as_ref().is_some_and(|(id, _)| inspector.focus.as_ref() == Some(id))
        && state.canvas_tab_order.borrow().1.len() > 1
    {
        fields::finish(state, app, false);
        state.particle_inspector.focus = None;
        state.canvas_controls.focus = Some("Particle2DFoldComponent".into());
        return crate::inspector_2d_actions::tab_field(state, app, reverse);
    }
    let (target, mut rect) = {
        let order = inspector.order.borrow();
        let count = order.len();
        if count == 0 { return false; }
        let current = inspector.focus.as_ref().and_then(|target| order.iter().position(|(name, _)| name == target));
        let index = match current {
            Some(i) if reverse => (i + count - 1) % count,
            Some(i) => (i + 1) % count,
            None if reverse => count - 1,
            None => 0,
        };
        order[index].clone()
    };
    if state.focused_input == FocusedInput::InspectorCanvas && fields::current(state).is_none() { return false; }
    if !fields::same_group(state, &target) { fields::finish(state, app, false); }
    if refresh_focus_layout(state, app) && let Some((_, updated)) = state.particle_inspector.order.borrow().iter().find(|(id, _)| *id == target) {
        rect = *updated;
    }
    let color_target = color_target(state);
    let color_open = color_target && state.open_menu == OpenMenu::ColorPicker;
    let inspector = &mut state.particle_inspector;
    let reveal = |rect: UiRect, bounds: UiRect| if rect.y < bounds.y { rect.y - bounds.y } else { (rect.y + rect.height - bounds.y - bounds.height).max(0.0) };
    if let Some(curve) = &mut inspector.curve {
        let bounds = inspector.curve_bounds.get();
        if bounds.height > 0.0 && curve_focus_section(&target) == 1 && !color_open {
            let rect = UiRect { y: rect.y - curve.scroll, ..rect };
            let delta = if rect.height > bounds.height { rect.y - bounds.y } else { reveal(rect, bounds) };
            curve.scroll = (curve.scroll + delta).clamp(0.0, inspector.scroll_max.get());
        }
    } else if !color_target {
        let scroll = (state.insp_scroll + reveal(rect, inspector.inspector_bounds.get())).max(0.0);
        if state.insp_scroll != scroll { inspector.focus_layout_dirty.set(true); }
        state.insp_scroll = scroll;
    }
    state.particle_inspector.focus = Some(target.clone());
    if let Some(field) = target.strip_prefix(fields::PREFIX) { fields::begin(field, state, app); }
    true
}
