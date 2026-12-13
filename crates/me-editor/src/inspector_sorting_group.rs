//! Native Sorting Group Inspector and world 2D renderer ownership feedback.

use crate::{canvas_binding_ui::wrapped_label, insp_widgets, kit, state::{EditorState, FocusedInput, OpenMenu}, theme_ext::pk};
use crate::theme_ext::{hex, with_alpha};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World, WorldTransform, tilemap::Tilemap};
use me_render::{SORTING_LAYERS_2D, SortingGroup, SpriteRenderer};
use me_scene::SceneName;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) mod actions;

pub(crate) const FOLD: &str = "Fold_SortingGroup";
pub(crate) const MENU: &str = "CompMenu_SortingGroup";
pub(crate) const LAYER: &str = "SortingGroupLayerPickBtn";
const ORDER: &str = "SortingGroupOrder";
const SCRUB: &str = "SortingGroupOrderScrub";
const ORDER_INPUT: &str = "CanvasEdit_SortingGroupOrder";
const FALLBACK: &str = "Btn_SortingGroupResetLayerDefault";

struct Layout {
    pad: [f32; 4],
    gap: f32,
    label: f32,
    shorten: usize,
}

impl Layout {
    fn new(width: f32) -> Self {
        if width >= 320.0 { Self { pad: [18.0, 2.0, 12.0, 10.0], gap: 8.0, label: 96.0, shorten: 28 } }
        else if width >= 260.0 { Self { pad: [12.0, 2.0, 8.0, 8.0], gap: 5.0, label: 78.0, shorten: 20 } }
        else { Self { pad: [8.0, 2.0, 8.0, 8.0], gap: 4.0, label: 54.0, shorten: 14 } }
    }
}

#[derive(Default)]
pub(super) struct Scope {
    pub(super) nearest: Option<Entity>,
    root: Option<Entity>,
    pub(super) disabled: Option<Entity>,
    groups: Vec<Entity>,
    invalid: Option<Entity>,
}

// Read the group prefix and the nearest disabled group needed for pass-through diagnostics.
pub(super) fn scope(world: &World, entity: Entity, include_self: bool) -> Scope {
    let first = if include_self { Some(entity) } else { world.get::<ParentEntity>(entity).map(|parent| parent.0) };
    let mut result = Scope::default();
    if crate::canvas_ops::canvas_ancestor(world, entity).is_some() { return result; }
    let mut current = first;
    let mut visited = Vec::new();
    while let Some(node) = current {
        if visited.contains(&node) { break; }
        visited.push(node);
        if let Some(group) = world.get::<SortingGroup>(node) {
            if result.nearest.is_none() && !group.enabled { result.disabled.get_or_insert(node); }
            if group.enabled {
                if !finite_z(world, node) { return Scope { invalid: Some(node), ..Default::default() }; }
                result.groups.push(node);
                result.nearest.get_or_insert(node);
                result.root = Some(node);
                if group.sort_at_root { break; }
            }
        }
        current = world.get::<ParentEntity>(node).map(|parent| parent.0);
    }
    result
}

fn finite_z(world: &World, entity: Entity) -> bool {
    world.get::<WorldTransform>(entity).is_none_or(|transform| transform.matrix[14].is_finite())
}

pub(super) fn group_name(world: &World, entity: Entity) -> String {
    world.get::<SceneName>(entity).map_or_else(|| format!("Entity #{}", entity.index()), |name| name.0.clone())
}

fn short(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max { return text.into(); }
    let prefix = max / 2;
    let tail = max - prefix - 1;
    format!("{}…{}", text.chars().take(prefix).collect::<String>(), text.chars().skip(count - tail).collect::<String>())
}

fn layer(raw: &str) -> (&'static str, i32, bool) {
    SORTING_LAYERS_2D.iter().find(|(name, _)| *name == raw).map_or(("Default", 0, true), |&(name, rank)| (name, rank, false))
}

#[derive(Clone, Copy)]
struct Role {
    fill: [f32; 4],
    border: [f32; 4],
    text: [f32; 4],
}

