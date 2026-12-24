//! Typed UiImage Inspector actions and one-transaction Fill Amount drag.

use crate::canvas_ops::edit_components;
use crate::inspector_2d::selection;
use crate::inspector_actions::{fields::edit_selection, header::common, multi_components::Value, transforms::MIXED};
use crate::timeline_2d_actions as timeline;
use me_anim::anim2d::{AnimationClip2D, TrackProperty2D, TrackValue2D};
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_base::{ImageFillMethod, SpriteDrawMode, normalize_fill_amount};
use me_ecs::Entity;
use me_scene::{CanvasComponentEdit as Edit, UiImage};
use me_ui::UiRect;
use std::cell::RefCell;

mod input;
pub(crate) mod alpha;
pub(crate) mod slicing;
pub(crate) use input::{begin_draft, draft_active, draft_cursor, draft_value, finish_draft, insert_text, key};

pub(crate) const DRAW_MODE: &str = "UiImgDrawModePickBtn";
pub(crate) const METHOD: &str = "UiImgFillMethodPickBtn";
pub(crate) const ORIGIN: &str = "UiImgFillOriginPickBtn";
pub(crate) const AMOUNT: &str = "UiImgFillAmount";
pub(crate) const NUMBER: &str = "CanvasEdit_UiImgFillAmount";
pub(crate) const SLIDER: &str = "UiImgFillAmountSlider";
pub(crate) const CLOCKWISE: &str = "UiImgFillClockwiseToggle";
pub(crate) const EDIT_LABEL: &str = "Edit UI Image Fill";

const DRAW_NAMES: &[&str] = &["Simple", "Sliced", "Tiled", "Filled"];
const MODES: [SpriteDrawMode; 4] = [SpriteDrawMode::Simple, SpriteDrawMode::Sliced, SpriteDrawMode::Tiled, SpriteDrawMode::Filled];
pub(crate) const METHOD_NAMES: &[&str] = &["Horizontal", "Vertical", "Radial 90", "Radial 180", "Radial 360"];
const METHODS: [ImageFillMethod; 5] = [ImageFillMethod::Horizontal, ImageFillMethod::Vertical, ImageFillMethod::Radial90, ImageFillMethod::Radial180, ImageFillMethod::Radial360];

pub(crate) fn origin_names(method: ImageFillMethod) -> &'static [&'static str] {
    if method == ImageFillMethod::Radial90 { &["Bottom Left", "Top Left", "Top Right", "Bottom Right"] } else { method.origin_labels() }
}

pub(crate) fn radial(method: ImageFillMethod) -> bool { method.origin_count() == 4 }

pub(crate) fn is_control(id: &str) -> bool {
    matches!(id, "UiImgSpritePickBtn" | "UiImgPingAssetBtn" | DRAW_MODE | METHOD | ORIGIN | SLIDER | CLOCKWISE
        | "OpenColor_UiImage" | "UiImgPreserveAspectToggle" | "UiImgRaycastToggle" | "UiImgClipToggle" | alpha::PICK | alpha::FIELD | slicing::CENTER)
}

pub(crate) fn is_picker(id: &str) -> bool { matches!(id, DRAW_MODE | METHOD | ORIGIN | alpha::PICK) }

pub(crate) fn available(state: &EditorState, app: &App, id: &str) -> bool {
    let targets = state.inspected_entities();
    let Some(first) = state.active_inspected_entity().and_then(|e| app.world.get::<UiImage>(e)) else { return false; };
    if targets.is_empty() || targets.len() > 1 && (state.is_playing || state.is_paused) { return false; }
    if matches!(id, AMOUNT | SLIDER) {
        let properties = [TrackProperty2D::ImageFillAmount];
        if targets.len() > 1 {
            if selection::animated(state, app, &properties) { return false; }
        } else if let Some(entity) = state.inspected_entity() {
            if selection::recording(state, app, entity) {
                let Some(preview) = state.anim2d.preview else { return false; };
                if state.anim2d.read_only || !state.anim2d.documents.contains_key(&preview.guid)
                    || app.world.get::<me_scene::animation_2d::AnimationPlayer2D>(preview.owner).is_none_or(|p| !p.enabled)
                    || !EditorState::is_entity_active(app, preview.owner) || !EditorState::is_entity_active(app, entity)
                    || crate::canvas_ops::canvas_ancestor(&app.world, entity).is_none() { return false; }
            } else if timeline::driven(state, &app.world, entity, &properties) { return false; }
        }
    }
    targets.iter().all(|&e| {
        if crate::inspector_2d_actions::object_locked(state, &app.world, e) { return false; }
        let Some(image) = app.world.get::<UiImage>(e) else { return false; };
        match id {
            DRAW_MODE => targets.len() > 1 || !image.has_render_texture(),
            alpha::PICK | alpha::FIELD => alpha::lock_reason(state, image).is_none() && (id != alpha::FIELD || image.alpha_hit_threshold.is_some()),
            _ if image.has_render_texture() || image.draw_mode != SpriteDrawMode::Filled => false,
            ORIGIN => image.fill.method == first.fill.method,
            CLOCKWISE => radial(image.fill.method),
            METHOD | AMOUNT | SLIDER => true,
            _ => false,
        }
    })
}

