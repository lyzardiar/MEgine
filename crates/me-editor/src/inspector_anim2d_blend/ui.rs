use super::*;
use crate::{inspector_anim2d::{self as anim, CYAN}, kit, theme_ext::pk};
use me_scene::animation_2d::AnimationRuntime2D;
use me_ui::{FontKind, UiNodeId, UiTree, WidgetKind};

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4], width: f32) -> UiNodeId {
    let text = kit::text(tree, id, value, 11.0, color, FontKind::Sans, Some(width));
    tree.add_child(parent, text);
    text
}

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, value: &str, width: f32, dropdown: bool) -> UiNodeId {
    let node = kit::text_btn(tree, state, id, None, value, dropdown, 22.0, true, false, pk::TEXT);
    let node_data = tree.get_mut(node).unwrap();
    node_data.accessible_label = Some(value.into());
    let mut style = node_data.style.clone();
    style.width = Some(width);
    style.clip_children = true;
    tree.set_style(node, style);
    tree.add_child(parent, node);
    node
}

fn issue(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, controls: &[&str], width: f32) {
    if let Some((field, reason)) = &state.animator2d.blend.error && controls.contains(&field.as_str()) {
        for (index, line) in reason.lines().enumerate() {
            let id = if index == 0 { "AnimBt::error".into() } else { format!("AnimBt::error_{index}") };
            label(tree, parent, &id, &format!("{} {line}", if index == 0 { "!" } else { " " }), pk::ERR, width);
        }
    }
}

pub(super) fn clip_name(clip: &ClipRef) -> &str {
    clip.path.rsplit('/').next().map(|name| name.strip_suffix(".anim2d.ron").unwrap_or(name))
        .filter(|name| !name.is_empty()).unwrap_or(if clip.guid.is_zero() { "Choose clip" } else { "2D clip" })
}

