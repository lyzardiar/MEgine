//! CanvasGroup Inspector commands, authored edits, and transient alpha preview.

use crate::canvas_ops::edit_components;
use crate::state::EditorState;
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{ButtonClickBinding as Binding, CanvasGroup, RectTransform, UiButton};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_ui::UiRect;
use me_ui::normalize_group_alpha;

mod binding;
pub(crate) use binding::{ACTION_ALPHA, BINDING_NAME, BOOLS, OVERRIDE_ALPHA, edit_action_field, new_binding};

pub(crate) const FOLD: &str = "Fold_CanvasGroup";
pub(crate) const MENU: &str = "CompMenu_CanvasGroup";
pub(crate) const ADD: &str = "Add2D_CanvasGroup";
pub(crate) const SLIDER: &str = "CanvasGroupAlphaSlider";
pub(crate) const ALPHA: &str = "CanvasGroupAlpha";
pub(crate) const CHECKS: [&str; 3] = ["CanvasGroupInteractableToggle", "CanvasGroupBlocksRaycastsToggle", "CanvasGroupIgnoreParentToggle"];
pub(crate) const PING: &str = "CanvasGroupPingSourceBtn";
pub(crate) const ADD_EXEMPT: &str = "CanvasGroupAddExemptBtn";
pub(crate) const QUICK_EXEMPT: &str = "CanvasGroupQuickExemptBtn";
pub(crate) const RESTORE: &str = "CanvasGroupRestoreDefaultBtn";
const EDIT_ALPHA: &str = "Edit Canvas Group Alpha";

pub(crate) fn is_check(id: &str) -> bool { CHECKS.contains(&id) || binding::is_check(id) }

pub(crate) fn is_alpha_field(field: &str) -> bool { matches!(field, ALPHA | ACTION_ALPHA) }

pub(crate) fn field_value(world: &World, entity: Entity, field: &str) -> Option<String> {
    if field == ALPHA {
        world.get::<CanvasGroup>(entity).map(|group| group.alpha.to_string())
    } else { binding::action_field(world, entity, field) }
}

pub(crate) fn alpha_draft(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|value| value.is_finite()).map(normalize_group_alpha)
}

fn add_exempt(state: &mut EditorState, app: &mut App, entity: Entity) {
    if state.is_playing || state.is_paused || app.world.get::<CanvasGroup>(entity).is_some() { return; }
    let mut edits = Vec::with_capacity(2);
    if app.world.get::<RectTransform>(entity).is_none() { edits.push(Edit::Rect(Some(RectTransform::default()))); }
    edits.push(Edit::CanvasGroup(Some(CanvasGroup { ignore_parent_groups: true, ..Default::default() })));
    edit_components(state, app, entity, "Exempt From Parent Canvas Groups", edits);
    state.canvas_fields_folded.remove(FOLD);
    state.set_rect_tool(true);
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if !matches!(name, PING | ADD_EXEMPT | QUICK_EXEMPT | RESTORE) && !is_check(name) { return false; }
    if state.inspected_entities().len() > 1 && !binding::is_check(name) { return true; }
    if name == PING {
        if let Some(source) = super::inspector_canvas_group::feedback(&app.world, entity).ping() {
            crate::canvas_binding_ui::select_in_hierarchy(state, app, source);
        }
        return true;
    }
    if state.locked_entities.contains(&entity.to_bits()) { return true; }
    if name == ADD_EXEMPT {
        if super::inspector_canvas_group::feedback(&app.world, entity).constrained() { add_exempt(state, app, entity); }
        return true;
    }
    if binding::is_check(name) { crate::inspector_2d_actions::button::toggle(state, app, entity, name); return true; }
    let Some(mut group) = app.world.get::<CanvasGroup>(entity).copied() else { return true; };
    let label = match name {
        RESTORE => { group = CanvasGroup { ignore_parent_groups: group.ignore_parent_groups, ..Default::default() }; "Restore Canvas Group" }
        QUICK_EXEMPT => { group.ignore_parent_groups = true; "Edit Canvas Group" }
        _ if name == CHECKS[0] => { group.interactable = !group.interactable; "Edit Canvas Group" }
        _ if name == CHECKS[1] => { group.blocks_raycasts = !group.blocks_raycasts; "Edit Canvas Group" }
        _ if name == CHECKS[2] => { group.ignore_parent_groups = !group.ignore_parent_groups; "Edit Canvas Group" }
        _ => return true,
    };
    write_group(state, app, entity, label, group);
    true
}

