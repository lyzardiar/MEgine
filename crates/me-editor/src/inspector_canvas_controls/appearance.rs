use super::*;

pub(crate) fn badges(world: &World, e: Entity) -> Vec<(&'static str, [u32; 3])> {
    let warning = [0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF];
    let mut out = Vec::new();
    if let Some(mask) = world.get::<RectMask2D>(e) {
        out.push(("Mask", if mask.enabled { [0x193226FF, 0x3FB950FF, 0x7EE787FF] } else { [0x23272EFF, 0x4B5263FF, 0x7F8796FF] }));
    }
    if world.get::<ScrollRect>(e).is_some() {
        out.push(if Slot::ScrollContent.resolve(world, e).is_ok() { ("Scroll", [0x1A2E44FF, 0x61AFEFFF, 0x79C0FFFF]) } else { ("!Scroll", warning) });
    }
    if world.get::<UiInputField>(e).is_some() {
        out.push(if Slot::InputText.resolve(world, e).is_ok() { ("Input", [0x2B2144FF, 0xA371F7FF, 0xD2A8FFFF]) } else { ("!Input", warning) });
    }
    out
}

const BADGE_FONT_SIZE: f32 = 10.0;

fn badge_width(text: &str) -> f32 {
    kit::measure(text, BADGE_FONT_SIZE, FontKind::Mono) + 8.0
}

pub(crate) fn badge(tree: &mut UiTree, row: UiNodeId, id: &str, text: &str, colors: [u32; 3]) {
    let [fill_color, border_color, text_color] = colors.map(rgba);
    let node = kit::text(tree, format!("{id}::Badge::{text}"), text, BADGE_FONT_SIZE, text_color, FontKind::Mono, Some(badge_width(text)));
    tree.set_style(node, UiStyle { height: Some(15.0), fill_color, border_color, border_width: 1.0, corner_radius: 5.0,
        flex_shrink: if matches!(text, "DRAG" | "DROP") { 0.0 } else { 1.0 },
        text_align: me_ui::TextAlign::Center, ..tree.get(node).unwrap().style });
    tree.add_child(row, node);
}

#[derive(Default)]
pub(crate) struct ControlUi {
    pub(crate) text_edit: Option<crate::inspector_2d::text_edit::Draft>,
    pub(crate) sprite_shape: crate::inspector_2d::inspector_sprite_shape_2d::actions::UiState,
    pub(crate) sprite_mask: crate::inspector_sprite_mask::EditorUi,
    pub mask_drag_side: Option<usize>,
    pub(crate) mask_drag: std::cell::Cell<Option<crate::inspector_2d::inspector_ui_mask_actions::UiMaskCutoffDragSession>>,
    pub(crate) drag_drop_alpha: std::cell::Cell<Option<crate::inspector_drag_drop_actions::AlphaDrag>>,
    pub(crate) mask_number_owner: std::cell::Cell<Option<Entity>>,
    pub(crate) canvas_scalar_drag: std::cell::RefCell<Option<actions::ScalarDrag>>,
    pub(crate) mask_flash: Option<(Entity, std::time::Instant)>,
    pub(crate) mask_picker_anchor: Option<String>,
    pub(crate) mask_picker_owner: Option<Entity>,
    pub(crate) mask_picker_generation: u64,
    pub(crate) mask_reveal_image: std::cell::Cell<Option<Entity>>,
    pub(crate) mask_opaque: std::cell::RefCell<std::collections::HashMap<std::path::PathBuf, (std::time::SystemTime, bool)>>,
    pub(crate) mask_fallbacks: std::collections::HashMap<me_render::sprite_assets::SpriteReference, (me_base::AssetGuid, String)>,
    pub image_fill: crate::inspector_image_fill_actions::FillUi,
    pub alpha_drag: std::cell::Cell<Option<crate::inspector_canvas_group_actions::AlphaDragSession>>,
    pub flash: Option<(Entity, String, std::time::Instant)>,
    pub(crate) scrollbar_binding_feedback: [Option<(Entity, String)>; 2],
    pub show_password: Option<Entity>,
    pub focus: Option<String>,
    pub frame: std::cell::RefCell<Option<me_ui_bridge::CanvasFrame>>,
    pub color_drag: Option<(Entity, crate::canvas_color::CanvasColor, [f32; 4])>,
    pub orders: std::collections::HashMap<Entity, [Control; 3]>,
}

