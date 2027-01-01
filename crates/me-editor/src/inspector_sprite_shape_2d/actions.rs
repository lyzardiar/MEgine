use super::{CLOSED, COLLIDER_SYNC, EDIT, END_CAP, FOLD, LAYER, LIGHT, MENU, POINT, REBUILD_COLLIDER, UV_MODE, fields, sprites};
use crate::{controls::scene_2d_gizmo_input::sprite_shape_gizmo as gizmo, menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel, OpenMenu}};
use me_app::App;
use me_base::{Vec2, Vec3, spline_shape_2d::{SplineControlPoint2D, SplineEndCapMode2D, SplineShapeError, SplineTangentMode}};
use me_ecs::{Entity, LocalTransform};
use me_render::{EdgeUvMode, LightMode2D, SpriteShape2D, SpriteShapeColliderSync};
use me_scene::transaction::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;
use std::cell::Cell;

pub(crate) use gizmo::{diagnose, selected_point};

pub(crate) const CREATE: &str = "CreateSpriteShapeBtn";
pub(super) const ADD: &str = "Add2D_SpriteShape2D";
pub(super) const MODES: [(&str, SplineTangentMode, &str); 3] = [
    ("Seg_ShapeMode_Linear", SplineTangentMode::Linear, "Linear"),
    ("Seg_ShapeMode_Cont", SplineTangentMode::Continuous, "Continuous"),
    ("Seg_ShapeMode_Broken", SplineTangentMode::Broken, "Broken"),
];

#[derive(Default)]
pub(crate) struct UiState {
    pub(super) draft: Option<(Entity, Option<usize>)>,
    pub(super) slider: Option<fields::Slider>,
    pub(super) drop: Cell<Option<(sprites::Slot, bool)>>,
    pub(super) picker: Option<Entity>,
    pub(super) query: String,
    pub(super) choices: Vec<crate::inspector_inline_sprite_assets::SpriteChoice>,
    clipboard: Option<SpriteShape2D>,
}

pub(crate) fn editable(state: &EditorState, owner: Entity) -> bool {
    !state.is_playing && !state.is_paused && !state.locked_entities.contains(&owner.to_bits())
}

fn add_reason(state: &EditorState, app: &App, target: Option<Entity>) -> Option<&'static str> {
    if state.is_playing || state.is_paused { return Some("Read-only while playing"); }
    let Some(owner) = target.filter(|e| app.world.get_entity(*e).is_ok()) else { return Some("Select a GameObject"); };
    if !editable(state, owner) { return Some("GameObject is locked"); }
    if app.world.get::<SpriteShape2D>(owner).is_some() { return Some("Already added"); }
    if app.world.get::<me_scene::RectTransform>(owner).is_some() || app.world.get::<me_scene::UiCanvas>(owner).is_some() { return Some("UI RectTransform uses Canvas"); }
    None
}

pub(crate) fn add_entry(state: &EditorState, app: &App, owner: Option<Entity>, enabled: bool) -> MenuEntry {
    let reason = add_reason(state, app, owner);
    item_ex(ADD, Some(ic::SHAPES), "Sprite Shape 2D", reason.unwrap_or_default(), enabled && reason.is_none(), false)
}

pub(crate) fn create_entry(playing: bool) -> MenuEntry {
    item_ex(CREATE, Some(ic::SHAPES), "Sprite Shape", if playing { "Read-only while playing" } else { "" }, !playing, false)
}

pub(super) fn is_editing(state: &EditorState, owner: Entity) -> bool {
    editable(state, owner) && gizmo::is_editing(state, owner) && state.scene_is_2d && state.show_gizmos
}

fn select(state: &mut EditorState, app: &App, owner: Entity, index: usize) {
    gizmo::select(state, app, owner, Some(index));
}

fn open(state: &mut EditorState, app: &App, owner: Entity) {
    state.canvas_fields_folded.remove(FOLD);
    select(state, app, owner, 0);
}

fn transact(state: &mut EditorState, app: &mut App, label: &str, op: SceneOp) -> Option<Vec<Entity>> {
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] })
}