const ATOMIC: Role = Role { fill: hex(0x162E29), border: pk::IC_IMAGE, text: hex(0x7CE8CC) };
const NESTED: Role = Role { fill: hex(0x18283E), border: pk::INFO, text: hex(0x9AC8FF) };
const ESCAPED: Role = Role { fill: hex(0x2E2714), border: pk::IC_LIGHT, text: hex(0xFFE082) };
const DISABLED: Role = Role { fill: with_alpha(hex(0x23272E), 0.0), border: pk::MUTED, text: hex(0x8B949E) };
const WARNING: Role = Role { fill: pk::CLEAR, border: pk::WARN, text: pk::WARN };

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let world = &app.world;
    let Some(group) = world.get::<SortingGroup>(entity) else { return; };
    let layout = Layout::new(width);
    let inner = width - layout.pad[0] - layout.pad[2];
    let outside = scope(world, entity, false).nearest;
    let outer = outside.map(|outer| short(&group_name(world, outer), layout.shorten));
    let role = if !group.enabled { DISABLED } else if group.sort_at_root { ESCAPED } else if outer.is_some() { NESTED } else { ATOMIC };
    let open = !state.canvas_fields_folded.contains(FOLD);
    let title = if !group.enabled && width >= 320.0 { "Sorting Group (Pass-through)" } else { "Sorting Group" };
    insp_widgets::component_header_checkable(tree, state, parent, FOLD, "Chk_SortingGroupEnabled", group.enabled, Some((ic::LAYERS, role.border)), title, open, MENU);
    if let Some(color) = actions::flash_color(state, entity, FOLD) {
        let header = tree.get(parent).unwrap().children.last().copied().unwrap();
        let mut style = tree.get(header).unwrap().style;
        style.border_color = color;
        style.border_width = 1.0;
        tree.set_style(header, style);
    }
    if !open { return; }
    let body = tree.spawn("SortingGroup::body", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, pad: Some(layout.pad), gap: layout.gap, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, body);
    if crate::canvas_ops::canvas_ancestor(world, entity).is_some() {
        wrapped_label(tree, body, "SortingGroup::canvas", "Inside Canvas subtree: SortingGroup only affects World 2D renderers; UI widgets follow Canvas tree order.", pk::WARN, inner);
    }
    let (effective, rank, unknown) = layer(&group.sorting_layer);
    layer_row(tree, state, body, entity, group, layout.label, layout.gap, width, inner);
    order_row(tree, state, body, entity, group.order_in_layer, &layout, width);
    let root = row(tree, body, "SortingGroup::root", if width < 260.0 { 6.0 } else { layout.gap });
    let root_check = insp_widgets::checkbox_box(tree, "Chk_SortingGroupSortAtRoot", group.sort_at_root);
    let root_label = kit::text(tree, "Chk_SortingGroupSortAtRoot::lbl", "Sort At Root", 12.0, pk::TEXT, FontKind::Sans, Some(if width < 260.0 { 83.0 } else { layout.label }));
    if width < 260.0 { tree.add_child(root, root_check); tree.add_child(root, root_label); }
    else { tree.add_child(root, root_label); tree.add_child(root, root_check); }
    let hint = match (group.enabled, group.sort_at_root, outer.as_deref()) {
        (false, _, _) => "Sort At Root is ignored while this group is disabled.".into(),
        (true, _, None) => "Already in the root World 2D stream.".into(),
        (true, true, Some(outer)) => format!("Escapes '{outer}' sorting prefix. Parent transform and activation are inherited."),
        (true, false, Some(outer)) => format!("Sorts as one atomic unit inside '{outer}'."),
    };
    wrapped_label(tree, body, "SortingGroupSortAtRootHint", &hint, if group.enabled && group.sort_at_root { pk::IC_LIGHT } else { pk::MUTED }, inner);
    let sep = kit::hline(tree, "SortingGroupEffectiveSep");
    tree.add_child(body, sep);
    let card = card(tree, body, "SortingGroupEffectiveCard", role);
    let width = inner - 16.0;
    if !EditorState::is_entity_active(app, entity) {
        wrapped_label(tree, card, "SortingGroupEffectiveCard::inactive", "Inactive in hierarchy", pk::WARN, width);
    }
    if !finite_z(world, entity) { wrapped_label(tree, card, "SortingGroupEffectiveCard::z", "Non-finite world Z · group is excluded from sorting", pk::ERR, width); }
    let status = match (group.enabled, group.sort_at_root, outer.as_deref()) {
        (false, _, _) => "Disabled (Pass-through)".into(),
        (true, true, _) => "Sort At Root · Escaped".into(),
        (true, false, Some(outer)) => format!("Scoped in '{outer}'"),
        _ => "Root Atomic Group".into(),
    };
    let badge = tree.spawn("SortingGroupEffectiveCard::role", WidgetKind::Panel, UiStyle { direction: FlexDir::Row,
        width: Some((kit::measure(&status, 11.0, FontKind::Sans) + 12.0).min(width)), height: Some(18.0), pad: Some([6.0, 0.0, 6.0, 0.0]),
        align_items: Some(Align::Center), corner_radius: 4.0, border_width: 1.0, border_color: role.border, fill_color: role.fill, clip_children: true, ..Default::default() });
    let caption = kit::text_grow(tree, "SortingGroupEffectiveCard::role::text", &status, 11.0, role.text, FontKind::Sans);
    tree.add_child(badge, caption);
    tree.add_child(card, badge);
    let order = group.order_in_layer;
    let rank = format!("Rank {rank:+}{}", if unknown { " · Fallback" } else { "" });
    let slot = match (group.enabled, group.sort_at_root, outer.as_deref()) {
        (false, _, Some(outer)) => format!("Passes through to '{outer}'"),
        (false, _, None) => "Passes through to Global World 2D Stream".into(),
        (true, false, Some(outer)) => format!("Scoped in '{outer}' → Local {effective} : {order} ({rank})"),
        (true, true, Some(outer)) => format!("World Slot: {effective} : {order} ({rank}) · Bypasses '{outer}'"),
        _ => format!("World Slot: {effective} : {order} ({rank})"),
    };
    wrapped_label(tree, card, "SortingGroupEffectiveCard::slot", &slot, pk::TEXT, width);
    let (counts, own) = renderer_counts(app, entity);
    let breakdown = renderer_names(counts);
    let total = counts.iter().sum::<usize>();
    let count = if breakdown.is_empty() { format!("Encapsulates {total} active 2D renderers") } else { format!("Encapsulates {total} active 2D renderers ({breakdown})") };
    wrapped_label(tree, card, "SortingGroupEffectiveCard::count", &count, pk::TEXT, width);
    if own.iter().any(|&n| n > 0) {
        wrapped_label(tree, card, "SortingGroupEffectiveCard::self", &format!("Includes self {} (drawn before children on tie)", renderer_names(own)), pk::MUTED, width);
    }
    if let Some(outer) = outer.filter(|_| group.enabled) {
        let label = if group.sort_at_root { format!("Locate Bypassed '{outer}'") } else { format!("Select Outer Group '{outer}'") };
        action(tree, state, card, "Btn_SgSelectOuterGroup", &label, None, true);
    }
}

