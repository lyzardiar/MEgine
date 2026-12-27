use super::{Drop, nearest_group, parent_of};
use crate::{kit, state::EditorState, theme_ext::{hex, pk}};
use me_app::App;
use me_ecs::{Entity, HierarchyOrder, ParentEntity, World, WorldTransform, bevy_ecs::{entity::EntityHash, world::EntityRef}, tilemap::Tilemap};
use me_render::{SortingGroup, SpriteRenderer, sorting_layer_rank, world_sort_key};
use me_scene::{SceneActive, SceneName, UiCanvas};
use me_ui::{Align, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::collections::{HashMap, HashSet, hash_map::Entry};

#[derive(Clone, Copy)]
enum Role { Root, Local, Escape, Disabled, Leaf }

impl Role {
    fn colors(self) -> ([f32; 4], [f32; 4], [f32; 4]) {
        match self {
            Self::Root => (pk::IC_IMAGE, hex(0x162E29), hex(0x7CE8CC)),
            Self::Local => (pk::INFO, hex(0x18283E), hex(0x9AC8FF)),
            Self::Escape => (pk::IC_LIGHT, hex(0x2E2714), hex(0xFFE082)),
            Self::Disabled => (hex(0x4B5263), pk::CLEAR, hex(0x8B949E)),
            Self::Leaf => (pk::DIM, pk::CLEAR, pk::MUTED),
        }
    }

    fn prefix(self) -> &'static str {
        match self { Self::Local => "·", Self::Escape => "^", _ => "" }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RowLayout {
    pub width: f32,
    pub step: f32,
    pub gap: f32,
    pub gutter: f32,
    pub chevron: f32,
}

impl RowLayout {
    pub fn new(width: f32) -> Self {
        if width < 200.0 { Self { width, step: 7.0, gap: 1.0, gutter: 12.0, chevron: 10.0 } }
        else if width < 260.0 { Self { width, step: 10.0, gap: 3.0, gutter: 12.0, chevron: 12.0 } }
        else { Self { width, step: 14.0, gap: 4.0, gutter: 15.0, chevron: 14.0 } }
    }
}

struct Rail {
    depth: usize,
    group: Entity,
    color: [f32; 4],
    disabled: bool,
}

#[derive(Default)]
pub(crate) struct GroupRow {
    pub(crate) active: bool,
    badge: Option<(Role, String, String, i32)>,
    rails: Vec<Rail>,
    transform_refs: Vec<usize>,
    escape: bool,
    rank: Option<(usize, usize, bool)>,
    owner: Option<String>,
}

pub(crate) struct GroupRows(HashMap<Entity, GroupRow, EntityHash>);

type Cohort = (Option<Entity>, i32, i32, i32);
type Ranked = (Entity, u32, bool);

impl GroupRows {
    pub fn collect(app: &App, state: &EditorState, candidates: &[Entity], visible: impl Iterator<Item = Entity>, next: Option<Entity>) -> Self {
        let mut visible = visible.peekable();
        let mut rows = HashMap::default();
        if visible.peek().is_none() { return Self(rows); }

        let world = &app.world;
        let hovered = row_entity(&state.hovered);
        let filtered = !state.hierarchy_search.trim().is_empty();
        let has_groups = world.component_id::<SortingGroup>().is_some_and(|id| world.archetypes().iter().any(|a| !a.is_empty() && a.contains(id)));
        let mut cohorts: HashMap<Cohort, Vec<Ranked>> = HashMap::new();
        let mut ancestry = RankAncestry::default();
        for e in visible {
            let Ok(node) = world.get_entity(e) else { continue };
            let group = node.get::<SortingGroup>();
            let context = ancestry.get(world, e);
            let drawable = drawable(node).filter(|_| context.map_or_else(|| crate::canvas_ops::canvas_ancestor(world, e).is_none(), |context| !context.in_canvas));
            let ancestors = if has_groups && !filtered { ancestors(world, e) } else { Vec::new() };
            let scope = if has_groups && filtered { ancestry.scope(world, e) }
                else { ancestors.iter().rev().find(|(_, group)| group.is_some_and(|g| g.enabled)).map(|(e, _)| *e) };
            let mut row = GroupRow::for_entity(group, ancestors, context.is_some_and(|context| context.active));
            if let Some(g) = group {
                let role = if !g.enabled { Role::Disabled } else if row.escape { Role::Escape } else if scope.is_some() { Role::Local } else { Role::Root };
                row.badge = Some((role, g.sorting_layer.clone(), layer_code(&g.sorting_layer).into(), g.order_in_layer));
            } else if let Some((layer, order, _)) = drawable {
                row.badge = Some((Role::Leaf, layer.into(), layer_code(layer).into(), order));
                if filtered { row.owner = scope.map(|owner| name(world, owner)); }
            }
            if row.active {
                for (key, member) in rank_entries(node, group, drawable, || scope).into_iter().flatten() {
                    cohorts.entry(key).or_default().push(member);
                }
            }
            rows.insert(e, row);
        }
        // A visible badge ranks against all matching candidates, including hidden descendants.
        if !cohorts.is_empty() {
            for &e in candidates {
                if rows.contains_key(&e) { continue; }
                let Ok(node) = world.get_entity(e) else { continue };
                let group = node.get::<SortingGroup>().filter(|g| g.enabled);
                let drawable = drawable(node).filter(|(_, _, enabled)| *enabled);
                if group.is_none() && drawable.is_none() { continue; }
                let Some(context) = ancestry.get(world, e).filter(|context| context.active) else { continue; };
                let drawable = drawable.filter(|_| !context.in_canvas);
                // The cached group includes the entity itself when it has an enabled group.
                let scope = || if group.is_some() { ancestry.scope(world, e) } else { context.group };
                for (key, member) in rank_entries(node, group, drawable, scope).into_iter().flatten() {
                    if let Some(members) = cohorts.get_mut(&key) { members.push(member); }
                }
            }
        }
        for ((parent, _, _, _), members) in &mut cohorts {
            if members.len() < 2 { continue; }
            members.sort_unstable_by_key(|(e, h, is_group)| (*h, e.to_bits(), !is_group));
            let reveal = state.selected.is_some_and(|e| Some(e) == *parent) || hovered.is_some_and(|e| Some(e) == *parent)
                || members.iter().any(|(e, _, _)| Some(*e) == state.selected || Some(*e) == hovered);
            for (i, (e, _, is_group)) in members.iter().enumerate() {
                if let Some(row) = rows.get_mut(e) && (*is_group || row.rank.is_none()) { row.rank = Some((i + 1, members.len(), reveal)); }
            }
        }
        // The last visible rail still needs the next row's group membership and escape state.
        if has_groups && !filtered && let Some(e) = next {
            rows.entry(e).or_insert_with(|| GroupRow::for_entity(world.get::<SortingGroup>(e), ancestors(world, e), ancestry.get(world, e).is_some_and(|context| context.active)));
        }
        Self(rows)
    }

    pub fn row(&self, entity: Entity) -> Option<&GroupRow> { self.0.get(&entity) }
}

#[derive(Clone, Copy)]
struct RankContext {
    active: bool,
    group: Option<Entity>,
    in_canvas: bool,
}

#[derive(Default)]
struct RankAncestry {
    resolved: HashMap<Entity, Option<RankContext>, EntityHash>,
    path: Vec<(Entity, RankContext)>,
}

impl RankAncestry {
    fn get(&mut self, world: &World, mut entity: Entity) -> Option<RankContext> {
        let root = RankContext { active: true, group: None, in_canvas: false };
        let mut context = loop {
            // A repeated unresolved entry marks a cycle. Cyclic entities cannot enter a rank.
            match self.resolved.entry(entity) {
                Entry::Occupied(entry) => break *entry.get(),
                Entry::Vacant(entry) => { entry.insert(None); }
            }
            let Ok(node) = world.get_entity(entity) else {
                let missing = RankContext { active: false, ..root };
                self.resolved.insert(entity, Some(missing));
                break Some(missing);
            };
            self.path.push((entity, RankContext {
                active: node.get::<SceneActive>().is_none_or(|active| active.0),
                group: node.get::<SortingGroup>().filter(|group| group.enabled).map(|_| entity),
                in_canvas: node.get::<UiCanvas>().is_some(),
            }));
            let Some(parent) = node.get::<ParentEntity>() else { break Some(root); };
            entity = parent.0;
        };
        for (entity, local) in self.path.drain(..).rev() {
            if let Some(parent) = &mut context {
                parent.active &= local.active;
                parent.group = local.group.or(parent.group);
                parent.in_canvas |= local.in_canvas;
                self.resolved.insert(entity, context);
            }
        }
        context
    }

    fn scope(&mut self, world: &World, entity: Entity) -> Option<Entity> {
        let parent = parent_of(world, entity)?;
        self.get(world, parent).map_or_else(|| nearest_group(world, entity), |context| context.group)
    }
}

fn rank_entries(node: EntityRef<'_>, group: Option<&SortingGroup>, drawable: Option<(&str, i32, bool)>, scope: impl FnOnce() -> Option<Entity>) -> [Option<(Cohort, Ranked)>; 2] {
    let group = group.filter(|g| g.enabled);
    let drawable = drawable.filter(|(_, _, enabled)| *enabled);
    if group.is_none() && drawable.is_none() { return [None, None]; }
    let e = node.id();
    let z = node.get::<WorldTransform>().map_or(0.0, |t| t.to_mat4().w_axis.z);
    if !z.is_finite() { return [None, None]; }
    let scope = group.is_none_or(|g| !g.sort_at_root).then(scope).flatten();
    let hierarchy_order = node.get::<HierarchyOrder>();
    let rank = |layer, order_in_layer, is_group, parent| {
        let (layer, order, z, h) = world_sort_key(layer, order_in_layer, z, e, hierarchy_order);
        ((parent, layer, order, z), (e, h, is_group))
    };
    let group_rank = group.map(|g| rank(g.sorting_layer.as_str(), g.order_in_layer, true, if g.sort_at_root { None } else { scope }));
    let drawable_rank = drawable.map(|(layer, order, _)| rank(layer, order, false, group.map(|_| e).or(scope)));
    [group_rank, drawable_rank]
}

fn ancestors(world: &World, entity: Entity) -> Vec<(Entity, Option<&SortingGroup>)> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor = parent_of(world, entity);
    for _ in 0..world.entities().len() {
        let Some(e) = cursor else { break };
        if !seen.insert(e) { break; }
        result.push((e, world.get::<SortingGroup>(e)));
        cursor = parent_of(world, e);
    }
    result.reverse();
    result
}

fn drawable(node: EntityRef<'_>) -> Option<(&str, i32, bool)> {
    if let Some(s) = node.get::<SpriteRenderer>() { Some((s.sorting_layer.as_str(), s.order_in_layer, s.enabled)) }
    else if let Some(t) = node.get::<Tilemap>() { Some((t.sorting_layer.as_str(), t.order_in_layer, t.enabled)) }
    else { let p = node.get::<me_vfx::ParticleSystem2D>()?; Some((p.sorting_layer.as_str(), p.order_in_layer, p.enabled)) }
}

fn draw_layer(world: &World, e: Entity) -> Option<(&str, i32, bool)> {
    drawable(world.get_entity(e).ok()?).filter(|_| crate::canvas_ops::canvas_ancestor(world, e).is_none())
}

fn row_entity(hit: &str) -> Option<Entity> {
    let bits = ["EntityRow_", "Fold_Ent_", "HierVis_", "HierLock_"].into_iter().find_map(|p| hit.strip_prefix(p))?;
    Entity::try_from_bits(bits.parse().ok()?)
}

fn layer_code(layer: &str) -> &'static str {
    match layer { "Background" => "Bg", "Default" => "Df", "Gameplay" => "Gp", "Foreground" => "Fg", "Overlay2D" => "Ov", _ => "!Df" }
}

