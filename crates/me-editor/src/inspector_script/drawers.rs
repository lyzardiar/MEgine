//! PropertyDrawer controls and multi-level nested group folding for Script Inspector.

use super::{ROW_PAD, ScriptFieldSchema, ScriptSlot, Value, actions, build_field, button, column, focus, inspector_style, kit, pk, wrapped};
use crate::{insp_widgets::fmt_num, state::{EditorState, FocusedInput}, theme_ext::hex};
use me_app::App;
use me_ecs::Entity;
use me_script::ScriptSchema;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::collections::HashMap;

const MAX_GROUP_DEPTH: usize = 3;
const MULTILINE_MIN_H: f32 = 56.0;
const MULTILINE_MAX_H: f32 = 112.0;
const OPTION_ACTIVE: [f32; 4] = hex(0x2B4C6F);
const DISABLED_FILL: [f32; 4] = hex(0x222222);
const DISABLED_BORDER: [f32; 4] = hex(0x303030);

pub(super) fn has_options(field: &ScriptFieldSchema, value: &Value) -> bool {
    !field.inspector.options.is_empty() && matches!(value, Value::Str(_) | Value::I32(_) | Value::F32(_))
}

pub(super) fn has_slider(field: &ScriptFieldSchema, value: &Value) -> bool {
    field.inspector.slider
        && matches!(value, Value::I32(_) | Value::F32(_))
        && matches!((field.inspector.min, field.inspector.max), (Some(min), Some(max)) if min.is_finite() && max.is_finite() && min < max)
}

pub(super) fn is_multiline(field: &ScriptFieldSchema, value: &Value) -> bool {
    (field.inspector.multiline || field.inspector.text_area.is_some())
        && matches!(value, Value::Str(_))
        && !has_options(field, value)
}

fn text_area_bounds(field: &ScriptFieldSchema) -> (f32, f32, usize) {
    if let Some((min_l, max_l)) = field.inspector.text_area {
        let min_h = (min_l as f32 * 18.0 + 12.0).clamp(48.0, 260.0);
        let max_h = (max_l.max(min_l) as f32 * 18.0 + 12.0).clamp(min_h, 260.0);
        (min_h, max_h, min_l.max(1) as usize)
    } else {
        (MULTILINE_MIN_H, MULTILINE_MAX_H, 1)
    }
}