fn options(picker: &str, state: &EditorState, app: &App) -> Option<&'static [&'static str]> {
    if !available(state, app, picker) { return None; }
    match picker {
        DRAW_MODE => Some(DRAW_NAMES),
        METHOD => Some(METHOD_NAMES),
        ORIGIN => Some(origin_names(app.world.get::<UiImage>(state.active_inspected_entity()?)?.fill.method)),
        alpha::PICK => Some(&alpha::SHAPES),
        _ => None,
    }
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    if !is_picker(picker) { return None; }
    let values = options(picker, state, app).unwrap_or_default();
    Some(values.iter().enumerate().map(|(i, label)| item(format!("CanvasPick_{picker}_{i}"), None, *label, "")).collect())
}

pub(crate) fn handle(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if id == crate::inspector_image_fill::native_size::BUTTON {
        return state.inspected_entities().len() > 1 || crate::inspector_image_fill::native_size::command(id, state, app, entity);
    }
    if slicing::command(id, state, app, entity) { return true; }
    if id == NUMBER { begin_draft(state, app, entity); return true; }
    if matches!(id, alpha::FIELD | alpha::NUMBER) { input::begin_field(state, app, entity, alpha::FIELD); return true; }
    if id == SLIDER { return true; }
    if is_picker(id) {
        if options(id, state, app).is_some() {
            if id == alpha::PICK { alpha::focus(state, app, entity, alpha::PICK); }
            state.canvas_picker = Some(id.to_owned());
            state.canvas_controls.image_fill.menu_index = if id == alpha::PICK {
                common(state, app, |a, e| usize::from(a.world.get::<UiImage>(e).unwrap().alpha_hit_threshold.is_some()))
            } else { None };
            state.canvas_picker_page = 0;
            state.open_menu = OpenMenu::CanvasPicker;
        }
        return true;
    }
    if id == CLOCKWISE {
        if available(state, app, id) {
            let on = state.inspected_entities().iter().any(|&e| !app.world.get::<UiImage>(e).unwrap().fill.clockwise);
            edit_images(state, app, EDIT_LABEL, |i| i.fill.clockwise = on);
        }
        return true;
    }
    let Some((picker, value)) = id.strip_prefix("CanvasPick_").and_then(|item| item.rsplit_once('_')).filter(|(picker, _)| is_picker(picker)) else { return false; };
    let Some(index) = value.parse::<usize>().ok().filter(|&i| options(picker, state, app).is_some_and(|values| i < values.len())) else { return true; };
    state.canvas_controls.focus = Some(picker.to_owned());
    if picker == alpha::PICK {
        alpha::focus(state, app, entity, alpha::PICK);
        edit_images(state, app, "Edit UI Image Hit Shape", |i| {
            i.alpha_hit_threshold = if index == 0 { None } else { i.alpha_hit_threshold.or(Some(alpha::DEFAULT_THRESHOLD)) };
        });
    } else {
        edit_images(state, app, EDIT_LABEL, |i| match picker {
            DRAW_MODE => i.draw_mode = MODES[index],
            METHOD => { i.fill.method = METHODS[index]; i.fill = i.fill.normalized(); }
            _ => i.fill.origin = index as u8,
        });
    }
    true
}

fn editable<'a>(state: &EditorState, app: &'a App, entity: Entity) -> Option<&'a UiImage> {
    if crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return None; }
    app.world.get::<UiImage>(entity)
}

