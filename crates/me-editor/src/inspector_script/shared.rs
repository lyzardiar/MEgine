//! Shared script field controls for the Inspector selection.

use super::{App, DraftTarget, EditorState, FontKind, ROW_PAD, ScriptEntityRef, ScriptFieldType, UiNodeId, UiTree, Value, actions, column, focus, ic, input_box, kit, picker, pk, property, script_ui, wrapped};
use crate::inspector_style;
use me_ui::{Align, FlexDir, UiStyle, WidgetKind};

fn static_header(tree: &mut UiTree, parent: UiNodeId, id: &str, icon: (char, [f32; 4]), title: &str) {
    let line = kit::hline(tree, format!("{id}::top"));
    tree.get_mut(line).unwrap().style.fill_color = inspector_style::EDGE;
    tree.add_child(parent, line);
    let hdr = tree.spawn(id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, height: Some(inspector_style::HEADER_H), gap: 4.0,
        pad: Some([8.0, 0.0, 4.0, 0.0]), align_items: Some(Align::Center), flex_shrink: 0.0,
        corner_radius: 0.0, fill_color: inspector_style::HEADER, ..Default::default()
    });
    tree.get_mut(hdr).unwrap().accessible_label = Some(title.into());
    let ic_node = kit::icon(tree, format!("{id}::ic"), icon.0, 13.5, icon.1);
    tree.add_child(hdr, ic_node);
    let lbl = kit::text_grow(tree, format!("{id}::lbl"), title, 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(hdr, lbl);
    tree.add_child(parent, hdr);
}

fn static_color_swatch(tree: &mut UiTree, id: &str, rgba: [f32; 4]) -> UiNodeId {
    let panel = tree.spawn(id, WidgetKind::Panel, UiStyle {
        flex_grow: 1.0, width: Some(0.0), height: Some(crate::insp_widgets::FIELD_H), padding: 3.0,
        corner_radius: 4.0, border_width: 1.0, border_color: pk::INPUT_BORDER, fill_color: pk::INPUT, ..Default::default()
    });
    let fill = tree.spawn(format!("{id}::fill"), WidgetKind::Panel, UiStyle {
        flex_grow: 1.0, corner_radius: 2.0, fill_color: [rgba[0], rgba[1], rgba[2], 1.0], ..Default::default()
    });
    tree.add_child(panel, fill);
    panel
}

