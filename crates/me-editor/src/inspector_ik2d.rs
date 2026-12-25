//! Self-drawn Sprite IK Inspector with stable chain control IDs.
mod author;
mod commands;
mod diagnostics;
mod from_tip;
mod goals;
#[cfg(test)]
mod tests;
pub(crate) mod input;

pub(crate) use author::target_lock;
pub(crate) use commands::{add_menu_item, command, drop_target, hover_target, keep_picker_open, picker_entries};
pub(crate) use diagnostics::{refresh_console, reset_console};
pub(crate) use input::{cancel, picker_key, preview_field};

use crate::{insp_widgets::{component_header_checkable, disable_checkbox}, inspector_skin2d::labeled_toggle, kit, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, World, bevy_ecs};
use me_render::{BendDirection2D, IkEffector2D, IkMirrorMode, RuntimeIkTargetBinding, SpriteIk2D, SpriteSkin2D, TwoBoneIkChain2D,
    sprite_ik::MAX_IK_SOLVERS_PER_SKIN, sprite_skin::ResolvedSpriteRig2D};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::collections::HashSet;

#[derive(me_ecs::Resource)]
#[derive(Default)]
pub(crate) struct UiState {
    folded: HashSet<(Entity, u32)>,
    search: String,
    picker_owner: Option<(Entity, std::sync::Weak<ResolvedSpriteRig2D>)>,
    drop_feedback: Option<(Entity, u32, bool)>,
    session: Option<input::Session>,
}

struct Panel<'a> { tree: &'a mut UiTree, state: &'a EditorState, outer: f32 }