/// Renders schema fields inside up to 3 levels of collapsible `/`-delimited group sections.
pub(super) fn build_grouped_fields(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    body: UiNodeId,
    width: f32,
    entity: Entity,
    slot: &ScriptSlot,
    schema: &ScriptSchema,
) {
    let id = slot.slot_id;
    let mut parent_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
    for field in &schema.fields {
        if field.inspector.hide_in_inspector { continue; }
        let Some(raw_group) = field.inspector.group.as_deref() else { continue };
        let segs: Vec<&str> = raw_group.split('/').map(str::trim).filter(|s| !s.is_empty()).take(MAX_GROUP_DEPTH).collect();
        let mut p = String::new();
        for seg in segs.iter().take(segs.len().saturating_sub(1)) {
            if !p.is_empty() { p.push('/'); }
            p.push_str(seg);
            parent_paths.insert(p.clone());
        }
    }
    // Maps normalized group path (e.g. "Combat/Damage") to Some(body_id) when expanded, None when folded.
    let mut groups: HashMap<String, Option<UiNodeId>> = HashMap::new();
    for field in &schema.fields {
        if field.inspector.hide_in_inspector { continue; }
        let Some(raw_group) = field.inspector.group.as_deref() else {
            build_field(tree, app, state, body, width, entity, slot, field);
            continue;
        };
        let segments: Vec<&str> = raw_group
            .split('/')
            .map(str::trim)
            .filter(|seg| !seg.is_empty())
            .take(MAX_GROUP_DEPTH)
            .collect();
        if segments.is_empty() {
            build_field(tree, app, state, body, width, entity, slot, field);
            continue;
        }
        let mut parent = body;
        let mut path = String::new();
        let mut visible = true;
        let mut depth = 0usize;
        let last_idx = segments.len() - 1;
        for (seg_idx, seg) in segments.into_iter().enumerate() {
            let is_leaf = seg_idx == last_idx;
            if !path.is_empty() { path.push('/'); }
            path.push_str(seg);
            if let Some(&cached) = groups.get(&path) {
                match cached {
                    Some(group_body) => {
                        parent = group_body;
                        depth += 1;
                    }
                    None => {
                        visible = false;
                        break;
                    }
                }
                continue;
            }
            let open = !state.script_ui.folded_groups.contains(&(entity, id, path.clone()));
            let pure_leaf = is_leaf && !parent_paths.contains(&path);
            let container_id = if pure_leaf { format!("ScriptFieldGroup_{id}_{}", field.name) } else { format!("ScriptFieldGroupPath_{id}_{path}") };
            let container = column(tree, &container_id, 3.0, 0.0);
            if depth > 0 {
                let s = tree.get(container).unwrap().style;
                tree.set_style(container, UiStyle {
                    pad: Some([8.0, 0.0, 0.0, 0.0]),
                    border_color: inspector_style::EDGE,
                    border_width: 0.0,
                    ..s
                });
            }
            tree.add_child(parent, container);

            let fold_id = format!("ScriptGrpFold_{id}_{path}");
            let header = kit::row(tree, &fold_id, 22.0, 4.0, [4.0, 0.0]);
            let hs = tree.get(header).unwrap().style;
            let hovered = state.hovered == fold_id;
            tree.set_style(header, UiStyle {
                fill_color: if hovered { inspector_style::HEADER_HOVER } else { inspector_style::GROUP },
                corner_radius: 2.0,
                ..hs
            });
            tree.get_mut(header).unwrap().kind = WidgetKind::Button { label: String::new(), hovered, pressed: false };
            tree.get_mut(header).unwrap().accessible_label = Some(format!("{} ({})", seg, if open { "Expanded" } else { "Folded" }));
            let chev = kit::icon(
                tree,
                format!("{fold_id}::chev"),
                if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT },
                11.0,
                pk::MUTED,
            );
            tree.add_child(header, chev);
            let title_id = if is_leaf { format!("ScriptFieldGroupTitle_{id}_{}::0", field.name) } else { format!("{fold_id}::lbl") };
            let title = kit::text(
                tree,
                title_id,
                seg,
                11.5,
                pk::HI,
                FontKind::SansSemibold,
                Some((width - 2.0 * ROW_PAD - 24.0 - depth as f32 * 8.0).max(24.0)),
            );
            tree.add_child(header, title);
            tree.add_child(container, header);
            focus(tree, state, header, true);

            if open {
                let inner = column(tree, &format!("ScriptFieldGroupBody_{id}_{path}"), 2.0, 0.0);
                tree.add_child(container, inner);
                groups.insert(path.clone(), Some(inner));
                parent = inner;
                depth += 1;
            } else {
                groups.insert(path.clone(), None);
                visible = false;
                break;
            }
        }
        if visible {
            let effective_width = (width - depth as f32 * 8.0).max(140.0);
            build_field(tree, app, state, parent, effective_width, entity, slot, field);
        }
    }
}

/// Renders `space` and `header` decorators above a field.
pub(super) fn decorators(tree: &mut UiTree, parent: UiNodeId, width: f32, id: u32, field: &ScriptFieldSchema) {
    let name = &field.name;
    if field.inspector.space.is_finite() && field.inspector.space > 0.0 {
        let h = field.inspector.space.clamp(0.0, 64.0);
        let spacer = tree.spawn(
            format!("ScriptFieldSpace_{id}_{name}"),
            WidgetKind::Panel,
            UiStyle { height: Some(h), flex_shrink: 0.0, hit_test_transparent: true, ..Default::default() },
        );
        tree.add_child(parent, spacer);
    }
    if let Some(header) = field.inspector.header.as_deref().filter(|text| !text.is_empty()) {
        let block = column(tree, &format!("ScriptFieldHeader_{id}_{name}"), 2.0, 0.0);
        let bs = tree.get(block).unwrap().style;
        tree.set_style(block, UiStyle { pad: Some([0.0, 3.0, 0.0, 1.0]), ..bs });
        let line = kit::hline(tree, format!("ScriptFieldHeader_{id}_{name}::line"));
        tree.get_mut(line).unwrap().style.fill_color = inspector_style::EDGE;
        tree.add_child(block, line);
        let label_w = (width - 2.0 * ROW_PAD).max(24.0);
        let title = kit::text(
            tree,
            format!("ScriptFieldHeader_{id}_{name}::lbl"),
            header,
            11.5,
            pk::HI,
            FontKind::SansSemibold,
            Some(label_w),
        );
        tree.add_child(block, title);
        tree.add_child(parent, block);
    }
}

