//! Tile Palette layout, hit nodes and keyboard focus geometry.

use super::{*, assets::tile_name};
use crate::{kit, theme_ext::pk};
use me_asset::{TileAnimationLoopMode, TilePhaseMode};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiStyle, WidgetKind, icons::lucide as ic};

const ROW: f32 = 22.0;
const PAD: f32 = 6.0;
const GAP: f32 = 4.0;
const GRID_ROW: f32 = 50.0;
const STATUS_W: f32 = 72.0;

struct FocusItem { id: String, y: f32, height: f32 }

#[derive(Default)]
pub(super) struct FocusLayout {
    controls: Vec<FocusItem>,
    tools: Vec<FocusItem>,
    tiles: Vec<FocusItem>,
    actions: Vec<FocusItem>,
    paths: Vec<(String, String)>,
    columns: usize,
    height: f32,
    pub(super) max_scroll: f32,
    tile_tab: usize,
    tool_tab: usize,
}

impl FocusLayout {
    pub(super) fn tab(&self, id: &str, reverse: bool) -> Option<String> {
        let mut ring: Vec<&str> = self.controls.iter().map(|item| item.id.as_str()).collect();
        if let Some(tool) = self.tools.get(self.tool_tab) { ring.insert(ring.len().saturating_sub(1), &tool.id); }
        if let Some(tile) = self.tiles.get(self.tile_tab) { ring.push(&tile.id); }
        ring.extend(self.actions.iter().map(|item| item.id.as_str()));
        if ring.is_empty() { return None; }
        let group_id = if self.tools.iter().any(|tool| tool.id == id) { self.tools.get(self.tool_tab).map_or(id, |tool| &tool.id) }
            else if id.starts_with("TilePaletteTile_") { self.tiles.get(self.tile_tab).map_or(id, |tile| &tile.id) } else { id };
        let pos = ring.iter().position(|&item| item == group_id);
        let step = if reverse { ring.len() - 1 } else { 1 };
        Some(ring[pos.map_or(if reverse { ring.len() - 1 } else { 0 }, |i| (i + step) % ring.len())].into())
    }

    pub(super) fn direction(&self, id: &str, code: KeyCode) -> Option<String> {
        let tiles = id.starts_with("TilePaletteTile_");
        let group = if tiles { &self.tiles } else { &self.tools };
        let i = group.iter().position(|item| item.id == id)?;
        let columns = self.columns.max(1);
        let next = match code {
            KeyCode::ArrowUp if tiles => i.saturating_sub(columns),
            KeyCode::ArrowDown if tiles => (i + columns).min(group.len() - 1),
            KeyCode::ArrowLeft | KeyCode::ArrowUp => i.saturating_sub(1),
            KeyCode::ArrowRight | KeyCode::ArrowDown => (i + 1).min(group.len() - 1),
            KeyCode::Home if tiles => 0,
            KeyCode::End if tiles => group.len() - 1,
            _ => return None,
        };
        Some(group[next].id.clone())
    }

    pub(super) fn reveal(&self, palette: &TilePalette, id: &str) {
        let Some(item) = self.controls.iter().chain(&self.tools).chain(&self.tiles).chain(&self.actions).find(|item| item.id == id) else { return; };
        let scroll = palette.scroll.get();
        let y = if item.y < scroll { item.y } else { scroll.max(item.y + item.height - self.height) };
        palette.scroll.set(y.clamp(0.0, self.max_scroll));
    }
}

struct Flow<'a> {
    tree: &'a mut UiTree,
    state: &'a EditorState,
    body: UiNodeId,
    width: f32,
    y: f32,
    layout: FocusLayout,
}