impl Panel<'_> {
    fn column(&mut self, parent: UiNodeId, id: &str, style: UiStyle) -> UiNodeId {
        let node = self.tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 3.0, flex_shrink: 0.0, ..style });
        self.tree.add_child(parent, node);
        node
    }

    fn row(&mut self, parent: UiNodeId, id: &str, width: f32) -> UiNodeId {
        let node = self.tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(width), direction: FlexDir::Row, height: Some(24.0), gap: 4.0,
            align_items: Some(Align::Center), flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(parent, node);
        node
    }

    fn label(&mut self, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
        let id = if id.starts_with("Lbl_Ik") && !id.contains("::") { format!("{id}::lbl") } else { id.to_owned() };
        let node = kit::text(self.tree, id, text, 11.0, color, FontKind::Sans, Some(width));
        self.tree.add_child(parent, node);
    }

    fn button(&mut self, parent: UiNodeId, id: &str, text: &str, width: f32, enabled: bool) -> UiNodeId {
        self.tinted(parent, id, text, width, enabled, pk::HI, None)
    }

    fn tinted(&mut self, parent: UiNodeId, id: &str, text: &str, width: f32, enabled: bool, color: [f32; 4], border: Option<[f32; 4]>) -> UiNodeId {
        let focused = self.state.canvas_controls.focus.as_deref() == Some(id);
        let node = self.tree.spawn(id, if enabled { WidgetKind::Button { label: String::new(), hovered: self.state.hovered == id, pressed: false } } else { WidgetKind::Panel },
            UiStyle { width: Some(width), height: Some(24.0), flex_shrink: 0.0, clip_children: true, align_items: Some(Align::Center),
                fill_color: if enabled && self.state.hovered == id { pk::INPUT_BORDER } else { pk::INPUT },
                border_width: 1.0, border_color: border.unwrap_or(if focused { pk::PINK } else { pk::INPUT_BORDER }),
                corner_radius: 2.0, pad: Some([2.0, 4.0, 2.0, 1.0]), ..Default::default() });
        let text_width = kit::measure(text, 11.0, FontKind::Sans).max(1.0);
        let font_size = (11.0 * (width - 7.0) / text_width).min(11.0);
        let label = kit::text(self.tree, format!("{id}::lbl"), text, font_size, if enabled || border.is_some() { color } else { pk::MUTED }, FontKind::Sans, None);
        self.tree.add_child(node, label);
        self.tree.add_child(parent, node);
        node
    }

    fn field(&mut self, parent: UiNodeId, id: &str, text: &str, width: f32, enabled: bool) {
        if enabled { crate::inspector_anim2d::field(self.tree, self.state, parent, id, width, text); }
        else { self.label(parent, &format!("{id}::readOnly"), text, pk::MUTED, width); }
    }

    fn separator(&mut self, parent: UiNodeId, width: f32) {
        let line = self.tree.spawn("SpriteIk2D::separator", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(1.0),
            fill_color: pk::INPUT_BORDER, corner_radius: 0.0, ..Default::default() });
        self.tree.add_child(parent, line);
    }

    fn banner(&mut self, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) -> UiNodeId {
        let rail = self.tree.spawn(format!("{id}::bar"), WidgetKind::Panel, UiStyle { width: Some(2.0),
            fill_color: color, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
        let banner = self.tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(width), direction: FlexDir::Row,
            gap: 4.0, fill_color: pk::INPUT, pad: Some([2.0; 4]), corner_radius: 2.0, ..Default::default() });
        self.tree.add_child(parent, banner);
        self.tree.add_child(banner, rail);
        let body = self.column(banner, &format!("{id}::body"), UiStyle { width: Some(width - 12.0), ..Default::default() });
        crate::canvas_binding_ui::wrapped_label(self.tree, body, &format!("{id}::lbl"), text, color, width - 12.0);
        body
    }

    fn fix(&mut self, parent: UiNodeId, id: &str, text: &str, width: f32, enabled: bool) {
        let editable = self.state.inspected_entity().is_some_and(|host| author::editable(self.state, host));
        let inspect = !self.state.is_playing && commands::inspection_action(id);
        self.button(parent, id, text, (width - 12.0).clamp(20.0, 210.0), enabled && (editable || inspect));
    }

    fn weight(&mut self, parent: UiNodeId, cid: Option<u32>, value: f32, width: f32, enabled: bool) {
        let id = |prefix| match cid { Some(cid) => format!("{prefix}_IkChainWeight_{cid}"), None => format!("{prefix}_IkGlobalWeight") };
        let name = match cid { Some(_) => "Chain Weight", None if value == 0.0 => "Weight · 0 ULP Bypass", None => "Weight" };
        let controls = self.row(parent, &id("Row"), width);
        let split = self.outer < 240.0;
        let label_width = if split { width - 70.0 } else { 79.0 };
        let label = if !split && cid.is_none() { "Weight" } else { name };
        self.label(controls, &id("Label"), label, pk::MUTED, label_width);
        let field_width = 64.0;
        if split { self.field(controls, &id("Input"), &format!("{value:.2}"), field_width, enabled); }
        let slider_id = id("Slider");
        let slider_parent = if split { parent } else { controls };
        let slider_width = if split { width } else { width - label_width - field_width - 8.0 };
        let slider = self.tree.spawn(&slider_id, if enabled { WidgetKind::Button { label: String::new(), hovered: self.state.hovered == slider_id, pressed: false } } else { WidgetKind::Panel },
            UiStyle { width: Some(slider_width), height: Some(24.0), flex_shrink: 0.0, justify: Some(Align::Center), ..Default::default() });
        self.tree.add_child(slider_parent, slider);
        crate::inspector_style::slider_parts(self.tree, slider, &slider_id, value, pk::PINK, enabled);
        if !split { self.field(controls, &id("Input"), &format!("{value:.2}"), field_width, enabled); }
        if !split && cid.is_none() && value == 0.0 { self.label(parent, "Lbl_IkGlobalWeight::bypass", "0 ULP Bypass", pk::MUTED, width); }
    }

    fn property(&mut self, parent: UiNodeId, id: &str, label: &str, width: f32) -> (UiNodeId, f32) {
        if self.outer < 240.0 {
            self.label(parent, &format!("{id}::caption"), label, pk::MUTED, width);
            return (parent, width);
        }
        let row = self.row(parent, &format!("{id}::row"), width);
        self.label(row, &format!("{id}::caption"), label, pk::MUTED, 82.0);
        (row, width - 86.0)
    }
}

fn fit(text: &str, width: f32) -> String {
    if kit::measure(text, 11.0, FontKind::Sans) <= width { return text.to_owned(); }
    let mut shortened = text.to_owned();
    while shortened.pop().is_some() {
        if kit::measure(&shortened, 11.0, FontKind::Sans) + 12.0 <= width { break; }
    }
    shortened.push('…');
    shortened
}

