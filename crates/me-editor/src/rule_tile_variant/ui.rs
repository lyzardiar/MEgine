//! Narrow RuleTile variant Inspector and conditional slot previews.

use super::{input::*, *};
use crate::{rule_tile_ui::Ui, theme_ext::pk, tile_palette::{VariantSpritePreview, variant_sprite_preview}, workspace::find_rect};
use me_asset::{NeighborCondition, RuleTileAsset, RuleTileSpriteRef};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};

const PAD: f32 = 8.0;
const ROW: f32 = 24.0;
const PLACEHOLDER: [f32; 4] = [1.0, 0.0, 1.0, 1.0];

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let variant = &state.rule_tile.variant;
    variant.focus_order.borrow_mut().clear();
    let root = tree.spawn(ROOT, WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), fill_color: pk::SIDE, corner_radius: 0.0, ..Default::default() });
    let mut ui = Ui { tree, state };
    let body = ui.add(root, "InspectorBody", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, ..Default::default() });
    let width = (crate::insp_widgets::inspector_available_width(ui.tree, body) - 2.0 * PAD).max(1.0);
    let content = ui.add(body, "InspectorContent", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), absolute_pos: Some([PAD, 6.0 - variant.reveal_scroll.get().unwrap_or(state.insp_scroll)]), gap: 6.0, ..Default::default()
    });
    let draft = draft(state);
    let dirty = draft.is_some_and(Draft::dirty);
    let conflict = draft.is_some_and(|draft| draft.conflict || dirty && draft.disk.stamps != Disk::stamps(path));
    let readonly = read_only(state);
    let suspended = readonly || variant.pending_base.is_some();
    ui.text(content, "RuleTileVariant::type", "Rule Tile Variant", pk::HI, width);
    let title = format!("{}{}", path.file_name().unwrap_or_default().to_string_lossy(), if dirty { " · Draft" } else { "" });
    ui.warning(content, "RuleTileVariant::title", &title, width, pk::MUTED);
    let actions = if width >= 184.0 { ui.row(content, "RuleTileVariant::actions", ROW, 4.0) } else { content };
    let action_width = if width >= 184.0 { 90.0 } else { width };
    button(&mut ui, actions, APPLY, "Apply", action_width, suspended || conflict || !dirty);
    button(&mut ui, actions, REVERT, "Revert", action_width, suspended || !dirty && !conflict && variant.error.is_none());
    if readonly { ui.warning(content, "RuleTileVariant::read_only", "Asset editing is disabled in Play / Pause", width, pk::MUTED); }
    let Some(draft) = draft else {
        ui.text(content, "RuleTileVariant::invalid_variant", "Invalid variant", pk::ERR, width);
        if let Some(error) = &variant.error { ui.warning(content, "RuleTileVariant::load_error", error, width, pk::ERR); }
        placeholder(&mut ui, content, "RuleTileVariant::invalid_preview");
        ui.text(content, "RuleTileVariant::invalid_preview_label", "Placeholder", pk::MUTED, width);
        return root;
    };
    if conflict { ui.warning(content, "RuleTileVariant::conflict", CONFLICT, width, pk::WARN); }
    if let Some(error) = &variant.error { ui.warning(content, "RuleTileVariant::disk_error", error, width, pk::WARN); }
    if let Some(error) = draft.error.as_deref().filter(|err| *err != CONFLICT) { ui.warning(content, "RuleTileVariant::error", error, width, pk::WARN); }
    let asset = &draft.author;
    let base = base(state, &asset.base);
    let name = base.as_ref().ok().map_or(asset.base.path.as_str(), |source| source.relative.as_str());
    ui.text(content, "RuleTileVariant::base_label", "Base Rule Tile", pk::HI, width);
    let base_name = Path::new(name).file_name().unwrap_or_default().to_string_lossy();
    ui.warning(content, "RuleTileVariant::base_name", &base_name, width, pk::HI);
    ui.warning(content, "RuleTileVariant::base_path", name, width, pk::MUTED);
    ui.warning(content, "RuleTileVariant::base_guid", &asset.base.guid.to_string(), width, pk::MUTED);
    if let Err(error) = &base { ui.warning(content, "RuleTileVariant::missing_base", &format!("Missing base · {error}"), width, pk::ERR); }
    button(&mut ui, content, CHANGE_BASE, "Change Base…  ▾", width, suspended);
    button(&mut ui, content, LOCATE_BASE, "Locate Base", width, suspended || base.is_err());
    if let Some(next) = &variant.pending_base {
        ui.warning(content, "RuleTileVariant::confirm_message", &format!("Change base to {}? This clears rule overrides and keeps the default override.", next.path), width, pk::WARN);
        button(&mut ui, content, CONFIRM_BASE, "Confirm Change", width, readonly);
        button(&mut ui, content, CANCEL_BASE, "Cancel", width, readonly);
    }

    let base_asset = base.as_ref().ok().map(|source| &source.asset);
    let mut slots = vec![(Slot::Default, None)];
    if let Some(base) = base_asset { slots.extend(base.rules.iter().enumerate().map(|(index, rule)| (Slot::Rule(rule.id), Some(index)))); }
    slots.extend(asset.rule_overrides.iter().filter(|entry| base_asset.is_none_or(|base| !base.rules.iter().any(|rule| rule.id == entry.rule_id)))
        .map(|entry| (Slot::Rule(entry.rule_id), None)));
    let preview_slot = if slots.iter().any(|(slot, _)| *slot == variant.slot) { variant.slot } else { Slot::Default };
    for &(slot, index) in &slots {
        let id = format!("RuleTileVariant::slot_{}", slot.suffix());
        let card = ui.panel(content, &id, width, pk::INPUT_BORDER);
        let width = (width - 14.0).max(1.0);
        ui.text(card, &format!("{id}::title"), &slot.title(), pk::HI, width);
        let view = SlotView::new(state, asset, base_asset, slot, index);
        view.draw_status(&mut ui, card, &id, width);
        if let Some(rule) = index.and_then(|index| base_asset?.rules.get(index)) {
            for (i, (direction, condition)) in crate::rule_tile_diagnostics::DIRECTIONS.into_iter().zip(&rule.neighbors).enumerate() {
                let label = match condition {
                    NeighborCondition::DontCare => continue,
                    NeighborCondition::This => "This".into(),
                    NeighborCondition::NotThis => "Not This".into(),
                    NeighborCondition::Empty => "Empty".into(),
                    NeighborCondition::AnyNonEmpty => "Any Non-Empty".into(),
                    NeighborCondition::Specific { guid, .. } => format!("Specific {guid}"),
                    NeighborCondition::MatchGroup(name) => format!("Match Group {name}"),
                };
                ui.warning(card, &format!("{id}::condition_{i}"), &format!("{direction} · {label}"), width, pk::MUTED);
            }
        }
        view.draw_sprites(&mut ui, card, &id, width, false);
        let pick = format!("{CHOOSE}{}", slot.suffix());
        let button_node = button(&mut ui, card, &pick, "Choose Sprite…", width, suspended || slot != Slot::Default && index.is_none());
        if let Some((reference, Ok(_))) = &view.override_sprite {
            ui.thumbnail(button_node, &format!("{pick}::thumbnail"), reference.sprite, 18.0);
            if let Some(&thumb) = ui.tree.get(button_node).and_then(|node| node.children.last()) {
                let style = ui.tree.get(thumb).unwrap().style;
                ui.tree.set_style(thumb, UiStyle { absolute_pos: Some([(width - 40.0).max(0.0), 2.0]), ..style });
            }
        }
        let arrow = crate::kit::text(ui.tree, format!("{pick}::arrow"), "▾", 11.0, pk::MUTED, me_ui::FontKind::Sans, Some(12.0));
        let style = ui.tree.get(arrow).unwrap().style;
        ui.tree.set_style(arrow, UiStyle { absolute_pos: Some([(width - 16.0).max(0.0), 3.0]), ..style });
        ui.tree.add_child(button_node, arrow);
        let can_locate = view.override_sprite.as_ref().is_some_and(|(reference, result)| {
            result.is_ok() || crate::tile_palette::variant_sprite_path(state, reference.sprite, reference.sprite_path).is_some()
        });
        button(&mut ui, card, &format!("{LOCATE}{}", slot.suffix()), "Locate Sprite", width, suspended || !can_locate);
        button(&mut ui, card, &format!("{CLEAR}{}", slot.suffix()), "Clear Override", width, suspended || view.override_sprite.is_none());
        button(&mut ui, card, &format!("{PREVIEW}{}", slot.suffix()), "Preview Slot", width, suspended);
    }
    let index = slots.iter().find(|(slot, _)| *slot == preview_slot).and_then(|(_, index)| *index);
    let preview = SlotView::new(state, asset, base_asset, preview_slot, index);
    let id = "RuleTileVariant::preview";
    let card = ui.panel(content, id, width, pk::INPUT_BORDER);
    let width = (width - 14.0).max(1.0);
    ui.text(card, "RuleTileVariant::preview_title", if dirty { "Slot Preview · Draft" } else { "Slot Preview" }, pk::HI, width);
    ui.warning(card, "RuleTileVariant::preview_base", &format!("Base · {name}"), width, pk::MUTED);
    ui.text(card, "RuleTileVariant::preview_rule", &preview_slot.title(), pk::MUTED, width);
    preview.draw_status(&mut ui, card, id, width);
    preview.draw_sprites(&mut ui, card, id, width, w < 260.0);
    root
}