fn name(world: &World, e: Entity) -> String {
    world.get::<SceneName>(e).map_or_else(|| format!("Entity #{}", e.index()), |n| n.0.clone())
}

impl GroupRow {
    fn for_entity(group: Option<&SortingGroup>, ancestors: Vec<(Entity, Option<&SortingGroup>)>, active: bool) -> Self {
        let escape = group.is_some_and(|g| g.enabled && g.sort_at_root);
        let mut row = Self { active, escape, ..Self::default() };
        let mut local_depth = 0;
        for (i, (ancestor, group)) in ancestors.into_iter().enumerate() {
            let Some(group) = group else { continue };
            if group.enabled && group.sort_at_root {
                row.transform_refs.extend(row.rails.drain(..).map(|rail| rail.depth));
                local_depth = 0;
            }
            let color = if !active || !group.enabled { pk::MUTED }
                else if group.sort_at_root { pk::IC_LIGHT }
                else { [pk::IC_IMAGE, pk::INFO, pk::IC_MESH][local_depth.min(2)] };
            row.rails.push(Rail { depth: i + 1, group: ancestor, color, disabled: !group.enabled && active });
            if group.enabled { local_depth += 1; }
        }
        if escape { row.rails.clear(); }
        row
    }

    pub fn has_badge(&self) -> bool { self.badge.is_some() }