impl Flow<'_> {
    fn button(&mut self, id: &str, label: &str, icon: Option<char>, x: f32, w: f32, disabled: bool, selected: bool) {
        let focus = self.state.focus_panel == FocusPanel::TilePalette && self.state.tile_palette.focus.as_deref() == Some(id);
        let node = button(self.tree, self.state, id, label, icon, [x, self.y, w, ROW], focus, disabled, selected, false);
        self.tree.add_child(self.body, node);
    }

    fn item(&self, id: &str) -> FocusItem { FocusItem { id: id.into(), y: self.y, height: ROW } }
    fn line(&mut self) { self.y += ROW + GAP; }

    fn tool(&mut self, id: &str, text: &str, icon: Option<char>, x: f32, width: f32, blocked: bool, selected: bool) {
        if !blocked {
            if self.state.tile_palette.focus.as_deref() == Some(id) || selected && !self.layout.tools.iter().any(|item| self.state.tile_palette.focus.as_deref() == Some(&item.id)) {
                self.layout.tool_tab = self.layout.tools.len();
            }
            self.layout.tools.push(self.item(id));
        }
        self.button(id, text, icon, x, width, blocked, selected);
    }

    fn action(&mut self, id: &str, title: &str, disabled: bool) {
        let item = self.item(id);
        if !disabled { self.layout.actions.push(item); }
        self.button(id, title, None, PAD, self.width.min(140.0), disabled, false);
        self.line();
    }

    fn message(&mut self, key: &str, text: &str, color: [f32; 4]) {
        let chars = ((self.width - 6.0) / 6.4).max(1.0) as usize;
        for (index, line) in wrapped(text, chars).iter().enumerate() {
            let label = kit::text(self.tree, format!("TilePaletteBody::{key}{index}"), line, 11.0, color, FontKind::Sans, Some(self.width));
            self.tree.set_style(label, UiStyle { absolute_pos: Some([PAD, self.y]), ..self.tree.get(label).unwrap().style });
            self.tree.add_child(self.body, label);
            self.y += 17.0;
        }
    }

    fn separator(&mut self) {
        let line = self.tree.spawn("TilePaletteBody::separator", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([PAD, self.y]), width: Some(self.width), height: Some(1.0), fill_color: pk::LINE, corner_radius: 0.0, ..Default::default()
        });
        self.tree.add_child(self.body, line);
        self.y += 5.0;
    }
}

fn wrapped(text: &str, capacity: usize) -> Vec<String> {
    let mut result = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + word.chars().count() + 1 > capacity {
            result.push(std::mem::take(&mut line));
        }
        if !line.is_empty() { line.push(' '); }
        for c in word.chars() {
            if line.chars().count() >= capacity { result.push(std::mem::take(&mut line)); }
            line.push(c);
        }
    }
    if !line.is_empty() { result.push(line); }
    result
}

fn compact_path(path: &str, width: f32) -> String {
    let fits = |text: &str| kit::measure(text, 11.0, FontKind::Sans) <= width;
    if fits(path) { return path.to_owned(); }
    let (prefix, leaf) = path.rsplit_once(" / ").map_or(("…", path), |(_, leaf)| ("…/", leaf));
    let mut end = leaf.len();
    loop {
        let label = format!("{prefix}{}{}", &leaf[..end], if end < leaf.len() { "…" } else { "" });
        if fits(&label) { return label; }
        let Some((index, _)) = leaf[..end].char_indices().next_back() else { return String::new(); };
        end = index;
    }
}

fn button(tree: &mut UiTree, state: &EditorState, id: &str, label: &str, icon: Option<char>, [x, y, w, h]: [f32; 4], focus: bool, disabled: bool, selected: bool, popup: bool) -> UiNodeId {
    let fill = if selected { pk::SEL } else if state.hovered == id && !disabled { pk::HOVER } else { pk::INPUT };
    let node = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(h), direction: FlexDir::Row,
        align_items: Some(Align::Center), pad: Some([5.0, 0.0, 5.0, 0.0]), gap: 3.0, corner_radius: 2.0, clip_children: true,
        fill_color: fill, border_color: if focus { pk::PINK } else if selected { pk::SEL_BORDER } else { pk::INPUT_BORDER }, border_width: 1.0, popup, ..Default::default()
    });
    let color = if disabled { pk::DIM } else { pk::HI };
    if let Some(icon) = icon {
        let glyph = kit::icon(tree, format!("{id}::icon"), icon, 12.0, color);
        tree.add_child(node, glyph);
    }
    if !label.is_empty() {
        let text = kit::text_grow(tree, format!("{id}::label"), label, 11.0, color, FontKind::Sans);
        tree.add_child(node, text);
    }
    node
}

