//! Persistent author controls and transient drafts for 3D particle emitters.

#[path = "inspector_particle_3d_advanced.rs"]
pub(crate) mod advanced;
#[path = "inspector_particle_3d_fields.rs"]
mod fields;
#[path = "inspector_particle_3d_ui.rs"]
mod ui;
#[cfg(test)]
#[path = "inspector_particle_3d_tests.rs"]
mod tests;

use crate::inspector_particle_2d::{Issue, curve::Curve};
use crate::menu_engine::{MenuEntry, item_ex};
use crate::particle_preview::{PreviewKind, select_kind, selected_kind};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_ecs::Entity;
use me_render::sprite_assets::SpriteReference;
use me_scene::{SceneOp, TransactionBatch};
use me_ui::{UiRect, UiTree};
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticlePlayback3D, ParticlePlaybackResult3D, ParticleRuntime3D, ParticleShape3D, ParticleSimulationBackend3D, ParticleSimulationSpace, ParticleSystem2D, ParticleSystem3D};
use std::{cell::{Cell, RefCell}, collections::BTreeMap};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

pub(crate) const TITLE: &str = "Particle System 3D";
const CREATE: &str = "CreateParticle3D";
const ADD: &str = "AddParticle3D";
const ADD_INSP: &str = "InspAddParticle3D";
const MENU: &str = "Particle3DComponentMenu";
const TEXTURE: &str = "Particle3DTexture";
const MAX_ALIVE: &str = "Particle3DField_max_particles";
const BLEND: &str = "Particle3DBlend";
const BACKEND: &str = "Particle3DBackend";
const SHAPE: &str = "Particle3DShape";
const SPACE: &str = "Particle3DSpace";
const SHARED_SPACE: &str = "Particle3DSharedSpace";
const SHARED_SPACE_OPTION: &str = "CanvasPick_Particle3DSharedSpace_";
const SHARED_ENABLED: &str = "Particle3DSharedEnabled";
const PREVIEW: &str = "Particle3DPreviewKind";
const PLAY_RESTART: &str = "Particle3DPlayRestart";
const PLAY_STOP: &str = "Particle3DPlayStop";
const FOLDS: [&str; 5] = ["Component", "Main", "Emission", "OverLifetime", "Renderer"];
const BLENDS: [ParticleBlendMode; 2] = [ParticleBlendMode::Alpha, ParticleBlendMode::Additive];
const BACKENDS: [(ParticleSimulationBackend3D, &str); 3] = [
    (ParticleSimulationBackend3D::Auto, "Auto"),
    (ParticleSimulationBackend3D::Cpu, "CPU"),
    (ParticleSimulationBackend3D::Gpu, "GPU"),
];
const SHAPES: [(ParticleShape3D, &str); 3] = [(ParticleShape3D::Point, "Point"), (ParticleShape3D::Sphere { radius: 0.5 }, "Sphere"),
    (ParticleShape3D::Box { half_extents: [0.5; 3] }, "Box")];
const SPACES: [(ParticleSimulationSpace, &str); 2] = [(ParticleSimulationSpace::World, "World"), (ParticleSimulationSpace::Local, "Local")];

fn shape_index(shape: ParticleShape3D) -> usize {
    match shape { ParticleShape3D::Point => 0, ParticleShape3D::Sphere { .. } => 1, ParticleShape3D::Box { .. } => 2 }
}

pub(crate) struct Inspector {
    pub(super) folds: [bool; 5],
    module_folds: [bool; 4],
    module_picker: Option<advanced::EditStamp>,
    shared_picker: Option<advanced::EditStamp>,
    shared_draft: Option<advanced::EditStamp>,
    text: BTreeMap<String, String>,
    scrub: Option<fields::Scrub>,
    curve: Option<Curve>,
    issue: Option<Issue>,
    focus: Option<String>,
    order: RefCell<Vec<(String, UiRect)>>,
    reveal: Cell<bool>,
    curve_reveal: Cell<Option<String>>,
    curve_scroll: Cell<f32>,
    curve_bounds: Cell<UiRect>,
    curve_scroll_max: Cell<f32>,
    pub(crate) texture_diagnostic: Option<(SpriteReference, Option<crate::canvas_preview::SpriteAssetProblem>)>,
    pub(crate) backend_status: String,
}