pub(in crate::inspector_panel) fn build_shared(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let Some(selection) = actions::shared::inspect(state, app) else { return; };
    let body = column(tree, "SharedScriptComponents", 4.0, ROW_PAD);
    tree.add_child(parent, body);
    if selection.unmatched {
        wrapped(tree, body, "SharedScriptUnmatched", "Only matching script slots and fields are shown.", pk::MUTED, width - 2.0 * ROW_PAD);
    }
    for group in selection.groups {
        let section = column(tree, &format!("SharedScript_{}", group.module), 2.0, 0.0);
        tree.add_child(body, section);
        let title = std::path::Path::new(&group.module).file_stem().and_then(|s| s.to_str()).unwrap_or(&group.module);
        static_header(tree, section, &format!("SharedScriptFold_{}", group.module), (ic::FILE_CODE_2, pk::OK), &format!("{title} (Script)"));
        wrapped(tree, section, "SharedScriptLabel", &group.module, pk::MUTED, width - 2.0 * ROW_PAD);
        let mut idx = 0;
        while idx < group.fields.len() {
            let field = &group.fields[idx];
            if field.declared.inspector.hide_in_inspector {
                idx += 1;
                continue;
            }
            let id = field.target.id();
            let axis_tag = id.split('_').nth(2);
            if field.kind == ScriptFieldType::Color && axis_tag == Some("X") && idx + 3 < group.fields.len() {
                let channels: [Option<f32>; 4] = std::array::from_fn(|c| match &group.fields[idx + c].value {
                    Some(Value::F32(v)) => Some(*v),
                    _ => None,
                });
                let any_mixed = channels.iter().any(Option::is_none);
                let rgba = channels.map(|v| v.unwrap_or(0.5));
                let is_hdr = field.declared.inspector.hdr;
                let shown = if is_hdr {
                    let rgb = crate::color_picker::hdr::normalize_rgb([rgba[0], rgba[1], rgba[2]]);
                    [rgb[0], rgb[1], rgb[2], rgba[3]]
                } else { rgba };
                let sw_row = property(tree, section, &format!("SharedColorSwatch_{}", field.declared.name), field.declared.inspector_label(), if is_hdr { "color HDR" } else { "color" }, width < 280.0, false, 24.0);
                let sw = static_color_swatch(tree, &format!("SharedColorPreview_{}", field.declared.name), shown);
                tree.add_child(sw_row, sw);
                let badge = if any_mixed { "Mixed".to_owned() } else if is_hdr { "HDR".to_owned() } else {
                    let b = shown.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                    format!("#{:02X}{:02X}{:02X}{:02X}", b[0], b[1], b[2], b[3])
                };
                let badge_node = kit::text(tree, format!("SharedColorBadge_{}", field.declared.name), &badge, 10.0, if is_hdr { pk::INFO } else { pk::MUTED }, FontKind::Mono, Some(58.0));
                tree.add_child(sw_row, badge_node);
            }
            let label = actions::shared::label(&field);
            let row = property(tree, section, &id, &label, field.kind.as_str(), width < 280.0, false, 24.0);
            if let Some(help) = &field.declared.inspector.tooltip { tree.set_tooltip(row, help.clone()); }
            if matches!(field.kind, ScriptFieldType::Vec2 | ScriptFieldType::Vec3) && let Some(ax @ ("X" | "Y" | "Z")) = axis_tag {
                let col = match ax { "X" => pk::ERR, "Y" => pk::OK, _ => pk::INFO };
                let ax_node = kit::text(tree, format!("{id}::ax"), ax, 10.5, col, FontKind::Mono, Some(12.0));
                tree.add_child(row, ax_node);
            }
            if field.kind == ScriptFieldType::Bool {
                let value = field.value.as_ref().map(|value| matches!(value, Value::Bool(true)));
                let checkbox = crate::insp_widgets::checkbox_value(tree, &id, value, field.editable);
                tree.get_mut(checkbox).unwrap().accessible_label = Some(format!("{label}: {}", value.map_or("Mixed", |value| if value { "On" } else { "Off" })));
                tree.add_child(row, checkbox);
                focus(tree, state, checkbox, field.editable);
            } else {
                let value = match &field.value {
                    Some(Value::EntityRef(reference)) => actions::entity_ref(app, *reference).map_or_else(
                        || if *reference == ScriptEntityRef::Unassigned { "None".into() } else { "Missing Entity".into() },
                        |entity| actions::entity_name(app, entity)),
                    Some(Value::AssetRef { path, .. }) if path.is_empty() => "None".into(),
                    Some(value) => {
                        if let Some(opt) = field.declared.inspector.options.iter().find(|o| &o.value == value) {
                            format!("{} ({})", opt.label, actions::shared::display_value(value))
                        } else {
                            actions::shared::display_value(value)
                        }
                    }
                    None if field.kind.element_type().is_some() => "Mixed lengths".into(),
                    None => "Mixed".into(),
                };
                if let Some(kind) = actions::shared::reference_picker(field.kind) {
                    let icon = if kind == script_ui::Picker::Entity { ic::CROSSHAIR } else { ic::FILE };
                    picker(tree, state, row, &id, &value, false, field.editable, Some(icon));
                } else if field.editable {
                    input_box(tree, state, row, DraftTarget::SharedField(field.target.clone()), &value, None, field.kind == ScriptFieldType::String, true);
                } else {
                    let label = kit::text_grow(tree, &id, &format!("{value} · Read-only"), 11.0, pk::MUTED, FontKind::Sans);
                    tree.add_child(row, label);
                }
            }
            if field.declared.inspector.slider
                && let (Some(min), Some(max)) = (field.declared.inspector.min, field.declared.inspector.max)
                && max > min
            {
                let cur = match &field.value { Some(Value::F32(v)) => Some(f64::from(*v)), Some(Value::I32(v)) => Some(f64::from(*v)), _ => None };
                let bar = tree.spawn(format!("{id}::rangebar"), WidgetKind::Panel, UiStyle { width: Some(40.0), height: Some(4.0), fill_color: pk::INPUT, corner_radius: 2.0, ..Default::default() });
                if let Some(v) = cur {
                    let frac = ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
                    let fill = tree.spawn(format!("{id}::rangefill"), WidgetKind::Panel, UiStyle { width: Some(40.0 * frac), height: Some(4.0), fill_color: pk::INFO, corner_radius: 2.0, ..Default::default() });
                    tree.add_child(bar, fill);
                }
                tree.add_child(row, bar);
            }
            if let Some(hint) = actions::range_hint(&field.declared) {
                wrapped(tree, section, &format!("{id}::range"), &hint, pk::MUTED, width - 2.0 * ROW_PAD);
            }
            idx += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::Selection;
    use me_script::{ScriptComponents, ScriptFieldEntry, ScriptSlot};
    use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../tmp/docs-artifacts/w2c-shared-{}-{stamp}", std::process::id()));
            std::fs::create_dir_all(root.join("assets")).unwrap();
            Self(root.canonicalize().unwrap())
        }
    }
    impl Drop for TempDir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

    #[test]
    fn shared_inspector_renders_header_color_swatch_vec_axes_and_hides_hidden_fields() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join("assets/Multi.mjs"), r#"export default { fields: {
            hidden: { type: 'i32', default: 1, inspector: { hideInInspector: true } },
            tint: { type: 'color', default: [0.2, 0.4, 0.6, 1.0] },
            offset: { type: 'vec3', default: [1, 2, 3] }
        } };"#).unwrap();
        let mut app = crate::build_editor_app(true);
        let mut mk = |slot_id: u32| app.world.spawn((
            me_ecs::LocalTransform::IDENTITY,
            me_scene::SceneName(format!("E{slot_id}")),
            ScriptComponents::from_slots(vec![ScriptSlot { slot_id, script_path: "assets/Multi.mjs".into(), fields: Vec::<ScriptFieldEntry>::new(), ..Default::default() }], slot_id + 1),
        )).id();
        let (a, b) = (mk(1), mk(2));
        let mut state = EditorState::for_project(dir.0.clone(), dir.0.join("assets"));
        state.select_entities(Selection::group(vec![a, b]), &app);

        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(400.0), ..Default::default() });
        tree.set_root(root);
        build_shared(&mut tree, &app, &state, root, 400.0);

        assert!(tree.iter().any(|(_, n)| n.name.starts_with("SharedScriptFold_") && matches!(n.kind, WidgetKind::Panel)));
        assert!(tree.iter().any(|(_, n)| n.name == "SharedColorPreview_tint" && matches!(n.kind, WidgetKind::Panel)));
        assert!(!tree.iter().any(|(_, n)| n.name.contains("_hidden_")));
        assert!(tree.iter().any(|(_, n)| n.name.ends_with("::ax") && matches!(&n.kind, WidgetKind::Label { text, .. } if text == "X")));
        assert!(tree.iter().any(|(_, n)| n.name.ends_with("::ax") && matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Z")));
    }
}