impl ControlUi {
    pub fn order(&self, entity: Entity) -> [Control; 3] { self.orders.get(&entity).copied().unwrap_or(Control::ALL) }
}

pub(crate) fn highlight_check(tree: &mut UiTree, state: &EditorState, id: &str) {
    if state.canvas_controls.focus.as_deref() != Some(id) { return; }
    let widget = tree.iter().find(|(_, node)| node.name == id).map(|(widget, _)| widget);
    if let Some(widget) = widget { highlight_check_at(tree, widget); }
}

pub(crate) fn highlight_check_at(tree: &mut UiTree, widget: UiNodeId) {
    let node = tree.get(widget).unwrap();
    let style = node.style;
    let color = if crate::insp_widgets::shared_tab_control(&node.name) && (style.border_color == pk::ERR || style.border_color == pk::PINK) { style.border_color } else { pk::HI };
    let well_name = format!("{}::well", node.name);
    let target = node.children.iter().copied()
        .find(|&child| tree.get(child).is_some_and(|node| node.name == well_name))
        .unwrap_or(widget);
    let target_style = tree.get(target).unwrap().style;
    tree.set_style(target, UiStyle { border_width: 2.0, border_color: color, ..target_style });
}

pub(crate) fn wrap_caption(text: &str, width: f32) -> String {
    let mut output = String::new();
    for (i, paragraph) in text.split('\n').enumerate() {
        if i > 0 { output.push('\n'); }
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() {
                if kit::measure(&format!("{line} {word}"), 11.0, FontKind::Sans) + 3.0 > width {
                    output.push_str(&line);
                    output.push('\n');
                    line.clear();
                } else { line.push(' '); }
            }
            line.push_str(word);
        }
        output.push_str(&line);
    }
    output
}

pub(super) fn constraint_column(tree: &mut UiTree, row: UiNodeId, label: &str, weight: f32) -> UiNodeId {
    let group = tree.spawn(format!("InputConstraints::{label}"), WidgetKind::Panel, UiStyle {
        width: Some(0.0), flex_grow: weight, gap: 2.0, ..Default::default()
    });
    let caption = kit::text(tree, format!("InputConstraints::{label}::caption"), label, 11.0, pk::MUTED, FontKind::Sans, None);
    tree.add_child(group, caption);
    let controls = kit::row(tree, format!("InputConstraints::{label}::row"), 24.0, 0.0, [0.0; 2]);
    tree.add_child(group, controls);
    tree.add_child(row, group);
    controls
}

// Form rows must stay still while the pointer moves to the next control.
// Render transient help in the same hit-transparent layer as reference paths.
fn field_help(state: &EditorState, id: &str) -> Option<&'static str> {
    match id {
        "Input_Col3dHalfX" | "Input_Col3dHalfY" | "Input_Col3dHalfZ" => Some("Full size = 2 × Half Extents × |WorldScale|"),
        "Input_Col3dHalfHeight" => Some("0.0 = spherical capsule"),
        _ if state.is_playing && ["ScriptAssetPick_", "ScriptMoveUp_", "ScriptMoveDown_"].iter().any(|prefix| id.starts_with(prefix)) =>
            Some("Stop Play Mode to modify script slot structure"),
        _ => None,
    }
}

fn script_reference(id: &str) -> bool { id.starts_with("Fold_Script_") || id.starts_with("ScriptAssetPick_") }

pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, [w, h]: [f32; 2]) -> bool {
    let id = state.hovered.as_str();
    let texture_choice = crate::inspector_raw_image::texture_picker::choice_tip(state, id).is_some();
    if state.open_menu != OpenMenu::None && !texture_choice { return false; }
    let script_tip = |id: &str| {
        if !script_reference(id) { return None; }
        let (_, node) = tree.iter().find(|(_, node)| node.name == id)?;
        // The rendered control carries the resolved path on the second line of its label.
        let (_, path) = node.accessible_label.as_deref()?.split_once('\n')?;
        Some(field_help(state, id).map_or_else(|| path.to_owned(), |help| format!("{path}\n{help}")))
    };
    let control_tip = |id| crate::inspector_raw_image::texture_tip(app, state, id)
        .or_else(|| crate::inspector_event_trigger::hover_tip(&app.world, state, id).map(|tip| (id, tip)))
        .or_else(|| crate::inspector_2d::sprite_reference_tip(app, state, id).map(|tip| (id, tip)))
        .or_else(|| crate::inspector_2d::adaptive::tooltip(id).map(|tip| (id, tip.into())))
        .or_else(|| script_tip(id).map(|tip| (id, tip)))
        .or_else(|| field_help(state, id).map(|tip| (id, tip.into())))
        .or_else(|| crate::inspector_particle_3d::texture_tip(state, app, id).map(|tip| (id, tip)));
    let focus_tip = control_tip(id).or_else(|| {
        if state.focus_panel != crate::state::FocusPanel::Inspector { return None; }
        state.canvas_controls.focus.as_deref().and_then(control_tip)
            .or_else(|| crate::inspector_particle_3d::focused_texture(state).and_then(control_tip))
            .or_else(|| state.script_ui.keyboard.as_deref().and_then(|target| script_tip(target).map(|tip| (target, tip))))
    });
    let inspector_tip = focus_tip.is_some();
    let (id, focus_tip) = focus_tip.map_or((id, None), |(id, tip)| (id, Some(tip)));
    let tip = if let Some(tip) = focus_tip {
        tip
    } else if id == "InspUniformScaleBtn" {
        "Constrain proportions. When linked, Shift-drag X or Y to scale only the XY plane.".into()
    } else if id == "Btn_SceneToggleMaskClip" {
        "Mask Clip · Toggle 25% overflow preview".into()
    } else if id == crate::viewport_tabs::canvas_image_mask_gizmos::TOGGLE {
        "Mask Aperture · Show pass-through and the Scene ray probe (Alt+M)".into()
    } else if id == crate::canvas_nav_actions::FLOW {
        "Nav Flow · Show Canvas navigation in Scene 2D".into()
    } else if let Some(tip) = crate::inspector_virtual_list::hover_tip(&app.world, state, id) {
        tip
    } else if let Some((bits, _)) = id.strip_prefix("EntityRow_").map(|row| row.split_once("::").unwrap_or((row, "")))
        && let Some(entity) = bits.parse::<u64>().ok().and_then(Entity::try_from_bits)
        && let Some(&mask) = app.world.get::<me_scene::UiMask>(entity)
        && let Some(gate) = crate::inspector_2d::inspector_ui_mask_diag::status(state, app, entity, mask).gate
    {
        gate.tip().into()
    } else if let Some(slot) = state.canvas_nav.drop_slot.filter(|_| state.hier_drag_entity.is_some()) {
        let (Some(owner), Some(target)) = (state.inspected_entity(), state.hier_drag_entity) else { return false };
        let Err(reason) = crate::canvas_nav_actions::validate(app, owner, slot, target) else { return false };
        reason.into()
    } else if let Some(tip) = state.inspected_entity().and_then(|owner| crate::inspector_canvas_sprite_swap::reference_tip(&app.world, owner, id)) {
        tip
    } else if let Some(tip) = state.inspected_entity().and_then(|owner| crate::inspector_standard_controls::scrollbar::reference_tip(&app.world, owner, id)) {
        tip
    } else {
        let Some((slot, owner)) = actions::slot_by_id(id).zip(state.inspected_entity()) else { return false; };
        if let Some(target) = state.hier_drag_entity {
            let Err(reason) = actions::validate(&app.world, owner, slot, target) else { return false; };
            reason.into()
        } else {
            let Some(target) = slot.binding(&app.world, owner).and_then(|binding| binding.resolve(&app.world)) else { return false; };
            actions::path(&app.world, target)
        }
    };
    let trigger = state.canvas_nav.drop_slot.filter(|_| state.hier_drag_entity.is_some()).unwrap_or(id);
    let anchor = trigger.starts_with("EntityRow_").then(|| crate::workspace::find_rect(tree, &format!("{trigger}::UiMaskBadge"))).flatten();
    let Some(anchor) = anchor.or_else(|| crate::workspace::find_rect(tree, if texture_choice { "RawImageTexturePick" } else { trigger })) else { return false; };
    let raw_image_tip = texture_choice || crate::inspector_raw_image::tab_control(trigger);
    let inspector_tip = inspector_tip || matches!(trigger, "SpriteAssetPickBtn" | "InspUniformScaleBtn") || crate::inspector_event_trigger::is_control(trigger) || raw_image_tip || crate::inspector_2d::adaptive::tooltip(trigger).is_some();
    let inspector = (inspector_tip && !texture_choice).then(|| crate::workspace::find_rect(tree, "InspectorBody")).flatten();
    if inspector.is_some_and(|body| anchor.y + anchor.height <= body.y || anchor.y >= body.y + body.height) { return false; }
    let sidebar = inspector.and_then(|body| {
        let left = body.x - 8.0;
        let right = w - body.x - body.width - 8.0;
        let (width, on_left) = if left >= right { (left, true) } else { (right, false) };
        (width >= 120.0).then_some((width, on_left, body))
    });
    let max_width = sidebar.map_or(w - 8.0, |(width, _, _)| width);
    let width = (kit::measure(&tip, 11.0, FontKind::Sans) + if inspector_tip { 17.0 } else { 14.0 }).clamp(20.0, max_width.max(20.0));
    let wrap = trigger.starts_with("Slot_Scrollbar") || crate::inspector_canvas_sprite_swap::tab_control(trigger) || inspector_tip;
    let native_wrap = raw_image_tip || script_reference(trigger);
    let tip = if wrap && !native_wrap { crate::inspector_standard_controls::scrollbar::wrap(&tip, width - 14.0) } else { tip };
    let height = if native_wrap { (kit::wrapped_text_height(&tip, 11.0, FontKind::Sans, width - 10.0).ceil() + 6.0).max(22.0) }
        else if wrap { (tip.lines().count() as f32 * 16.0 + 6.0).max(22.0) } else { 22.0 };
    let x = anchor.x.clamp(4.0, (w - width - 4.0).max(4.0));
    let (x, y) = if let Some((_, on_left, body)) = sidebar {
        let x = if on_left { body.x - width - 4.0 } else { body.x + body.width + 4.0 };
        (x, (anchor.y + (anchor.height - height) * 0.5).clamp(4.0, (h - height - 4.0).max(4.0)))
    } else if let Some(body) = inspector.filter(|body| body.y >= height + 4.0) {
        (x, body.y - height - 4.0)
    } else {
        (x, if anchor.y + anchor.height + height + 4.0 < h { anchor.y + anchor.height + 3.0 } else { (anchor.y - height - 3.0).max(0.0) })
    };
    let node = kit::text(tree, "CanvasControls::Tooltip", &tip, 11.0, pk::HI, FontKind::Sans, Some(width));
    tree.set_style(node, UiStyle { absolute_pos: Some([x, y]), popup: true, hit_test_transparent: true, height: Some(height), ellipsis: !wrap, padding: 5.0, fill_color: pk::INPUT,
        border_color: pk::INPUT_BORDER, border_width: 1.0, corner_radius: 4.0, ..tree.get(node).unwrap().style });
    tree.add_child(root, node);
    true
}