fn layer_row(tree: &mut UiTree, state: &EditorState, body: UiNodeId, entity: Entity, group: &SortingGroup, label: f32, gap: f32, width: f32, inner: f32) {
    let r = row(tree, body, "SortingGroup::layer", gap);
    let title = kit::text(tree, "SortingGroup::layer_label", if width < 260.0 { "Layer" } else { "Sorting Layer" }, 12.0, pk::TEXT, FontKind::Sans, Some(label));
    tree.add_child(r, title);
    let (effective, rank, unknown) = layer(&group.sorting_layer);
    let text = if unknown {
        let suffix = if width >= 320.0 { " (Fallback: Default)" } else { " (→ Default)" };
        let available = inner - label - gap - 56.0;
        (3..=Layout::new(width).shorten).rev().map(|n| format!("{}{suffix}", short(&group.sorting_layer, n)))
            .find(|text| kit::measure(text, 12.0, FontKind::Sans) <= available).unwrap_or_else(|| "→ Default".into())
    } else if width >= 320.0 { format!("{effective} · {rank:+}") } else { format!("{effective} ({rank:+})") };
    let pick = insp_widgets::picker_field(tree, state, LAYER, unknown.then_some((ic::TRIANGLE_ALERT, pk::WARN)), &text,
        state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(LAYER));
    let mut style = tree.get(pick).unwrap().style;
    style.clip_children = true;
    style.height = Some(24.0);
    if unknown { style.border_color = pk::WARN; }
    if let Some(color) = actions::flash_color(state, entity, LAYER) { style.border_color = color; }
    tree.set_style(pick, style);
    tree.add_child(r, pick);
    if unknown {
        let diagnostic = card(tree, body, "SortingGroupUnknownLayerCard", WARNING);
        wrapped_label(tree, diagnostic, "SortingGroupUnknownLayerCard::title", "⚠ Unknown Sorting Layer", pk::WARN, inner - 16.0);
        wrapped_label(tree, diagnostic, "SortingGroupUnknownLayerCard::detail", &format!("'{}' is not in SORTING_LAYERS_2D. Runtime uses 'Default' (rank 0). Authored name is preserved until you select a valid layer.", group.sorting_layer), pk::TEXT, inner - 16.0);
        action(tree, state, diagnostic, FALLBACK, "Use 'Default' Layer", None, true);
    }
}