impl Default for Inspector {
    fn default() -> Self {
        Self { folds: [true, true, true, false, true], module_folds: [false; 4], module_picker: None, shared_picker: None, shared_draft: None, text: BTreeMap::new(), scrub: None, curve: None, issue: None,
            focus: None, order: RefCell::default(), reveal: Cell::default(), curve_reveal: Cell::default(), curve_scroll: Cell::default(), curve_bounds: Cell::default(),
            curve_scroll_max: Cell::default(), texture_diagnostic: None, backend_status: "CPU · idle".into() }
    }
}

impl Inspector {
    pub(crate) fn fold_bits(&self) -> u32 {
        let mut bits = 0u32;
        for (i, flag) in self.folds.into_iter().enumerate() {
            if flag { bits |= 1u32 << i; }
        }
        for (i, flag) in self.module_folds.into_iter().enumerate() {
            if flag { bits |= 1u32 << (i + 5); }
        }
        bits
    }
}

fn settings<'a>(state: &EditorState, app: &'a App) -> Option<&'a ParticleSystem3D> {
    app.world.get::<ParticleSystem3D>(state.inspected_entity()?)
}

fn dual(app: &App, entity: Entity) -> bool {
    app.world.get::<ParticleSystem2D>(entity).is_some() && app.world.get::<ParticleSystem3D>(entity).is_some()
}

fn writable(state: &EditorState, entity: Entity) -> bool {
    crate::inspector_actions::components::edit_lock(state, entity).is_empty()
}

fn playback_allowed(state: &EditorState, app: &App, entity: Entity) -> bool {
    state.is_playing && !state.inspector_locked && !state.multi_selected() && state.selected == Some(entity)
        && !state.locked_entities.contains(&entity.to_bits()) && app.world.contains_resource::<ParticleRuntime3D>()
        && me_vfx::check_particle_playback_3d(&app.world, entity) == ParticlePlaybackResult3D::Queued
}

fn attachment_error(state: &EditorState, app: &App, entity: Option<Entity>) -> Option<&'static str> {
    if state.is_playing { return Some("Locked during Play"); }
    let Some(entity) = entity else { return Some("Select a GameObject"); };
    let reason = crate::inspector_actions::components::blocked(state, app, entity);
    if !reason.is_empty() { return Some(reason); }
    app.world.get::<ParticleSystem3D>(entity).map(|_| "Already added")
}

pub(crate) fn creation_entry(playing: bool) -> MenuEntry {
    item_ex(CREATE, Some(me_ui::icons::lucide::SPARKLES), TITLE,
        if playing { "Locked during Play" } else { "" }, !playing, false)
}

pub(crate) fn add_entry(state: &EditorState, app: &App, entity: Option<Entity>, inspector: bool) -> MenuEntry {
    let reason = attachment_error(state, app, entity).unwrap_or_default();
    item_ex(if inspector { ADD_INSP } else { ADD }, Some(me_ui::icons::lucide::SPARKLES), TITLE, reason, reason.is_empty(), false)
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, value: Option<ParticleSystem3D>, label: &str) -> Result<(), Issue> {
    if !writable(state, entity) || app.world.get::<ParticleSystem3D>(entity) == value.as_ref() { return Ok(()); }
    if let Some(value) = &value { value.validate().map_err(Issue::from)?; }
    let op = SceneOp::SetParticle3D { entity_bits: entity.to_bits(), settings: value.map(Box::new) };
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] })
        .map(|_| ()).ok_or_else(|| Issue::new("component", "could not apply particle transaction"))
}

