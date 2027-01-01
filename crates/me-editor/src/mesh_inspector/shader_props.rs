//! Reflected Blackboard properties for `MeshSurfaceShaderRef` written O(1) to `MaterialPropertyBlock`.
use crate::insp_widgets::{checkbox_row, color_swatch_btn, prop_row, section_fold, slider_row_editable};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_asset::surface_shader::{GraphProperty, GraphPropertyKind, Program, PropertyId};
use me_ecs::Entity;
use me_render::MaterialPropertyBlock;
use me_scene::MeshSurfaceShaderRef;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) fn resolve_program(app: &App, state: &EditorState, entity: Entity) -> Option<Arc<Program>> {
    if let Some(prog) = app.world.get_resource::<me_render::ExtractedScene>()
        .and_then(|scene| scene.surface_shaders.as_ref())
        .and_then(|map| map.get(&entity))
    {
        return Some(Arc::clone(prog));
    }
    let binding = app.world.get::<MeshSurfaceShaderRef>(entity)?;
    let source = me_asset::surface_shader::Index::scan(&state.project_root).ok()?
        .resolve(binding.guid, &binding.path).ok()?;
    let full = state.project_root.join(&source.path);
    let text = std::fs::read_to_string(full).ok()?;
    Program::compile_cached(&text).ok()
}

fn current_slot_value(mpb: Option<&MaterialPropertyBlock>, program: &Program, prop: &GraphProperty) -> [f32; 4] {
    let defaults = program.default_custom_params();
    let layout = program.property_layout();
    let packed = mpb.map_or(defaults, |block| block.pack_custom_params(defaults, layout));
    if let Some(slot) = layout.and_then(|l| l.slot_by_id(prop.id())) {
        let row = packed[usize::from(slot.vec4_index)];
        let start = usize::from(slot.component);
        let mut out = [0.0; 4];
        for i in 0..usize::from(slot.width).min(4) {
            out[i] = row[start + i];
        }
        out
    } else {
        prop.kind.default_floats()
    }
}

fn range_to_unit(value: f32, min: f32, max: f32, power: f32) -> f32 {
    let span = (max - min).max(1e-6);
    let linear = ((value - min) / span).clamp(0.0, 1.0);
    if (power - 1.0).abs() < 1e-4 || power <= 0.0 { linear } else { linear.powf(1.0 / power) }
}

fn unit_to_range(unit: f32, min: f32, max: f32, power: f32) -> f32 {
    let u = unit.clamp(0.0, 1.0);
    let curved = if (power - 1.0).abs() < 1e-4 || power <= 0.0 { u } else { u.powf(power) };
    min + curved * (max - min)
}