    pub fn draw_rails(&self, tree: &mut UiTree, id: &str, indent: UiNodeId, depth: usize, layout: RowLayout, next: Option<&Self>) {
        let rail_x = |depth: usize| depth as f32 * layout.step + (layout.gap + layout.chevron / 2.0 - 1.0).min(layout.step - 3.0);
        for &depth in &self.transform_refs {
            quad(tree, indent, format!("{id}::rail_ref_{depth}"), [rail_x(depth), 10.0], [2.0, 2.0], [pk::DIM[0], pk::DIM[1], pk::DIM[2], 0.35]);
        }
        for rail in &self.rails {
            let x = rail_x(rail.depth);
            let rail_id = format!("{id}::rail_{}", rail.depth);
            if rail.disabled {
                for i in 0..3 { quad(tree, indent, format!("{rail_id}::{i}"), [x, 2.0 + i as f32 * 7.0], [2.0, 4.0], rail.color); }
                // Keep a named rail for layout and tooling even when it is dashed.
                quad(tree, indent, rail_id, [x, 0.0], [2.0, kit::ROW_H], pk::CLEAR);
            } else {
                let end = next.is_none_or(|n| !n.rails.iter().any(|other| other.group == rail.group) && !(n.escape && n.rails.is_empty()));
                quad(tree, indent, rail_id.clone(), [x, 0.0], [2.0, if end { 13.0 } else { kit::ROW_H }], rail.color);
                if end { quad(tree, indent, format!("{rail_id}::foot"), [x, 11.0], [4.0, 2.0], rail.color); }
            }
        }
        if self.escape && depth > 0 {
            quad(tree, indent, format!("{id}::rail_escape_anchor"), [(depth as f32 * layout.step - 6.0).max(0.0), 8.0], [6.0, 6.0], pk::IC_LIGHT);
        }
    }