pub(crate) fn build(tree_ui: &mut UiTree, state: &EditorState, app: &App, parent: UiNodeId, node: &AnimatorStateNode, width: f32) {
    if state.is_playing {
        readout(tree_ui, state, app, parent, node, width);
        return;
    }
    let blend = tree(state, node);
    let draft = state.animator2d.blend.draft.is_some() && !state.animator2d.blend.adding;
    let narrow = width < 195.0;
    let mode = kit::row(tree_ui, "AnimBt::mode", 22.0, 4.0, [0.0, 0.0]);
    label(tree_ui, mode, "AnimBt::motionLabel", "Motion", pk::HI, 44.0);
    button(tree_ui, state, mode, "AnimBtMotion", if blend.is_some() { "1D Blend Tree" } else { "Clip" }, width - 48.0, true);
    tree_ui.add_child(parent, mode);
    let Some(blend) = blend else {
        anim::animator_state(tree_ui, state, parent, node.motion_2d.as_ref(), width);
        return;
    };

    if draft { label(tree_ui, parent, "AnimBt::draft", "New Blend Tree", pk::HI, width); }
    let param = if blend.parameter.is_empty() { "Select parameter" } else { &blend.parameter };
    let float_row = if narrow { parent } else { kit::row(tree_ui, "AnimBt::floatRow", 22.0, 4.0, [0.0, 0.0]) };
    label(tree_ui, float_row, "AnimBt::floatLabel", "Float", pk::MUTED, 44.0);
    button(tree_ui, state, float_row, "AnimBtParam", param, if narrow { width } else { width - 48.0 }, true);
    if !narrow { tree_ui.add_child(parent, float_row); }
    issue(tree_ui, state, parent, &["AnimBtParam"], width);
    if controller(state, app).is_some_and(|ctrl| !ctrl.parameters.iter().any(|param| valid_float(&ctrl.parameters, &param.name))) {
        label(tree_ui, parent, "AnimBt::noFloat", "Add a valid Float parameter", pk::WARN, width);
        label(tree_ui, parent, "AnimBt::paramsHint", "in Params.", pk::WARN, width);
    }
    if !narrow { label(tree_ui, parent, "AnimBt::rows", "Threshold   Clip", pk::MUTED, width); }
    for (row, child) in blend.children.iter().enumerate() {
        let threshold = format!("Input_AnimBtThreshold_{row}");
        let clip = format!("AnimBtClip_{row}");
        let remove = format!("AnimBtRemove_{row}");
        let line = kit::row(tree_ui, format!("AnimBt::row_{row}"), 22.0, 4.0, [0.0, 0.0]);
        if narrow { label(tree_ui, line, "AnimBt::thresholdLabel", "Threshold", pk::MUTED, width - 88.0); }
        let value = state.animator2d.blend.error.as_ref().filter(|(field, _)| field == &threshold)
            .and(state.animator2d.blend.rejected_threshold.as_ref()).cloned().unwrap_or_else(|| child.threshold.to_string());
        anim::field(tree_ui, state, line, &threshold, 56.0, &value);
        let field = *tree_ui.get(line).unwrap().children.last().unwrap();
        tree_ui.get_mut(field).unwrap().accessible_label = Some(format!("Threshold {value}"));
        if !narrow { button(tree_ui, state, line, &clip, clip_name(&child.clip), width - 88.0, true); }
        let remove_node = button(tree_ui, state, line, &remove, "×", 24.0, false);
        tree_ui.get_mut(remove_node).unwrap().accessible_label = Some(format!("Remove {} · {}", child.threshold, clip_name(&child.clip)));
        tree_ui.add_child(parent, line);
        issue(tree_ui, state, parent, &[&threshold, &remove], width);
        if narrow {
            let slot = kit::row(tree_ui, format!("AnimBt::clipRow_{row}"), 22.0, 4.0, [0.0, 0.0]);
            label(tree_ui, slot, "AnimBt::clipLabel", "Clip", pk::MUTED, 32.0);
            button(tree_ui, state, slot, &clip, clip_name(&child.clip), width - 36.0, true);
            tree_ui.add_child(parent, slot);
        }
        issue(tree_ui, state, parent, &[&clip], width);
    }
    button(tree_ui, state, parent, "AnimBtAdd", "+ Add Child", 110.0, false);
    issue(tree_ui, state, parent, &["AnimBtAdd"], width);
    if draft {
        let footer = kit::row(tree_ui, "AnimBt::footer", 22.0, 4.0, [0.0, 0.0]);
        button(tree_ui, state, footer, "AnimBtApply", "Apply", (width - 4.0) * 0.5, false);
        button(tree_ui, state, footer, "AnimBtCancel", "Cancel", (width - 4.0) * 0.5, false);
        tree_ui.add_child(parent, footer);
    }
    if let Some(clip) = &node.motion_2d { label(tree_ui, parent, "AnimBt::fallback", &format!("Fallback  {}", clip_name(clip)), pk::MUTED, width); }
}

pub(crate) fn parameter(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, index: usize, param: &AnimatorParam, width: f32) {
    let name = format!("Input_AnimBtName_{index}");
    let default = format!("Input_AnimBtDefault_{index}");
    let kind = format!("AnimBtType_{index}");
    let delete = format!("AnimBtDelete_{index}");
    let header = kit::row(tree, format!("AnimBt::param_{index}"), 22.0, 4.0, [0.0, 0.0]);
    anim::field(tree, state, header, &name, width - 106.0, &anim::short(&param.name, ((width - 114.0) / 6.5).max(4.0) as usize));
    button(tree, state, header, &kind, param.value.kind_badge(), 72.0, true);
    button(tree, state, header, &delete, "−", 26.0, false);
    tree.add_child(parent, header);
    match param.value {
        AnimatorParamValue::Float(value) => anim::field(tree, state, parent, &default, width, &value.to_string()),
        AnimatorParamValue::Int(value) => anim::field(tree, state, parent, &default, width, &value.to_string()),
        AnimatorParamValue::Bool(value) => crate::insp_widgets::checkbox_row(tree, parent, &format!("AnimParamToggle_{index}"), "Default", value),
        AnimatorParamValue::Trigger(value) => { label(tree, parent, "AnimBt::trigger", if value { "Armed" } else { "Unarmed" }, pk::MUTED, width); }
    }
    issue(tree, state, parent, &[&name, &kind, &delete, &default], width);
}