fn order_row(tree: &mut UiTree, state: &EditorState, body: UiNodeId, entity: Entity, value: i32, layout: &Layout, width: f32) {
    let r = row(tree, body, "SortingGroup::order", layout.gap);
    let active = actions::scrubbing(state, entity);
    let wide = width >= 260.0;
    let title = if wide { "Order in Layer" } else { "Order" };
    let scrub = action(tree, state, r, SCRUB, title, Some(layout.label), true);
    let mut style = tree.get(scrub).unwrap().style;
    style.fill_color = if active || state.hovered == SCRUB { pk::HOVER } else { pk::CLEAR };
    style.border_color = if active { pk::PINK } else { pk::CLEAR };
    style.pad = Some([0.0; 4]);
    style.justify = Some(Align::Start);
    tree.set_style(scrub, style);
    let glyph = kit::text(tree, "SortingGroupOrderScrub::ic", "↔", 10.0, if active { pk::PINK } else { pk::MUTED }, FontKind::Sans, Some(11.0));
    tree.add_child(scrub, glyph);
    let fields = if width < 220.0 { row(tree, body, "SortingGroup::order_value", 4.0) } else {
        let id = tree.spawn("SortingGroup::order_value", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, width: Some(0.0),
            flex_grow: 1.0, height: Some(24.0), gap: if width >= 260.0 { 3.0 } else { 4.0 }, ..Default::default() });
        tree.add_child(r, id);
        id
    };
    let editing = state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(ORDER);
    let number = if editing { format!("{}{}", state.numeric_draft, state.ime_preedit) } else { value.to_string() };
    let mut style = UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(24.0), clip_children: true, align_items: Some(Align::Center),
        direction: FlexDir::Row, pad: Some([5.0, 0.0, 5.0, 0.0]), corner_radius: 4.0, border_width: 1.0, fill_color: pk::INPUT,
        border_color: if editing || active { pk::PINK } else { pk::INPUT_BORDER }, ..Default::default() };
    if let Some(color) = actions::flash_color(state, entity, ORDER_INPUT) { style.border_color = color; }
    let input = tree.spawn(ORDER_INPUT, hit(true), style);
    let text = kit::text_grow(tree, "CanvasEdit_SortingGroupOrder::value", &number, 11.5, pk::HI, FontKind::Mono);
    tree.add_child(input, text);
    tree.add_child(fields, input);
    let step_width = Some(if wide { 22.0 } else { 24.0 });
    action(tree, state, fields, "SortingGroupOrderDecBtn", "−", step_width, value > i32::MIN);
    action(tree, state, fields, "SortingGroupOrderIncBtn", "+", step_width, value < i32::MAX);
}

pub(crate) fn renderer_scope(tree: &mut UiTree, state: &EditorState, body: UiNodeId, world: &World, entity: Entity, local: (&str, i32), width: f32) -> (&'static str, &'static str) {
    let scope = scope(world, entity, true);
    if scope.disabled.is_none() && scope.root.is_none() && scope.invalid.is_none() { return ("Sorting Layer", "Order in Layer"); }
    let inner = insp_widgets::inspector_available_width(tree, body).min(width) - tree.get(body).map_or(0.0, |node| {
        let pad = node.style.padding_sides(); pad[0] + pad[2]
    }) - 16.0;
    let layout = Layout::new(width);
    let name = |entity| short(&group_name(world, entity), layout.shorten);
    let role = if scope.disabled.is_some() { WARNING } else { NESTED };
    let banner = card(tree, body, "SgRendererScopeBanner", role);
    if let Some(group) = scope.invalid {
        wrapped_label(tree, banner, "SgRendererScopeBanner::invalid", &format!("Non-finite world Z in Sorting Group '{}' · renderer excluded", name(group)), pk::ERR, inner);
        return ("Sorting Layer", "Order in Layer");
    }
    if let Some(disabled) = scope.disabled {
        let through = scope.nearest.map_or_else(|| "Global World 2D Stream".into(), |nearest| format!("'{}'", name(nearest)));
        wrapped_label(tree, banner, "SgRendererScopeBanner::disabled", &format!("Group Pass-through: '{}' is Disabled → {through}", name(disabled)), pk::WARN, inner);
    }
    if let Some(root) = scope.root.and_then(|root| world.get::<SortingGroup>(root).map(|group| (root, group))) {
        let (effective, _, unknown) = layer(&root.1.sorting_layer);
        let fallback = if unknown { " · Fallback" } else { "" };
        wrapped_label(tree, banner, "SgRendererScopeBanner::scope", &format!("Group Scope: '{}' ({effective} : {}{fallback})", name(root.0), root.1.order_in_layer), role.text, inner);
        wrapped_label(tree, banner, "SgRendererScopeBanner::local", &format!("Local Order in Group: {} : {}", short(local.0, layout.shorten), local.1), pk::TEXT, inner);
    }
    let buttons = row(tree, banner, "SgRendererScopeBanner::buttons", 4.0);
    let narrow = width < 260.0;
    action(tree, state, buttons, "Btn_SgPingGroup", if narrow { "⌖ Ping" } else { "⌖ Ping Group" }, None, true);
    action(tree, state, buttons, "Btn_SgSelectGroup", if narrow { "↗ Select" } else { "↗ Select Group" }, None, true);
    if scope.disabled.is_some() && scope.nearest.is_some() {
        action(tree, state, banner, "Btn_SgSelectDisabledGroup", "Select Disabled Group", None, true);
    }
    if scope.root.is_none() { ("Sorting Layer", "Order in Layer") }
    else if width >= 320.0 { ("Sorting Layer (Local)", "Order in Group") }
    else if width >= 260.0 { ("Local Layer", "Order in Group") }
    else { ("Loc Layer", "Loc Order") }
}