fn edit_images(state: &mut EditorState, app: &mut App, label: &str, change: impl Fn(&mut UiImage)) {
    if state.inspected_entities().len() > 1 {
        return edit_selection(state, app, crate::state::CompKind::UiImage, |v| if let Value::Image(image) = v { change(image); });
    }
    let Some(entity) = state.inspected_entity() else { return; };
    let Some(before) = app.world.get::<UiImage>(entity) else { return; };
    let mut image = before.clone();
    change(&mut image);
    if image == *before { return; }
    if state.is_playing { *app.world.get_mut::<UiImage>(entity).unwrap() = image; }
    else { edit_components(state, app, entity, label, [Edit::Image(Some(image))]); }
}

fn change_amount(state: &mut EditorState, app: &mut App, change: impl Fn(f32) -> f32) {
    if !available(state, app, AMOUNT) { return; }
    if let [entity] = state.inspected_entities() && selection::recording(state, app, *entity) {
        let entity = *entity;
        let old = timeline::image_fill_amount(state, app, entity).unwrap_or_else(|| app.world.get::<UiImage>(entity).unwrap().fill.amount);
        let amount = normalize_fill_amount(change(old));
        if old != amount { timeline::auto_record(state, &app.world, entity, [(TrackProperty2D::ImageFillAmount, TrackValue2D::ImageFillAmount(amount))]); }
        return;
    }
    edit_images(state, app, EDIT_LABEL, |i| i.fill.amount = normalize_fill_amount(change(i.fill.amount)));
}

#[derive(Default)]
pub(crate) struct FillUi {
    drag: RefCell<Option<FillDrag>>,
    pub(super) cursor: usize,
    pub(super) show_error: bool,
    pub(super) menu_index: Option<usize>,
    threshold_owner: Option<Entity>,
    slicing_draft: Option<slicing::Draft>,
    draft: Option<Targets>,
}

struct Targets {
    entities: Vec<Entity>,
    playing: bool,
    recording: Option<timeline::PreviewSession2D>,
}

impl Targets {
    fn new(state: &EditorState, app: &App, field: &str) -> Self {
        let recording = field == AMOUNT && state.inspected_entity().is_some_and(|e| selection::recording(state, app, e));
        Self { entities: state.inspected_entities().to_vec(), playing: state.is_playing, recording: state.anim2d.preview.filter(|_| recording) }
    }

    fn current(&self, state: &EditorState, app: &App, field: &str) -> bool {
        if self.entities != state.inspected_entities() || self.playing != state.is_playing || !available(state, app, field) { return false; }
        let recording = field == AMOUNT && selection::recording(state, app, self.entities[0]);
        self.recording == state.anim2d.preview.filter(|_| recording)
    }
}

struct FillDrag {
    targets: Targets,
    before: Vec<f32>,
    preview: Option<f32>,
    rect: UiRect,
    recording: Option<RecordingDrag>,
}

struct RecordingDrag {
    owner: Entity,
    guid: me_base::AssetGuid,
    slot: u32,
    tick: u32,
    clip: AnimationClip2D,
}

fn recording_address(state: &EditorState, app: &App, entity: Entity) -> Option<(Entity, me_base::AssetGuid, u32, u32)> {
    let (preview, slot) = timeline::recording_slot(state, &app.world, entity)?;
    Some((preview.owner, preview.guid, slot, preview.tick))
}

pub(crate) fn recording_clip<'a>(state: &'a EditorState, app: &App) -> Option<std::cell::Ref<'a, AnimationClip2D>> {
    std::cell::Ref::filter_map(state.canvas_controls.image_fill.drag.borrow(), |drag| {
        let drag = drag.as_ref()?;
        drag.current(state, app).then_some(&drag.recording.as_ref()?.clip)
    }).ok()
}

impl FillDrag {
    fn current(&self, state: &EditorState, app: &App) -> bool {
        self.targets.current(state, app, AMOUNT)
            && self.recording.as_ref().is_none_or(|r| {
                self.targets.entities.len() == 1
                    && recording_address(state, app, self.targets.entities[0]) == Some((r.owner, r.guid, r.slot, r.tick))
            })
    }
    fn amount(&self, x: f32, shift: bool) -> f32 {
        let raw = ((x - self.rect.x - 6.0) / (self.rect.width - 12.0)).clamp(0.0, 1.0);
        normalize_fill_amount(if shift { (raw * 20.0).round() / 20.0 } else { raw })
    }