fn create(state: &mut EditorState, app: &mut App) {
    if state.is_playing || state.is_paused { return; }
    let at = state.scene_ctx_point_2d.take().or_else(|| state.scene_is_2d.then_some(state.cam_target)).unwrap_or(Vec3::ZERO);
    let local = LocalTransform { translation: [at.x, at.y, 0.0], ..Default::default() };
    let op = SceneOp::SpawnSpriteShape2D { local, sibling_index: crate::canvas_ops::next_sibling(&app.world, None) };
    if let Some(owner) = transact(state, app, "Create Sprite Shape", op).and_then(|entities| entities.first().copied()) {
        state.select_entity(Some(owner), app);
        state.scene_is_2d = true;
        state.show_gizmos = true;
        open(state, app, owner);
    }
}

pub(super) use gizmo::{can_revert, can_untangle};

pub(super) fn open_picker(state: &mut EditorState, owner: Entity, id: &str) {
    let choices = if sprites::Slot::for_picker(id).is_some() { crate::inspector_inline_sprite_assets::entries(state) } else { Vec::new() };
    let ui = &mut state.canvas_controls.sprite_shape;
    ui.picker = Some(owner);
    ui.query.clear();
    ui.choices = choices;
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
    state.focus_panel = FocusPanel::Inspector;
}

fn picker(id: &str) -> bool { matches!(id, MENU | POINT | UV_MODE | LAYER | LIGHT | END_CAP | COLLIDER_SYNC) || sprites::Slot::for_picker(id).is_some() }

pub(crate) fn keep_menu(state: &EditorState, id: &str) -> bool {
    id == ADD && state.open_menu == OpenMenu::Component || state.open_menu == OpenMenu::CanvasPicker
        && state.canvas_picker.as_deref().is_some_and(picker) && (id.starts_with("ShapePick_") || matches!(id, "CanvasPickerNext" | "CanvasPickerPrevious" | sprites::SEARCH))
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    if !picker(id) { return None; }
    let Some(owner) = state.inspected_entity().filter(|&owner| state.canvas_controls.sprite_shape.picker == Some(owner) && editable(state, owner))
        else { return Some(Vec::new()) };
    let Some(shape) = app.world.get::<SpriteShape2D>(owner) else { return Some(Vec::new()); };
    let choice = |value: &str, label: &str| item(format!("ShapePick_{value}"), None, label, "");
    Some(match id {
        MENU => vec![choice("reset", "Reset"), choice("copy", "Copy"),
            item_ex("ShapePick_paste", None, "Paste", "", state.canvas_controls.sprite_shape.clipboard.is_some(), false), choice("remove", "Remove Component")],
        POINT => sprites::page(state, (0..shape.control_points.len().min(64)).map(|i| choice(&i.to_string(), &format!("Point #{i}"))).collect()),
        UV_MODE => vec![choice("0", "Seamless Stretch"), choice("1", "Continuous Arc Length")],
        END_CAP => vec![choice("0", "None"), choice("1", "Square"), choice("2", "Bevel")],
        COLLIDER_SYNC => vec![choice("0", "None"), choice("1", "Edge"), choice("2", "Polygon")],
        LIGHT => vec![choice("0", "Lit"), choice("1", "Unlit")],
        LAYER => crate::inspector_2d_actions::world_sorting_layer_entries("ShapePick_", Some(&shape.sorting_layer)),
        _ => sprites::entries(state, sprites::Slot::for_picker(id).unwrap()),
    })
}