fn change(state: &mut EditorState, app: &mut App, label: &str, update: impl FnOnce(&mut ParticleSystem3D)) {
    let Some((entity, mut value)) = state.inspected_entity().zip(settings(state, app).cloned()) else { return; };
    update(&mut value);
    state.particle_3d_inspector.issue = commit(state, app, entity, Some(value), label).err();
}

fn shared_settings<'a>(state: &EditorState, app: &'a App) -> Option<Vec<&'a ParticleSystem3D>> {
    let targets = state.inspected_entities();
    if targets.len() < 2 { return None; }
    targets.iter().map(|&entity| app.world.get::<ParticleSystem3D>(entity)).collect()
}

fn change_shared(state: &mut EditorState, app: &mut App, label: &str, update: impl Fn(&mut ParticleSystem3D) -> Result<(), Issue>) -> Result<(), Issue> {
    let mut ops = Vec::new();
    if state.inspected_entities().len() < 2 || !advanced::editable(state, app) { return Ok(()); }
    for &entity in state.inspected_entities() {
        let before = app.world.get::<ParticleSystem3D>(entity).unwrap();
        let mut after = before.clone();
        update(&mut after)?;
        after.validate().map_err(Issue::from)?;
        if after == *before { continue; }
        ops.push(SceneOp::SetParticle3D { entity_bits: entity.to_bits(), settings: Some(Box::new(after)) });
    }
    if ops.is_empty() { return Ok(()); }
    state.commit_tx(app, TransactionBatch { label: label.into(), ops })
        .map(|_| ()).ok_or_else(|| Issue::new("component", "Could not apply particle transaction"))
}

pub(crate) fn discard(state: &mut EditorState) {
    fields::cancel(state);
    let inspector = &mut state.particle_3d_inspector;
    inspector.curve = None;
    inspector.module_picker = None;
    inspector.shared_picker = None;
    inspector.scrub = None;
    inspector.issue = None;
    inspector.focus = None;
    inspector.reveal.set(false);
    inspector.curve_reveal.set(None);
    inspector.curve_scroll.set(0.0);
    if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().is_some_and(|name| name.starts_with("Particle3D")) {
        state.close_menus();
    }
}

pub(crate) fn window_unfocus(state: &mut EditorState) {
    if state.particle_3d_inspector.scrub.take().is_some() { fields::cancel(state); }
    if let Some(curve) = &mut state.particle_3d_inspector.curve { curve.finish_drag(true); }
}

pub(crate) fn inspected_sprite(state: &EditorState, app: &App) -> Option<SpriteReference> {
    settings(state, app).map(sprite_ref).filter(|reference| !reference.is_empty())
}

fn sprite_ref(value: &ParticleSystem3D) -> SpriteReference {
    SpriteReference { guid: value.sprite_guid, path: value.sprite_path.clone(), slice_id: value.sprite_slice_id }
}

pub(crate) fn focused_texture(state: &EditorState) -> Option<&'static str> {
    (state.particle_3d_inspector.focus.as_deref() == Some(TEXTURE)).then_some(TEXTURE)
}

fn texture_name(reference: &SpriteReference) -> String {
    if reference.is_empty() { return "None (White Texture)".into(); }
    let name = crate::canvas_preview::sprite_reference_label(reference.guid, &reference.path);
    if reference.slice_id == 0 { name } else { format!("{name} #{}", reference.slice_id) }
}

pub(crate) fn texture_tip(state: &EditorState, app: &App, id: &str) -> Option<String> {
    if id != TEXTURE { return None; }
    inspected_sprite(state, app).map(|reference| texture_name(&reference))
}