pub(super) fn value_height(
    state: &EditorState,
    target: &super::FieldTarget,
    field: &ScriptFieldSchema,
    value: &Value,
    editable: bool,
    narrow: bool,
) -> f32 {
    if is_multiline(field, value) {
        let (min_h, max_h, min_lines) = text_area_bounds(field);
        let line_h = if field.inspector.text_area.is_some() { 18.0 } else { 15.0 };
        let draft_target = super::DraftTarget::Field(target.clone());
        let draft = state.script_ui.draft.as_ref()
            .filter(|d| editable && d.target == draft_target && state.focused_input == FocusedInput::InspectorScript);
        if let Some(d) = draft {
            let lines = if state.ime_preedit.is_empty() {
                d.text.split('\n').count().max(min_lines) as f32
            } else {
                format!("{}{}", d.text, state.ime_preedit).split('\n').count().max(min_lines) as f32
            };
            return (lines * line_h + 12.0).clamp(min_h, max_h);
        }
        if let Value::Str(text) = value {
            let lines = text.split('\n').count().max(min_lines) as f32;
            return (lines * line_h + 12.0).clamp(min_h, max_h);
        }
        return min_h;
    }
    super::value_height(value, narrow)
}

/// Renders custom PropertyDrawer inline controls. Returns `true` when it handled the value.
pub(super) fn build_value(
    tree: &mut UiTree,
    state: &EditorState,
    row: UiNodeId,
    width: f32,
    narrow: bool,
    field: &ScriptFieldSchema,
    target: &super::FieldTarget,
    value: &Value,
    editable: bool,
) -> bool {
    let suffix = target.suffix();
    if has_options(field, value) {
        build_dropdown_trigger(tree, state, row, field, target, value, editable);
        return true;
    }
    if has_slider(field, value) {
        if !narrow {
            build_slider_track(tree, state, row, field, &suffix, value, editable);
            button(tree, state, row, &format!("ScriptSliderDec_{suffix}"), "", Some(ic::MINUS), Some(22.0), editable);
            button(tree, state, row, &format!("ScriptSliderInc_{suffix}"), "", Some(ic::PLUS), Some(22.0), editable);
        }
        let text = match value {
            Value::I32(v) => v.to_string(),
            Value::F32(v) => fmt_num(*v),
            _ => unreachable!(),
        };
        super::input_box(tree, state, row, super::DraftTarget::Field(target.clone()), &text, None, false, editable);
        return true;
    }
    if is_multiline(field, value) {
        if let Value::Str(text) = value {
            build_multiline(tree, state, row, width, field, target, text, editable);
            return true;
        }
    }
    false
}

/// Renders companion rows placed below the property row (dropdown menu list or narrow-width slider).
pub(super) fn after_property(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    width: f32,
    narrow: bool,
    field: &ScriptFieldSchema,
    target: &super::FieldTarget,
    value: &Value,
    editable: bool,
) {
    let suffix = target.suffix();
    if has_options(field, value) && editable {
        let key = actions::dropdown_key(target);
        if state.script_ui.open_dropdown.as_ref() == Some(&key) {
            build_dropdown_list(tree, state, parent, width, field, &suffix, value, editable);
        }
    }
    if has_slider(field, value) && narrow {
        let sub = kit::row(tree, format!("ScriptSliderRow_{suffix}"), 22.0, 4.0, [5.0, 0.0]);
        build_slider_track(tree, state, sub, field, &suffix, value, editable);
        button(tree, state, sub, &format!("ScriptSliderDec_{suffix}"), "", Some(ic::MINUS), Some(22.0), editable);
        button(tree, state, sub, &format!("ScriptSliderInc_{suffix}"), "", Some(ic::PLUS), Some(22.0), editable);
        tree.add_child(parent, sub);
    }
}

fn format_value(value: &Value) -> String {
    match value {
        Value::Str(s) => s.clone(),
        Value::I32(v) => v.to_string(),
        Value::F32(v) => fmt_num(*v),
        _ => super::describe(value),
    }
}

