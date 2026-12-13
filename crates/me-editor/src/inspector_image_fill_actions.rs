//! Typed UiImage Inspector actions and one-transaction Fill Amount drag.

use crate::canvas_ops::edit_components;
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

fn options(picker: &str, state: &EditorState, image: &UiImage) -> Option<&'static [&'static str]> {
    match picker {
        DRAW_MODE => Some(DRAW_NAMES),
        METHOD if image.draw_mode == SpriteDrawMode::Filled => Some(METHOD_NAMES),
        ORIGIN if image.draw_mode == SpriteDrawMode::Filled => Some(origin_names(image.fill.method)),
        alpha::PICK if alpha::lock_reason(state, image).is_none() => Some(&alpha::SHAPES),
        _ => None,
    }
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    if !is_picker(picker) { return None; }
    let values = state.inspected_entity().and_then(|entity| editable(state, app, entity)).and_then(|image| options(picker, state, image)).unwrap_or_default();
    Some(values.iter().enumerate().map(|(i, label)| item(format!("CanvasPick_{picker}_{i}"), None, *label, "")).collect())
}

pub(crate) fn handle(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if crate::inspector_image_fill::native_size::command(id, state, app, entity) { return true; }
    if slicing::command(id, state, app, entity) { return true; }
    if id == NUMBER { begin_draft(state, app, entity); return true; }
    if matches!(id, alpha::FIELD | alpha::NUMBER) { input::begin_field(state, app, entity, alpha::FIELD); return true; }
    let picker = id.strip_prefix("CanvasPick_").and_then(|item| item.rsplit_once('_')).filter(|(picker, _)| is_picker(picker));
    if !is_picker(id) && picker.is_none() && id != CLOCKWISE && id != SLIDER { return false; }
    if id == SLIDER { return true; }
    let Some(mut image) = editable(state, app, entity).cloned() else { return true; };
    if is_picker(id) {
        if options(id, state, &image).is_some() {
            if id == alpha::PICK { alpha::focus(state, app, entity, alpha::PICK); }
            state.canvas_picker = Some(id.to_owned());
            state.canvas_controls.image_fill.menu_index = (id == alpha::PICK).then_some(usize::from(image.alpha_hit_threshold.is_some()));
            state.canvas_picker_page = 0;
            state.open_menu = OpenMenu::CanvasPicker;
        }
        return true;
    }
    if let Some((picker, value)) = picker {
        let Some(index) = value.parse::<usize>().ok().filter(|&i| options(picker, state, &image).is_some_and(|values| i < values.len())) else { return true; };
        state.canvas_controls.focus = Some(picker.to_owned());
        match picker {
            DRAW_MODE => image.draw_mode = MODES[index],
            METHOD => image.fill.method = METHODS[index],
            alpha::PICK => {
                alpha::focus(state, app, entity, alpha::PICK);
                alpha::write(state, app, entity, if index == 0 { None } else { image.alpha_hit_threshold.or(Some(alpha::DEFAULT_THRESHOLD)) });
                return true;
            }
            _ => image.fill.origin = index as u8,
        }
    } else if image.draw_mode == SpriteDrawMode::Filled && radial(image.fill.method) {
        image.fill.clockwise = !image.fill.clockwise;
    }
    write(state, app, entity, image);
    true
}

fn editable<'a>(state: &EditorState, app: &'a App, entity: Entity) -> Option<&'a UiImage> {
    if crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return None; }
    app.world.get::<UiImage>(entity)
}

fn filled<'a>(state: &EditorState, app: &'a App, entity: Entity) -> Option<&'a UiImage> {
    editable(state, app, entity).filter(|image| image.draw_mode == SpriteDrawMode::Filled)
}

fn write(state: &mut EditorState, app: &mut App, entity: Entity, image: UiImage) {
    let image = image.normalized();
    if app.world.get::<UiImage>(entity).is_none_or(|before| before == &image) { return; }
    if state.is_playing { *app.world.get_mut::<UiImage>(entity).unwrap() = image; }
    else { edit_components(state, app, entity, EDIT_LABEL, [Edit::Image(Some(image))]); }
}

fn edit_amount(state: &EditorState, app: &App, entity: Entity) -> Option<f32> {
    let image = filled(state, app, entity)?;
    if timeline::recording_slot(state, &app.world, entity).is_some() {
        return Some(timeline::image_fill_amount(state, app, entity).unwrap_or(image.fill.amount));
    }
    Some(image.fill.amount)
}