type SpriteRow<'a> = (RuleTileSpriteRef<'a>, Result<VariantSpritePreview, String>);

struct SlotView<'a> {
    status: Option<String>,
    base_sprite: Option<SpriteRow<'a>>,
    override_sprite: Option<SpriteRow<'a>>,
    dormant: bool,
    uses_default: bool,
}

impl<'a> SlotView<'a> {
    fn new(state: &EditorState, asset: &'a RuleTileVariantAsset, base: Option<&'a RuleTileAsset>, slot: Slot, index: Option<usize>) -> Self {
        let rule = index.and_then(|i| base?.rules.get(i));
        let dormant = rule.is_some_and(|rule| !rule.enabled) || base.is_some() && slot != Slot::Default && index.is_none();
        let status = match (slot, rule) {
            (_, Some(rule)) if rule.enabled => Some(format!("Priority {} · Enabled", index.unwrap() + 1)),
            (_, Some(_)) => Some(format!("Priority {} · Disabled\nDormant · Rule disabled", index.unwrap() + 1)),
            (Slot::Rule(_), None) if base.is_some() => Some("Dormant · Rule missing".into()),
            (Slot::Rule(_), None) => Some("Missing base".into()),
            _ => None,
        };
        let resolve = |reference: RuleTileSpriteRef<'a>| (reference, variant_sprite_preview(state, reference.sprite, reference.sprite_path));
        let base_sprite = base.filter(|_| slot == Slot::Default || index.is_some()).and_then(|base| base.sprite_reference(index)).map(resolve);
        let override_sprite = asset.sprite_override(slot.rule_id()).map(|sprite| resolve(RuleTileSpriteRef {
            rule_id: slot.rule_id(), rule_index: index, sprite: sprite.key(), sprite_path: &sprite.path,
        }));
        Self { status, base_sprite, override_sprite, dormant, uses_default: rule.is_some_and(|rule| rule.sprite_guid.is_none()) }
    }

