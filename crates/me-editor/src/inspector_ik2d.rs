//! Self-drawn Sprite IK Inspector with stable chain control IDs.
mod author;
mod commands;
mod diagnostics;
#[cfg(test)]
mod tests;
pub(crate) mod input;

#[cfg(test)]
use author::target_request;
pub(crate) use commands::{add_menu_item, command, drop_target, hover_target, keep_picker_open, picker_entries};
pub(crate) use diagnostics::{refresh_console, reset_console};
pub(crate) use input::{cancel, picker_key, preview_field};

use crate::{kit, state::EditorState, theme_ext::pk};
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
    picker_owner: Option<Entity>,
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
                border_width: 1.0, border_color: border.unwrap_or(if focused { pk::IC_ANIM } else { pk::INPUT_BORDER }),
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

    fn stripe(&mut self, parent: UiNodeId, id: &str, position: [f32; 2], size: [f32; 2], color: [f32; 4]) {
        let child = self.tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some(position), width: Some(size[0]), height: Some(size[1]),
            fill_color: color, corner_radius: 0.0, ..Default::default() });
        self.tree.add_child(parent, child);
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
            UiStyle { width: Some(slider_width), height: Some(24.0), flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(slider_parent, slider);
        let position = (slider_width - 6.0) * value.clamp(0.0, 1.0);
        let position = if position.is_finite() { position } else { 0.0 };
        self.stripe(slider, &format!("{slider_id}::Track"), [3.0, 10.0], [slider_width - 6.0, 4.0], pk::INPUT_BORDER);
        if position > 0.0 { self.stripe(slider, &format!("{slider_id}::Fill"), [3.0, 10.0], [position, 4.0], pk::IC_ANIM); }
        self.stripe(slider, &format!("{slider_id}::Thumb"), [position, 7.0], [6.0, 10.0], pk::HI);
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
    let top = kit::hline(ui.tree, "Fold_SpriteIk2D::top");
    ui.tree.get_mut(top).unwrap().style.fill_color = crate::inspector_style::EDGE;
    ui.tree.add_child(body, top);
    let header = ui.tree.spawn("SpriteIk2D::header", WidgetKind::Panel, UiStyle {
        width: Some(outer), direction: FlexDir::Row, height: Some(23.0), gap: 4.0, pad: Some([3.0, 0.0, 4.0, 0.0]),
        align_items: Some(Align::Center), flex_shrink: 0.0, fill_color: crate::inspector_style::HEADER, ..Default::default()
    });
    ui.tree.add_child(body, header);
    let folded = state.canvas_fields_folded.contains("Fold_SpriteIk2D");
    let title = if ik.enabled { "Sprite IK 2D" } else { "Sprite IK 2D · Bypassed" };
    let fold_focused = ui.state.canvas_controls.focus.as_deref() == Some("Fold_SpriteIk2D");
    let fold = ui.tree.spawn("Fold_SpriteIk2D", WidgetKind::Button { label: String::new(), hovered: ui.state.hovered == "Fold_SpriteIk2D", pressed: false }, UiStyle {
        direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(23.0), gap: 4.0,
        pad: Some([0.0, 0.0, 2.0, 0.0]), align_items: Some(Align::Center), clip_children: true,
        fill_color: if ui.state.hovered == "Fold_SpriteIk2D" { pk::HOVER } else { pk::CLEAR },
        border_width: if fold_focused { 1.0 } else { 0.0 }, border_color: if fold_focused { pk::IC_ANIM } else { pk::CLEAR }, corner_radius: 0.0, ..Default::default()
    });
    let chev = kit::icon(ui.tree, "Fold_SpriteIk2D::chev", if folded { ic::CHEVRON_RIGHT } else { ic::CHEVRON_DOWN }, 12.0, pk::MUTED);
    ui.tree.add_child(fold, chev);
    let cb = crate::insp_widgets::checkbox_control(ui.tree, "Chk_Ik2dEnabled", ik.enabled, edit);
    let title_lbl = kit::text_grow(ui.tree, "Fold_SpriteIk2D::lbl", title, 12.0, if ik.enabled { pk::HI } else { pk::MUTED }, FontKind::SansSemibold);
    ui.tree.add_child(fold, title_lbl);
    ui.tree.add_child(header, fold);
    ui.tree.add_child(header, cb);
    if edit {
        let menu = kit::icon_btn(ui.tree, ui.state, "CompMenu_SpriteIk2D", ic::MORE_VERTICAL, 22.0, 13.0, false, pk::TEXT);
        ui.tree.add_child(header, menu);
    } else {
        let menu = ui.tree.spawn("CompMenu_SpriteIk2D", WidgetKind::Panel, UiStyle {
            width: Some(22.0), height: Some(22.0), align_items: Some(Align::Center), justify: Some(Align::Center),
            flex_shrink: 0.0, hit_test_transparent: true, ..Default::default()
        });
        let icon = kit::icon(ui.tree, "CompMenu_SpriteIk2D::ic", ic::MORE_VERTICAL, 13.0, pk::MUTED);
        ui.tree.add_child(menu, icon);
        ui.tree.add_child(header, menu);
    }
    if folded { return; }
    let body = ui.column(body, "SpriteIk2D::body", UiStyle { width: Some(outer), pad: Some([8.0, 4.0, 8.0, 6.0]), ..Default::default() });
    ui.weight(body, None, ik.weight, width, edit);
    let show_gizmos = state.ik2d_show_gizmos;
    let gizmo_focused = ui.state.canvas_controls.focus.as_deref() == Some("Chk_Ik2dShowGizmos");
    let gizmo_btn = ui.tree.spawn("Chk_Ik2dShowGizmos", WidgetKind::Button { label: String::new(), hovered: ui.state.hovered == "Chk_Ik2dShowGizmos", pressed: false }, UiStyle {
        direction: FlexDir::Row, width: Some(width), height: Some(24.0), gap: 5.0, pad: Some([5.0, 0.0, 5.0, 0.0]),
        align_items: Some(Align::Center), flex_shrink: 0.0, clip_children: true, corner_radius: 2.0,
        fill_color: if ui.state.hovered == "Chk_Ik2dShowGizmos" { pk::INPUT_BORDER } else { pk::INPUT },
        border_width: 1.0, border_color: if gizmo_focused { pk::IC_ANIM } else { pk::INPUT_BORDER }, ..Default::default()
    });
    let gizmo_ic = kit::icon(ui.tree, "Chk_Ik2dShowGizmos::ic", if show_gizmos { ic::CHECK } else { ic::SQUARE }, 12.0, if show_gizmos { pk::IC_ANIM } else { pk::MUTED });
    let gizmo_lbl = kit::text_grow(ui.tree, "Chk_Ik2dShowGizmos::lbl", "Show IK Gizmos", 11.0, pk::HI, FontKind::Sans);
    ui.tree.add_child(gizmo_btn, gizmo_ic);
    ui.tree.add_child(gizmo_btn, gizmo_lbl);
    ui.tree.add_child(body, gizmo_btn);
    ui.separator(body, width);
    let rig = draw_upstream(&mut ui, body, author::upstream(world, host), width);
    let can_add = edit && rig.is_some() && ik.solvers.len() < MAX_IK_SOLVERS_PER_SKIN && ik.next_solver_id < u32::MAX;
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
    if ik.solvers.len() > MAX_IK_SOLVERS_PER_SKIN { ui.banner(body, "Banner_IkSolverCapExceeded", "Only the first 16 solvers execute.", pk::WARN, width); }
    if rig.is_some() && diagnostics::degenerate(world, host, ik) {
        let card = ui.banner(body, "Banner_IkDegenerateTransform", "Degenerate transform or non-finite offset. IK keeps the FK pose.", pk::WARN, width);
        ui.fix(card, "Btn_IkFixDegenerateTransform", "Restore Valid 2D Scale/Pose", width, author::editable(state, author::degenerate_source(world, host)));
        if author::degenerate_source(world, host) != host { ui.fix(card, "Btn_IkPingDegenerateSource", "Select Source Ancestor", width, true); }
    }
    for (index, chain) in ik.solvers.iter().enumerate() {
        let collapsed = view.is_some_and(|view| view.folded.contains(&(host, chain.id)));
        draw_chain(&mut ui, body, world, host, ik, rig, index, width, collapsed);
    }
}