fn choose_texture(value: &str, state: &mut EditorState, app: &mut App) {
    if value == "none" {
        change(state, app, "Clear Particle Texture", |settings| {
            settings.sprite_guid = None;
            settings.sprite_path.clear();
            settings.sprite_slice_id = 0;
        });
        return;
    }
    let (index, slice) = value.split_once('-').unwrap_or((value, "0"));
    let Some((asset, slice)) = index.parse::<usize>().ok().and_then(|index| state.asset_index.get(index)).zip(slice.parse::<u32>().ok()) else { return; };
    let path = asset.path.clone();
    let relative = state.rel_path(&path);
    let valid = crate::canvas_preview::asset_meta(&path).filter(|meta| path.is_file() && meta.importer == me_asset::ImporterKind::Sprite
        && (slice == 0 || meta.sprite.slices.iter().any(|region| region.id == slice)));
    if let Some(meta) = valid {
        change(state, app, "Set Particle Texture", |settings| {
            (settings.sprite_guid, settings.sprite_path, settings.sprite_slice_id) = (Some(meta.guid), relative, slice);
        });
    } else {
        state.particle_3d_inspector.issue = Some(Issue::new("sprite_path", format!("Sprite or region unavailable: {relative} #{slice}")));
    }
}

fn open_picker(state: &mut EditorState, name: &str) {
    state.canvas_picker = Some(name.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

fn preview_name(kind: PreviewKind) -> &'static str {
    match kind { PreviewKind::TwoD => "Particle System 2D", PreviewKind::ThreeD => TITLE }
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    Some(match picker {
        SHARED_SPACE => {
            let values = shared_settings(state, app)?;
            let current = advanced::agreed(&values, |value| value.simulation_space);
            let editable = advanced::editable(state, app) && state.particle_3d_inspector.shared_picker.as_ref().is_some_and(|stamp| stamp.matches(state, false));
            SPACES.iter().enumerate().map(|(index, &(space, label))| {
                item_ex(format!("{SHARED_SPACE_OPTION}{index}"), None, label, "", editable, current == Some(space))
            }).collect()
        }
        MENU => {
            let entity = state.inspected_entity().filter(|&entity| app.world.get::<ParticleSystem3D>(entity).is_some())?;
            let reason = crate::inspector_actions::components::edit_lock(state, entity);
            vec![
                item_ex("Particle3DReset", None, "Reset", reason, reason.is_empty(), false),
                item_ex("Particle3DRemove", None, "Remove Component", reason, reason.is_empty(), false),
            ]
        }
        TEXTURE => crate::inspector_2d_actions::sprite_picker_entries(state, TEXTURE),
        BLEND => {
            let current = settings(state, app)?.blend_mode;
            BLENDS.into_iter().zip(["Alpha", "Additive"]).enumerate().map(|(index, (blend, label))| {
                item_ex(format!("CanvasPick_{BLEND}_{index}"), None, label, "", true, current == blend)
            }).collect()
        }
        BACKEND => {
            let entity = state.inspected_entity()?;
            let current = app.world.get::<ParticleSystem3D>(entity)?.simulation_backend;
            let reason = crate::inspector_actions::components::edit_lock(state, entity);
            BACKENDS.into_iter().enumerate().map(|(index, (backend, label))| {
                item_ex(format!("CanvasPick_{BACKEND}_{index}"), None, label, reason, reason.is_empty(), current == backend)
            }).collect()
        }
        SHAPE | SPACE => {
            let entity = state.inspected_entity()?;
            let value = app.world.get::<ParticleSystem3D>(entity)?;
            let reason = crate::inspector_actions::components::edit_lock(state, entity);
            let entry = |index, label: &str, selected| item_ex(format!("CanvasPick_{picker}_{index}"), None, label, reason, reason.is_empty(), selected);
            if picker == SHAPE {
                SHAPES.iter().enumerate().map(|(index, &(_, label))| entry(index, label, index == shape_index(value.shape))).collect()
            } else {
                SPACES.iter().enumerate().map(|(index, &(space, label))| entry(index, label, space == value.simulation_space)).collect()
            }
        }
        PREVIEW => {
            let entity = state.inspected_entity().filter(|&entity| dual(app, entity))?;
            let current = selected_kind(state, app, entity);
            [PreviewKind::TwoD, PreviewKind::ThreeD].into_iter().enumerate().map(|(index, kind)| {
                item_ex(format!("CanvasPick_{PREVIEW}_{index}"), None, preview_name(kind), "", !state.is_playing, current == Some(kind))
            }).collect()
        }
        _ => return advanced::picker_entries(state, app, picker),
    })
}

pub(crate) fn keep_shared_picker(state: &EditorState, name: &str) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(SHARED_SPACE) && name.starts_with(SHARED_SPACE_OPTION)
}