pub(crate) fn build_section(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let Some(program) = resolve_program(app, state, entity) else { return; };
    let props = program.properties();
    if props.is_empty() { return; }
    let open = !state.canvas_fields_folded.contains("MatSec_ShaderProps");
    if !section_fold(tree, state, parent, "MatSec_ShaderProps", "Shader Properties", open) { return; }
    let mpb = app.world.get::<MaterialPropertyBlock>(entity);
    let mut groups: BTreeMap<&str, Vec<&GraphProperty>> = BTreeMap::new();
    for prop in props.iter().filter(|p| p.exposed) {
        let group = if prop.group.is_empty() { "Properties" } else { prop.group.as_str() };
        groups.entry(group).or_default().push(prop);
    }
    let group_count = groups.len();
    for (group, items) in groups {
        if group_count > 1 || group != "Properties" {
            let lbl = kit::text(tree, format!("ShdPropGrp_{group}"), group, 11.0, pk::MUTED, FontKind::SansSemibold, None);
            tree.add_child(parent, lbl);
        }
        for prop in items {
            let val = current_slot_value(mpb, &program, prop);
            let label = prop.ui_label();
            let row_id = format!("ShdPropRow_{}", prop.name);
            let reset_id = format!("ShdPropReset_{}", prop.name);
            match &prop.kind {
                GraphPropertyKind::Float(_) => {
                    let r = kit::row(tree, &row_id, 24.0, 4.0, [0.0; 2]);
                    let cap = kit::text(tree, format!("{row_id}::lbl"), label, 11.5, pk::TEXT, FontKind::Sans, Some(88.0));
                    if !prop.tooltip.is_empty() { tree.get_mut(cap).unwrap().accessible_label = Some(prop.tooltip.clone()); }
                    tree.add_child(r, cap);
                    crate::insp_widgets::slider_bar(tree, r, &format!("Slider_ShdProp_{}", prop.name), val[0], -10.0, 10.0);
                    let vlbl = kit::text(tree, format!("Slider_ShdProp_{}_Val", prop.name), &crate::insp_widgets::fmt_num(val[0]), 11.0, pk::HI, FontKind::Mono, Some(38.0));
                    let rbtn = kit::icon_btn(tree, state, &reset_id, ic::ROTATE_CCW, 20.0, 11.0, false, pk::MUTED);
                    tree.add_child(r, vlbl);
                    tree.add_child(r, rbtn);
                    tree.add_child(parent, r);
                }
                GraphPropertyKind::Range { min, max, power, .. } => {
                    let r = kit::row(tree, &row_id, 24.0, 4.0, [0.0; 2]);
                    let cap = kit::text(tree, format!("{row_id}::lbl"), label, 11.5, pk::TEXT, FontKind::Sans, Some(88.0));
                    if !prop.tooltip.is_empty() { tree.get_mut(cap).unwrap().accessible_label = Some(prop.tooltip.clone()); }
                    tree.add_child(r, cap);
                    let u = range_to_unit(val[0], *min, *max, *power);
                    crate::insp_widgets::slider_bar(tree, r, &format!("Slider_ShdProp_{}", prop.name), u, 0.0, 1.0);
                    let vlbl = kit::text(tree, format!("Slider_ShdProp_{}_Val", prop.name), &crate::insp_widgets::fmt_num(val[0]), 11.0, pk::HI, FontKind::Mono, Some(38.0));
                    let rbtn = kit::icon_btn(tree, state, &reset_id, ic::ROTATE_CCW, 20.0, 11.0, false, pk::MUTED);
                    tree.add_child(r, vlbl);
                    tree.add_child(r, rbtn);
                    tree.add_child(parent, r);
                }
                GraphPropertyKind::Bool(_) => {
                    let r = kit::row(tree, &row_id, 22.0, 4.0, [0.0; 2]);
                    let inner = tree.spawn(format!("{row_id}::in"), me_ui::WidgetKind::Panel, me_ui::UiStyle { flex_grow: 1.0, ..Default::default() });
                    checkbox_row(tree, inner, &format!("ShdPropBool_{}", prop.name), label, val[0] > 0.5);
                    let rbtn = kit::icon_btn(tree, state, &reset_id, ic::ROTATE_CCW, 20.0, 11.0, false, pk::MUTED);
                    tree.add_child(r, inner);
                    tree.add_child(r, rbtn);
                    tree.add_child(parent, r);
                }
                GraphPropertyKind::Color(_) | GraphPropertyKind::HdrColor { .. } => {
                    let is_hdr = matches!(prop.kind, GraphPropertyKind::HdrColor { .. });
                    let r = prop_row(tree, parent, &row_id, label);
                    let display_rgb = if is_hdr {
                        crate::color_picker::hdr::normalize_rgb([val[0], val[1], val[2]])
                    } else {
                        [val[0], val[1], val[2]]
                    };
                    let sw = color_swatch_btn(
                        tree,
                        state,
                        &format!("ShdPropColor_{}", prop.name),
                        [display_rgb[0], display_rgb[1], display_rgb[2], if is_hdr { 1.0 } else { val[3] }],
                    );
                    if !prop.tooltip.is_empty() { tree.set_tooltip(sw, prop.tooltip.clone()); }
                    tree.add_child(r, sw);
                    if is_hdr {
                        let badge = crate::color_picker::hdr::format_badge([val[0], val[1], val[2]]);
                        let hlbl = kit::text(tree, format!("{row_id}::hdr"), &badge, 10.0, pk::INFO, FontKind::Mono, None);
                        tree.add_child(r, hlbl);
                    } else {
                        let rgba = val.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                        let hex = format!("#{:02X}{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2], rgba[3]);
                        let hlbl = kit::text(tree, format!("{row_id}::hex"), &hex, 10.0, pk::HI, FontKind::Mono, None);
                        tree.add_child(r, hlbl);
                    }
                    let rbtn = kit::icon_btn(tree, state, &reset_id, ic::ROTATE_CCW, 20.0, 11.0, false, pk::MUTED);
                    tree.add_child(r, rbtn);
                    let chs = if is_hdr { ["R", "G", "B", "I"] } else { ["R", "G", "B", "A"] };
                    let peak = val[0].max(val[1]).max(val[2]).max(0.0);
                    for (ci, ch) in chs.iter().enumerate() {
                        let max = if is_hdr && ci == 3 { 8.0 } else { 1.0 };
                        let shown = if is_hdr {
                            if ci == 3 { peak.clamp(0.0, 8.0) } else { display_rgb[ci] }
                        } else {
                            val[ci]
                        };
                        slider_row_editable(tree, state, parent, &format!("Slider_ShdProp_{}_C{ci}", prop.name), &format!("  {ch}"), shown, 0.0, max);
                    }
                }
                GraphPropertyKind::Vec2(_) | GraphPropertyKind::Vec3(_) | GraphPropertyKind::Vec4(_) => {
                    let count = prop.kind.float_count();
                    let hdr = kit::row(tree, &row_id, 22.0, 4.0, [0.0; 2]);
                    let hlbl = kit::text_grow(tree, format!("{row_id}::lbl"), label, 11.5, pk::TEXT, FontKind::Sans);
                    let rbtn = kit::icon_btn(tree, state, &reset_id, ic::ROTATE_CCW, 20.0, 11.0, false, pk::MUTED);
                    tree.add_child(hdr, hlbl);
                    tree.add_child(hdr, rbtn);
                    tree.add_child(parent, hdr);
                    for (ci, ch) in ["X", "Y", "Z", "W"].iter().take(count).enumerate() {
                        slider_row_editable(tree, state, parent, &format!("Slider_ShdProp_{}_C{ci}", prop.name), &format!("  {ch}"), val[ci], -10.0, 10.0);
                    }
                }
            }
        }
    }
}

fn with_mpb(app: &mut App, entity: Entity, f: impl FnOnce(&mut MaterialPropertyBlock)) {
    if app.world.get::<MaterialPropertyBlock>(entity).is_none() {
        app.world.entity_mut(entity).insert(MaterialPropertyBlock::new());
    }
    if let Some(mut mpb) = app.world.get_mut::<MaterialPropertyBlock>(entity) {
        f(&mut mpb);
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == "MatSec_ShaderProps" {
        if !state.canvas_fields_folded.remove("MatSec_ShaderProps") {
            state.canvas_fields_folded.insert("MatSec_ShaderProps");
        }
        return true;
    }
    let Some(entity) = state.inspected_entity() else { return false; };
    if let Some(prop_name) = name.strip_prefix("ShdPropReset_") {
        let Some(program) = resolve_program(app, state, entity) else { return true; };
        let Some(prop) = program.properties().iter().find(|p| p.name == prop_name) else { return true; };
        let def = prop.kind.default_floats();
        let id = PropertyId::from_name(prop_name);
        let width = prop.kind.float_count();
        with_mpb(app, entity, |mpb| match width {
            1 => { mpb.set_float(id, def[0]); }
            2 => { mpb.set_vec2(id, [def[0], def[1]]); }
            3 => { mpb.set_vec3(id, [def[0], def[1], def[2]]); }
            _ => { mpb.set_vec4(id, def); }
        });
        app.tick_edit_only();
        return true;
    }
    if let Some(prop_name) = name.strip_prefix("ShdPropBool_") {
        let Some(program) = resolve_program(app, state, entity) else { return true; };
        let Some(prop) = program.properties().iter().find(|p| p.name == prop_name) else { return true; };
        let cur = current_slot_value(app.world.get::<MaterialPropertyBlock>(entity), &program, prop)[0] > 0.5;
        with_mpb(app, entity, |mpb| { mpb.set_float(PropertyId::from_name(prop_name), if cur { 0.0 } else { 1.0 }); });
        app.tick_edit_only();
        return true;
    }
    false
}

pub(crate) fn slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    let Some(rest) = id.strip_prefix("Slider_ShdProp_") else { return false; };
    if !t.is_finite() { return true; }
    let Some(entity) = state.inspected_entity() else { return true; };
    let Some(program) = resolve_program(app, state, entity) else { return true; };
    let (prop_name, channel) = match rest.rsplit_once("_C") {
        Some((p, c)) if c.len() == 1 && matches!(c, "0" | "1" | "2" | "3") => (p, c.parse::<usize>().ok()),
        _ => (rest, None),
    };
    let Some(prop) = program.properties().iter().find(|p| p.name == prop_name) else { return false; };
    let u = t.clamp(0.0, 1.0);
    let mut cur = current_slot_value(app.world.get::<MaterialPropertyBlock>(entity), &program, prop);
    let pid = PropertyId::from_name(prop_name);
    match (&prop.kind, channel) {
        (GraphPropertyKind::Float(_), None) => {
            with_mpb(app, entity, |mpb| { mpb.set_float(pid, -10.0 + u * 20.0); });
        }
        (GraphPropertyKind::Range { min, max, power, .. }, None) => {
            let val = unit_to_range(u, *min, *max, *power);
            with_mpb(app, entity, |mpb| { mpb.set_float(pid, val); });
        }
        (GraphPropertyKind::Vec2(_), Some(ci)) if ci < 2 => {
            cur[ci] = -10.0 + u * 20.0;
            with_mpb(app, entity, |mpb| { mpb.set_vec2(pid, [cur[0], cur[1]]); });
        }
        (GraphPropertyKind::Vec3(_), Some(ci)) if ci < 3 => {
            cur[ci] = -10.0 + u * 20.0;
            with_mpb(app, entity, |mpb| { mpb.set_vec3(pid, [cur[0], cur[1], cur[2]]); });
        }
        (GraphPropertyKind::Vec4(_), Some(ci)) if ci < 4 => {
            cur[ci] = -10.0 + u * 20.0;
            with_mpb(app, entity, |mpb| { mpb.set_vec4(pid, cur); });
        }
        (GraphPropertyKind::Color(_), Some(ci)) if ci < 4 => {
            cur[ci] = u;
            with_mpb(app, entity, |mpb| { mpb.set_color(pid, cur); });
        }
        (GraphPropertyKind::HdrColor { .. }, Some(ci)) if ci < 4 => {
            cur = update_hdr_channel(cur, ci, u);
            with_mpb(app, entity, |mpb| { mpb.set_color(pid, cur); });
        }
        _ => return false,
    }
    app.tick_edit_only();
    true
}

fn update_hdr_channel(mut cur: [f32; 4], ci: usize, u: f32) -> [f32; 4] {
    if ci == 3 {
        let target_peak = (u * 8.0).max(0.0);
        let peak = cur[0].max(cur[1]).max(cur[2]);
        let base = if peak <= 1e-6 {
            [1.0, 1.0, 1.0]
        } else {
            [cur[0] / peak, cur[1] / peak, cur[2] / peak]
        };
        [base[0] * target_peak, base[1] * target_peak, base[2] * target_peak, 1.0]
    } else {
        let peak = cur[0].max(cur[1]).max(cur[2]).max(1.0);
        let mut base = crate::color_picker::hdr::normalize_rgb([cur[0], cur[1], cur[2]]);
        base[ci] = u;
        cur = [base[0] * peak, base[1] * peak, base[2] * peak, 1.0];
        cur
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_intensity_slider_recovers_from_zero_and_scales_normalized_rgb() {
        let zeroed = update_hdr_channel([4.0, 2.0, 1.0, 1.0], 3, 0.0);
        assert_eq!(zeroed, [0.0, 0.0, 0.0, 1.0]);
        let recovered = update_hdr_channel(zeroed, 3, 0.5);
        assert_eq!(recovered, [4.0, 4.0, 4.0, 1.0]);
        let tinted = update_hdr_channel([4.0, 2.0, 0.0, 1.0], 1, 0.75);
        assert_eq!(tinted, [4.0, 3.0, 0.0, 1.0]);
    }

    #[test]
    fn slider_row_editable_renders_editable_number_box_with_range_tooltip() {
        let state = EditorState::default();
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", me_ui::WidgetKind::Panel, me_ui::UiStyle { width: Some(320.0), ..Default::default() });
        tree.set_root(root);
        slider_row_editable(&mut tree, &state, root, "Slider_Demo", "Demo", 0.5, 0.0, 2.0);
        let val_node = tree.iter().map(|(_, n)| n).find(|n| n.name == "Slider_Demo_Val").expect("missing _Val box");
        assert!(matches!(val_node.kind, me_ui::WidgetKind::Button { .. }));
        assert_eq!(val_node.tooltip.as_deref(), Some("Range: 0.00 .. 2.00"));
        assert!(tree.iter().any(|(_, n)| n.name == "Slider_Demo_Val::v" && matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text == "0.50")));
    }
}