fn draw_upstream<'a>(ui: &mut Panel<'_>, parent: UiNodeId, upstream: author::Upstream<'a>, width: f32) -> Option<&'a ResolvedSpriteRig2D> {
    use author::Upstream::*;
    let (id, text, color, action, label) = match upstream {
        Ready(rig) => return Some(rig),
        MissingSkin => ("Banner_IkMissingSkin2D", "Add SpriteSkin2D to use IK.", pk::WARN, "Btn_IkAddSpriteSkin2D", "+ Add SpriteSkin2D"),
        Disabled => ("Banner_IkUnassignedRig", "SpriteSkin2D is disabled.", pk::INFO, "Btn_IkEnableSkin2D", "Enable SpriteSkin2D"),
        Unassigned => ("Banner_IkUnassignedRig", "Assign a SpriteRig2D to use IK.", pk::INFO, "Btn_IkFocusSkin2dRig", "Choose Rig Asset"),
        Suspended => ("Banner_IkUpstreamRigSuspended", "Suspended — Upstream SpriteRig2D failed validation. Fix the rig above; IK chains stay intact.",
            pk::WARN, "Btn_IkInspectUpstreamRig", "Inspect Rig Asset"),
    };
    let card = ui.banner(parent, id, text, color, width);
    ui.fix(card, action, label, width, true);
    None
}