fn input(tree: &mut UiTree, id: &str, value: &str, placeholder: &str, preedit: &str, [x, y, w]: [f32; 3], focused: bool) -> UiNodeId {
    tree.spawn(id, WidgetKind::TextInput { value: value.into(), placeholder: placeholder.into(), focused, ime_preedit: preedit.into() }, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(ROW), corner_radius: 2.0, padding: 4.0,
        fill_color: pk::INPUT, border_width: 1.0, border_color: if focused { pk::PINK } else { pk::INPUT_BORDER }, text_color: pk::HI, ..Default::default()
    })
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    sync(state, app);
    let root = tree.spawn("TilePalette", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), fill_color: pk::SIDE, clip_children: true, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default()
    });
    let body = tree.spawn("TilePalette::content", WidgetKind::Panel, UiStyle {
        width: Some(w), absolute_pos: Some([0.0, 0.0]), gap: 0.0, ..Default::default()
    });
    tree.add_child(root, body);

    let palette = &state.tile_palette;
    let mut catalog = palette.catalog.borrow_mut();
    catalog.update(state);
    let entries = catalog.entries(&palette.search);
    let layers = layers(&app.world);
    let target = palette.target_layer(&app.world);
    let w = (w - 2.0 * PAD).max(1.0);
    let mut flow = Flow { tree, state, body, width: w, y: PAD, layout: FocusLayout { height: h, columns: if w + 2.0 * PAD >= 420.0 { ((w + GAP) / 100.0).floor() as usize } else { 1 }, ..Default::default() } };
    let wide = w + 2.0 * PAD >= 420.0;
    let add_layer = palette.group.get().is_some_and(|grid| me_scene::transaction::validate_tilemap_grid(&app.world, grid).is_ok());
    let compact = w + 2.0 * PAD < 260.0;
    let new_layer_label = if add_layer { "+ Layer" } else { "Create Tilemap" };
    let new_layer_w = if compact { w } else if add_layer { 58.0 } else { 112.0 };
    let tools_width = if compact { [42.0, 44.0, 37.0, 53.0] } else { [55.0, 56.0, 51.0, 57.0] };
    let tool_band = tools_width.iter().sum::<f32>() + GAP * 4.0;
    let shown_layer = target.or(palette.inactive_target.get());
    let (tag, caption) = shown_layer.map(|entity| target_caption(&app.world, entity, true))
        .or_else(|| palette.group.get().map(|grid| target_caption(&app.world, grid, false)))
        .unwrap_or_else(|| ("", "Select Layer".into()));
    let target_w = if compact { w } else { w - new_layer_w - GAP - if wide { tool_band } else { 0.0 } };
    let grid = target.and_then(|layer| parent_grid(&app.world, layer)).and_then(|grid| app.world.get::<Grid2D>(grid));
    let details_grid = grid.filter(|grid| grid.layout != GridLayout2D::Rectangular);
    let disabled = state.is_playing;
    let asset = palette.chosen.as_ref().map(|reference| catalog.reference(reference));
    let details = asset.as_ref().map(|reference| catalog.details(reference));
    let paint_valid = details.as_ref().is_none_or(|details| details.error.is_none());
    if !disabled {
        flow.layout.controls.push(flow.item("TilePaletteTarget"));
    }
    flow.layout.paths.push(("TilePaletteTarget".into(), format!("Target Layer · {tag} {caption}")));
    let id = "TilePaletteTarget";
    let focus = state.focus_panel == FocusPanel::TilePalette && palette.focus.as_deref() == Some(id);
    let capsule = button(flow.tree, state, id, "", Some(ic::CHEVRON_DOWN), [PAD, flow.y, target_w, ROW], focus, disabled, false, false);
    let mut label_width = target_w - 28.0;
    if let Some(color) = topology_badge(tag) {
        let badge = kit::text(flow.tree, format!("{id}::badge"), tag, 11.0, if disabled { pk::DIM } else { color }, FontKind::Sans, None);
        flow.tree.add_child(capsule, badge);
        label_width -= kit::measure(tag, 11.0, FontKind::Sans) + 3.0;
    }
    let title = format!("Target Layer · {caption}");
    let text = if kit::measure(&title, 11.0, FontKind::Sans) <= label_width { title } else { compact_path(&caption, label_width) };
    let label = kit::text_grow(flow.tree, format!("{id}::label"), &text, 11.0, if disabled { pk::DIM } else { pk::HI }, FontKind::Sans);
    flow.tree.add_child(capsule, label);
    flow.tree.add_child(body, capsule);
    if compact { flow.line(); }
    if !disabled { flow.layout.controls.push(flow.item(CREATE)); }
    flow.button(CREATE, new_layer_label, (!add_layer).then_some(ic::CHEVRON_DOWN), if compact { PAD } else { PAD + target_w + GAP }, new_layer_w, disabled, false);

    if !wide { flow.line(); }
    let mut x = if wide { PAD + target_w + new_layer_w + 2.0 * GAP } else { PAD };
    for ((tool, icon), width) in TileTool::ALL.into_iter().zip([Some(ic::PENCIL), Some(ic::TRASH_2), Some(ic::CROSSHAIR), None]).zip(tools_width) {
        let blocked = disabled || target.is_none() || tool.uses_tile() && !paint_valid;
        flow.tool(tool.button(), tool.label(), if compact { None } else { icon }, x, width, blocked, palette.active_tool() == Some(tool));
        x += width + GAP;
    }
    flow.line();
    let mut x = PAD;
    let widths = if compact { [44.0, 37.0, 43.0, 52.0] } else { [58.0, 52.0, 56.0, 62.0] };
    for (tool, width) in TileTool::ALL.into_iter().skip(4).zip(widths) {
        let blocked = disabled || target.is_none() || tool.uses_tile() && !paint_valid || tool.uses_stamp() && !stamp_available(state, app, tool);
        flow.tool(tool.button(), tool.label(), None, x, width, blocked, palette.active_tool() == Some(tool));
        x += width + GAP;
    }
    flow.layout.paths.push(("TilePaletteCopy".into(), "Drag over tiles in Scene to sample a stamp and random brush".into()));
    flow.layout.paths.push(("TilePaletteBucket".into(), "Fill connected tiles or enclosed empty cells".into()));
    flow.line();
    if stamp_available(state, app, TileTool::Stamp) {
        let rotate = if grid.is_some_and(|grid| grid.layout.is_hexagonal()) { "Rotate 60°" } else { "Rotate 90°" };
        let mut x = PAD;
        for (id, text, width) in [("TilePaletteRotate", rotate, 74.0), ("TilePaletteFlipX", "Flip X", 48.0), ("TilePaletteFlipY", "Flip Y", 48.0)] {
            flow.tool(id, text, None, x, width, disabled, false);
            x += width + GAP;
        }
        flow.line();
    }

    let search_focus = state.focused_input == FocusedInput::TilePaletteSearch;
    let search_w = if palette.search.is_empty() { w } else { w - 68.0 };
    let search = input(flow.tree, "TilePaletteSearch", &palette.search, "Search Tiles", &state.ime_preedit, [PAD, flow.y, search_w], search_focus);
    flow.tree.add_child(body, search);
    flow.layout.controls.push(flow.item("TilePaletteSearch"));
    if !palette.search.is_empty() {
        flow.button("TilePaletteClearFilter", "Clear", None, PAD + search_w + GAP, 64.0, false, false);
    }
    flow.line();
    flow.separator();

    if disabled { flow.message("editOnly", EDIT_ONLY, pk::MUTED); }
    if layers.is_empty() { flow.message("noLayers", "No Tilemap in this scene", pk::MUTED); }
    if let Some(layer) = target.and_then(|entity| app.world.get::<Tilemap>(entity)) {
        flow.message("cellCount", &format!("{} cells", layer.occupied_count()), pk::MUTED);
    } else if let Some(entity) = palette.inactive_target.get() {
        if invalid_grid_parent(&app.world, entity).is_some() {
            flow.message("badLayer", "Invalid Grid Cell Size · Use finite, positive dimensions", pk::WARN);
            if !disabled { flow.action("TilePaletteSelectGrid", "Select Grid", false); }
        } else {
            if let Some(problem) = layer_problem(&app.world, entity) { flow.message("badLayer", problem.message(), pk::WARN); }
            if !disabled { flow.action("TilePaletteSelectLayer", "Select Layer", false); }
        }
    }

    let hidden = asset.as_ref().is_some_and(|selected| !entries.iter().any(|reference| reference.tile_guid == selected.tile_guid));
    let pinned = details.as_ref().is_some_and(|details| details.error.is_some());
    if pinned { selected_details(&mut flow, &catalog, asset.as_ref().unwrap(), details.as_ref().unwrap(), hidden, details_grid); }
    if entries.is_empty() {
        if catalog.empty() {
            flow.message("noTiles", "No Tiles yet · Create a Tile from a Sprite", pk::MUTED);
            flow.action("TilePaletteProject", "Open Project", false);
        } else {
            flow.message("noMatches", "No matching Tiles", pk::MUTED);
            if !hidden { flow.action("TilePaletteClearSelectedFilter", "Clear Filter", false); }
        }
    }
    let start = flow.y;
    let columns = flow.layout.columns;
    let step = if wide { GRID_ROW + GAP } else { ROW };
    for (i, reference) in entries.iter().enumerate() {
        let id = format!("TilePaletteTile_{}", reference.tile_guid);
        let y = start + (i / columns) as f32 * step;
        let item = FocusItem { id: id.clone(), y, height: if wide { GRID_ROW } else { ROW } };
        if palette.list_focus.as_deref() == Some(&id) || (palette.list_focus.is_none() && asset.as_ref().is_some_and(|selected| selected.tile_guid == reference.tile_guid)) {
            flow.layout.tile_tab = i;
        }
        flow.layout.paths.push((id, reference.tile_path.clone()));
        flow.layout.tiles.push(item);
    }
    flow.y += entries.len().div_ceil(columns) as f32 * step;
    if !entries.is_empty() {
        flow.y += GAP;
        flow.separator();
    }
    if !pinned && let (Some(asset), Some(details)) = (&asset, &details) {
        selected_details(&mut flow, &catalog, asset, details, hidden, details_grid);
    }

    flow.layout.max_scroll = (flow.y + PAD - h).max(0.0);
    let scroll = palette.scroll.get().clamp(0.0, flow.layout.max_scroll);
    palette.scroll.set(scroll);
    let tile_w = (w - (columns - 1) as f32 * GAP) / columns as f32;
    for (i, item) in flow.layout.tiles.iter().enumerate() {
        if item.y + item.height <= scroll || item.y >= scroll + h { continue; }
        let reference = &entries[i];
        let x = PAD + (i % columns) as f32 * (tile_w + GAP);
        let focused = state.focus_panel == FocusPanel::TilePalette && palette.focus.as_deref() == Some(&item.id);
        let selected = asset.as_ref().is_some_and(|selected| selected.tile_guid == reference.tile_guid);
        let details = catalog.details(reference);
        if let Some(source) = &details.source
            && let Some((_, path)) = flow.layout.paths.iter_mut().find(|(id, _)| id == &item.id) {
            *path = format!("{} · {} · #{}", reference.tile_path, source.name, source.key.slice_id);
        }
        let variant = assets::variant_path(&reference.tile_path);
        let rule = variant || crate::rule_tile_actions::is_asset(std::path::Path::new(&reference.tile_path));
        let node = button(flow.tree, state, &item.id, "", None, [x, item.y, tile_w, item.height], focused, details.error.is_some() && !rule, selected, false);
        flow.tree.add_child(body, node);
        let badge = tile_badge(&details, rule, variant);
        let thumb_y = if wide { 5.0 } else { 3.0 };
        let thumb_x = if wide { (tile_w - 16.0) * 0.5 } else { 4.0 };
        if item.y + thumb_y >= scroll && item.y + thumb_y + 16.0 <= scroll + h {
            let thumb_style = UiStyle { absolute_pos: Some([thumb_x, thumb_y]), width: Some(16.0), height: Some(16.0), fill_color: pk::INPUT, ..Default::default() };
            let thumb = if let Some(source) = &details.source {
                if let Some(view_id) = crate::timeline_2d_panel::thumbnail_id(state, source.key.guid, source.key.slice_id) {
                    Some(flow.tree.spawn(format!("{}::thumbnail", item.id), WidgetKind::ViewportSlot { view_id, title: tile_name(&reference.tile_path).into() }, thumb_style))
                } else { None }
            } else {
                Some(flow.tree.spawn(format!("{}::missing", item.id), WidgetKind::Panel, UiStyle { fill_color: [1.0, 0.0, 1.0, 1.0], corner_radius: 0.0, ..thumb_style }))
            };
            if let Some(thumb) = thumb { flow.tree.add_child(node, thumb); }
            if let Some((key, _, color)) = &badge {
                let kind = if *key == "rule_badge" { WidgetKind::Label { text: if variant { "V" } else { "R" }.into(), font_size: 6.0 } } else { WidgetKind::Panel };
                let indicator = flow.tree.spawn(format!("{}::{key}", item.id), kind, UiStyle {
                    absolute_pos: Some([thumb_x + 9.0, thumb_y + 9.0]), width: Some(7.0), height: Some(7.0), fill_color: *color,
                    text_color: pk::INPUT, text_align: TextAlign::Center, corner_radius: 0.0, ..Default::default()
                });
                flow.tree.add_child(node, indicator);
            }
        }
        let name_w = tile_w - if wide { 10.0 } else if badge.is_some() { 28.0 + STATUS_W } else { 27.0 };
        let name = kit::text(flow.tree, format!("{}::label", item.id), tile_name(&reference.tile_path), 11.0, if details.error.is_some() { pk::ERR } else { pk::HI }, FontKind::Sans, Some(name_w.max(1.0)));
        let style = flow.tree.get(name).unwrap().style;
        flow.tree.set_style(name, UiStyle { absolute_pos: Some(if wide { [5.0, 27.0] } else { [24.0, 2.0] }),
            text_align: if wide { TextAlign::Center } else { style.text_align }, ellipsis: true, ..style });
        flow.tree.add_child(node, name);
        if let Some((_, caption, color)) = badge.filter(|_| !wide) {
            let label = kit::text(flow.tree, format!("{}::{}", item.id, if rule { "rule_label" } else { "anim_label" }), &caption, 10.0, color, FontKind::Sans, Some(STATUS_W));
            flow.tree.set_style(label, UiStyle { absolute_pos: Some([(tile_w - STATUS_W - 4.0).max(0.0), 2.0]), text_align: TextAlign::Right, ellipsis: true, ..flow.tree.get(label).unwrap().style });
            flow.tree.add_child(node, label);
        }
    }
    flow.tree.set_style(body, UiStyle { absolute_pos: Some([0.0, -scroll]), height: Some((flow.y + PAD).max(h)), ..flow.tree.get(body).unwrap().style });
    *palette.layout.borrow_mut() = flow.layout;
    root
}