fn build_dropdown_trigger(
    tree: &mut UiTree,
    state: &EditorState,
    row: UiNodeId,
    field: &ScriptFieldSchema,
    target: &super::FieldTarget,
    value: &Value,
    editable: bool,
) {
    let suffix = target.suffix();
    let btn_id = format!("ScriptOptBtn_{suffix}");
    let matched = field.inspector.options.iter().find(|opt| &opt.value == value);
    let invalid = matched.is_none();
    let label_text = match matched {
        Some(opt) => opt.label.clone(),
        None => format!("{} (Invalid)", format_value(value)),
    };
    let key = actions::dropdown_key(target);
    let open = editable && state.script_ui.open_dropdown.as_ref() == Some(&key);
    let hovered = state.hovered == btn_id;
    let border = if invalid { pk::ERR } else if open { pk::PINK } else if hovered && editable { pk::MUTED } else if editable { pk::INPUT_BORDER } else { DISABLED_BORDER };
    let btn = tree.spawn(
        &btn_id,
        WidgetKind::Button { label: String::new(), hovered, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(24.0),
            gap: 4.0,
            pad: Some([6.0, 0.0, 4.0, 0.0]),
            align_items: Some(Align::Center),
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: border,
            fill_color: if editable { pk::INPUT } else { DISABLED_FILL },
            clip_children: true,
            ..Default::default()
        },
    );
    tree.get_mut(btn).unwrap().accessible_label = Some(if invalid { format!("{label_text} · Select valid option") } else { label_text.clone() });
    let text_color = if invalid { pk::WARN } else if editable { pk::HI } else { pk::MUTED };
    let lbl = kit::text_grow(tree, format!("{btn_id}::lbl"), &label_text, 11.5, text_color, FontKind::Sans);
    tree.add_child(btn, lbl);
    let chev = kit::icon(
        tree,
        format!("{btn_id}::chev"),
        if open { ic::CHEVRON_UP } else { ic::CHEVRON_DOWN },
        11.0,
        if editable { pk::MUTED } else { pk::DIM },
    );
    tree.add_child(btn, chev);
    tree.add_child(row, btn);
    focus(tree, state, btn, editable);
}

fn build_dropdown_list(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    width: f32,
    field: &ScriptFieldSchema,
    suffix: &str,
    current: &Value,
    editable: bool,
) {
    let list_panel = column(tree, &format!("ScriptOptList_{suffix}"), 1.0, 2.0);
    let ls = tree.get(list_panel).unwrap().style;
    tree.set_style(list_panel, UiStyle {
        fill_color: inspector_style::GROUP,
        border_color: pk::INPUT_BORDER,
        border_width: 1.0,
        corner_radius: 3.0,
        ..ls
    });
    let text_w = (width - 2.0 * ROW_PAD - 16.0).max(40.0);
    for (idx, opt) in field.inspector.options.iter().enumerate() {
        let pick_id = format!("ScriptOptPick_{suffix}_{idx}");
        let active = &opt.value == current;
        let hovered = state.hovered == pick_id;
        let item = tree.spawn(
            &pick_id,
            WidgetKind::Button { label: String::new(), hovered, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                height: Some(22.0),
                pad: Some([6.0, 0.0, 6.0, 0.0]),
                align_items: Some(Align::Center),
                corner_radius: 2.0,
                fill_color: if active { OPTION_ACTIVE } else if hovered { inspector_style::HEADER_HOVER } else { [0.0; 4] },
                border_color: if active { pk::INFO } else { [0.0; 4] },
                border_width: if active { 1.0 } else { 0.0 },
                clip_children: true,
                ..Default::default()
            },
        );
        let lbl = kit::text(
            tree,
            format!("{pick_id}::lbl"),
            &opt.label,
            11.0,
            if active { pk::WHITE } else { pk::HI },
            if active { FontKind::SansSemibold } else { FontKind::Sans },
            Some(text_w),
        );
        tree.add_child(item, lbl);
        tree.add_child(list_panel, item);
        focus(tree, state, item, editable);
    }
    tree.add_child(parent, list_panel);
}

fn build_slider_track(
    tree: &mut UiTree,
    state: &EditorState,
    row: UiNodeId,
    field: &ScriptFieldSchema,
    suffix: &str,
    value: &Value,
    editable: bool,
) {
    let (Some(min), Some(max)) = (field.inspector.min, field.inspector.max) else { return };
    let cur = match value { Value::I32(v) => f64::from(*v), Value::F32(v) => f64::from(*v), _ => return };
    let fraction = ((cur - min) / (max - min)).clamp(0.0, 1.0) as f32;
    let slider_id = format!("ScriptSlider_{suffix}");
    let hit = tree.spawn(
        &slider_id,
        WidgetKind::Button { label: String::new(), hovered: state.hovered == slider_id, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(20.0),
            align_items: Some(Align::Center),
            ..Default::default()
        },
    );
    inspector_style::slider_parts(tree, hit, &slider_id, fraction, pk::INFO, editable);
    tree.add_child(row, hit);
    focus(tree, state, hit, editable);
}

