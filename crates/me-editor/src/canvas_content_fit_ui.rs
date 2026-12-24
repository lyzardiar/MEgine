//! Native Inspector controls and diagnostics for Canvas content fitting.

use crate::canvas_layout_actions::{content_fit as fit, frame};
use crate::insp_widgets::{compact_inspector_section, component_header_checkable, fmt_num, inspector_available_width, picker_field, prop_row, section_body};
use crate::kit;
use crate::state::{CompKind, EditorState, OpenMenu};
use crate::inspector_actions::{multi_components as components, header::common_for};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{ContentFitMode, ContentSizeFitter, GridConstraint, GridStartAxis, LayoutGroupKind, SceneName, UiLayoutElement, UiLayoutGroup, UiText};
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasLayoutAxisSource as Source, ContentFitIssueKind as Issue};
use me_ui_bridge::canvas_localization::{ResolvedCanvasTexts, effective_ui_text};

pub(super) const FIT_BG: [f32; 4] = [22.0 / 255.0, 32.0 / 255.0, 42.0 / 255.0, 1.0];

pub(crate) fn source_label(source: Source) -> &'static str {
    match source {
        Source::ScreenCanvasRoot => "🖥 Viewport",
        Source::ParentGroup => "🔗 Group",
        Source::SelfFitter => "📐 Fit",
        Source::AspectRatioFitter => "📐 Aspect Ratio Fitter",
        Source::AuthoredRect => "✎ Authored",
    }
}

pub(super) fn wrap(tree: &mut UiTree, body: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let width = (inspector_available_width(tree, body) - 16.0).max(120.0);
    crate::canvas_binding_ui::wrapped_label(tree, body, id, text, color, width);
}

fn lock(tree: &mut UiTree, node: UiNodeId) {
    tree.get_mut(node).unwrap().kind = WidgetKind::Panel;
    tree.set_style(node, UiStyle { border_color: pk::DIM, fill_color: pk::INPUT, ..tree.get(node).unwrap().style });
    let children = tree.get(node).unwrap().children.clone();
    for child in children { tree.set_style(child, UiStyle { text_color: pk::MUTED, ..tree.get(child).unwrap().style }); }
}

