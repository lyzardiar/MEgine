//! RuleTile Inspector and shared creation dialog.

use crate::{kit, rule_tile_actions as author, rule_tile_diagnostics as diagnostics, state::{EditorState, FocusedInput, OpenMenu}, theme_ext::pk};
use me_asset::{NeighborCondition as Cond, RuleTileAsset, SpriteKey};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

const GRID: f32 = 84.0;
const CELL: f32 = 26.0;
const ROW: f32 = 24.0;
const NARROW: f32 = 260.0;
const PAD: f32 = 8.0;

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("RuleTileInspector", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), fill_color: pk::SIDE, corner_radius: 0.0, ..Default::default() });
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, ..Default::default() });
    tree.add_child(root, body);
    let width = crate::insp_widgets::inspector_available_width(tree, body);
    let narrow = width < NARROW;
    let width = (width - 2.0 * PAD).max(1.0);
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(width), absolute_pos: Some([PAD, 6.0 - state.insp_scroll]), gap: 6.0, ..Default::default() });
    tree.add_child(body, content);
    let ui = &mut Ui { tree, state };
    let draft = author::draft(state);
    let dirty = draft.is_some_and(|d| d.dirty());
    let title = format!("{}{}", path.file_name().unwrap_or_default().to_string_lossy(), if dirty { " *" } else { "" });
    let header = if narrow { content } else { ui.row(content, "RuleTileInspector::header", ROW, 5.0) };
    ui.text(header, "RuleTileTitle", &title, pk::HI, if narrow { width } else { (width - 132.0).max(1.0) });
    let actions = if narrow { ui.row(content, "RuleTileInspector::actions", ROW, 4.0) } else { header };
    let action_width = if narrow { (width - 4.0) * 0.5 } else { 60.0 };
    ui.button(actions, "RuleTileRevertBtn", "Revert", action_width, !dirty || state.is_playing);
    ui.button(actions, "RuleTileApplyBtn", "Apply", action_width, !dirty || state.is_playing);
    if state.is_playing { ui.warning(content, "RuleTilePlayNotice", "Asset editing is disabled in Play Mode", width, pk::MUTED); }
    let Some(draft) = draft else {
        ui.warning(content, "RuleTileLoadError", state.rule_tile.load_error.as_deref().unwrap_or("RuleTile asset is unavailable"), width, pk::ERR);
        return root;
    };
    let asset = &draft.author;
    if let Some(error) = &draft.error { ui.warning(content, "RuleTileWriteError", error, width, pk::WARN); }
    if diagnostics::atlas_fallback(state, asset).is_some() {
        ui.warning(content, "RuleTileAtlasFallback", "Source Sprite fallback", width, pk::WARN);
        ui.button(content, "RuleTileOpenAtlasBtn", "Open Sprite Atlas", width, false);
    }
    let folded = state.canvas_fields_folded.contains("Fold_RuleTileDefaults");
    ui.button(content, "Fold_RuleTileDefaults", if folded { "▸ Default & Shared Settings" } else { "▾ Default & Shared Settings" }, width, false);
    if !folded { ui.defaults(content, asset, width, narrow); }
    let rules_header = format!("Tiling Rules ({} / {}) · First-Match Wins", asset.rules.len(), author::MAX_RULES);
    let wide_header = width >= 330.0;
    let rules_row = if wide_header { ui.row(content, "RuleTileInspector::rules_row", ROW, 5.0) } else { content };
    ui.warning(rules_row, "RuleTileRulesHeader", &rules_header, if wide_header { width - 90.0 } else { width }, pk::HI);
    ui.button(rules_row, "RuleTileAddRuleBtn", "+ Add Rule", if wide_header { 85.0 } else { width }, state.is_playing || asset.rules.len() >= author::MAX_RULES || asset.next_rule_id == u32::MAX);
    let last_enabled = asset.rules.iter().rposition(|rule| rule.enabled);
    for (i, rule) in asset.rules.iter().enumerate() {
        let (key, hint) = author::output(asset, i).unwrap();
        let missing = !diagnostics::sprite_available(state, key, hint);
        let card = ui.panel(content, &format!("RuleCard_{i}"), width, if missing && rule.enabled { pk::ERR } else { pk::LINE });
        let inner = (width - 12.0).max(1.0);
        let header = ui.row(card, &format!("RuleCard_{i}::header"), 22.0, 3.0);
        ui.control(header, &format!("RuleEnable_{i}"), &format!("{} #{} ID:{}", if rule.enabled { "☑" } else { "☐" }, i, rule.id), [(inner - 100.0).max(1.0), 22.0], state.is_playing, pk::HI, pk::LINE, false);
        for (id, label, disabled) in [("Up", "▲", i == 0), ("Down", "▼", i + 1 == asset.rules.len()), ("Dup", "⧉", asset.rules.len() >= author::MAX_RULES || asset.next_rule_id == u32::MAX), ("Del", "✕", false)] {
            ui.control(header, &format!("Rule{id}_{i}"), label, [22.0; 2], disabled || state.is_playing, pk::HI, pk::INPUT_BORDER, true);
        }
        let middle = ui.row(card, &format!("RuleCard_{i}::middle"), if narrow { GRID } else { 134.0 }, 6.0);
        let left = if narrow { middle } else { ui.column(middle, &format!("RuleCard_{i}::grid_column"), GRID, 4.0) };
        ui.matrix(left, i, rule, draft.selected_cell.filter(|(id, _)| *id == rule.id).map(|(_, slot)| slot));
        let controls = if narrow { ui.column(middle, &format!("RuleCard_{i}::quick"), (inner - GRID - 6.0).max(1.0), 4.0) } else { left };
        if narrow { ui.thumbnail(controls, &format!("RuleCard_{i}::output_preview"), key, 36.0); }
        ui.button(controls, &format!("RuleAdvancedCondBtn_{i}"), "Cond ▾", 72.0, state.is_playing);
        let fields = if narrow { card } else { ui.column(middle, &format!("RuleCard_{i}::output"), (inner - GRID - 6.0).max(1.0), 3.0) };
        ui.output(fields, i, asset, key, hint, if narrow { inner } else { (inner - GRID - 6.0).max(1.0) });
        if let Some(shadow) = draft.shadows.iter().find(|shadow| shadow.rule_index == i) {
            let above = shadow.shadowing_rule_index;
            ui.warning(card, &format!("RuleShadowWarn_{i}"), &format!("⚠ Shadowed by Rule #{above} (ID:{}) — First-Match stops at #{above}.", asset.rules[above].id), inner, pk::WARN);
            ui.button(card, &format!("RulePromoteAbove_{i}"), &format!("Move Above #{above}"), inner, state.is_playing);
        }
        if rule.enabled && last_enabled.is_some_and(|last| i < last) && rule.neighbors.iter().all(|cond| matches!(cond, Cond::DontCare)) {
            ui.warning(card, &format!("RuleWildcardWarn_{i}"), "⚠ All-DontCare wildcard blocks every rule below", inner, pk::WARN);
        }
        if rule.neighbors.iter().any(|cond| matches!(cond, Cond::MatchGroup(group) if group.is_empty())) {
            ui.warning(card, &format!("RuleEmptyGroupWarn_{i}"), "⚠ Empty MatchGroup never matches", inner, pk::WARN);
        }
        if missing {
            let color = if rule.enabled { pk::ERR } else { pk::MUTED };
            ui.warning(card, &format!("RuleMissingSlice_{i}"), &format!("⊗ Missing Slice #{} (Rule ID:{})", key.slice_id, rule.id), inner, color);
            ui.button(card, &format!("RuleRebindSlice_{i}"), "Rebind Slice", inner, state.is_playing);
            ui.button(card, &format!("RuleLocateSprite_{i}"), "Locate Sprite", inner, crate::canvas_preview::resolve_sprite_source(state, Some(key.guid), hint).is_none());
        }
        if state.focused_input == FocusedInput::RuleTileConditionGroup && state.rule_tile.condition_target.as_ref().is_some_and(|(id, _, _)| *id == rule.id) {
            ui.text(card, &format!("RuleCard_{i}::group_label"), "Match Group", pk::MUTED, inner);
            ui.input(card, author::COND_GROUP, &state.rule_tile.input, "Group name", inner, true, false);
        }
    }
    root
}