fn build_multiline(
    tree: &mut UiTree,
    state: &EditorState,
    row: UiNodeId,
    width: f32,
    field: &ScriptFieldSchema,
    target: &super::FieldTarget,
    value: &str,
    editable: bool,
) {
    let (min_h, max_h, min_lines) = text_area_bounds(field);
    let line_h = if field.inspector.text_area.is_some() { 18.0 } else { 15.0 };
    let id = target.id();
    let draft_target = super::DraftTarget::Field(target.clone());
    let draft = state.script_ui.draft.as_ref().filter(|d| editable && d.target == draft_target && state.focused_input == FocusedInput::InspectorScript);
    let display: std::borrow::Cow<'_, str> = match draft {
        Some(d) if !state.ime_preedit.is_empty() => std::borrow::Cow::Owned(format!("{}{}", d.text, state.ime_preedit)),
        Some(d) => std::borrow::Cow::Borrowed(d.text.as_str()),
        None => std::borrow::Cow::Borrowed(value),
    };
    let lines = display.split('\n').count().max(min_lines) as f32;
    let height = (lines * line_h + 12.0).clamp(min_h, max_h);
    let hovered = state.hovered == id;
    let box_node = tree.spawn(
        &id,
        WidgetKind::Button { label: String::new(), hovered, pressed: false },
        UiStyle {
            direction: FlexDir::Column,
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(height),
            gap: 1.0,
            padding: 5.0,
            align_items: Some(Align::Start),
            justify: Some(Align::Start),
            corner_radius: 4.0,
            border_width: if draft.is_some() { 1.5 } else { 1.0 },
            border_color: if state.script_ui.flashing(&id) { pk::ERR } else if draft.is_some() { pk::PINK } else if hovered && editable { pk::MUTED } else { pk::INPUT_BORDER },
            fill_color: if editable { pk::INPUT } else { DISABLED_FILL },
            clip_children: true,
            ..Default::default()
        },
    );
    let text_w = (width - super::LABEL_W - 44.0).max(80.0);
    let text_color = if draft.is_some() { pk::WHITE } else if editable { pk::HI } else { pk::MUTED };
    wrapped(tree, box_node, &format!("{id}::text"), &display, text_color, text_w);
    if let Some(d) = draft {
        let counter = kit::text(tree, format!("{id}::bytes"), &format!("{}/16384B", d.text.len()), 9.0, pk::MUTED, FontKind::Mono, Some(68.0));
        tree.add_child(box_node, counter);
    }
    tree.add_child(row, box_node);
    focus(tree, state, box_node, editable);
}

#[cfg(test)]
mod wave2c_tests {
    use super::*;
    use crate::workspace::find_rect;
    use me_script::ScriptComponents;
    use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../tmp/docs-artifacts/{tag}-{}-{stamp}", std::process::id()));
            std::fs::create_dir_all(root.join("assets")).unwrap();
            Self(root.canonicalize().unwrap())
        }
    }
    impl Drop for TempDir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

    #[test]
    fn hide_in_inspector_hdr_color_and_text_area_sizing() {
        let dir = TempDir::new("w2c-drawers");
        std::fs::write(dir.0.join("assets/W2c.mjs"), r#"export default { fields: {
            secret: { type: 'i32', default: 7, inspector: { hideInInspector: true, group: 'HiddenGrp' } },
            glow: { type: 'color', default: [1, 0.5, 0.2, 1], inspector: { hdr: true } },
            bio: { type: 'string', default: 'hi', inspector: { textArea: [4, 8] } }
        } };"#).unwrap();
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(dir.0.clone(), dir.0.join("assets"));
        let entity = app.world.spawn((
            me_ecs::LocalTransform::IDENTITY,
            me_scene::SceneName("W2C".into()),
            ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/W2c.mjs".into(), ..Default::default() }], 2),
        )).id();
        state.selected = Some(entity);
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(400.0), height: Some(800.0), ..Default::default() });
        tree.set_root(root);
        super::super::build(&mut tree, &app, &state, root, entity, 400.0);
        tree.compute_layout(400.0, 800.0);

        assert!(!tree.iter().any(|(_, n)| n.name.contains("secret") || n.name.contains("HiddenGrp")));
        assert!(tree.iter().any(|(_, n)| n.name == "ScriptField_1_glow::hdr"));
        let bio = find_rect(&tree, "ScriptField_1_bio").expect("missing textArea box");
        let expected_min = (4.0_f32 * 18.0 + 12.0).clamp(48.0, 260.0);
        assert!((bio.height - expected_min).abs() < 0.01, "expected {expected_min}, got {}", bio.height);

        assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptField_1_glow"));
        actions::apply_color(&mut state, &mut app, [4.0, 2.0, 0.5, 1.0]);
        assert_eq!(actions::color(&state, &app), [4.0, 2.0, 0.5, 1.0]);
        assert!(actions::finish_preview(&mut state, &mut app, false));
        assert_eq!(actions::saved(actions::slot(&app, entity, 1).unwrap(), "glow"), Some(&Value::Color([4.0, 2.0, 0.5, 1.0])));
    }
}