pub(crate) fn shortcut(tree: &mut UiTree, state: &EditorState, body: UiNodeId, id: &str, title: &str) {
    let name = if state.is_playing { format!("{id}::readonly") } else { id.into() };
    let button = kit::text_btn(tree, state, &name, None, title, false, 22.0, true, false, pk::IC_CANVAS);
    let in_row = tree.get(body).is_some_and(|node| node.style.direction == FlexDir::Row);
    tree.set_style(button, UiStyle { width: in_row.then_some(0.0), flex_grow: if in_row { 1.0 } else { 0.0 }, ..tree.get(button).unwrap().style });
    if state.is_playing { lock(tree, button); }
    tree.add_child(body, button);
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, targets: &[Entity]) {
    let active = common_for(targets, app, |app, e| app.world.get::<ContentSizeFitter>(e).unwrap().enabled);
    let readonly = targets.iter().any(|&e| !components::editable(state, e, CompKind::ContentSizeFitter));
    let open = !state.canvas_fields_folded.contains(fit::FOLD);
    let width = inspector_available_width(tree, parent);
    let title = if active == Some(false) && width >= 300.0 { "Content Size Fitter (Disabled)" } else { "Content Size Fitter" };
    let check = if readonly { "FitterEnableToggle::readonly" } else { fit::ENABLE };
    let menu = if readonly { "CompMenu_ContentSizeFitter::readonly" } else { fit::MENU };
    component_header_checkable(tree, state, parent, fit::FOLD, check, active, Some((ic::MAXIMIZE_2, pk::IC_CANVAS)), title, open, menu);
    let header = *tree.get(parent).unwrap().children.last().unwrap();
    if readonly {
        for index in [1, 4] { lock(tree, tree.get(header).unwrap().children[index]); }
    }
    if active == Some(false) && width < 300.0 {
        crate::inspector_2d::label(tree, parent, "Fold_ContentSizeFitter::disabled", "(Disabled)", pk::MUTED);
    }
    if !open { return; }
    let body = section_body(tree, "Fold_ContentSizeFitterBody");
    tree.add_child(parent, body);
    compact_inspector_section(tree, body, width);
    let current = frame(&app.world);
    for (axis, id) in fit::PICKERS.into_iter().enumerate() {
        let label = ["Horizontal Fit", "Vertical Fit"][axis];
        let row = if width < 260.0 {
            let caption = kit::text(tree, format!("{id}::caption"), label, 12.0, pk::TEXT, FontKind::Sans, None);
            tree.set_style(caption, UiStyle { height: Some(16.0), ..tree.get(caption).unwrap().style });
            tree.add_child(body, caption);
            let row = kit::row(tree, format!("{id}::row"), 24.0, 0.0, [0.0; 2]);
            tree.add_child(body, row);
            row
        } else { prop_row(tree, body, &format!("{id}::row"), label) };
        let editable = active == Some(true) && !readonly;
        let name = if editable { id.to_owned() } else { format!("{id}::readonly") };
        let showing = editable && state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
        let value = common_for(targets, app, |app, e| fit::mode(*app.world.get::<ContentSizeFitter>(e).unwrap(), axis));
        let picker = picker_field(tree, state, &name, None, value.map(fit::caption).unwrap_or("—"), showing);
        if !editable { lock(tree, picker); }
        if current.is_some_and(|frame| frame.content_fit_issues().iter().any(|issue| targets.contains(&issue.entity) && issue.axis == axis && issue.kind == Issue::LayoutAxisConflict)) {
            tree.set_style(picker, UiStyle { border_color: pk::WARN, ..tree.get(picker).unwrap().style });
        }
        tree.add_child(row, picker);
    }
    let &[entity] = targets else { return };
    let fitter = app.world.get::<ContentSizeFitter>(entity).unwrap();
    let summary = tree.spawn("FitterResolvedSummary::card", WidgetKind::Panel, UiStyle { gap: 3.0, fill_color: FIT_BG, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(body, summary);
    for axis in 0..2 {
        let prefix = ["Axis X (Pass 1→2)", "Axis Y (Pass 3→4)"][axis];
        let message = current.and_then(|frame| frame.layout_axis(entity, axis)).map_or_else(|| format!("{prefix}: Preview unavailable"), |info| {
            format!("{prefix}: Min {} · Pref {} → Final {} px ({})", fmt_num(info.min_size), fmt_num(info.preferred_size), fmt_num(info.final_size), source_label(info.source))
        });
        wrap(tree, summary, ["FitterResolvedSummary", "FitterResolvedSummary::axis_y"][axis], &message, pk::MUTED);
    }
    diagnostics(tree, app, state, body, entity, false);
    if fitter.enabled && fitter.horizontal_fit != ContentFitMode::Unconstrained
        && app.world.get::<UiLayoutGroup>(entity).is_some_and(|group| group.enabled && matches!(group.kind, LayoutGroupKind::Grid(grid) if grid.constraint == GridConstraint::Flexible && grid.start_axis == GridStartAxis::Vertical))
    {
        wrap(tree, body, "FitterGridOrderNote", "ℹ Horizontal fit estimates column count from authored height in Pass 1.", pk::MUTED);
    }
}

fn entity_name(world: &World, entity: Option<Entity>) -> &str {
    entity.and_then(|entity| world.get::<SceneName>(entity)).map_or("Object", |name| name.0.as_str())
}

pub(crate) fn diagnostics(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, child_rect: bool) {
    let Some(current) = frame(&app.world) else { return; };
    let width = inspector_available_width(tree, body);
    let mut cards = 0;
    for (index, issue) in fit::diagnostic_rows(current, entity) {
        let cycle_child = issue.kind == Issue::LayoutCycleDetected && issue.entity == entity;
        if cycle_child != child_rect { continue; }
        let axis = ["Horizontal", "Vertical"][issue.axis];
        let parent = entity_name(&app.world, issue.parent);
        let child = entity_name(&app.world, Some(issue.entity));
        let (color, message, labels) = match issue.kind {
            Issue::LayoutAxisConflict => (pk::WARN, format!("⚠ LayoutAxisConflict ({axis}) — Parent '{parent}' controls {axis} size; Fitter on {axis} is ignored."),
                vec![format!("Set {axis} Unconstrained"), "Select Parent Group".into()]),
            Issue::LayoutCycleDetected if cycle_child => (pk::ERR, format!("⚠ LayoutCycleDetected — Stretches on {axis} inside auto-fit parent '{parent}' (fallback size used)."),
                vec!["Select Auto-Fit Parent".into(), "Use Fixed Anchor".into()]),
            Issue::LayoutCycleDetected => (pk::ERR, format!("⚠ LayoutCycleDetected — Child '{child}' stretches on {axis} inside auto-fit parent (fallback size used)."),
                vec![format!("Select '{child}'"), "Convert Child to Fixed Anchor".into()]),
            Issue::UnsupportedCanvasRootFitter => (pk::WARN, "⚠ UnsupportedCanvasRootFitter — ScreenSpace Canvas size is fixed by viewport (WorldSpace supported).".into(),
                vec!["Disable Fitter".into()]),
        };
        let id = if child_rect { "RectFitterDiagBanner" } else { "FitterDiagBanner" };
        let card = tree.spawn(format!("{id}::card_{cards}"), WidgetKind::Panel, UiStyle {
            border_width: 1.0, border_color: color, fill_color: FIT_BG, corner_radius: 4.0,
            pad: Some([4.0, 4.0, 4.0, 4.0]), gap: 4.0, flex_shrink: 0.0, ..Default::default()
        });
        tree.add_child(body, card);
        let wrap_width = (width - 24.0).max(120.0);
        crate::canvas_binding_ui::wrapped_label(tree, card, &fit::diagnostic_id(id, cards), &message, color, wrap_width);
        let total = labels.iter().map(|label| kit::measure(label, 12.0, FontKind::Sans) + 18.0).sum::<f32>();
        let buttons = if width < 260.0 || total + 4.0 > wrap_width { card } else {
            let row = kit::row(tree, format!("{id}::actions_{cards}"), 22.0, 4.0, [0.0; 2]);
            tree.add_child(card, row);
            row
        };
        for (base, label) in fit::diagnostic_buttons(issue, entity).iter().zip(labels) {
            shortcut(tree, state, buttons, &fit::diagnostic_id(base, index), &label);
        }
        cards += 1;
    }
}

pub(crate) fn text_intrinsic(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, text: &UiText) {
    let width = crate::sprite_authoring_ui::inner_width(tree, body);
    if let Some(frame) = frame(&app.world) {
        let locale = app.world.get_resource::<ResolvedCanvasTexts>().and_then(|texts| texts.get(entity)).and_then(|result| result.locale.as_deref());
        let prefix = locale.map_or_else(|| "Intrinsic".to_owned(), |locale| format!("Intrinsic [{locale}]"));
        let summary = if effective_ui_text(&app.world, entity).unwrap_or(&text.text).is_empty() {
            Some(format!("{prefix}: 0 × 0 px (Empty text)"))
        } else {
            frame.text_intrinsic(entity).map(|measure| {
                let lines = if measure.line_count == 1 { "line" } else { "lines" };
                let [w, h, line] = [measure.preferred_width, measure.preferred_height, measure.line_height].map(fmt_num);
                if text.wrap && let Some(axis) = frame.layout_axis(entity, 0) {
                    format!("{prefix} @ W {} px: {} {lines} × {line} px = Pref H {h} px (Natural W: {w} px)", fmt_num(axis.final_size), measure.line_count)
                } else { format!("{prefix} (Unwrapped): {w} × {h} px ({} {lines})", measure.line_count) }
            })
        };
        if let Some(summary) = summary {
            crate::canvas_binding_ui::wrapped_label(tree, body, "UiTextIntrinsicSummary", &summary, pk::MUTED, width);
        }
    }
    if app.world.get::<UiLayoutElement>(entity).is_some_and(|element| element.preferred_width.is_some() || element.preferred_height.is_some()) {
        crate::canvas_binding_ui::wrapped_label(tree, body, "UiTextIntrinsicSummary::override", "Overridden by Layout Element Preferred Size", pk::MUTED, width);
    }
    if fit::text_axes(app, entity).is_some() { shortcut(tree, state, body, fit::TEXT, "Fit Rect to Text"); }
}