    fn draw_status(&self, ui: &mut Ui<'_>, parent: UiNodeId, id: &str, width: f32) {
        if let Some(status) = &self.status {
            for (i, line) in status.lines().enumerate() { ui.warning(parent, &format!("{id}::status_{i}"), line, width, pk::MUTED); }
        }
    }

    fn draw_sprites(&self, ui: &mut Ui<'_>, parent: UiNodeId, id: &str, width: f32, compact: bool) {
        ui.text(parent, &format!("{id}::base_label"), "Base Sprite", pk::HI, width);
        show_sprite(ui, parent, &format!("{id}::base"), self.base_sprite.as_ref(), "—", width, compact);
        if self.uses_default { ui.text(parent, &format!("{id}::uses_default"), "Uses base default", pk::MUTED, width); }
        ui.text(parent, &format!("{id}::override_label"), "Override", pk::HI, width);
        show_sprite(ui, parent, &format!("{id}::override"), self.override_sprite.as_ref(), "Inherited", width, compact);
        ui.text(parent, &format!("{id}::final_label"), "Final Sprite", pk::HI, width);
        let final_sprite = if self.dormant {
            ui.text(parent, &format!("{id}::final_value"), "—", pk::MUTED, width);
            None
        } else if let Some(base) = self.base_sprite.as_ref().filter(|(_, value)| value.is_ok()) {
            let (sprite, label) = match self.override_sprite.as_ref() {
                Some(sprite @ (_, Ok(_))) => (sprite, "From override"),
                Some((_, Err(_))) => (base, "Fallback · Base Sprite"),
                None => (base, "From base"),
            };
            show_sprite(ui, parent, &format!("{id}::final"), Some(sprite), "—", width, compact);
            ui.warning(parent, &format!("{id}::final_source"), label, width, pk::MUTED);
            ui.warning(parent, &format!("{id}::sampling"), sprite.1.as_ref().unwrap().sampling, width, pk::MUTED);
            Some(sprite)
        } else {
            let label = if self.base_sprite.is_some() { "Invalid base sprite" } else { "Placeholder · Missing base" };
            placeholder(ui, parent, &format!("{id}::placeholder"));
            ui.warning(parent, &format!("{id}::final_value"), label, width, pk::ERR);
            None
        };
        if compact {
            for (kind, label, sprite) in [("base", "Base Sprite reference", self.base_sprite.as_ref()),
                ("override", "Override reference", self.override_sprite.as_ref()), ("final", "Final Sprite reference", final_sprite)] {
                let Some(sprite) = sprite else { continue; };
                ui.text(parent, &format!("{id}::{kind}::reference"), label, pk::HI, width);
                sprite_reference(ui, parent, &format!("{id}::{kind}"), sprite, width);
            }
        }
    }
}