    pub fn draw_badge(&self, tree: &mut UiTree, parent: UiNodeId, id: &str, state: &EditorState, active: bool, hidden: bool, layout: RowLayout, depth: usize) {
        let Some((role, layer, code, order)) = &self.badge else { return };
        let leaf = matches!(role, Role::Leaf);
        let hovered = &state.hovered == id;
        if layout.width < 128.0 || leaf && layout.width < 200.0 || leaf && layer == "Default" && *order == 0 && self.rank.is_none() && !hovered { return; }
        let (mut border, mut fill, mut color) = role.colors();
        if *code == "!Df" { border = pk::WARN; }
        let alpha = if !active { 0.40 } else if hidden { 0.50 } else { 1.0 };
        for c in [&mut border, &mut fill, &mut color] { c[3] *= alpha; }
        let short = if layout.width >= 260.0 {
            if *code == "!Df" { format!("!{}→Df", layer.chars().take(6).collect::<String>()) } else { layer.clone() }
        } else { code.clone() };
        let show_order = leaf || layer != "Default" || *order != 0 || self.rank.is_some();
        let prefix = if leaf && !state.hierarchy_search.trim().is_empty() { self.owner.as_ref().map(|s| format!("{}/", s.chars().take(6).collect::<String>())).unwrap_or_default() } else { role.prefix().into() };
        let label = format!("{prefix}{short}{}{}", if show_order { format!(":{order}") } else { String::new() }, if self.rank.is_some() { "=" } else { "" });
        let badge_limit = (layout.width - depth as f32 * layout.step - if layout.width >= 260.0 { 125.0 } else { 110.0 }).clamp(16.0, 104.0);
        let label_width = if layout.width < 200.0 { 0.0 } else { kit::measure(&label, 10.0, FontKind::Mono) + 8.0 };
        let icon_only = layout.width < 200.0 || label_width > badge_limit;
        if let Some((index, count, true)) = self.rank && layout.width >= 260.0 && badge_limit >= 48.0 {
            let (glyph, tint) = if index == count { ("↑", pk::PINK) } else if index == 1 { ("↓", pk::INFO) } else { ("↕", pk::MUTED) };
            let rank = kit::text(tree, format!("{id}::tie_rank"), &format!("#{index}/{count} {glyph}"), 10.0, tint, FontKind::Mono, Some(43.0));
            tree.add_child(parent, rank);
        }
        let width = if icon_only { 16.0 } else { label_width };
        let badge_id = format!("{id}::sg_badge");
        let badge = tree.spawn(&badge_id, WidgetKind::Panel, UiStyle { width: Some(width), height: Some(15.0), flex_shrink: 0.0, fill_color: fill,
            align_items: Some(Align::Center), justify: Some(Align::Center), border_color: border, border_width: if leaf { 0.0 } else { 1.0 }, corner_radius: 3.0, ..Default::default() });
        tree.add_child(parent, badge);
        let content = if icon_only { kit::icon(tree, format!("{badge_id}::ic"), ic::LAYERS, 10.0, color) }
            else { kit::text(tree, format!("{badge_id}::label"), &label, 10.0, color, FontKind::Mono, None) };
        tree.add_child(badge, content);
        if matches!(role, Role::Disabled) && active { quad(tree, badge, format!("{badge_id}::strike"), [1.0, 7.0], [width - 2.0, 1.0], border); }
        if matches!(role, Role::Escape) && icon_only { quad(tree, badge, format!("{badge_id}::esc"), [12.0, 0.0], [3.0, 3.0], border); }
    }
}