fn handle_shared(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(index) = name.strip_prefix(SHARED_SPACE_OPTION) {
        if !keep_shared_picker(state, name) { return true; }
        let valid = state.particle_3d_inspector.shared_picker.take().is_some_and(|stamp| stamp.matches(state, false));
        state.close_menus();
        if valid && let Some(&(space, _)) = index.parse::<usize>().ok().and_then(|index| SPACES.get(index)) {
            state.particle_3d_inspector.issue = change_shared(state, app, "Set Particle Simulation Space", |value| { value.simulation_space = space; Ok(()) }).err();
        }
        return true;
    }
    let field = name.strip_prefix(fields::PREFIX).filter(|&field| field == fields::SHARED_RATE);
    if field.is_none() && !matches!(name, SHARED_ENABLED | SHARED_SPACE | "Particle3DFoldShared") { return false; }
    let Some(values) = shared_settings(state, app) else { return true; };
    state.focus_panel = FocusPanel::Inspector;
    state.particle_3d_inspector.focus = Some(name.into());
    if name == "Particle3DFoldShared" { state.particle_3d_inspector.folds[0] ^= true; return true; }
    if !advanced::editable(state, app) { return true; }
    if let Some(field) = field { fields::begin(state, app, field); }
    else if name == SHARED_SPACE {
        state.particle_3d_inspector.shared_picker = Some(advanced::EditStamp::new(state));
        open_picker(state, name);
    } else {
        let enabled = !advanced::agreed(&values, |value| value.enabled).unwrap_or(false);
        state.particle_3d_inspector.issue = change_shared(state, app, "Toggle Particle System 3D", |value| { value.enabled = enabled; Ok(()) }).err();
    }
    true
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if handle_shared(name, state, app) || advanced::handle(name, state, app) { return true; }
    if name == CREATE {
        if !state.is_playing {
            state.create_particle_3d(app);
            state.particle_3d_inspector.folds[0] = true;
        }
        return true;
    }
    if matches!(name, ADD | ADD_INSP) {
        let target = if name == ADD { state.selected.filter(|_| !state.multi_selected()) } else { state.inspected_entity() };
        if let Some(reason) = attachment_error(state, app, target) { state.status_message = reason.into(); }
        else if let Some(entity) = target {
            state.particle_3d_inspector.issue = commit(state, app, entity, Some(ParticleSystem3D::default()), "Add Particle System 3D").err();
            state.particle_3d_inspector.folds[0] = true;
        }
        return true;
    }
    if let Some((picker, value)) = name.strip_prefix("CanvasPick_").and_then(|name| name.rsplit_once('_')) {
        if !matches!(picker, TEXTURE | BLEND | BACKEND | PREVIEW | SHAPE | SPACE) { return false; }
        if state.inspected_entity().is_some_and(|entity| writable(state, entity)) {
            match picker {
                TEXTURE => choose_texture(value, state, app),
                BLEND => if let Some(blend) = value.parse::<usize>().ok().and_then(|index| BLENDS.get(index)) {
                    change(state, app, "Set Particle Blend", |settings| settings.blend_mode = *blend);
                },
                BACKEND => if let Some(&(backend, _)) = value.parse::<usize>().ok().and_then(|index| BACKENDS.get(index)) {
                    change(state, app, "Set Particle Simulation Backend", |settings| settings.simulation_backend = backend);
                },
                SHAPE => if let Ok(index) = value.parse::<usize>() && let Some(&(shape, _)) = SHAPES.get(index) {
                    change(state, app, "Set Particle Shape", |settings| if shape_index(settings.shape) != index { settings.shape = shape; });
                },
                SPACE => if let Some(&(space, _)) = value.parse::<usize>().ok().and_then(|index| SPACES.get(index)) {
                    change(state, app, "Set Particle Simulation Space", |settings| settings.simulation_space = space);
                },
                PREVIEW => if let Some(entity) = state.inspected_entity().filter(|&entity| dual(app, entity))
                    && let Some(kind) = match value { "0" => Some(PreviewKind::TwoD), "1" => Some(PreviewKind::ThreeD), _ => None } {
                        select_kind(state, app, entity, kind);
                },
                _ => {}
            }
        }
        return true;
    }
    let Some(command) = name.strip_prefix("Particle3D") else { return false; };
    let Some(entity) = state.inspected_entity().filter(|&entity| app.world.get::<ParticleSystem3D>(entity).is_some()) else { return true; };
    state.focus_panel = FocusPanel::Inspector;
    state.particle_3d_inspector.focus = Some(name.into());
    if matches!(name, PLAY_RESTART | PLAY_STOP) {
        if playback_allowed(state, app, entity) {
            let command = if name == PLAY_RESTART { ParticlePlayback3D::Restart } else { ParticlePlayback3D::Stop };
            me_vfx::queue_particle_playback_3d(&mut app.world, entity, command);
        }
        return true;
    }
    if let Some(fold) = command.strip_prefix("Fold").and_then(|fold| FOLDS.iter().position(|&group| group == fold)) {
        state.particle_3d_inspector.folds[fold] ^= true;
        return true;
    }
    if command == "RevealTexture" { reveal_renderer_field(state, TEXTURE); return true; }
    if command == "RevealMaxAlive" { reveal_renderer_field(state, MAX_ALIVE); return true; }
    if command == "LocateTexture" { locate_texture(state, app); return true; }
    if !writable(state, entity) { return true; }
    if let Some(field) = name.strip_prefix(fields::PREFIX) { fields::begin(state, app, field); return true; }
    if let Some(index) = command.strip_prefix("DeleteBurst_").and_then(|index| index.parse::<usize>().ok()) {
        change(state, app, "Remove Particle Burst", |value| { if index < value.bursts.len() { value.bursts.remove(index); } });
        return true;
    }
    match name {
        MENU | TEXTURE | BLEND | BACKEND | SHAPE | SPACE => open_picker(state, name),
        PREVIEW if dual(app, entity) => open_picker(state, name),
        _ => match command {
            "Reset" | "Remove" => {
                discard(state);
                let (value, label) = if command == "Reset" {
                    (Some(ParticleSystem3D::default()), "Reset Particle System 3D")
                } else {
                    (None, "Remove Particle System 3D")
                };
                state.particle_3d_inspector.issue = commit(state, app, entity, value, label).err();
            }
            "Enabled" => change(state, app, "Toggle Particle System 3D", |value| value.enabled ^= true),
            "Awake" => change(state, app, "Toggle Play on Awake", |value| value.play_on_awake ^= true),
            "Loop" => change(state, app, "Toggle Particle Loop", |value| value.looping ^= true),
            "AddBurst" => change(state, app, "Add Particle Burst", |value| { if value.bursts.len() < 32 { value.bursts.push(ParticleBurst { time_seconds: 0.0, count: 1 }); } }),
            "ColorCurve" | "SizeCurve" => {
                fields::cancel(state);
                state.particle_3d_inspector.curve = settings(state, app).map(|value| Curve::new_3d(value, command == "ColorCurve"));
                state.particle_3d_inspector.focus = Some(ui::PLOT.into());
                state.particle_3d_inspector.issue = None;
            }
            "CurveCancel" | "CurveClose" => close_curve(state),
            "CurveApply" => apply_curve(state, app),
            "CurveInsert" | "CurveDelete" | "CurvePrevious" | "CurveNext" => {
                fields::finish(state, app, true);
                if fields::current(state).is_none() && let Some(curve) = &mut state.particle_3d_inspector.curve {
                    match command {
                        "CurveInsert" if curve.len() < curve.key_limit() => curve.insert ^= true,
                        "CurveDelete" => curve.delete_key(),
                        "CurvePrevious" | "CurveNext" => curve.step_key(command == "CurveNext"),
                        _ => {}
                    }
                    state.particle_3d_inspector.issue = None;
                }
            }
            _ => {}
        },
    }
    true
}

