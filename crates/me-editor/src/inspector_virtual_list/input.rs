use crate::canvas_ops::edit_op;
use crate::inspector_virtual_list_actions::{self as actions, FIELDS, content, editable};
use crate::state::{EditorState, FocusedInput};
use me_app::App;
use me_ecs::Entity;
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{ContentFitMode, ContentSizeFitter, SceneActive, SceneOp, TransactionBatch, UiLayoutGroup, UiVirtualList, VirtualListRowBinding};
use winit::keyboard::KeyCode;

pub(super) const HEIGHT_CLAMP_FLASH: &str = "Input_VListRowHeight::clamped";

pub(crate) fn field_index(id: &str) -> Option<usize> { FIELDS.iter().position(|(field, _)| *field == id) }
pub(crate) fn is_field(id: &str) -> bool { field_index(id).is_some() }
pub(crate) fn keeps_draft(state: &EditorState, name: &str) -> bool {
    state.numeric_field.as_deref() == Some(FIELDS[10].0) && matches!(name, "Btn_VListTokKey" | "Btn_VListTokIdx" | "Btn_VListTokNum")
}

fn editing_template(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(FIELDS[10].0)
}

pub(crate) fn insert_template_text(state: &mut EditorState, text: &str) -> bool {
    if !editing_template(state) { return false; }
    if std::mem::take(&mut state.canvas_replace_draft) {
        state.numeric_draft.clear();
        state.virtual_list_template_caret = 0;
    }
    state.numeric_draft.insert_str(state.virtual_list_template_caret, text);
    state.virtual_list_template_caret += text.len();
    true
}

pub(crate) fn template_key(state: &mut EditorState, key: KeyCode) -> bool {
    if !editing_template(state) || !matches!(key, KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End | KeyCode::Backspace | KeyCode::Delete) { return false; }
    if std::mem::take(&mut state.canvas_replace_draft) && matches!(key, KeyCode::Backspace | KeyCode::Delete) {
        state.numeric_draft.clear();
        state.virtual_list_template_caret = 0;
        return true;
    }
    let text = &mut state.numeric_draft;
    let caret = &mut state.virtual_list_template_caret;
    let left = text[..*caret].char_indices().next_back().map_or(0, |(i, _)| i);
    let right = text[*caret..].chars().next().map_or(*caret, |ch| *caret + ch.len_utf8());
    match key {
        KeyCode::ArrowLeft => *caret = left,
        KeyCode::ArrowRight => *caret = right,
        KeyCode::Home => *caret = 0,
        KeyCode::End => *caret = text.len(),
        KeyCode::Backspace => { text.replace_range(left..*caret, ""); *caret = left; }
        KeyCode::Delete => { text.replace_range(*caret..right, ""); }
        _ => unreachable!(),
    }
    true
}

fn number(value: &UiVirtualList, field: usize) -> f64 {
    match field {
        0 => value.row_height.into(), 1 => value.row_spacing.into(), 2 => value.padding.left.into(), 3 => value.padding.right.into(),
        4 => value.padding.top.into(), 5 => value.padding.bottom.into(), 6 => value.item_count.into(), 7 => value.overscan_rows.into(),
        8 => value.max_pool_extra.into(), _ => unreachable!(),
    }
}

pub(crate) fn display(value: &UiVirtualList, field: usize) -> String {
    if field < 9 { return number(value, field).to_string(); }
    match &value.on_bind_row {
        VirtualListRowBinding::FormatChildText { child_name, template } => if field == 9 { child_name.clone() } else { template.clone() },
        VirtualListRowBinding::None => String::new(),
    }
}

fn write_number(value: &mut UiVirtualList, field: usize, n: f64) {
    let px = n as f32;
    match field {
        0 => value.row_height = px, 1 => value.row_spacing = px, 2 => value.padding.left = px, 3 => value.padding.right = px,
        4 => value.padding.top = px, 5 => value.padding.bottom = px, 6 => value.item_count = n as u32,
        7 => value.overscan_rows = n as u32, 8 => value.max_pool_extra = n as u32, _ => unreachable!(),
    }
}

fn apply_number(value: &mut UiVirtualList, field: usize, n: f64) {
    let (min, max) = match field { 0 => (1.0, 16384.0), 6 => (0.0, f64::from(u32::MAX)), 7 => (0.0, 16.0), 8 => (0.0, 64.0), _ => (0.0, 16384.0) };
    write_number(value, field, n.clamp(min, max));
}

pub(super) fn parse(field: usize, draft: &str) -> Option<f64> {
    draft.trim().parse::<f64>().ok().filter(|n| n.is_finite() && (field < 6 || n.fract() == 0.0))
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, e: Entity, field: &str) -> bool {
    let Some(field) = field_index(field) else { return false };
    if !editable(state, &app.world, e) { return true; }
    let Some(mut value) = app.world.get::<UiVirtualList>(e).cloned() else { return true };
    let draft = &state.numeric_draft;
    if field < 9 {
        let Some(n) = parse(field, draft) else {
            state.canvas_controls.flash = Some((e, FIELDS[field].0.into(), std::time::Instant::now()));
            return true;
        };
        if field == 0 && n < 1.0 { state.canvas_controls.flash = Some((e, HEIGHT_CLAMP_FLASH.into(), std::time::Instant::now())); }
        apply_number(&mut value, field, n);
    } else if let VirtualListRowBinding::FormatChildText { child_name, template } = &mut value.on_bind_row {
        *(if field == 9 { child_name } else { template }) = draft.clone();
    }
    actions::commit_value(state, app, e, "Edit Virtual List", value);
    true
}

#[derive(Clone, Debug)]
pub(crate) struct Drag { owner: Entity, field: usize, initial: f64, start: f32 }