pub(crate) struct Ui<'a> { pub tree: &'a mut UiTree, pub state: &'a EditorState }

impl Ui<'_> {
    pub(crate) fn panel(&mut self, parent: UiNodeId, id: &str, width: f32, border: [f32; 4]) -> UiNodeId {
        self.add(parent, id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(width), padding: 6.0, gap: 5.0, border_width: 1.0, border_color: border, corner_radius: 0.0, ..Default::default() })
    }

    pub(crate) fn row(&mut self, parent: UiNodeId, id: &str, height: f32, gap: f32) -> UiNodeId {
        self.add(parent, id, WidgetKind::Panel, UiStyle { direction: FlexDir::Row, height: Some(height), gap, flex_shrink: 0.0, ..Default::default() })
    }

    fn column(&mut self, parent: UiNodeId, id: &str, width: f32, gap: f32) -> UiNodeId {
        self.add(parent, id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(width), gap, flex_shrink: 0.0, ..Default::default() })
    }

    pub(crate) fn add(&mut self, parent: UiNodeId, id: &str, kind: WidgetKind, style: UiStyle) -> UiNodeId {
        let node = self.tree.spawn(id, kind, style);
        self.tree.add_child(parent, node);
        node
    }

    pub(crate) fn text(&mut self, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
        let node = kit::text(self.tree, id, text, 11.0, color, FontKind::Sans, Some(width));
        self.tree.add_child(parent, node);
    }

    pub(crate) fn control(&mut self, parent: UiNodeId, id: &str, label: &str, [w, h]: [f32; 2], disabled: bool, color: [f32; 4], border: [f32; 4], centered: bool) -> UiNodeId {
        let hover = !disabled && self.state.hovered == id;
        let node = self.add(parent, id, if disabled { WidgetKind::Panel } else { WidgetKind::Button { label: String::new(), hovered: hover, pressed: false } }, UiStyle {
            direction: FlexDir::Row, align_items: Some(Align::Center), width: Some(w), height: Some(h), clip_children: true, flex_shrink: 0.0,
            corner_radius: 0.0, border_width: 1.0, border_color: border, fill_color: if hover { pk::HOVER } else { pk::INPUT }, ..Default::default()
        });
        if !label.is_empty() {
            let caption = kit::text(self.tree, format!("{id}::glyph"), label, if centered { 13.0 } else { 11.0 }, if disabled { pk::DIM } else { color }, FontKind::Sans, Some((w - if centered { 0.0 } else { 8.0 }).max(1.0)));
            let style = self.tree.get(caption).unwrap().style;
            self.tree.set_style(caption, UiStyle { absolute_pos: Some([if centered { 0.0 } else { 4.0 }, 0.0]), height: Some(h), text_align: if centered { TextAlign::Center } else { TextAlign::Left }, ..style });
            self.tree.add_child(node, caption);
        }
        node
    }

    fn button(&mut self, parent: UiNodeId, id: &str, label: &str, width: f32, disabled: bool) -> UiNodeId {
        self.control(parent, id, label, [width, ROW], disabled, pk::HI, pk::INPUT_BORDER, false)
    }

    fn input(&mut self, parent: UiNodeId, id: &str, value: &str, placeholder: &str, width: f32, focused: bool, popup: bool) {
        self.add(parent, id, WidgetKind::TextInput { value: value.into(), placeholder: placeholder.into(), focused, ime_preedit: if focused { self.state.ime_preedit.clone() } else { String::new() } }, UiStyle {
            width: Some(width), height: Some(ROW), flex_shrink: 0.0, fill_color: pk::INPUT, border_width: 1.0,
            border_color: if focused { pk::IC_CANVAS } else { pk::INPUT_BORDER }, text_color: pk::HI, font_size: 11.0, corner_radius: 0.0, padding: 4.0, popup, ..Default::default()
        });
    }

    pub(crate) fn warning(&mut self, parent: UiNodeId, id: &str, message: &str, width: f32, color: [f32; 4]) {
        let box_id = self.column(parent, id, width, 0.0);
        let mut line = String::new();
        let accent = color == pk::WARN || color == pk::ERR;
        let available = (width - if accent { 12.0 } else { 6.0 }).max(12.0);
        if accent {
            self.tree.set_style(box_id, UiStyle { pad: Some([6.0, 0.0, 0.0, 0.0]), ..self.tree.get(box_id).unwrap().style });
        }
        let mut n = 0;
        for word in message.split_whitespace() {
            let full = if line.is_empty() { word.into() } else { format!("{line} {word}") };
            if kit::measure(&full, 11.0, FontKind::Sans) <= available { line = full; continue; }
            if !line.is_empty() { self.text(box_id, &format!("{id}::line{n}"), &line, color, available); n += 1; line.clear(); }
            for ch in word.chars() {
                line.push(ch);
                if kit::measure(&line, 11.0, FontKind::Sans) > available {
                    line.pop();
                    self.text(box_id, &format!("{id}::line{n}"), &line, color, available);
                    n += 1;
                    line.clear();
                    line.push(ch);
                }
            }
        }
        if !line.is_empty() { self.text(box_id, &format!("{id}::line{n}"), &line, color, available); n += 1; }
        if accent {
            self.add(box_id, &format!("{id}::accent"), WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(2.0), height: Some(n as f32 * 16.0), corner_radius: 0.0, fill_color: color, ..Default::default() });
        }
    }

    pub(crate) fn thumbnail(&mut self, parent: UiNodeId, id: &str, key: SpriteKey, size: f32) {
        if let Some(view_id) = crate::timeline_2d_panel::thumbnail_id(self.state, key.guid, key.slice_id) {
            self.add(parent, id, WidgetKind::ViewportSlot { view_id, title: String::new() }, UiStyle { width: Some(size), height: Some(size), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
        } else {
            self.add(parent, id, WidgetKind::Panel, UiStyle { width: Some(size), height: Some(size), corner_radius: 0.0, flex_shrink: 0.0, fill_color: pk::INPUT, ..Default::default() });
        }
    }

    fn defaults(&mut self, parent: UiNodeId, asset: &RuleTileAsset, width: f32, narrow: bool) {
        let key = asset.default_sprite_key();
        let slice = sprite_label(self.state, key, &asset.default_sprite_path);
        let name = crate::canvas_preview::resolve_sprite_source(self.state, Some(key.guid), &asset.default_sprite_path)
            .and_then(|path| path.file_stem().map(|name| name.to_string_lossy().into_owned()));
        let source = name.map_or_else(|| slice.clone(), |name| format!("{name} / {slice}"));
        let inline_locate = width >= 310.0;
        let label_width = if narrow { width } else { 100.0 };
        let field_width = if narrow { width } else { (width - label_width - 5.0).max(1.0) };
        let disabled = self.state.is_playing;
        for (id, title) in [("sprite", "Default Sprite"), ("tint", "Tint"), ("collider", "Default Collider"), ("group", "Match Group")] {
            let row = if narrow { parent } else { self.row(parent, &format!("RuleTileDefaults::{id}"), ROW, 5.0) };
            self.text(row, &format!("RuleTileDefaults::{id}_label"), title, pk::MUTED, label_width);
            match id {
                "sprite" => {
                    let source_w = if inline_locate { field_width - 65.0 } else { field_width };
                    let picker = self.button(row, "RuleTileDefaultSpritePickBtn", "", source_w, disabled);
                    self.thumbnail(picker, "RuleTileDefaultSpritePickBtn::thumbnail", key, 20.0);
                    self.text(picker, "RuleTileDefaultSpritePickBtn::label", &format!("{source} ▾"), pk::HI, (source_w - 24.0).max(1.0));
                }
                "tint" => {
                    let value = asset.tint.map(|value| (value * 255.0).round() as u8);
                    let id = "OpenColor_RuleTileTint";
                    let btn = self.button(row, id, "", field_width, disabled);
                    self.add(btn, "OpenColor_RuleTileTint::swatch", WidgetKind::Panel, UiStyle { width: Some(20.0), height: Some(18.0), fill_color: asset.tint, corner_radius: 0.0, ..Default::default() });
                    self.text(btn, "OpenColor_RuleTileTint::hex", &format!("#{:02X}{:02X}{:02X}{:02X}", value[0], value[1], value[2], value[3]), pk::HI, (field_width - 22.0).max(1.0));
                }
                "collider" => { self.button(row, "RuleTileDefaultCollisionPickBtn", &format!("{} ▾", author::collision(asset.default_collision)), field_width, disabled); }
                _ => {
                    let focused = self.state.focused_input == FocusedInput::RuleTileMatchGroup;
                    if disabled { self.button(row, author::GROUP, &asset.match_group, field_width, true); }
                    else { self.input(row, author::GROUP, if focused { &self.state.rule_tile.input } else { &asset.match_group }, "Optional group", field_width, focused, false); }
                }
            }
            if id == "sprite" {
                if !diagnostics::sprite_available(self.state, key, &asset.default_sprite_path) {
                    self.warning(parent, "RuleTileMissingDefault", &format!("⊗ Missing Default Slice #{}", key.slice_id), width, pk::ERR);
                    self.button(parent, "RuleTileRebindDefault", "Rebind Slice", width, disabled);
                }
                self.button(if inline_locate { row } else { parent }, "RuleTilePingDefaultBtn", "Locate", if narrow { width } else { 60.0 }, crate::canvas_preview::resolve_sprite_source(self.state, Some(key.guid), &asset.default_sprite_path).is_none());
            }
        }
    }

    fn matrix(&mut self, parent: UiNodeId, i: usize, rule: &me_asset::TilingRule, selected: Option<usize>) {
        let matrix = self.add(parent, &format!("RuleCard_{i}::matrix"), WidgetKind::Panel, UiStyle { width: Some(GRID), height: Some(GRID), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
        for n in [28.0, 56.0] {
            for (axis, [x, y, w, h]) in [[n, 0.0, 1.0, GRID], [0.0, n, GRID, 1.0]].into_iter().enumerate() {
                self.add(matrix, &format!("RuleCard_{i}::line{axis}_{n}"), WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w), height: Some(h), fill_color: pk::LINE, corner_radius: 0.0, ..Default::default() });
            }
        }
        for row in 0..3 {
            for col in 0..3 {
                let j = row * 3 + col;
                let (id, symbol, ink, border, cond) = if j == 4 {
                    (format!("RuleCenter_{i}"), ["•", "↻", "↔", "↕", "✥"][author::symmetry_index(rule.symmetry)], pk::IC_CANVAS, pk::INPUT_BORDER, None)
                } else {
                    let slot = if j > 4 { j - 1 } else { j };
                    let cond = &rule.neighbors[slot];
                    let (symbol, ink, border) = condition_style(cond);
                    (format!("RuleCell_{i}_{slot}"), symbol, ink, border, Some(cond))
                };
                let node = self.control(matrix, &id, symbol, [CELL; 2], self.state.is_playing, ink, border, true);
                self.tree.set_style(node, UiStyle { absolute_pos: Some([1.0 + col as f32 * 28.0, 1.0 + row as f32 * 28.0]), border_width: if matches!(cond, Some(Cond::Empty)) { 0.0 } else { 1.0 }, ..self.tree.get(node).unwrap().style });
                let slot = if j > 4 { j - 1 } else { j };
                if j == 4 && author::symmetry_index(rule.symmetry) != 0 {
                    self.add(node, &format!("{id}::direction"), WidgetKind::Panel, UiStyle { absolute_pos: Some([9.0, 22.0]), width: Some(8.0), height: Some(1.0), fill_color: pk::IC_CANVAS, corner_radius: 0.0, ..Default::default() });
                }
                if j != 4 && selected == Some(slot) && !self.state.is_playing {
                    self.add(node, &format!("{id}::selected"), WidgetKind::Panel, UiStyle { absolute_pos: Some([4.0, 22.0]), width: Some(6.0), height: Some(1.0), fill_color: pk::IC_CANVAS, corner_radius: 0.0, ..Default::default() });
                }
                if matches!(cond, Some(Cond::Empty)) {
                    for (n, j) in [1.0, 7.0, 13.0, 19.0].into_iter().enumerate() {
                        for (edge, [x, y, w, h]) in [[j, 0.0, 4.0, 1.0], [j, 25.0, 4.0, 1.0], [0.0, j, 1.0, 4.0], [25.0, j, 1.0, 4.0]].into_iter().enumerate() {
                            self.add(node, &format!("{id}::dash{edge}_{n}"), WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w), height: Some(h), fill_color: pk::MUTED, corner_radius: 0.0, ..Default::default() });
                        }
                    }
                }
                if let Some(Cond::Specific { guid, path }) = cond {
                    if let Some(key) = crate::tile_palette::rule_default_key(self.state, *guid, path) {
                        let corner = self.add(node, &format!("{id}::specific_badge"), WidgetKind::Panel, UiStyle { absolute_pos: Some([17.0, 17.0]), width: Some(7.0), height: Some(7.0), corner_radius: 0.0, ..Default::default() });
                        self.thumbnail(corner, &format!("{id}::specific_thumbnail"), key, 7.0);
                    }
                }
            }
        }
    }

    fn output(&mut self, parent: UiNodeId, i: usize, asset: &RuleTileAsset, key: SpriteKey, hint: &str, width: f32) {
        let rule = &asset.rules[i];
        let symmetry = author::symmetry_index(rule.symmetry);
        let source = if rule.sprite_guid.is_none() { "Inherit Default Sprite" } else { Path::new(hint).file_name().and_then(|name| name.to_str()).unwrap_or(hint) };
        let slice = sprite_label(self.state, key, hint);
        let collider = rule.collision_override.map_or_else(|| format!("Inherit ({})", author::collision(asset.default_collision)), |value| author::collision(value).into());
        let playing = self.state.is_playing;
        for (id, label, blocked) in [
            ("SpriteSourcePick", format!("Output · {source} ▾"), playing),
            ("SlicePick", format!("{slice} ▾"), playing),
            ("SymmetryPick", format!("Symmetry · {} ▾", author::SYMMETRY_NAMES[symmetry]), playing),
            ("ApplySymmetryToggle", format!("{} Transform Output", if rule.apply_symmetry_to_output { "☑" } else { "☐" }), playing || symmetry == 0),
            ("CollisionPick", format!("Collider · {collider} ▾"), playing),
        ] { self.button(parent, &format!("Rule{id}_{i}"), &label, width, blocked); }
    }
}