fn close_curve(state: &mut EditorState) {
    fields::cancel(state);
    let inspector = &mut state.particle_3d_inspector;
    inspector.focus = inspector.curve.take().map(|curve| if curve.color() { "Particle3DColorCurve" } else { "Particle3DSizeCurve" }.into());
    inspector.issue = None;
    inspector.curve_reveal.set(None);
    inspector.curve_scroll.set(0.0);
}

fn apply_curve(state: &mut EditorState, app: &mut App) {
    fields::finish(state, app, true);
    if fields::current(state).is_some() { return; }
    let Some(curve) = state.particle_3d_inspector.curve.clone() else { return; };
    change(state, app, if curve.color() { "Edit Particle Gradient" } else { "Edit Particle Size Curve" }, |value| curve.write_to_3d(value));
    if state.particle_3d_inspector.issue.is_none() { close_curve(state); }
}

fn locate_texture(state: &mut EditorState, app: &App) {
    if let Some(reference) = inspected_sprite(state, app)
        && let Some(source) = crate::canvas_preview::resolve_sprite_source(state, reference.guid, &reference.path)
        && let Some(parent) = source.parent() {
        state.open_folder(parent.to_owned());
        state.selected_asset = Some(source);
        state.project_sprite_slice = reference.slice_id;
        state.focus_panel = FocusPanel::Project;
    } else if state.inspected_entity().is_some_and(|entity| writable(state, entity)) {
        open_picker(state, TEXTURE);
    }
}