fn target_missing(world: &World, target: RuntimeIkTargetBinding) -> bool {
    match target {
        RuntimeIkTargetBinding::Unassigned => false,
        RuntimeIkTargetBinding::Missing(_) => true,
        RuntimeIkTargetBinding::Entity { entity, .. } => world.get::<me_ecs::WorldTransform>(entity).is_none(),
    }
}

pub(crate) fn skin_shortcut(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, host: Entity, width: f32) {
    if app.world.get::<SpriteIk2D>(host).is_none() && author::rig(&app.world, host).is_some() {
        let mut ui = Panel { tree, state, outer: width + 16.0 };
        let row = ui.row(parent, "Skin2d::ikShortcut", width);
        ui.label(row, "Skin2d::ikCaption", "Sprite IK 2D", pk::MUTED, width - 76.0);
        ui.tinted(row, "Btn_Skin2dAddIk2D", "+ Add IK", 72.0, author::editable(state, host), pk::IC_ANIM, None);
    }
}

pub(crate) fn component(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, host: Entity, outer: f32) {
    let world = &app.world;
    let Some(ik) = world.get::<SpriteIk2D>(host) else { return };
    let view = world.get_resource::<UiState>();
    let width = (outer - 16.0).max(184.0);
    let mut ui = Panel { tree, state, outer };
    let body = ui.column(parent, "SpriteIk2D", UiStyle { width: Some(outer), gap: 0.0, ..Default::default() });
    let edit = author::editable(state, host);
    let folded = state.canvas_fields_folded.contains("Fold_SpriteIk2D");
    let title = if ik.enabled { "Sprite IK 2D" } else { "Sprite IK 2D · Bypassed" };
    let check_id = "Chk_Ik2dEnabled";
    let check = component_header_checkable(ui.tree, state, body, "Fold_SpriteIk2D", check_id, ik.enabled, Some((ic::GIT_BRANCH, pk::IC_ANIM)), title, !folded, "CompMenu_SpriteIk2D");
    if !edit {
        disable_checkbox(ui.tree, check);
        let header = ui.tree.get(check).unwrap().parent.unwrap();
        let menu = *ui.tree.get(header).unwrap().children.last().unwrap();
        let menu = ui.tree.get_mut(menu).unwrap();
        menu.kind = WidgetKind::Panel;
        menu.style.fill_color = pk::CLEAR;
        let icon = menu.children[0];
        ui.tree.get_mut(icon).unwrap().style.text_color = pk::MUTED;
    } else if state.focus_panel == crate::state::FocusPanel::Inspector && state.canvas_controls.focus.as_deref() == Some(check_id) {
        let style = &mut ui.tree.get_mut(check).unwrap().style;
        style.border_width = 1.0;
        style.border_color = pk::HI;
    }
    if folded { return; }
    let body = ui.column(body, "SpriteIk2D::body", UiStyle { width: Some(outer), pad: Some([8.0, 4.0, 8.0, 6.0]), ..Default::default() });
    ui.weight(body, None, ik.weight, width, edit);
    labeled_toggle(ui.tree, state, body, "Chk_Ik2dShowGizmos", "Show IK Gizmos", state.ik2d_show_gizmos, width);
    ui.separator(body, width);
    let rig = draw_upstream(&mut ui, body, author::upstream(world, host), width);
    if rig.is_some() { diagnostics::draw_pause(&mut ui, body, app, host, width); }
    let can_add = edit && rig.is_some() && author::can_add(ik);
    let count = format!("Solvers (Serial): {} / {MAX_IK_SOLVERS_PER_SKIN}", ik.solvers.len());
    let at_cap = ik.solvers.len() >= MAX_IK_SOLVERS_PER_SKIN;
    let add_text = if at_cap { "Max 16 solvers reached" } else { "+ Add IK Chain" };
    if outer < 240.0 || at_cap {
        ui.label(body, "SpriteIk2D::count", &count, pk::MUTED, width);
        ui.button(body, "Btn_IkAddChain", add_text, width, can_add);
    } else {
        let row = ui.row(body, "SpriteIk2D::solvers", width);
        ui.label(row, "SpriteIk2D::count", &count, pk::MUTED, width - 96.0);
        ui.button(row, "Btn_IkAddChain", add_text, 92.0, can_add);
    }
    if rig.is_some() && !at_cap {
        let label = if author::can_add(ik) { "+ Chain and Target from Tip…" } else { "No solver IDs available" };
        ui.button(body, commands::FROM_TIP, label, width, can_add);
    }
    if ik.solvers.len() > MAX_IK_SOLVERS_PER_SKIN { ui.banner(body, "Banner_IkSolverCapExceeded", "Only the first 16 solvers execute.", pk::WARN, width); }
    if rig.is_some() && diagnostics::degenerate(world, host, ik) {
        let card = ui.banner(body, "Banner_IkDegenerateTransform", "Degenerate transform or non-finite offset. IK keeps the FK pose.", pk::WARN, width);
        ui.fix(card, "Btn_IkFixDegenerateTransform", "Restore Valid 2D Scale/Pose", width, author::editable(state, author::degenerate_source(world, host)));
        if author::degenerate_source(world, host) != host { ui.fix(card, "Btn_IkPingDegenerateSource", "Select Source Ancestor", width, true); }
    }
    for (index, chain) in ik.solvers.iter().enumerate() {
        let collapsed = view.is_some_and(|view| view.folded.contains(&(host, chain.id)));
        draw_chain(&mut ui, body, app, host, ik, rig, index, width, collapsed);
    }
}