fn show_sprite(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, sprite: Option<&SpriteRow<'_>>, empty: &str, width: f32, compact: bool) {
    let Some(sprite @ (reference, result)) = sprite else { ui.text(parent, id, empty, pk::MUTED, width); return; };
    match result {
        Ok(sprite) => {
            let (row, name_width) = if compact {
                let row = ui.add(parent, &format!("{id}::summary"), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, width: Some(width), gap: 6.0, ..Default::default() });
                (row, (width - 30.0).max(1.0))
            } else { (parent, width) };
            ui.thumbnail(row, &format!("{id}::thumbnail"), reference.sprite, 24.0);
            ui.warning(row, &format!("{id}::name"), &sprite.name, name_width, pk::HI);
        }
        Err(error) => {
            let label = if id.ends_with("::override") { format!("Missing override · {error}") } else { error.clone() };
            ui.warning(parent, &format!("{id}::missing"), &label, width, pk::ERR);
        }
    }
    if !compact { sprite_reference(ui, parent, id, sprite, width); }
}

fn sprite_reference(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, (reference, resolved): &SpriteRow<'_>, width: f32) {
    let path = resolved.as_ref().map_or(reference.sprite_path, |sprite| sprite.path.as_str());
    if !path.is_empty() { ui.warning(parent, &format!("{id}::path"), path, width, pk::MUTED); }
    let key = reference.sprite;
    ui.warning(parent, &format!("{id}::key"), &format!("{} #{}", key.guid, key.slice_id), width, pk::MUTED);
}

fn placeholder(ui: &mut Ui<'_>, parent: UiNodeId, id: &str) {
    ui.add(parent, id, WidgetKind::Panel, UiStyle { width: Some(24.0), height: Some(24.0), fill_color: PLACEHOLDER, ..Default::default() });
}

fn button(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, label: &str, width: f32, disabled: bool) -> UiNodeId {
    let ui_state = &ui.state.rule_tile.variant;
    if !disabled { ui_state.focus_order.borrow_mut().push(id.into()); }
    let focused = !disabled && ui.state.focus_panel == FocusPanel::Inspector && ui_state.focus.as_deref() == Some(id);
    let key = if disabled { format!("{id}::disabled") } else { id.into() };
    ui.control(parent, &key, label, [width, ROW], disabled, pk::HI, if focused { pk::IC_CANVAS } else { pk::INPUT_BORDER }, false)
}

pub(crate) fn reveal(tree: &mut UiTree, state: &EditorState) -> bool {
    let ui = &state.rule_tile.variant;
    if !ui.reveal.replace(false) { return false; }
    let preview = ui.preview_reveal.replace(false);
    let id = if preview { Some("RuleTileVariant::preview_title") } else { ui.focus.as_deref() };
    let Some(focus) = id.and_then(|id| find_rect(tree, id)) else { return false; };
    let Some(body) = find_rect(tree, "InspectorBody") else { return false; };
    let shift = if preview || focus.y < body.y + 4.0 { body.y + 4.0 - focus.y }
        else if focus.y + focus.height > body.y + body.height - 4.0 { body.y + body.height - 4.0 - focus.y - focus.height }
        else { return false; };
    let Some((content, node)) = tree.iter().find(|(_, node)| node.name == "InspectorContent") else { return false; };
    let style = node.style;
    let [x, y] = style.absolute_pos.unwrap_or([0.0, 0.0]);
    let next = (y + shift).min(6.0);
    ui.reveal_scroll.set(Some(6.0 - next));
    tree.set_style(content, UiStyle { absolute_pos: Some([x, next]), ..style });
    true
}
