//! Content Size Fitter commands shared by the Inspector and Canvas creation menus.

use super::{Edit, Kind, TransactionBatch, Value, apply, components, edit_components, edit_op, frame, rect_for_slot};
use crate::state::{EditorState, OpenMenu};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasBindingSlot, CanvasRenderMode, ContentFitMode, ContentSizeFitter, LayoutGroupKind, LayoutPadding, LinearLayout, RectTransform, UiCanvas, UiLayoutGroup, UiText};
use me_ui_bridge::{CanvasLayoutAxisSource as Source, ContentFitIssue, ContentFitIssueKind as Issue};

pub(crate) const FOLD: &str = "Fold_ContentSizeFitter";
pub(crate) const MENU: &str = "CompMenu_ContentSizeFitter";
pub(crate) const ADD: &str = "Add2D_ContentSizeFitter";
pub(crate) const ENABLE: &str = "FitterEnableToggle";
pub(crate) const PICKERS: [&str; 2] = ["FitterHorizPickBtn", "FitterVertPickBtn"];
pub(crate) const MODES: [&str; 3] = ["Unconstrained", "Min Size", "Preferred Size"];
pub(crate) const SETUP: &str = "Btn_ScrollSetupAutoContent";
pub(crate) const TEXT: &str = "Btn_TextAddFitter";
pub(crate) const CREATE: &str = "Menu_CreateUiAutoScrollView";
pub(crate) const BAKE: &str = "FitterMenu_Bake";

const VALUES: [ContentFitMode; 3] = [ContentFitMode::Unconstrained, ContentFitMode::MinSize, ContentFitMode::PreferredSize];

pub(crate) fn mode(fitter: ContentSizeFitter, axis: usize) -> ContentFitMode {
    [fitter.horizontal_fit, fitter.vertical_fit][axis]
}

pub(crate) fn caption(mode: ContentFitMode) -> &'static str {
    MODES[VALUES.iter().position(|&value| value == mode).unwrap_or(0)]
}

fn set_mode(fitter: &mut ContentSizeFitter, axis: usize, mode: ContentFitMode) {
    if axis == 0 { fitter.horizontal_fit = mode; } else { fitter.vertical_fit = mode; }
}

pub(crate) fn screen_root(world: &World, entity: Entity) -> bool {
    world.get::<UiCanvas>(entity).is_some_and(|canvas| canvas.render_mode != CanvasRenderMode::WorldSpace)
}

pub(crate) fn source(app: &App, entity: Entity, axis: usize) -> Source {
    let world = &app.world;
    if screen_root(world, entity) { return Source::ScreenCanvasRoot; }
    if let Some(info) = frame(world).and_then(|frame| frame.layout_axis(entity, axis)) { return info.source; }
    if super::driven_parent(app, entity).is_some_and(|(_, group)| group.kind.control_axes()[axis]) { return Source::ParentGroup; }
    if EditorState::is_entity_active(app, entity) && world.get::<ContentSizeFitter>(entity).is_some_and(|fitter| fitter.enabled && mode(*fitter, axis) != ContentFitMode::Unconstrained) {
        return Source::SelfFitter;
    }
    Source::AuthoredRect
}

pub(crate) fn add_reason(world: &World, entity: Option<Entity>) -> &'static str {
    match entity {
        None => "Select an object",
        Some(entity) if world.get::<ContentSizeFitter>(entity).is_some() => "Already added",
        Some(entity) if screen_root(world, entity) => "ScreenSpace Canvas root size is fixed by viewport",
        _ => "",
    }
}

pub(crate) fn text_axes(app: &App, entity: Entity) -> Option<[bool; 2]> {
    if !add_reason(&app.world, Some(entity)).is_empty() || app.world.get::<UiText>(entity).is_none() { return None; }
    let axes = [0, 1].map(|axis| source(app, entity, axis) == Source::AuthoredRect);
    axes.contains(&true).then_some(axes)
}