fn draw_chain(ui: &mut Panel<'_>, parent: UiNodeId, world: &World, host: Entity, ik: &SpriteIk2D, rig: Option<&ResolvedSpriteRig2D>, index: usize, outer: f32, collapsed: bool) {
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
    ui.button(first, &id("Chk_IkChainEnabled"), if chain.enabled { "✓" } else { "□" }, 20.0, edit);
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
    draw_target(ui, card, world, host, rig, chain, width, edit);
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
        RuntimeIkTargetBinding::Unassigned => return ("None (Transform)".into(), pk::MUTED),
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

fn draw_target(ui: &mut Panel<'_>, parent: UiNodeId, world: &World, host: Entity, rig: Option<&ResolvedSpriteRig2D>, chain: &TwoBoneIkChain2D, width: f32, edit: bool) {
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
    let active = chain.target.resolve_target(world).is_some();
    let bound = matches!(chain.target, RuntimeIkTargetBinding::Entity { .. }) && !missing;
    let create = edit && rig.is_some_and(|rig| author::matrices(world, host, rig, chain, true).is_some()) && author::target_request(world, host, chain.id).is_some();
    if wide {
        ui.button(actions, &id("Btn_IkPingTarget"), "Select", 45.0, bound);
        ui.button(actions, &id("Btn_IkClearTarget"), "×", 22.0, author::editable(ui.state, host) && chain.target != RuntimeIkTargetBinding::Unassigned);
        ui.button(actions, &id("Btn_IkCreateTarget"), if missing { "Recreate" } else { "⌖ At Tip" }, 65.0, create);
    } else {
        ui.button(actions, &id("Btn_IkCreateTarget"), if missing { "Recreate" } else { "⌖ Tip" }, 72.0, create);
        ui.button(actions, &id("Btn_IkPingTarget"), "Sel", 52.0, bound);
        ui.button(actions, &id("Btn_IkClearTarget"), "×", 40.0, author::editable(ui.state, host) && chain.target != RuntimeIkTargetBinding::Unassigned);
    }
    if bound && !active { ui.label(parent, &format!("{slot_id}::inactive"), "(Inactive · Skipped)", pk::MUTED, width); }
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
    let is_joint = matches!(chain.effector, IkEffector2D::Joint { .. });
    let caption = if !is_joint { "Tip Joint required for rotation" } else if chain.constrain_effector_rotation { "✓ Constrain Effector Rotation" } else { "□ Constrain Effector Rotation" };
    ui.button(parent, &id("Chk_IkConstrainRot"), caption, width, edit && is_joint);
}