fn draw_upstream<'a>(ui: &mut Panel<'_>, parent: UiNodeId, upstream: author::Upstream<'a>, width: f32) -> Option<&'a ResolvedSpriteRig2D> {
    use author::Upstream::*;
    let (id, text, color, action, label) = match upstream {
        Ready(rig) => return Some(rig),
        Shared => ("Banner_IkSharedSkin", "Shared parts follow their group skeleton. This IK needs an independent rig.", pk::INFO, "Btn_IkBindingMode", "Review Binding Mode"),
        MissingSkin => ("Banner_IkMissingSkin2D", "IK requires Sprite Skin 2D.", pk::WARN, "Btn_IkAddSpriteSkin2D", "+ Add Sprite Skin 2D"),
        Disabled => ("Banner_IkUnassignedRig", "Sprite Skin 2D is disabled.", pk::INFO, "Btn_IkEnableSkin2D", "Enable Sprite Skin 2D"),
        Unassigned => ("Banner_IkUnassignedRig", "Assign a rig to use IK.", pk::MUTED, "Btn_IkFocusSkin2dRig", "Choose Rig Asset"),
        Suspended => ("Banner_IkUpstreamRigSuspended", "Suspended — Upstream SpriteRig2D failed validation. Fix the rig above; IK chains stay intact.",
            pk::WARN, "Btn_IkInspectUpstreamRig", "Inspect Rig Asset"),
    };
    let card = ui.banner(parent, id, text, color, width);
    ui.fix(card, action, label, width, true);
    None
}