fn readout(tree: &mut UiTree, state: &EditorState, app: &App, parent: UiNodeId, node: &AnimatorStateNode, width: f32) {
    label(tree, parent, "AnimBt::liveHeader", "Play · Read Only", pk::HI, width);
    let Some(authored) = &node.blend_tree_1d else {
        label(tree, parent, "AnimBt::liveClip", node.motion_2d.as_ref().map_or("Empty Pose", clip_name), pk::TEXT, width);
        return;
    };
    let runtime = app.world.get_resource::<AnimationRuntime2D>();
    let frame = state.inspected_entity().and_then(|entity| runtime?.animator_fixed_frame(entity));
    let mut frames = frame.into_iter().flat_map(|frame| &frame.trees).filter(|frame| frame.state == node.name).peekable();
    if frames.peek().is_none() {
        label(tree, parent, "AnimBt::inactive", "No active tree sample", pk::MUTED, width);
    }
    for sample in frames {
        let role = format!("{:?}", sample.role);
        let narrow = width < 195.0;
        let step = runtime.map_or(0, AnimationRuntime2D::steps);
        label(tree, parent, &format!("AnimBt::live{role}"), &format!("F{step} · {} = {}", sample.parameter, sample.parameter_effective), pk::HI, width);
        if !matches!(sample.parameter_input, Some(AnimatorParamValue::Float(value)) if value == sample.parameter_effective) {
            let input = sample.parameter_input.as_ref().map_or("missing".into(), |input| format!("{input:?}"));
            label(tree, parent, &format!("AnimBt::live{role}Input"), &format!("Input  {input}"), pk::WARN, width);
        }
        let name = |child: &me_scene::animation_2d::BlendTreeChildFrame2D| authored.children.get(child.index)
            .filter(|row| row.clip.guid == child.clip || row.clip.guid.is_zero()).map_or_else(|| child.clip.to_string(), |row| clip_name(&row.clip).into());
        if let Some(child) = sample.children.iter().find(|child| child.dominant) {
            let clip = name(child);
            let timing = format!("Threshold {} · tick {}", child.threshold, child.local_tick);
            if narrow {
                label(tree, parent, &format!("AnimBt::dominant{role}"), &format!("Dominant {clip}"), CYAN, width);
                label(tree, parent, &format!("AnimBt::timing{role}"), &timing, CYAN, width);
            } else {
                label(tree, parent, &format!("AnimBt::dominant{role}"), &format!("{} · Dominant {clip}", timing), CYAN, width);
            }
        }
        for child in &sample.children {
            let color = if child.dominant { CYAN } else { pk::TEXT };
            let id = format!("AnimBtSample_{role}_{}", child.index);
            let value = format!("{} · {}", child.threshold, name(child));
            let weight = format!("{:.1}%{}", child.weight * 100.0, if child.dominant { " · Dominant" } else { "" });
            let clip_node = if narrow {
                let clip = label(tree, parent, &id, &value, color, width);
                label(tree, parent, &format!("AnimBt::weight{role}_{}", child.index), &format!("Weight {weight}"), color, width);
                clip
            } else {
                let row = kit::row(tree, format!("AnimBt::liveRow_{role}_{}", child.index), 16.0, 4.0, [0.0, 0.0]);
                let clip = label(tree, row, &id, &value, color, width - 112.0);
                label(tree, row, "AnimBt::sampleWeight", &weight, color, 108.0);
                tree.add_child(parent, row);
                clip
            };
            tree.get_mut(clip_node).unwrap().accessible_label = Some(value);
        }
    }
}

pub(crate) fn tooltip(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [width, height]: [f32; 2]) -> bool {
    if state.open_menu != OpenMenu::None { return false; }
    let Some(view) = crate::workspace::find_rect(tree, "AnimatorSidebar") else { return false };
    let focus = state.animator2d.blend.focus.as_deref().filter(|_| state.focus_panel == FocusPanel::Animator);
    let candidate = [Some(state.hovered.as_str()), focus].into_iter().flatten().find_map(|id| {
        if id != "AnimBtParam" && !id.starts_with("AnimBtClip_") && !id.starts_with("AnimBtRemove_") && !id.starts_with("AnimBtSample_") { return None; }
        let (_, node) = tree.iter().find(|(_, node)| node.name == id)?;
        let rect = node.computed_rect;
        if rect.y < view.y || rect.y + rect.height > view.y + view.height { return None; }
        let text = node.accessible_label.as_ref()?;
        let needed = kit::measure(text, 12.0, FontKind::Sans) + 32.0;
        (needed > rect.width).then_some((text.clone(), rect, needed))
    });
    let Some((text, rect, needed)) = candidate else { return false };
    let w = needed.min(width);
    let x = rect.x.clamp(0.0, (width - w - 4.0).max(0.0));
    let y = (rect.y + rect.height + 4.0).min(height - 22.0);
    let tip = tree.spawn("AnimBt::tooltip", WidgetKind::Label { text, font_size: 12.0 }, me_ui::UiStyle {
        absolute_pos: Some([x, y]), popup: true, hit_test_transparent: true, width: Some(w), height: Some(22.0), padding: 4.0,
        text_color: pk::HI, fill_color: pk::POPOVER, border_width: 1.0, border_color: pk::INPUT_BORDER, ellipsis: true, ..Default::default()
    });
    tree.add_child(root, tip);
    true
}