pub(crate) fn auto_content_group() -> UiLayoutGroup {
    UiLayoutGroup {
        kind: LayoutGroupKind::Vertical(LinearLayout { spacing: 10.0, child_force_expand_width: true, ..Default::default() }),
        padding: LayoutPadding { left: 10.0, right: 10.0, top: 10.0, bottom: 10.0 },
        ..Default::default()
    }
}

pub(crate) const AUTO_CONTENT_FITTER: ContentSizeFitter = ContentSizeFitter {
    enabled: true, horizontal_fit: ContentFitMode::Unconstrained, vertical_fit: ContentFitMode::PreferredSize,
};

pub(crate) fn setup_target(world: &World, owner: Entity) -> Option<Entity> {
    let entity = CanvasBindingSlot::ScrollContent.resolve(world, owner).ok()?;
    (!screen_root(world, entity) && !world.get::<ContentSizeFitter>(entity).is_some_and(|fitter| fitter.enabled)).then_some(entity)
}

pub(crate) fn scroll_uses_layout(world: &World, content: Entity) -> bool {
    world.get::<UiLayoutGroup>(content).is_some_and(|group| group.enabled)
        || world.get::<ContentSizeFitter>(content).is_some_and(|fitter| fitter.modes() != [ContentFitMode::Unconstrained; 2])
}

fn setup(state: &mut EditorState, app: &mut App, owner: Entity) -> Option<()> {
    let entity = setup_target(&app.world, owner)?;
    if !components::editable(state, entity, Kind::ContentSizeFitter) || crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return None; }
    let mut rect = *app.world.get::<RectTransform>(entity)?;
    rect.anchor_min = [0.0, 1.0];
    rect.anchor_max = [1.0, 1.0];
    rect.pivot = [0.5, 1.0];
    rect.size_delta[0] = 0.0;
    rect.anchored_position = [0.0; 2];
    let mut edits = vec![Edit::Rect(Some(rect))];
    match app.world.get::<UiLayoutGroup>(entity).copied() {
        Some(mut group) if matches!(group.kind, LayoutGroupKind::Vertical(_)) => {
            if !group.enabled {
                group.enabled = true;
                edits.push(Edit::LayoutGroup(Some(group)));
            }
        }
        _ => edits.push(Edit::LayoutGroup(Some(auto_content_group()))),
    }
    edits.push(Edit::ContentSizeFitter(Some(AUTO_CONTENT_FITTER)));
    edit_components(state, app, entity, "Setup Vertical Auto-Fit", edits);
    Some(())
}

fn add(state: &mut EditorState, app: &mut App, entity: Entity, axes: [bool; 2]) {
    if !add_reason(&app.world, Some(entity)).is_empty() { return; }
    let mut edits = Vec::new();
    if app.world.get::<RectTransform>(entity).is_none() { edits.push(Edit::Rect(Some(RectTransform::default()))); }
    let mut fitter = ContentSizeFitter::default();
    for (axis, preferred) in axes.into_iter().enumerate() {
        if preferred { set_mode(&mut fitter, axis, ContentFitMode::PreferredSize); }
    }
    edits.push(Edit::ContentSizeFitter(Some(fitter)));
    edit_components(state, app, entity, "Add Content Size Fitter", edits);
    state.canvas_fields_folded.remove(FOLD);
    state.set_rect_tool(true);
}

pub(crate) fn can_bake(world: &World, entity: Entity) -> bool {
    world.get::<ContentSizeFitter>(entity).is_some_and(|fitter| fitter.enabled) && frame(world).is_some_and(|frame| {
        (0..2).any(|axis| frame.layout_axis(entity, axis).is_some_and(|info| info.source == Source::SelfFitter))
    })
}