fn condition_style(cond: &Cond) -> (&'static str, [f32; 4], [f32; 4]) {
    let (glyph, color) = match cond {
        Cond::DontCare => return ("·", pk::DIM, pk::INPUT_BORDER),
        Cond::This => ("✓", pk::OK),
        Cond::NotThis => ("✕", pk::ERR),
        Cond::Empty => return ("∅", pk::HI, pk::MUTED),
        Cond::AnyNonEmpty => ("+", pk::WARN),
        Cond::Specific { .. } => ("S", pk::IC_MESH),
        Cond::MatchGroup(group) if group.is_empty() => return ("G", pk::IC_CANVAS, pk::WARN),
        Cond::MatchGroup(_) => ("G", pk::IC_CANVAS),
    };
    (glyph, color, [color[0], color[1], color[2], 0.6])
}

fn sprite_label(state: &EditorState, key: SpriteKey, path: &str) -> String {
    let label = crate::canvas_preview::resolve_sprite_source(state, Some(key.guid), path)
        .and_then(|path| crate::canvas_preview::asset_meta(&path)).and_then(|meta| {
            if key.slice_id == 0 { Some("Whole Sprite".into()) }
            else { meta.sprite.slices.into_iter().find(|slice| slice.id == key.slice_id).map(|slice| slice.name) }
        });
    format!("#{} {}", key.slice_id, label.as_deref().unwrap_or("Missing Slice"))
}