fn reveal_renderer_field(state: &mut EditorState, field: &str) {
    let inspector = &mut state.particle_3d_inspector;
    inspector.folds[0] = true;
    inspector.folds[4] = true;
    inspector.focus = Some(field.into());
    inspector.reveal.set(true);
}

pub(crate) use fields::{finish, keep_text_focus};
pub(crate) use ui::{attach, build, build_shared, register_focus, reveal, scroll};

pub(crate) fn captured_button(button: MouseButton, event: ElementState, tree: &UiTree, cursor: [f32; 2], state: &mut EditorState, app: &mut App) -> bool {
    if event == ElementState::Released && button == MouseButton::Left && fields::release(state, app) { return true; }
    if state.particle_3d_inspector.curve.is_some() {
        if event == ElementState::Released && button == MouseButton::Left {
            if let Some(curve) = &mut state.particle_3d_inspector.curve { curve.finish_drag(false); }
            return true;
        }
        if event != ElementState::Pressed || button != MouseButton::Left { return true; }
        let hit = crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]);
        if hit == ui::PLOT {
            fields::finish(state, app, true);
            if fields::current(state).is_none()
                && let Some((curve, rect)) = state.particle_3d_inspector.curve.as_mut().zip(crate::workspace::find_rect(tree, ui::PLOT)) {
                state.particle_3d_inspector.focus = Some(ui::PLOT.into());
                state.particle_3d_inspector.issue = curve.press(rect, cursor).err();
            }
        } else if hit.starts_with("Particle3DCurve") || hit.starts_with("Particle3DField_key.") {
            handle(&hit, state, app);
        }
        return true;
    }
    false
}