fn write_group(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, group: CanvasGroup) {
    let group = group.normalized();
    let old = app.world.get::<CanvasGroup>(entity);
    if old == Some(&group) && old.is_some_and(|old| old.alpha.to_bits() == group.alpha.to_bits()) { return; }
    if state.is_playing {
        if let Some(mut current) = app.world.get_mut::<CanvasGroup>(entity) { *current = group; }
        refresh(state, app);
    } else {
        edit_components(state, app, entity, label, [Edit::CanvasGroup(Some(group))]);
    }
}

pub(crate) fn write_binding(state: &mut EditorState, app: &mut App, entity: Entity, button: UiButton) {
    if state.is_playing {
        if let Some(mut current) = app.world.get_mut::<UiButton>(entity) { *current = button; }
        refresh(state, app);
    } else {
        edit_components(state, app, entity, "Edit Canvas Group Binding", [Edit::Button(Some(button))]);
    }
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, entity: Entity, field: &str, draft: &str) -> bool {
    if !is_alpha_field(field) { return false; }
    if state.locked_entities.contains(&entity.to_bits()) { return true; }
    let Some(alpha) = alpha_draft(draft) else {
        state.canvas_controls.flash = Some((entity, field.into(), std::time::Instant::now()));
        return true;
    };
    if field == ALPHA {
        if let Some(mut group) = app.world.get::<CanvasGroup>(entity).copied() {
            group.alpha = alpha;
            write_group(state, app, entity, EDIT_ALPHA, group);
        }
    } else {
        edit_action_field(state, app, entity, field, draft);
    }
    true
}

fn refresh(state: &EditorState, app: &mut App) {
    app.tick_edit_only();
    state.refresh_canvas_reference(app);
}

#[derive(Clone, Copy)]
pub(crate) struct AlphaDragSession {
    entity: Entity,
    selected: Option<Entity>,
    before: CanvasGroup,
    rect: UiRect,
    playing: bool,
}

impl AlphaDragSession {
    pub(crate) fn begin(state: &EditorState, app: &App, entity: Entity, rect: UiRect) -> Option<Self> {
        if state.canvas_controls.alpha_drag.get().is_some() || state.locked_entities.contains(&entity.to_bits()) { return None; }
        state.canvas_controls.alpha_drag.set(Some(Self {
            entity, selected: state.selected, before: *app.world.get::<CanvasGroup>(entity)?, rect, playing: state.is_playing,
        }));
        state.canvas_controls.alpha_drag.get()
    }

    fn current(self, state: &EditorState) -> bool {
        state.selected == self.selected && state.inspected_entity() == Some(self.entity) && state.is_playing == self.playing
            && !state.locked_entities.contains(&self.entity.to_bits())
    }

    fn alpha(self, x: f32) -> f32 { normalize_group_alpha((x - self.rect.x) / self.rect.width.max(1.0)) }

    pub(crate) fn update(state: &EditorState, app: &mut App, x: f32) {
        let Some(drag) = state.canvas_controls.alpha_drag.get() else { return; };
        if !drag.current(state) { Self::cancel(state, app); return; }
        let alpha = drag.alpha(x);
        if let Some(mut group) = app.world.get_mut::<CanvasGroup>(drag.entity) && group.alpha.to_bits() != alpha.to_bits() {
            group.alpha = alpha;
            refresh(state, app);
        }
    }

    pub(crate) fn finish(state: &mut EditorState, app: &mut App, x: f32, save: bool) {
        let Some(drag) = state.canvas_controls.alpha_drag.take() else { return; };
        if !drag.restore(app) { return; }
        if save && drag.current(state) {
            let group = CanvasGroup { alpha: drag.alpha(x), ..drag.before };
            if group.alpha.to_bits() != drag.before.alpha.to_bits() {
                write_group(state, app, drag.entity, EDIT_ALPHA, group);
                return;
            }
        }
        refresh(state, app);
    }

    pub(crate) fn cancel_if_stale(state: &EditorState, app: &mut App) {
        if state.canvas_controls.alpha_drag.get().is_some_and(|drag| !drag.current(state)) { Self::cancel(state, app); }
    }

    pub(crate) fn cancel(state: &EditorState, app: &mut App) {
        if let Some(drag) = state.canvas_controls.alpha_drag.take() && drag.restore(app) { refresh(state, app); }
    }

    fn restore(self, app: &mut App) -> bool {
        let Some(mut group) = app.world.get_mut::<CanvasGroup>(self.entity) else { return false; };
        *group = self.before;
        true
    }
}