    fn restore(&self, app: &mut App) {
        if self.recording.is_some() || self.targets.recording.is_some() { return; }
        for (&entity, &amount) in self.targets.entities.iter().zip(&self.before) {
            if let Some(mut image) = app.world.get_mut::<UiImage>(entity) && image.fill.amount != amount { image.fill.amount = amount; }
        }
    }
}

pub(crate) fn begin_drag(state: &EditorState, app: &App, rect: UiRect) -> bool {
    if !available(state, app, AMOUNT) || !rect.x.is_finite() || !rect.width.is_finite() || rect.width <= 12.0 { return false; }
    let mut slot = state.canvas_controls.image_fill.drag.borrow_mut();
    if slot.is_some() { return false; }
    let targets = Targets::new(state, app, AMOUNT);
    let before = targets.entities.iter().map(|&e| app.world.get::<UiImage>(e).unwrap().fill.amount).collect();
    let recording = (targets.entities.len() == 1).then(|| {
        recording_address(state, app, targets.entities[0]).and_then(|(owner, guid, slot, tick)| {
            Some(RecordingDrag { owner, guid, slot, tick, clip: state.anim2d.documents.get(&guid)?.value.clone() })
        })
    }).flatten();
    *slot = Some(FillDrag { targets, before, preview: None, rect, recording });
    true
}

pub(crate) fn update_drag(state: &EditorState, app: &mut App, x: f32, shift: bool) {
    cancel_if_stale(state, app);
    let mut slot = state.canvas_controls.image_fill.drag.borrow_mut();
    let Some(drag) = slot.as_mut().filter(|_| x.is_finite()) else { return; };
    let amount = drag.amount(x, shift);
    if let Some(recording) = &mut drag.recording {
        drag.preview = Some(amount);
        timeline::record_value(&mut recording.clip, recording.slot, recording.tick, TrackProperty2D::ImageFillAmount, TrackValue2D::ImageFillAmount(amount));
        return;
    }
    if drag.targets.recording.is_some() { drag.preview = Some(amount); return; }
    for &entity in &drag.targets.entities {
        if let Some(mut image) = app.world.get_mut::<UiImage>(entity) && image.fill.amount != amount { image.fill.amount = amount; }
    }
}

pub(crate) fn recording_preview(state: &EditorState, app: &App) -> Option<(Entity, f32)> {
    let slot = state.canvas_controls.image_fill.drag.borrow();
    let drag = slot.as_ref()?;
    let amount = drag.preview?;
    drag.current(state, app).then_some((drag.targets.entities[0], amount))
}

pub(crate) fn finish_drag(state: &mut EditorState, app: &mut App, x: f32, shift: bool, commit: bool) {
    let Some(drag) = state.canvas_controls.image_fill.drag.borrow_mut().take() else { return; };
    drag.restore(app);
    if commit && x.is_finite() && drag.current(state, app) {
        change_amount(state, app, |_| drag.amount(x, shift));
    }
}

pub(crate) fn recording_drag_active(state: &EditorState) -> bool {
    state.canvas_controls.image_fill.drag.borrow().as_ref().is_some_and(|drag| drag.recording.is_some() || drag.targets.recording.is_some())
}

pub(crate) fn drag_active(state: &EditorState) -> bool { state.canvas_controls.image_fill.drag.borrow().is_some() }

/// Build and apply the value edit once the shared Prefab layer resolves the source.
#[allow(dead_code)] // Inspector source discovery is provided by task_d56b1fda.
pub(crate) fn revert_from_source(state: &mut EditorState, app: &mut App, entity: Entity, source: Option<&UiImage>, revert: me_scene::prefab_image_fill::PrefabImageRevert) -> bool {
    if state.is_playing || crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return false; }
    let Some(edit) = me_scene::prefab_image_fill::revert_prefab_image(source, app.world.get::<UiImage>(entity), revert) else { return false; };
    edit_components(state, app, entity, "Revert UI Image to Prefab", [edit]);
    true
}

pub(crate) fn cancel_drag(state: &EditorState, app: &mut App) -> bool {
    let Some(drag) = state.canvas_controls.image_fill.drag.borrow_mut().take() else { return false; };
    drag.restore(app);
    true
}

pub(crate) fn cancel_if_stale(state: &EditorState, app: &mut App) {
    if state.canvas_controls.image_fill.drag.borrow().as_ref().is_some_and(|drag| !drag.current(state, app)) {
        cancel_drag(state, app);
    }
}