pub(crate) fn pointer_button(button: MouseButton, event: ElementState, tree: &UiTree, cursor: [f32; 2], state: &mut EditorState, app: &mut App) -> bool {
    if event == ElementState::Pressed && button == MouseButton::Left && state.open_menu == OpenMenu::None {
        let hit = crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]);
        if ["EntityRow_", "HierRow_", "ProjItem_", "ProjDir_", "AssetRow_"].iter().any(|prefix| hit.starts_with(prefix))
            || matches!(hit.as_str(), "scene_view" | "HierSceneRoot" | "PlayButton" | "StopButton" | "StepButton" | "InspLockBtn") { discard(state); }
        if hit.strip_prefix(fields::PREFIX).is_some_and(|field| fields::press(state, app, field, cursor[0])) { return true; }
        if !hit.starts_with("Particle3D") { state.particle_3d_inspector.focus = None; }
    }
    false
}

pub(crate) fn pointer_move(cursor: [f32; 2], state: &mut EditorState) -> bool {
    if let Some(curve) = state.particle_3d_inspector.curve.as_mut().filter(|curve| curve.dragging()) {
        curve.move_pointer(cursor);
        return true;
    }
    fields::move_scrub(state, cursor[0])
}

pub(crate) fn curve_changed(state: &EditorState) -> bool {
    let Some(curve) = &state.particle_3d_inspector.curve else { return false; };
    curve.changed(state, fields::display)
}

pub(crate) fn finish_curve_drag(state: &mut EditorState) {
    if let Some(curve) = &mut state.particle_3d_inspector.curve { curve.finish_drag(false); }
}

pub(crate) fn curve_open(state: &EditorState) -> bool {
    state.particle_3d_inspector.curve.is_some()
}

pub(crate) fn key(key: KeyCode, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if ctrl && matches!(key, KeyCode::KeyZ | KeyCode::KeyY) && fields::current(state).is_some() { discard(state); }
    if ctrl || alt || state.open_menu != OpenMenu::None { return false; }
    let popup = state.particle_3d_inspector.curve.is_some();
    let field = fields::current(state).is_some();
    if key == KeyCode::Escape {
        if let Some(curve) = state.particle_3d_inspector.curve.as_mut().filter(|curve| curve.dragging()) { curve.finish_drag(true); return true; }
        if popup { close_curve(state); return true; }
        if field || state.particle_3d_inspector.scrub.take().is_some() {
            state.particle_3d_inspector.scrub = None;
            fields::cancel(state);
            state.particle_3d_inspector.issue = None;
            return true;
        }
    }
    if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter) && field { fields::finish(state, app, true); return true; }
    if state.focus_panel != FocusPanel::Inspector && !popup { return false; }
    let Some(current) = state.particle_3d_inspector.focus.clone() else { return false; };
    if key == KeyCode::Tab {
        let order = state.particle_3d_inspector.order.borrow();
        let next = order.iter().position(|(id, _)| *id == current).and_then(|index| {
            let next = if shift { index.checked_sub(1).or_else(|| popup.then_some(order.len() - 1)) }
                else if index + 1 < order.len() { Some(index + 1) } else { popup.then_some(0) };
            next.map(|index| order[index].0.clone())
        });
        drop(order);
        let Some(next) = next else {
            fields::finish(state, app, false);
            state.particle_3d_inspector.focus = None;
            return popup;
        };
        if !fields::keep_text_focus(state, &next) {
            fields::finish(state, app, popup);
            if popup && fields::current(state).is_some() { return true; }
        }
        state.particle_3d_inspector.focus = Some(next.clone());
        if let Some(field) = next.strip_prefix(fields::PREFIX) { fields::begin(state, app, field); }
        if popup { state.particle_3d_inspector.curve_reveal.set(Some(next)); }
        else { state.particle_3d_inspector.reveal.set(true); }
        return true;
    }
    if matches!(key, KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter) && !field {
        if current != ui::PLOT { handle(&current, state, app); }
        return true;
    }
    false
}