fn bake(state: &mut EditorState, app: &mut App, entity: Entity) -> Option<()> {
    let world = &app.world;
    if !can_bake(world, entity) { return None; }
    let mut fitter = *world.get::<ContentSizeFitter>(entity)?;
    let mut rect = *world.get::<RectTransform>(entity)?;
    let frame = frame(world)?;
    let node = frame.node(entity)?;
    let slot = frame.unscrolled_layout_rect(entity)?;
    let root = world.get::<UiCanvas>(entity).is_some();
    let baked = rect_for_slot(rect, slot, node.parent_local_rect);
    for axis in 0..2 {
        let info = frame.layout_axis(entity, axis)?;
        if info.source != Source::SelfFitter { continue; }
        // A WorldSpace root takes its extent from size_delta directly.
        rect.size_delta[axis] = if root { info.final_size } else { baked.size_delta[axis] };
        if !root { rect.anchored_position[axis] = baked.anchored_position[axis]; }
    }
    if !rect.anchored_position.into_iter().chain(rect.size_delta).all(f32::is_finite) { return None; }
    fitter.enabled = false;
    state.commit_tx(app, TransactionBatch {
        label: "Bake Content Size Fitter".into(),
        ops: vec![edit_op(entity, Edit::Rect(Some(rect))), edit_op(entity, Edit::ContentSizeFitter(Some(fitter)))],
    })?;
    Some(())
}

pub(crate) fn diagnostic_id(base: &str, index: usize) -> String {
    if index == 0 { base.to_owned() } else { format!("{base}_{index}") }
}

fn diagnostic_action(state: &mut EditorState, app: &mut App, selected: Entity, name: &str) -> Option<()> {
    let issue = diagnostic_rows(frame(&app.world)?, selected).find_map(|(index, issue)| diagnostic_command(issue, selected, name, index).map(|action| (issue, action)))?;
    let (ContentFitIssue { entity, parent, axis, .. }, command) = issue;
    match command {
        "Btn_FitterSelectParent" | "Btn_FitterSelectCycleParent" | "Btn_FitterSelectCycleChild" => {
            let target = if command == "Btn_FitterSelectCycleChild" { entity } else { parent? };
            if state.inspector_locked { state.locked_entity = Some(target); state.insp_scroll = 0.0; }
            state.select_entity(Some(target), app);
        }
        _ if crate::inspector_2d_actions::object_locked(state, &app.world, entity) => return None,
        "Btn_FitterFixChildAnchor" | "Btn_FitterUseFixedAnchor" => {
            if !components::editable(state, entity, Kind::ContentSizeFitter) { return None; }
            let mut rect = *app.world.get::<RectTransform>(entity)?;
            rect.anchor_min[axis] = 0.5;
            rect.anchor_max[axis] = 0.5;
            rect.size_delta[axis] = rect.size_delta[axis].max(1.0);
            edit_components(state, app, entity, "Use Fixed Anchor", [Edit::Rect(Some(rect))]);
        }
        _ => {
            if !components::editable(state, entity, Kind::ContentSizeFitter) { return None; }
            let mut fitter = *app.world.get::<ContentSizeFitter>(entity)?;
            if command == "Btn_FitterDisable" { fitter.enabled = false; }
            else { set_mode(&mut fitter, axis, ContentFitMode::Unconstrained); }
            edit_components(state, app, entity, "Resolve Content Size Fitter", [Edit::ContentSizeFitter(Some(fitter))]);
        }
    }
    Some(())
}

pub(crate) fn diagnostics_for(issue: ContentFitIssue, selected: Entity) -> bool {
    issue.entity == selected || (issue.kind == Issue::LayoutCycleDetected && issue.parent == Some(selected))
}

pub(crate) fn diagnostic_rows(frame: &me_ui_bridge::CanvasFrame, selected: Entity) -> impl Iterator<Item = (usize, ContentFitIssue)> + '_ {
    let mut counts = [0; 4];
    frame.content_fit_issues().iter().copied().filter(move |&issue| diagnostics_for(issue, selected)).filter_map(move |issue| {
        let kind = match issue.kind {
            Issue::LayoutAxisConflict => 0,
            Issue::LayoutCycleDetected if issue.entity == selected => 1,
            Issue::LayoutCycleDetected => 2,
            Issue::UnsupportedCanvasRootFitter => 3,
        };
        let index = counts[kind];
        counts[kind] += 1;
        (kind != 3 || index == 0).then_some((index, issue))
    })
}