fn quad(tree: &mut UiTree, parent: UiNodeId, id: String, pos: [f32; 2], size: [f32; 2], color: [f32; 4]) {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some(pos), width: Some(size[0]), height: Some(size[1]), fill_color: color, corner_radius: 0.0, ..Default::default() });
    tree.add_child(parent, node);
}

pub(super) fn bubble(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, anchor: [f32; 2], [w, h]: [f32; 2], color: [f32; 4]) {
    let width = (kit::measure(text, 11.0, FontKind::Sans) + 16.0).min(w);
    let node = tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 11.0 }, UiStyle {
        absolute_pos: Some([(anchor[0] + 14.0).clamp(0.0, (w - width - 4.0).max(0.0)), (anchor[1] + 12.0).min((h - 26.0).max(0.0))]),
        popup: true, hit_test_transparent: true, width: Some(width), height: Some(24.0), padding: 4.0, fill_color: pk::POPOVER, ellipsis: true,
        text_color: pk::HI, text_align: TextAlign::Center, border_width: 1.0, border_color: color, corner_radius: 3.0, ..Default::default()
    });
    tree.add_child(parent, node);
}

pub(super) fn drop_message(world: &World, source: Entity, drop: Drop, count: usize) -> String {
    if let Some(error) = drop.error { return error.message().into(); }
    if count > 1 {
        let action = match drop.edge { -1 => "above", 1 => "below", _ => "into" };
        let target = drop.target.map_or_else(|| "Scene Root".into(), |e| name(world, e));
        return format!("Move {count} GameObjects {action} {target}");
    }
    let Some(target) = drop.target else {
        let owner = nearest_group(world, source).map(|e| name(world, e));
        let layer = draw_layer(world, source).map_or_else(|| "Default:0".into(), |(layer, order, _)| format!("{layer}:{order}"));
        return owner.map_or_else(|| format!("Detach to Root ({layer})"), |owner| format!("Detach to Root (Leaves {owner} → {layer})"));
    };
    let target_name = name(world, target);
    if drop.edge != 0 && parent_of(world, source) == parent_of(world, target) {
        let (direction, relation) = if drop.edge < 0 { ("above", "Under") } else { ("below", "Covers") };
        let key = |e| {
            let (layer, order) = world.get::<SortingGroup>(e).filter(|g| g.enabled).map(|g| (g.sorting_layer.as_str(), g.order_in_layer))
                .or_else(|| draw_layer(world, e).map(|(layer, order, _)| (layer, order)))?;
            let z = world.get::<WorldTransform>(e).map_or(0.0, |t| t.to_mat4().w_axis.z);
            Some((sorting_layer_rank(layer), order, (z * 10_000.0).round() as i32))
        };
        let detail = if key(source).is_some() && key(source) == key(target) { format!("{relation} {target_name}") } else { "Draw order unchanged".into() };
        return format!("Reorder {direction} {target_name} ({detail})");
    }
    let parent = if drop.edge == 0 { Some(target) } else { parent_of(world, target) };
    let owner = parent.and_then(|e| if world.get::<SortingGroup>(e).is_some_and(|g| g.enabled) { Some(e) } else { nearest_group(world, e) });
    let placement = if drop.edge == 0 { format!("Move into {target_name}") } else { format!("Move {} {target_name}", if drop.edge < 0 { "above" } else { "below" }) };
    let Some(group) = owner.and_then(|e| world.get::<SortingGroup>(e)) else { return placement };
    let (prefix, suffix) = if group.sort_at_root { ("^", " · Root Escape") } else { ("", "") };
    format!("{placement} ({prefix}{}:{}{suffix})", group.sorting_layer, group.order_in_layer)
}

pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, bounds: [f32; 2]) -> bool {
    if state.hier_drag_entity.is_some() { return false; }
    let Some(entity) = row_entity(&state.hovered) else { return false };
    let Some(rect) = crate::workspace::find_rect(tree, &format!("EntityRow_{}", entity.to_bits())) else { return false };
    let owner = nearest_group(&app.world, entity);
    let group = app.world.get::<SortingGroup>(entity);
    let layer = group.map(|g| (g.sorting_layer.as_str(), g.order_in_layer)).or_else(|| draw_layer(&app.world, entity).map(|(layer, order, _)| (layer, order)));
    let overflow_id = format!("EntityRow_{}::more", entity.to_bits());
    let overflow = tree.iter().find(|(_, n)| n.name == overflow_id).and_then(|(_, n)| n.accessible_label.clone());
    let Some((layer, order)) = layer else {
        let Some(text) = overflow else { return false };
        bubble(tree, root, "Hierarchy::StatusTooltip", &text, [rect.x, rect.y + rect.height - 8.0], bounds, pk::DIM);
        return true;
    };
    let scope = if group.is_some_and(|g| !g.enabled) { "Disabled · Pass-through".into() }
        else if group.is_some_and(|g| g.sort_at_root) { "Root Escape".into() }
        else { owner.map_or_else(|| "Root".into(), |g| format!("In {}", name(&app.world, g))) };
    let rank = tree.iter().find_map(|(_, n)| (n.name == format!("EntityRow_{}::tie_rank", entity.to_bits())).then_some(&n.kind)).and_then(|kind| match kind {
        WidgetKind::Label { text, .. } => Some(format!(" · Hierarchy {text}")), _ => None,
    }).unwrap_or_default();
    let statuses = overflow.map_or_else(String::new, |text| format!(" · {text}"));
    bubble(tree, root, "Hierarchy::GroupTooltip", &format!("{scope} · {layer}:{order}{rank}{statuses}"), [rect.x, rect.y + rect.height - 8.0], bounds, pk::DIM);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_group_and_drawable_keep_their_respective_hover_ranks() {
        let mut app = App::new();
        let parent = app.world.spawn(SortingGroup { order_in_layer: 9, ..Default::default() }).id();
        let root_peer = app.world.spawn((SortingGroup::default(), HierarchyOrder(0))).id();
        let local_peer = app.world.spawn((ParentEntity(parent), SpriteRenderer::default(), HierarchyOrder(0))).id();
        let mixed = app.world.spawn((ParentEntity(parent), SortingGroup { sort_at_root: true, ..Default::default() }, SpriteRenderer::default(), HierarchyOrder(1))).id();
        let child = app.world.spawn((ParentEntity(mixed), SpriteRenderer::default(), HierarchyOrder(2))).id();
        let mut state = EditorState::default();
        state.hovered = format!("HierLock_{}", mixed.to_bits());
        let candidates = [parent, root_peer, local_peer, mixed, child];
        let ranks = |app: &App| {
            let visible = [root_peer, local_peer, child];
            let rows = GroupRows::collect(app, &state, &candidates, visible.into_iter(), None);
            visible.map(|entity| rows.row(entity).unwrap().rank)
        };

        assert_eq!(ranks(&app), [Some((1, 2, true)), None, Some((2, 2, true))]);
        app.world.get_mut::<SortingGroup>(mixed).unwrap().sort_at_root = false;
        assert_eq!(ranks(&app), [None, Some((1, 2, true)), Some((2, 2, true))]);
        app.world.get_mut::<SortingGroup>(mixed).unwrap().enabled = false;
        assert_eq!(ranks(&app), [None, Some((1, 3, true)), Some((3, 3, true))]);
    }
}