pub(crate) fn light_root(world: &World, entity: Entity) -> Option<(String, &'static str)> {
    let root = scope(world, entity, true).root?;
    let group = world.get::<SortingGroup>(root)?;
    let rank = me_render::sorting_layer_rank(&group.sorting_layer);
    let effective = SORTING_LAYERS_2D.iter().find(|(_, layer_rank)| *layer_rank == rank).map_or("Default", |&(name, _)| name);
    Some((group_name(world, root), effective))
}

fn renderer_counts(app: &App, group: Entity) -> ([usize; 3], [usize; 3]) {
    let world = &app.world;
    let mut counts = [0; 3];
    let mut own = [0; 3];
    for entity in world.archetypes().iter().flat_map(|archetype| archetype.entities()).map(|e| e.id()) {
        let renderers = [world.get::<SpriteRenderer>(entity).is_some_and(|renderer| renderer.enabled),
            world.get::<Tilemap>(entity).is_some_and(|renderer| renderer.enabled),
            world.get::<me_vfx::ParticleSystem2D>(entity).is_some_and(|renderer| renderer.enabled)];
        if !renderers.contains(&true) || !EditorState::is_entity_active(app, entity) || !finite_z(world, entity) { continue; }
        if !scope(world, entity, true).groups.contains(&group) { continue; }
        for i in 0..3 { counts[i] += usize::from(renderers[i]); }
        if entity == group { own = renderers.map(usize::from); }
    }
    (counts, own)
}

fn renderer_names(counts: [usize; 3]) -> String {
    counts.into_iter().zip(["Sprite", "Tilemap", "Particle"]).filter(|(count, _)| *count > 0)
        .map(|(count, name)| format!("{count} {name}")).collect::<Vec<_>>().join(", ")
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, gap: f32) -> UiNodeId {
    let r = kit::row(tree, id, 24.0, gap, [0.0; 2]);
    tree.add_child(parent, r);
    r
}

fn card(tree: &mut UiTree, parent: UiNodeId, id: &str, role: Role) -> UiNodeId {
    let card = tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, pad: Some([8.0, 5.0, 8.0, 5.0]), gap: 4.0, flex_shrink: 0.0,
        border_width: 1.0, border_color: role.border, fill_color: role.fill, corner_radius: 4.0, clip_children: true, ..Default::default() });
    tree.add_child(parent, card);
    card
}

fn hit(enabled: bool) -> WidgetKind {
    if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel }
}

fn action(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, width: Option<f32>, enabled: bool) -> UiNodeId {
    let button = tree.spawn(id, hit(enabled), UiStyle { direction: FlexDir::Row, width: if width.is_none() && tree.get(parent).is_some_and(|node| node.style.direction == FlexDir::Row) { Some(0.0) } else { width }, height: Some(24.0),
        flex_grow: if width.is_none() { 1.0 } else { 0.0 }, clip_children: true, gap: 2.0,
        align_items: Some(Align::Center), justify: Some(Align::Center), corner_radius: 4.0, border_width: 1.0, border_color: pk::INPUT_BORDER,
        fill_color: if enabled && state.hovered == id { pk::HOVER } else { pk::INPUT }, ..Default::default() });
    let text = kit::text_grow(tree, format!("{id}::lbl"), label, 11.0, if enabled { pk::TEXT } else { pk::DIM }, FontKind::Sans);
    let mut style = tree.get(text).unwrap().style;
    style.text_align = if id == SCRUB { TextAlign::Left } else { TextAlign::Center };
    tree.set_style(text, style);
    tree.add_child(button, text);
    tree.add_child(parent, button);
    button
}