fn draw_chain(ui: &mut Panel<'_>, parent: UiNodeId, app: &App, host: Entity, ik: &SpriteIk2D, rig: Option<&ResolvedSpriteRig2D>, index: usize, outer: f32, collapsed: bool) {
    let world = &app.world;
    let chain = &ik.solvers[index];
    let cid = chain.id;
    let id = |name| format!("{name}_{cid}");
    let width = outer - 12.0;
    let edit = rig.is_some() && author::editable(ui.state, host);
    let card = ui.column(parent, &id("Panel_IkChain"), UiStyle { width: Some(outer), fill_color: pk::INPUT,
        border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 2.0, pad: Some([6.0, 3.0, 6.0, 4.0]), ..Default::default() });
    let first = ui.row(card, &id("Row_IkHead"), width);
    let wide = ui.outer >= 320.0;
    let tiny = ui.outer < 240.0;
    let effective = if ik.enabled && chain.enabled && ik.weight.is_finite() && chain.weight.is_finite() {
        ik.weight.clamp(0.0, 1.0) * chain.weight.clamp(0.0, 1.0)
    } else { 0.0 };
    ui.button(first, &id("Fold_IkChain"), if collapsed { "▸" } else { "▾" }, 20.0, true);
    let check_id = id("Chk_IkChainEnabled");
    let check = crate::insp_widgets::checkbox_control(ui.tree, &check_id, chain.enabled, edit);
    let node = ui.tree.get_mut(check).unwrap();
    node.accessible_label = Some(if chain.enabled { "Enable chain on".into() } else { "Enable chain off".into() });
    if edit && ui.state.canvas_controls.focus.as_deref() == Some(check_id.as_str()) {
        node.style.border_width = 1.0;
        node.style.border_color = pk::IC_ANIM;
    }
    ui.tree.add_child(first, check);
    let index_caption = format!("#{index}");
    let order_width = kit::measure(&index_caption, 11.0, FontKind::Sans).ceil() + 2.0;
    ui.label(first, &id("Lbl_IkOrder"), &index_caption, pk::MUTED, order_width);
    // Fold and Enabled take 20 px each. Every extra item adds a 4 px row gap.
    let order_buttons = if tiny { 0.0 } else { 3.0 * (22.0 + 4.0) };
    let weight_label = if wide { 45.0 + 4.0 } else { 0.0 };
    let name_width = width - 2.0 * 20.0 - 3.0 * 4.0 - order_width - order_buttons - weight_label;
    ui.field(first, &id("Input_IkChainName"), &fit(&chain.name, name_width - 7.0), name_width, edit);
    let controls = if tiny { ui.row(card, &id("Row_IkOrder"), width) } else { first };
    if tiny || wide { ui.label(controls, &id("Lbl_IkWeightHead"), &format!("w_eff {effective:.2}"), pk::MUTED, if tiny { width - 78.0 } else { 45.0 }); }
    ui.button(controls, &id("Btn_IkChainUp"), "↑", 22.0, edit && index > 0);
    ui.button(controls, &id("Btn_IkChainDown"), "↓", 22.0, edit && index + 1 < ik.solvers.len());
    ui.button(controls, &id("Btn_IkChainDelete"), "×", 22.0, author::editable(ui.state, host));
    if collapsed { return; }
    draw_joints(ui, card, world, host, rig, chain, width, edit);
    draw_target(ui, card, app, host, rig, chain, width, edit);
    draw_settings(ui, card, world, host, chain, width, edit);
    ui.weight(card, Some(cid), chain.weight, width, edit);
    ui.label(card, &format!("Lbl_IkEffWeight_{cid}::lbl"), &format!("Effective: w_eff = {effective:.2}{}", if effective == 0.0 { " (0 ULP)" } else { "" }), pk::MUTED, width);
    if let Some(rig) = rig { diagnostics::draw(ui, card, world, host, rig, ik, index, width); }
}

fn draw_joints(ui: &mut Panel<'_>, parent: UiNodeId, world: &World, host: Entity, rig: Option<&ResolvedSpriteRig2D>, chain: &TwoBoneIkChain2D, width: f32, edit: bool) {
    let id = |name| format!("{name}_{}", chain.id);
    for (prefix, label, joint) in [("Pick_IkRootJoint", "Root Joint", chain.root_joint_id), ("Pick_IkMidJoint", "Mid Joint", chain.mid_joint_id)] {
        joint_picker(ui, parent, &id(prefix), label, joint, rig, width, edit);
    }
    let eff_id = id("Row_IkEffector");
    let (control, available) = ui.property(parent, &eff_id, "Effector", width);
    let row = if control == parent { ui.row(parent, &eff_id, width) } else { control };
    let is_tip = matches!(chain.effector, IkEffector2D::Joint { .. });
    let has_tip = rig.is_some_and(|rig| author::children(rig, chain.mid_joint_id).next().is_some());
    let half = (available - 4.0) / 2.0;
    ui.button(row, &id("Btn_IkEffModeJoint"), if is_tip { "● Joint" } else { "Joint" }, half, edit && has_tip);
    ui.button(row, &id("Btn_IkEffModeOffset"), if is_tip { "Offset" } else if half < 72.0 { "● Offset" } else { "● Local Offset" }, half, edit);
    // Keep the explanation in the form for as long as this mid joint is a leaf.
    // Adding or removing a row on hover moves the controls the user is pointing at.
    if !has_tip && rig.and_then(|rig| author::joint(rig, chain.mid_joint_id)).is_some() {
        crate::canvas_binding_ui::wrapped_label(ui.tree, parent, &id("IkLeafHint::lbl"),
            &format!("#{} has no child joint; Local Offset drives 2-joint rigs natively", chain.mid_joint_id), pk::MUTED, width);
    }
    match chain.effector {
        IkEffector2D::Joint { tip_joint_id } => joint_picker(ui, parent, &id("Pick_IkTipJoint"), "Tip Joint", tip_joint_id, rig, width, edit && has_tip),
        IkEffector2D::LocalOffset { offset } => {
            for (axis, value) in ["X", "Y"].into_iter().zip(offset) {
                let field = format!("Input_IkOffset{axis}_{}", chain.id);
                let row = ui.row(parent, &format!("{field}::row"), width);
                ui.label(row, &format!("{field}::caption"), &format!("Offset {axis}"), pk::MUTED, 55.0);
                ui.field(row, &field, &format!("{value:.3}"), 74.0, edit);
            }
            ui.button(parent, &id("Btn_IkResetOffsetUnitX"), "[1, 0]", 54.0, edit);
        }
    }
    let lengths = rig.and_then(|rig| diagnostics::lengths(world, host, rig, chain));
    let text = lengths.map_or_else(|| "L1 = — · L2 = —".into(), |[l1,l2]| format!("L1 = {l1:.2} u · L2 = {l2:.2} u"));
    let node = kit::text(ui.tree, format!("Lbl_IkBoneLengths_{}::lbl", chain.id), &text, 11.0, pk::MUTED, FontKind::Mono, Some(width));
    ui.tree.add_child(parent, node);
}