impl Drag {
    pub(crate) fn begin(id: &str, x: f32, state: &EditorState, app: &App) -> Option<Self> {
        let field = field_index(id).filter(|&field| field < 9)?;
        let owner = state.inspected_entity().filter(|&e| editable(state, &app.world, e))?;
        let initial = number(app.world.get::<UiVirtualList>(owner)?, field);
        initial.is_finite().then_some(Self { owner, field, initial, start: x })
    }

    fn delta(&self, x: f32) -> f64 { f64::from(((x - self.start) / 3.0).trunc()) }

    pub(crate) fn update(&self, x: f32, state: &EditorState, app: &mut App) {
        if !editable(state, &app.world, self.owner) || state.inspected_entity() != Some(self.owner) { return; }
        let delta = self.delta(x);
        if delta != 0.0 && let Some(mut value) = app.world.get_mut::<UiVirtualList>(self.owner) {
            apply_number(&mut value, self.field, self.initial + delta);
        } else if let Some(mut value) = app.world.get_mut::<UiVirtualList>(self.owner) {
            write_number(&mut value, self.field, self.initial);
        }
    }

    pub(crate) fn finish(self, x: f32, state: &mut EditorState, app: &mut App, save: bool) {
        let Some(mut draft) = app.world.get::<UiVirtualList>(self.owner).cloned() else { return };
        if let Some(mut live) = app.world.get_mut::<UiVirtualList>(self.owner) {
            write_number(&mut live, self.field, self.initial);
        }
        if !save || !editable(state, &app.world, self.owner) || state.inspected_entity() != Some(self.owner) { return; }
        let delta = self.delta(x);
        if delta == 0.0 {
            actions::handle(FIELDS[self.field].0, state, app, self.owner);
        } else {
            apply_number(&mut draft, self.field, self.initial + delta);
            actions::commit_value(state, app, self.owner, "Adjust Virtual List", draft);
        }
    }
}

pub(crate) fn change_command(name: &str, state: &mut EditorState, app: &mut App, e: Entity, value: &mut UiVirtualList) -> bool {
    let world = &app.world;
    let mut ops = Vec::new();
    match name {
        actions::CHECK => value.enabled = !value.enabled,
        "VList_Reset" => {
            let scroll_rect = if value.scroll_rect.resolve(world).is_some_and(|target| world.get::<me_scene::ScrollRect>(target).is_some()) {
                value.scroll_rect
            } else { Default::default() };
            *value = UiVirtualList { scroll_rect, ..Default::default() };
        }
        "Btn_VListPadReset" => value.padding = Default::default(),
        "Btn_VListCount0" => value.item_count = 0,
        "Btn_VListCount3" => value.item_count = 3,
        "Btn_VListCount20" | "Btn_VListSetDemoRows" => value.item_count = 20,
        "Btn_VListCount10k" => value.item_count = 10_000,
        "VList_BindNone" => value.on_bind_row = VirtualListRowBinding::None,
        "VList_BindText" if matches!(value.on_bind_row, VirtualListRowBinding::None) => {
            value.on_bind_row = VirtualListRowBinding::FormatChildText { child_name: "Label".into(), template: "Item #{number} ({key})".into() };
        }
        "VList_BindText" => return true,
        "Btn_VListTokKey" | "Btn_VListTokIdx" | "Btn_VListTokNum" => {
            let token = match name { "Btn_VListTokKey" => "{key}", "Btn_VListTokIdx" => "{index}", _ => "{number}" };
            if insert_template_text(state, token) { return true; }
            if let VirtualListRowBinding::FormatChildText { template, .. } = &mut value.on_bind_row { template.push_str(token); }
        }
        "Btn_VListSyncHeight" => {
            if let Some(target) = value.row_template.resolve(world)
                && let Some(height) = super::template_height(app, state, target) { value.row_height = height; }
        }
        "Btn_VListDisableDuplicate" => value.enabled = false,
        "Btn_VListSelectPrimaryOwner" => {
            if let Some(target) = super::primary_owner(world, e, value) { actions::select_target(state, app, target); }
            return true;
        }
        "Btn_VListSelectOffendingNode" => {
            if let Some(target) = value.row_template.resolve(world) {
                let target = super::template_details(world, target).1.unwrap_or(target);
                actions::select_target(state, app, target);
            }
            return true;
        }
        "Btn_VListMoveTplOut" => {
            if let Some(t) = value.row_template.resolve(world).filter(|&t| !actions::descendant(world, e, t) && editable(state, world, t)) {
                ops.extend([SceneOp::SetParent { entity_bits: t.to_bits(), parent_bits: Some(e.to_bits()) }, edit_op(t, Edit::Active(Some(SceneActive(false))))]);
            }
        }
        "Btn_VListDisableContentLayout" => {
            if let Some(target) = content(world, e, value).filter(|&e| editable(state, world, e)) {
                if let Some(group) = world.get::<UiLayoutGroup>(target).filter(|group| group.enabled) {
                    let mut group = group.clone();
                    group.enabled = false;
                    ops.push(edit_op(target, Edit::LayoutGroup(Some(group))));
                }
                if let Some(fitter) = world.get::<ContentSizeFitter>(target).filter(|fitter| fitter.modes() != [ContentFitMode::Unconstrained; 2]) {
                    let fitter = ContentSizeFitter { horizontal_fit: ContentFitMode::Unconstrained, vertical_fit: ContentFitMode::Unconstrained, ..*fitter };
                    ops.push(edit_op(target, Edit::ContentSizeFitter(Some(fitter))));
                }
            }
        }
        _ => return false,
    }
    if ops.is_empty() { actions::commit_value(state, app, e, "Edit Virtual List", value.clone()); }
    else { state.commit_tx(app, TransactionBatch { label: "Repair Virtual List Topology".into(), ops }); }
    true
}