pub(crate) fn diagnostic_buttons(issue: ContentFitIssue, selected: Entity) -> &'static [&'static str] {
    match issue.kind {
        Issue::LayoutAxisConflict => &["Btn_FitterSetUnconstrained", "Btn_FitterSelectParent"],
        Issue::LayoutCycleDetected if issue.entity == selected => &["Btn_FitterSelectCycleParent", "Btn_FitterUseFixedAnchor"],
        Issue::LayoutCycleDetected => &["Btn_FitterSelectCycleChild", "Btn_FitterFixChildAnchor"],
        Issue::UnsupportedCanvasRootFitter => &["Btn_FitterDisable"],
    }
}

fn diagnostic_command(issue: ContentFitIssue, selected: Entity, name: &str, index: usize) -> Option<&'static str> {
    diagnostic_buttons(issue, selected).iter().copied().find(|base| diagnostic_id(base, index) == name)
}

pub(super) fn handle(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    let pick = PICKERS.iter().position(|&id| id == name);
    let option = name.strip_prefix("CanvasPick_").and_then(|key| key.rsplit_once('_'))
        .and_then(|(key, value)| Some((PICKERS.iter().position(|&id| id == key)?, *VALUES.get(value.parse::<usize>().ok()?)?)));
    if !matches!(name, MENU | ENABLE | SETUP | TEXT | BAKE | "FitterMenu_Reset" | "FitterMenu_Remove")
        && !name.starts_with("Btn_Fitter") && pick.is_none() && option.is_none() { return false; }
    let targets = state.inspected_entities();
    if targets.is_empty() || targets.len() > 1 && (matches!(name, BAKE | TEXT | SETUP) || name.starts_with("Btn_Fitter")) { return true; }
    if name.starts_with("Btn_FitterSelect") {
        if state.is_playing { return true; }
    } else if !targets.iter().all(|&e| components::editable(state, e, Kind::ContentSizeFitter) && !crate::inspector_2d_actions::object_locked(state, &app.world, e)) {
        return true;
    }
    match name {
        TEXT => { if let Some(axes) = text_axes(app, entity) { add(state, app, entity, axes); } }
        SETUP => { setup(state, app, entity); }
        MENU => {
            crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CompContext, MENU);
            state.context_comp = Some(Kind::ContentSizeFitter);
        }
        BAKE => {
            if bake(state, app, entity).is_none() { state.status_message = "Fitted layout preview is unavailable for Bake".into(); }
        }
        _ if name.starts_with("Btn_Fitter") => { diagnostic_action(state, app, entity, name); }
        "FitterMenu_Reset" | "FitterMenu_Remove" => {
            state.context_comp = Some(Kind::ContentSizeFitter);
            components::context(if name == "FitterMenu_Reset" { "CompCtx_Reset" } else { "CompCtx_Remove" }, state, app, entity);
        }
        ENABLE => {
            let enabled = !targets.iter().all(|&e| app.world.get::<ContentSizeFitter>(e).is_some_and(|v| v.enabled));
            apply(state, app, Kind::ContentSizeFitter, |world, e| Some(Value::ContentSizeFitter(ContentSizeFitter { enabled, ..*world.get::<ContentSizeFitter>(e)? })));
        }
        _ => {
            if !targets.iter().all(|&e| app.world.get::<ContentSizeFitter>(e).is_some_and(|v| v.enabled)) { return true; }
            if let Some(axis) = pick {
                state.canvas_picker = Some(PICKERS[axis].into());
                state.canvas_picker_page = 0;
                state.open_menu = OpenMenu::CanvasPicker;
            } else if let Some((axis, mode)) = option {
                apply(state, app, Kind::ContentSizeFitter, |world, e| {
                    let mut fitter = *world.get::<ContentSizeFitter>(e)?;
                    set_mode(&mut fitter, axis, mode);
                    Some(Value::ContentSizeFitter(fitter))
                });
            }
        }
    }
    true
}