fn apply_pick(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, value: &str, shape: SpriteShape2D) {
    let index = value.parse::<usize>().ok();
    match id {
        POINT => { if let Some(index) = index { select(state, app, owner, index); } }
        MENU => match value {
            "copy" => state.canvas_controls.sprite_shape.clipboard = Some(shape),
            "reset" => { edit(state, app, owner, |shape| *shape = SpriteShape2D::default()); select(state, app, owner, 0); }
            "paste" => {
                if let Some(copy) = state.canvas_controls.sprite_shape.clipboard.clone() {
                    edit(state, app, owner, |shape| *shape = copy);
                    select(state, app, owner, 0);
                }
            }
            "remove" => { transact(state, app, "Remove Sprite Shape", SceneOp::RemoveSpriteShape2D { entity_bits: owner.to_bits() }); }
            _ => {}
        },
        LAYER => {
            if let Some((layer, _)) = index.and_then(|i| me_render::SORTING_LAYERS_2D.get(i)) {
                edit(state, app, owner, |shape| shape.sorting_layer = (*layer).into());
            }
        }
        LIGHT if index.is_some_and(|i| i < 2) => edit(state, app, owner, |shape| shape.light_mode = if index == Some(0) { LightMode2D::Lit } else { LightMode2D::Unlit }),
        UV_MODE if index.is_some_and(|i| i < 2) => edit(state, app, owner, |shape| shape.edge_uv_mode = if index == Some(0) { EdgeUvMode::SeamlessStretch } else { EdgeUvMode::ContinuousArcLength }),
        END_CAP if index.is_some_and(|i| i < 3) => edit(state, app, owner, |shape| {
            shape.end_cap_mode = match index { Some(1) => SplineEndCapMode2D::Square, Some(2) => SplineEndCapMode2D::Bevel, _ => SplineEndCapMode2D::None };
        }),
        COLLIDER_SYNC if index.is_some_and(|i| i < 3) => edit(state, app, owner, |shape| {
            shape.collider_sync = match index { Some(1) => SpriteShapeColliderSync::Edge, Some(2) => SpriteShapeColliderSync::Polygon, _ => SpriteShapeColliderSync::None };
        }),
        _ => { if let Some(slot) = sprites::Slot::for_picker(id) { sprites::pick(state, app, owner, slot, value); } }
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id == CREATE { create(state, app); return true; }
    if id == ADD {
        let target = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
        if let Some(owner) = target.filter(|_| add_reason(state, app, target).is_none())
            && transact(state, app, "Add Sprite Shape 2D", SceneOp::AddSpriteShape2D { entity_bits: owner.to_bits() }).is_some() { open(state, app, owner); }
        state.close_menus();
        return true;
    }
    let control = id.starts_with("Input_Shape") || id.starts_with("Btn_Shape") || id.starts_with("Chk_Shape")
        || id.starts_with("Seg_ShapeMode_") || id.starts_with("ShapePick_") || picker(id) || sprites::Slot::owns(id) || matches!(id, EDIT | super::ENABLE | CLOSED | REBUILD_COLLIDER);
    if !control { return false; }
    let Some(owner) = state.inspected_entity().filter(|&owner| editable(state, owner)) else { return true; };
    let Some(shape) = app.world.get::<SpriteShape2D>(owner).cloned() else { return true; };
    if fields::focus(state, app, owner, &shape, id) { return true; }
    if picker(id) { open_picker(state, owner, id); return true; }
    if let Some(value) = id.strip_prefix("ShapePick_") {
        let Some(picker) = state.canvas_picker.clone().filter(|_| state.open_menu == OpenMenu::CanvasPicker) else { return true; };
        if state.canvas_controls.sprite_shape.picker == Some(owner)
            && picker_entries(state, app, &picker).is_some_and(|rows| rows.iter().any(|row|
                matches!(row, MenuEntry::Item { id: key, enabled: true, .. } if key == id)))
        {
            apply_pick(state, app, owner, &picker, value, shape);
            state.close_menus();
        }
        return true;
    }
    if sprites::command(id, state, app, owner, &shape) { return true; }
    let point = selected_point(state, app, owner);
    let index = point.unwrap_or(0);
    let count = shape.control_points.len().min(64);
    if let Some((_, mode, _)) = MODES.iter().find(|(name, _, _)| id == *name) {
        if let Some(point) = point { gizmo::set_mode(state, app, owner, point, *mode); }
        return true;
    }
    match id {
        EDIT => {
            let active = !is_editing(state, owner);
            gizmo::set_editing(state, app, owner, active);
            state.scene_is_2d = true;
            state.show_gizmos = true;
            select(state, app, owner, index.min(count.saturating_sub(1)));
        }
        "Btn_ShapePrevPoint" if count > 0 => select(state, app, owner, (index + count - 1) % count),
        "Btn_ShapeNextPoint" if count > 0 => select(state, app, owner, (index + 1) % count),
        "Btn_ShapeInsertMidpoint" => { if let Some(point) = point { gizmo::insert_midpoint(state, app, owner, point); } }
        "Btn_ShapeDeletePoint" => { if let Some(point) = point { gizmo::delete_point(state, app, owner, point); } }
        "Btn_ShapeSelectSegment" => {
            if let Some(SplineShapeError::SelfIntersecting { first_segment, .. }) = diagnose(state, app, owner) {
                state.scene_is_2d = true;
                state.show_gizmos = true;
                gizmo::set_editing(state, app, owner, true);
                select(state, app, owner, first_segment);
            }
        }
        super::ENABLE => edit(state, app, owner, |shape| shape.enabled = !shape.enabled),
        CLOSED => edit(state, app, owner, |shape| shape.is_closed = !shape.is_closed),
        REBUILD_COLLIDER => { gizmo::rebuild_collider(state, app, owner); }
        "Chk_ShapeFillEnabled" => edit(state, app, owner, |shape| shape.fill_enabled = !shape.fill_enabled),
        "Chk_ShapeEdgeEnabled" => edit(state, app, owner, |shape| shape.edge_enabled = !shape.edge_enabled),
        "Btn_ShapeOrderDown" => edit(state, app, owner, |shape| shape.order_in_layer = shape.order_in_layer.saturating_sub(1)),
        "Btn_ShapeOrderUp" => edit(state, app, owner, |shape| shape.order_in_layer = shape.order_in_layer.saturating_add(1)),
        "Btn_ShapeEdgeIn" | "Btn_ShapeEdgeMid" | "Btn_ShapeEdgeOut" => edit(state, app, owner, |shape| shape.edge_offset = match id { "Btn_ShapeEdgeIn" => -1.0, "Btn_ShapeEdgeOut" => 1.0, _ => 0.0 }),
        "Btn_ShapePresetSquare" | "Btn_ShapePresetOctagon" | "Btn_ShapePresetArch" => {
            let points = match id {
                "Btn_ShapePresetOctagon" => (0..8).map(|i| Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_4).to_array()).collect(),
                "Btn_ShapePresetArch" => vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 0.0], [0.7, 0.7], [0.0, 1.0], [-0.7, 0.7], [-1.0, 0.0]],
                _ => SpriteShape2D::default().control_points.iter().map(|point| point.position).collect(),
            };
            edit(state, app, owner, |shape| shape.control_points = points.into_iter().map(|position| SplineControlPoint2D { position, ..Default::default() }).collect());
            select(state, app, owner, 0);
        }
        _ => recover(id, state, app, owner),
    }
    true
}