fn set_amount(state: &mut EditorState, app: &mut App, entity: Entity, amount: f32) {
    if let Some(mut image) = filled(state, app, entity).cloned() {
        if timeline::recording_slot(state, &app.world, entity).is_some() {
            if edit_amount(state, app, entity) != Some(amount) {
                timeline::auto_record(state, &app.world, entity, [(TrackProperty2D::ImageFillAmount, TrackValue2D::ImageFillAmount(amount))]);
            }
            return;
        }
        image.fill.amount = amount;
        write(state, app, entity, image);
    }
}

#[derive(Default)]
pub(crate) struct FillUi {
    drag: RefCell<Option<FillDrag>>,
    pub(super) cursor: usize,
    pub(super) show_error: bool,
    pub(super) menu_index: Option<usize>,
    threshold_owner: Option<Entity>,
    slicing_draft: Option<slicing::Draft>,
}

struct FillDrag {
    entity: Entity,
    selected: Option<Entity>,
    before: UiImage,
    rect: UiRect,
    playing: bool,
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
        state.selected == self.selected && state.inspected_entity() == Some(self.entity) && state.is_playing == self.playing
            && recording_address(state, app, self.entity) == self.recording.as_ref().map(|r| (r.owner, r.guid, r.slot, r.tick))
            && !crate::inspector_2d_actions::object_locked(state, &app.world, self.entity)
    }

    fn amount(&self, x: f32, shift: bool) -> f32 {
        let raw = ((x - self.rect.x - 6.0) / (self.rect.width - 12.0)).clamp(0.0, 1.0);
        normalize_fill_amount(if shift { (raw * 20.0).round() / 20.0 } else { raw })
    }

    fn restore(&self, app: &mut App) -> bool {
        let Some(mut live) = app.world.get_mut::<UiImage>(self.entity) else { return false; };
        if self.recording.is_none() && *live != self.before { *live = self.before.clone(); }
        true
    }
}

pub(crate) fn begin_drag(state: &EditorState, app: &App, rect: UiRect) -> bool {
    let Some(entity) = state.inspected_entity() else { return false; };
    let Some(before) = filled(state, app, entity).cloned() else { return false; };
    let mut slot = state.canvas_controls.image_fill.drag.borrow_mut();
    if slot.is_some() || !rect.x.is_finite() || !rect.width.is_finite() || rect.width <= 12.0 { return false; }
    let recording = recording_address(state, app, entity).and_then(|(owner, guid, slot, tick)| {
        Some(RecordingDrag { owner, guid, slot, tick, clip: state.anim2d.documents.get(&guid)?.value.clone() })
    });
    *slot = Some(FillDrag { entity, selected: state.selected, before, rect, playing: state.is_playing, recording });
    true
}

pub(crate) fn update_drag(state: &EditorState, app: &mut App, x: f32, shift: bool) {
    cancel_if_stale(state, app);
    let mut slot = state.canvas_controls.image_fill.drag.borrow_mut();
    let Some(drag) = slot.as_mut().filter(|_| x.is_finite()) else { return; };
    let amount = drag.amount(x, shift);
    if let Some(recording) = &mut drag.recording {
        timeline::record_value(&mut recording.clip, recording.slot, recording.tick, TrackProperty2D::ImageFillAmount, TrackValue2D::ImageFillAmount(amount));
        return;
    }
    if let Some(mut image) = app.world.get_mut::<UiImage>(drag.entity) && image.fill.amount.to_bits() != amount.to_bits() { image.fill.amount = amount; }
}

pub(crate) fn finish_drag(state: &mut EditorState, app: &mut App, x: f32, shift: bool, commit: bool) {
    let Some(drag) = state.canvas_controls.image_fill.drag.borrow_mut().take() else { return; };
    if drag.restore(app) && commit && x.is_finite() && drag.current(state, app) {
        set_amount(state, app, drag.entity, drag.amount(x, shift));
    }
}

pub(crate) fn recording_drag_active(state: &EditorState) -> bool {
    state.canvas_controls.image_fill.drag.borrow().as_ref().is_some_and(|drag| drag.recording.is_some())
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
    if state.canvas_controls.image_fill.drag.borrow().as_ref().is_some_and(|drag| !drag.current(state, app) || filled(state, app, drag.entity).is_none()) {
        cancel_drag(state, app);
    }
}