pub(crate) fn attach_create(tree: &mut UiTree, root: UiNodeId, state: &EditorState, width: f32, height: f32) {
    let Some(dialog) = &state.rule_tile.create else { return };
    let mut ui = Ui { tree, state };
    let w = (width - 16.0).clamp(200.0, 420.0);
    let h = if dialog.error.is_some() { 232.0 } else { 192.0 };
    let backdrop = ui.add(root, "RuleTileCreateBackdrop", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(width), height: Some(height), fill_color: [0.0, 0.0, 0.0, 0.5], popup: true, ..Default::default() });
    let body = ui.add(backdrop, "RuleTileCreateDialog", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, absolute_pos: Some([(width - w).max(0.0) * 0.5, (height - h).max(0.0) * 0.5]),
        width: Some(w), height: Some(h), padding: 12.0, gap: 5.0, fill_color: pk::POPOVER, border_width: 1.0, border_color: pk::INPUT_BORDER, popup: true, ..Default::default() });
    let w = w - 26.0;
    let (title, extension) = if dialog.variant { ("Create Rule Tile Variant", ".ruletilevariant.ron") } else { ("Create Rule Tile", ".ruletile.ron") };
    ui.text(body, "RuleTileCreateDialog::title", title, pk::HI, w);
    ui.button(body, "RuleTileCreateFolderPick", &format!("{} ▾", state.rel_path(&dialog.folder)), w, state.is_playing);
    if dialog.variant {
        let label = dialog.base.as_ref().map_or("Choose Base Rule Tile", |base| base.path.as_str());
        ui.button(body, crate::rule_tile_variant::CREATE_BASE, &format!("{label} ▾"), w, crate::rule_tile_variant::read_only(state));
    } else {
        let source = dialog.sprite.as_ref().map_or_else(|| "Choose Default Sprite ▾".into(), |(key, path)| format!("{path} / {} ▾", sprite_label(state, *key, path)));
        ui.button(body, "RuleTileCreateSpritePick", &source, w, state.is_playing);
    }
    ui.text(body, "RuleTileCreateDialog::file_label", &format!("File name ({extension})"), pk::MUTED, w);
    ui.input(body, author::NAME, &dialog.name, "Rule Tile name", w, state.focused_input == FocusedInput::RuleTileCreateName, true);
    if let Some(error) = &dialog.error { ui.warning(body, "RuleTileCreateError", error, w, pk::WARN); }
    let row = ui.row(body, "RuleTileCreateDialog::actions", ROW, 4.0);
    ui.button(row, "RuleTileCreateCancel", "Cancel", (w - 4.0) * 0.5, false);
    ui.button(row, "RuleTileCreateConfirm", "Create", (w - 4.0) * 0.5, crate::rule_tile_variant::read_only(state) || dialog.variant && dialog.base.is_none());
}