fn recover(id: &str, state: &mut EditorState, app: &mut App, owner: Entity) {
    use gizmo::Recovery;
    let action = match id {
        "Btn_ShapeRevertValid" => Recovery::RevertLastValid,
        "Btn_ShapeUntangle" => Recovery::UntangleCrossing,
        "Btn_ShapeResetSquare" => Recovery::ResetSquare,
        "Btn_ShapeTrimPoints" => Recovery::TrimTo64,
        "Btn_ShapeSanitizeParams" => Recovery::SanitizeParameters,
        "Btn_ShapeFlatten" => Recovery::FlattenToXy,
        "Btn_ShapeFixZeroScale" => Recovery::FixZeroScale,
        _ => return,
    };
    gizmo::recover(state, app, owner, action);
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, owner: Entity, change: impl FnOnce(&mut SpriteShape2D)) {
    if !editable(state, owner) { return; }
    let Some(mut shape) = app.world.get::<SpriteShape2D>(owner).cloned() else { return; };
    change(&mut shape);
    gizmo::commit(state, app, owner, shape);
}

pub(crate) fn begin(state: &mut EditorState, app: &App, owner: Entity) -> bool {
    editable(state, owner) && gizmo::begin(state, app, owner)
}

pub(crate) fn preview(state: &mut EditorState, app: &mut App, owner: Entity, change: impl FnOnce(&mut SpriteShape2D)) -> bool {
    if !editable(state, owner) || gizmo::inspector_preview_owner(state) != Some(owner) { return false; }
    let Some(mut shape) = app.world.get::<SpriteShape2D>(owner).cloned() else { return false; };
    change(&mut shape);
    gizmo::preview(state, app, owner, shape)
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, save: bool) -> bool {
    let Some(owner) = gizmo::inspector_preview_owner(state) else { return false; };
    let publish = save && state.inspected_entity() == Some(owner) && editable(state, owner);
    gizmo::finish(state, app, publish)
}

pub(crate) fn cancel_preview(state: &mut EditorState, app: &mut App) -> bool {
    fields::Slider::finish(state, app, false) || finish(state, app, false)
}

pub(crate) fn cancel_if_stale(state: &mut EditorState, app: &mut App) {
    if gizmo::inspector_preview_owner(state).is_some_and(|owner| state.inspected_entity() != Some(owner)
        || !editable(state, owner) || app.world.get::<SpriteShape2D>(owner).is_none()) { cancel_preview(state, app); }
}