pub(crate) fn layout(tree: &mut UiTree, state: &EditorState) -> bool {
    let sidebar = &state.animator2d.blend;
    let mut controls = sidebar.controls.borrow_mut();
    controls.clear();
    let Some(view) = crate::workspace::find_rect(tree, "AnimatorSidebar") else { return false };
    let Some((content_id, content)) = tree.iter().find(|(_, node)| node.name == "Animator2dSidebarContent") else { return false };
    let max = (content.computed_rect.height - view.height).max(0.0);
    sidebar.scroll_max.set(max);
    let reveal = sidebar.reveal.replace(false);
    let mut next_scroll = sidebar.scroll.get().min(max);
    let mut buttons = Vec::new();
    if !state.is_playing { sidebar_buttons(tree, content_id, &mut buttons); }
    for idx in 1..buttons.len() {
        if let Some(row) = buttons[idx].1.strip_prefix("AnimBtClip_")
            && buttons[idx - 1].1.strip_prefix("AnimBtRemove_") == Some(row) { buttons.swap(idx - 1, idx); }
    }
    let error_end = tree.iter().filter(|(_, node)| node.name.starts_with("AnimBt::error"))
        .map(|(_, node)| node.computed_rect.y + node.computed_rect.height).reduce(f32::max);
    for (id, name, rect) in buttons {
        let issue = sidebar.error.as_ref().filter(|(field, _)| field == &name);
        let invalid = issue.is_some();
        let node = tree.get_mut(id).unwrap();
        if let Some((_, reason)) = issue {
            let label = node.accessible_label.as_deref().unwrap_or(&name);
            node.accessible_label = Some(format!("{label}. {}", reason.replace('\n', " ")));
            node.style.border_color = pk::ERR;
            node.style.border_width = 1.0;
        }
        let style = &mut node.style;
        if state.focus_panel == FocusPanel::Animator && sidebar.focus.as_deref() == Some(&name) {
            if invalid { style.fill_color = [0.24, 0.10, 0.15, 1.0]; }
            style.border_color = CYAN;
            style.border_width = if invalid { 2.0 } else { 1.0 };
            if reveal {
                let end = if invalid { error_end.unwrap_or(rect.y + rect.height) } else { rect.y + rect.height };
                let delta = if rect.y < view.y + 4.0 { rect.y - view.y - 4.0 }
                    else { (end + 4.0 - view.y - view.height).max(0.0) };
                next_scroll = (sidebar.scroll.get() + delta).clamp(0.0, max);
            }
        }
        controls.push(name);
    }
    if sidebar.scroll.replace(next_scroll) == next_scroll { return false; }
    let mut style = tree.get(content_id).unwrap().style.clone();
    style.absolute_pos = Some([0.0, -next_scroll]);
    tree.set_style(content_id, style);
    true
}

fn sidebar_buttons(tree: &UiTree, id: UiNodeId, buttons: &mut Vec<(UiNodeId, String, me_ui::UiRect)>) {
    let Some(node) = tree.get(id) else { return };
    if matches!(node.kind, WidgetKind::Button { .. }) && (node.name.starts_with("AnimBt") || node.name.starts_with("Input_AnimBt")
        || matches!(node.name.as_str(), "Slot_AnimStateMotion2D" | "AnimStateLoopToggle" | "AnimBeginTransBtn" | "AnimSetDefaultBtn")) {
        buttons.push((id, node.name.clone(), node.computed_rect));
    }
    for &child in &node.children { sidebar_buttons(tree, child, buttons); }
}