fn tile_badge(details: &assets::TileDetails, rule: bool, variant: bool) -> Option<(&'static str, String, [f32; 4])> {
    if rule { return Some(("rule_badge", if variant { "Variant" } else { "Rule" }.into(), pk::IC_CANVAS)); }
    if details.error.is_some() { return Some(("anim_badge", "Broken".into(), pk::ERR)); }
    let animation = details.animation.as_ref()?;
    let (label, color) = if animation.missing_frame.is_some() { ("Anim ⚠".into(), pk::WARN) }
        else if animation.enabled { (format!("Anim · {}f", animation.frames), pk::OK) }
        else { ("Anim (Off)".into(), pk::DIM) };
    Some(("anim_badge", label, color))
}

fn selected_details(flow: &mut Flow<'_>, catalog: &assets::Catalog, reference: &TileRef, details: &assets::TileDetails, hidden: bool, grid: Option<&Grid2D>) {
    let selected_name = tile_name(&reference.tile_path);
    let variant = assets::variant_path(&reference.tile_path);
    let rule = variant || crate::rule_tile_actions::is_asset(std::path::Path::new(&reference.tile_path));
    let kind = if variant { "Rule Tile Variant" } else { "Rule Tile" };
    let title = details.rule.as_ref().map_or_else(|| selected_name.to_owned(), |(active, total, group)| {
        let suffix = if group.is_empty() { String::new() } else { format!(" · Group: {group}") };
        format!("{selected_name} ({kind} · {active}/{total} rules){suffix}")
    });
    let title = if let Some(animation) = &details.animation {
        if animation.enabled {
            let loop_mode = match animation.loop_mode { TileAnimationLoopMode::Loop => "Loop", TileAnimationLoopMode::PingPong => "PingPong", TileAnimationLoopMode::Once => "Once" };
            let phase = match animation.phase_mode { TilePhaseMode::Synchronized => "Sync", TilePhaseMode::SpatialLinear { .. } => "Linear", TilePhaseMode::CellHash { .. } => "Hash" };
            format!("{selected_name} (Animated · {}f · {loop_mode} · {phase})", animation.frames)
        } else { format!("{selected_name} (Animated Off · {}f)", animation.frames) }
    } else { title };
    flow.message("selected", &title, pk::HI);
    if let Some(index) = details.animation.as_ref().and_then(|animation| animation.missing_frame) {
        flow.message("missing_frame", &format!("Frame #{index} missing → Base fallback"), pk::WARN);
    }
    if let Some(error) = &details.source_error { flow.message("source_error", error, pk::WARN); }
    if let Some(error) = &details.error {
        flow.message("error", &format!("{} {} · {} · {error}", if rule { kind } else { "Tile" }, reference.tile_guid, reference.tile_path), pk::ERR);
    }
    if let Some(source) = &details.source {
        flow.message("source", &format!("{} / {} · #{}", source.path, source.name, source.key.slice_id), pk::MUTED);
        if let Some(grid) = grid {
            let [sw, sh] = source.size;
            let [w, h] = grid.cell_size.map(f64::from);
            let ratio = w * f64::from(sh) / (f64::from(sw) * h);
            let mut slice = format!("Slice {sw}×{sh} px");
            if ratio > 1.0 { slice.push_str(&format!(" · Tall Quad ({ratio:.2}× cell H, bottom-aligned)")); }
            flow.message("slice", &slice, pk::MUTED);
        }
    }
    if hidden && !flow.state.tile_palette.search.is_empty() {
        flow.message("filtered", "Selected tile is filtered out", pk::MUTED);
        flow.action("TilePaletteClearSelectedFilter", "Clear Filter", false);
    }
    if catalog.ping_path(flow.state, reference).is_some() {
        flow.action("TilePalettePing", "Ping", false);
        if variant { flow.action("TilePaletteInspectVariantBtn", "Inspect Variant", false); }
        else if details.rule.is_some() { flow.action("TilePaletteEditRulesBtn", "Edit Rules", false); }
        if !rule { flow.action("TilePaletteEditTileBtn", "Edit Tile", false); }
        flow.layout.paths.push(("TilePalettePing".into(), reference.tile_path.clone()));
        if details.error.is_some() { flow.action("TilePaletteReimport", "Refresh Index", flow.state.is_playing); }
    }
    if details.fallback.is_some() {
        flow.message("atlasFallback", "Source Sprite fallback", pk::WARN);
        flow.action(if rule { "RuleTileOpenAtlasBtn" } else { "TileOpenAtlasBtn" }, "Open Sprite Atlas", false);
    }
}