fn joint_picker(ui: &mut Panel<'_>, parent: UiNodeId, id: &str, label: &str, joint: u32, rig: Option<&ResolvedSpriteRig2D>, width: f32, edit: bool) {
    let (row, width) = ui.property(parent, id, label, width);
    let text = rig.and_then(|rig| author::joint(rig, joint)).map_or_else(|| if joint == 0 { "Unassigned ▾".into() } else { format!("#{joint} ▾") },
        |joint| format!("#{} {} ▾", joint.id, joint.name));
    ui.button(row, id, &fit(&text, width - 6.0), width, edit);
}

fn target_text(world: &World, target: RuntimeIkTargetBinding, width: f32) -> (String, [f32; 4]) {
    let (entity, stable_id) = match target {
        RuntimeIkTargetBinding::Unassigned => return ("Unassigned".into(), pk::MUTED),
        RuntimeIkTargetBinding::Missing(id) => return (format!("✖ Missing (#{id})"), pk::ERR),
        RuntimeIkTargetBinding::Entity { entity, stable_id } => (entity, stable_id),
    };
    if target_missing(world, target) { return (format!("✖ Missing (#{stable_id})"), pk::ERR); }
    let suffix = format!(" (#{stable_id})");
    let available = width - 6.0 - kit::measure(&suffix, 11.0, FontKind::Sans);
    let mut name = format!("⌖ {}", author::name(world, entity));
    if kit::measure(&name, 11.0, FontKind::Sans) > available {
        let original = name;
        name = (1..original.chars().count()).rev().map(|count| crate::inspector_anim2d::short(&original, count))
            .find(|short| kit::measure(short, 11.0, FontKind::Sans) <= available).unwrap_or_else(|| "…".into());
    }
    (format!("{name}{suffix}"), pk::HI)
}