pub(crate) fn ime_anchor(tree: &UiTree, state: &EditorState) -> Option<[f32; 4]> {
    let id = match state.focused_input {
        FocusedInput::RuleTileCreateName => author::NAME,
        FocusedInput::RuleTileMatchGroup => author::GROUP,
        FocusedInput::RuleTileConditionGroup => author::COND_GROUP,
        _ => return None,
    };
    let rect = crate::workspace::find_rect(tree, id)?;
    Some([rect.x + 4.0, rect.y, 1.0, rect.height])
}

pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [w, h]: [f32; 2]) -> bool {
    if state.open_menu != OpenMenu::None { return false; }
    let hovered = state.hovered.split("::").next().unwrap_or("");
    let Some((i, slot)) = author::cell(hovered) else { return false; };
    let Some(cond) = author::draft(state).and_then(|d| d.author.rules.get(i)).and_then(|rule| rule.neighbors.get(slot)) else { return false; };
    let message = match cond {
        Cond::DontCare => "Don't Care (*)".into(),
        Cond::This => "This RuleTile (T)".into(),
        Cond::NotThis => "Not This / Empty (!T)".into(),
        Cond::Empty => "Strictly Empty (0)".into(),
        Cond::AnyNonEmpty => "Any Non-Empty Tile (+)".into(),
        Cond::Specific { guid, path } => format!("Specific -> {path} ({guid})"),
        Cond::MatchGroup(group) => format!("Match Group '{group}'"),
    };
    let Some(rect) = crate::workspace::find_rect(tree, hovered) else { return false; };
    let [x, y] = me_asset::RULE_NEIGHBOR_OFFSETS[slot];
    let text = format!("{} ({x},{y}): {message}", diagnostics::DIRECTIONS[slot]);
    let width = (kit::measure(&text, 11.0, FontKind::Sans) + 16.0).min((w - 12.0).max(1.0));
    let label = kit::text(tree, "RuleTileTooltip::label", &text, 11.0, pk::HI, FontKind::Sans, Some(width));
    tree.set_style(label, UiStyle { absolute_pos: Some([rect.x.min((w - width - 6.0).max(0.0)), (rect.y + rect.height + 4.0).min((h - ROW).max(0.0))]),
        fill_color: pk::POPOVER, border_width: 1.0, border_color: pk::LINE, padding: 5.0, height: Some(ROW), corner_radius: 0.0, popup: true, hit_test_transparent: true, ..tree.get(label).unwrap().style });
    tree.add_child(root, label);
    true
}