pub(crate) fn attach_create_dialog(tree: &mut UiTree, root: UiNodeId, state: &EditorState, width: f32, height: f32) {
    let Some(draft) = &state.tile_palette.create else { return };
    let w = 420.0f32.min(width - 16.0).max(200.0);
    let h = if draft.error.is_some() { 222.0 } else { 186.0 };
    let animated = crate::inspector_panel::tile_inspector_actions::creation::active(state);
    let backdrop = tree.spawn("TileCreateBackdrop", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, 0.0]), width: Some(width), height: Some(height), fill_color: [0.0, 0.0, 0.0, 0.5], popup: true, ..Default::default()
    });
    tree.add_child(root, backdrop);
    let dialog = tree.spawn("TileCreateDialog", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([((width - w) * 0.5).max(0.0), ((height - h) * 0.5).max(0.0)]), width: Some(w), height: Some(h),
        fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER, border_width: 1.0, popup: true, ..Default::default()
    });
    tree.add_child(backdrop, dialog);
    for (id, text, y, color) in [
        ("title", if animated { "Create Animated Tile" } else { "Create Tile" }.into(), 9.0, pk::HI),
        ("source", draft.source_path.clone(), 29.0, pk::MUTED),
        ("slice", format!("{} · #{}", draft.slice_name, draft.key.slice_id), 47.0, pk::MUTED),
        ("name", "File name (.tile.ron)".into(), 96.0, pk::MUTED),
    ] {
        if animated && matches!(id, "source" | "slice") { continue; }
        let label = kit::text(tree, format!("TileCreateDialog::{id}"), &text, 12.0, color, FontKind::Sans, Some(w - 24.0));
        tree.set_style(label, UiStyle { absolute_pos: Some([12.0, y]), ..tree.get(label).unwrap().style });
        tree.add_child(dialog, label);
    }
    if animated {
        let sprite = if draft.source_path.is_empty() { "Choose Base Sprite…".into() } else { format!("{} · #{}", draft.source_path, draft.key.slice_id) };
        let pick = button(tree, state, "TileCreateSpritePick", &sprite, Some(ic::IMAGE), [12.0, 37.0, w - 24.0, ROW], false, state.is_playing, false, true);
        tree.add_child(dialog, pick);
    }
    let folder = button(tree, state, "TileCreateFolderPick", &state.rel_path(&draft.folder), Some(ic::FOLDER), [12.0, 69.0, w - 24.0, ROW], false, false, false, true);
    tree.add_child(dialog, folder);
    let name = input(tree, "TileCreateName", &draft.name, "Tile name", &state.ime_preedit, [12.0, 116.0, w - 24.0], state.focused_input == FocusedInput::TileCreateName);
    tree.add_child(dialog, name);
    if let Some(error) = &draft.error {
        for (i, text) in wrapped(error, ((w - 24.0) / 6.5).floor() as usize).iter().take(2).enumerate() {
            let label = kit::text(tree, format!("TileCreateDialog::error{i}"), text, 11.0, pk::WARN, FontKind::Sans, Some(w - 24.0));
            tree.set_style(label, UiStyle { absolute_pos: Some([12.0, 143.0 + 16.0 * i as f32]), ..tree.get(label).unwrap().style });
            tree.add_child(dialog, label);
        }
    }
    for (id, title, x) in [("TileCreateCancel", "Cancel", w - 151.0), ("TileCreateConfirm", "Create", w - 79.0)] {
        let action = button(tree, state, id, title, None, [x, h - 34.0, 67.0, ROW], false, state.is_playing, id == "TileCreateConfirm", true);
        tree.add_child(dialog, action);
    }
}

pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [w, h]: [f32; 2]) -> bool {
    if !state.dock.is_tab_active(ID) || state.open_menu != OpenMenu::None || state.tile_palette.create.is_some() { return false; }
    let layout = state.tile_palette.layout.borrow();
    let candidate = if state.hovered.starts_with("TilePalette") { state.hovered.as_str() }
        else if state.focus_panel == FocusPanel::TilePalette { state.tile_palette.focus.as_deref().unwrap_or("") } else { "" };
    let Some((_, text)) = layout.paths.iter().find(|(id, _)| id == candidate) else { return false; };
    let Some(rect) = crate::workspace::find_rect(tree, candidate) else { return false; };
    let width = (kit::measure(text, 11.0, FontKind::Sans) + 14.0).min(w - 12.0);
    if width <= rect.width && !candidate.starts_with("TilePaletteTile_") { return false; }
    let x = rect.x.clamp(6.0, (w - width - 6.0).max(6.0));
    let pane = crate::workspace::find_rect(tree, "TilePalette").unwrap_or(rect);
    let y = if pane.y >= 52.0 { pane.y - 51.0 } else { (h - 23.0).max(0.0) };
    let tip = kit::text(tree, "TilePaletteTooltip::label", text, 11.0, pk::HI, FontKind::Sans, Some(width));
    tree.set_style(tip, UiStyle { absolute_pos: Some([x, y]), height: Some(22.0), padding: 5.0, fill_color: pk::POPOVER,
        border_width: 1.0, border_color: pk::LINE, popup: true, hit_test_transparent: true, ..tree.get(tip).unwrap().style });
    tree.add_child(root, tip);
    true
}