fn draw_target(ui: &mut Panel<'_>, parent: UiNodeId, app: &App, host: Entity, rig: Option<&ResolvedSpriteRig2D>, chain: &TwoBoneIkChain2D, width: f32, edit: bool) {
    let world = &app.world;
    let id = |name| format!("{name}_{}", chain.id);
    let wide = ui.outer >= 320.0;
    ui.label(parent, &id("Lbl_IkTarget"), "Target", pk::MUTED, width);
    let row = ui.row(parent, &id("Row_IkTarget"), width);
    let slot_id = id("Slot_IkTarget");
    let view = world.get_resource::<UiState>();
    let missing = target_missing(world, chain.target);
    let slot_width = if wide { width - 144.0 } else { width };
    let (text, color) = target_text(world, chain.target, slot_width);
    let border = view.and_then(|view| view.drop_feedback).filter(|(entity, cid, _)| (*entity, *cid) == (host, chain.id))
        .map(|(_, _, valid)| if valid { pk::OK } else { pk::ERR }).or(missing.then_some(pk::ERR));
    ui.tinted(row, &slot_id, &text, slot_width, edit, color, border);
    let actions = if wide { row } else { ui.row(parent, &id("Row_IkTargetActions"), width) };
    let active = chain.target.resolve_target(world);
    let bound = matches!(chain.target, RuntimeIkTargetBinding::Entity { .. }) && !missing;
    let ready = edit && rig.is_some_and(|rig| goals::can_place(world, host, rig, chain));
    let create = ready && goals::parent_ready(world, host);
    if wide {
        ui.button(actions, &id("Btn_IkPingTarget"), "Select", 45.0, bound);
        ui.button(actions, &id("Btn_IkClearTarget"), "×", 22.0, author::editable(ui.state, host) && chain.target != RuntimeIkTargetBinding::Unassigned);
        ui.button(actions, &id("Btn_IkCreateTarget"), if missing { "Recreate" } else { "⌖ At Tip" }, 65.0, create);
    } else {
        ui.button(actions, &id("Btn_IkCreateTarget"), if missing { "Recreate" } else { "⌖ Tip" }, 72.0, create);
        ui.button(actions, &id("Btn_IkPingTarget"), "Sel", 52.0, bound);
        ui.button(actions, &id("Btn_IkClearTarget"), "×", 40.0, author::editable(ui.state, host) && chain.target != RuntimeIkTargetBinding::Unassigned);
    }
    if let Some(target) = active {
        let lock = goals::alignment_lock(ui.state, app, host, target);
        ui.button(parent, &id(goals::ALIGN), lock.unwrap_or("Match Target to FK Pose"), width, ready && lock.is_none());
    } else if bound { ui.label(parent, &format!("{slot_id}::inactive"), "(Inactive · Skipped)", pk::MUTED, width); }
}

fn draw_settings(ui: &mut Panel<'_>, parent: UiNodeId, world: &World, host: Entity, chain: &TwoBoneIkChain2D, width: f32, edit: bool) {
    let id = |name| format!("{name}_{}", chain.id);
    let ccw = chain.bend_direction == BendDirection2D::CounterClockwise;
    let anatomy = chain.mirror_mode == IkMirrorMode::PreserveAnatomy;
    let (line, available) = if ui.outer >= 320.0 { ui.property(parent, &id("IkBend"), "Bend Direction", width) } else {
        ui.label(parent, &id("Lbl_IkBend"), "Bend Direction", pk::MUTED, width);
        (ui.row(parent, &id("Row_IkBend"), width), width)
    };
    let flip = if ui.outer < 240.0 { 44.0 } else { 52.0 };
    let half = (available - flip - 8.0) / 2.0;
    ui.tinted(line, &id("Seg_IkBendCcw"), "↺ CCW", half, edit, if ccw { pk::OK } else { pk::MUTED }, ccw.then_some(pk::OK));
    ui.tinted(line, &id("Seg_IkBendCw"), "↻ CW", half, edit, if ccw { pk::MUTED } else { pk::INFO }, (!ccw).then_some(pk::INFO));
    ui.button(line, &id("Btn_IkFlipBend"), if ui.outer < 240.0 { "⇄" } else { "⇄ Flip" }, flip, edit);
    let mirror = id("Pick_IkMirrorMode");
    let (row, picker_width) = ui.property(parent, &mirror, "Mirror Mode", width);
    ui.button(row, &mirror, if anatomy { "Preserve Anatomy ▾" } else { "World Chirality ▾" }, picker_width, edit);
    if author::host_plane(world, host).is_some_and(|plane| author::determinant(plane) < 0.0) {
        let sign = if ccw == anatomy { "CCW" } else { "CW" };
        crate::canvas_binding_ui::wrapped_label(ui.tree, parent, &format!("Lbl_IkMirrorHint_{}::lbl", chain.id),
            &format!("Mirrored (σ = −1) · Effective Bend: {sign}"), pk::INFO, width);
    }
    let constrain = id("Chk_IkConstrainRot");
    let caption = if ui.outer < 240.0 { "Constrain Rotation" } else { "Constrain Effector Rotation" };
    if !matches!(chain.effector, IkEffector2D::Joint { .. }) { ui.button(parent, &constrain, "Tip Joint required for rotation", width, false); }
    else if edit { labeled_toggle(ui.tree, ui.state, parent, &constrain, caption, chain.constrain_effector_rotation, width); }
    else {
        let caption = if chain.constrain_effector_rotation { "Constrain Rotation: On" } else { "Constrain Rotation: Off" };
        ui.button(parent, &constrain, caption, width, false);
    }
}
