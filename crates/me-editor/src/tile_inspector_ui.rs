//! Tile Asset Inspector and the authored animation frame table.

#[path = "tile_inspector_preview_ui.rs"]
mod preview_ui;

use crate::{kit, state::{EditorState, FocusedInput}, theme_ext::pk};
use crate::inspector_panel::tile_inspector_actions::{self as author, input, picker};
use me_asset::{SpriteKey, TileAnimation, TileAnimationSampler, TileAsset, TilePhaseMode};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

const ROW: f32 = 24.0;
const PAD: f32 = 6.0;
const GAP: f32 = 4.0;

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("TileAssetInspector", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), fill_color: pk::SIDE, corner_radius: 0.0, ..Default::default() });
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), corner_radius: 0.0, clip_children: true, ..Default::default() });
    tree.add_child(root, body);
    let width = crate::insp_widgets::inspector_available_width(tree, body);
    let narrow = width < 260.0;
    let width = (width - 2.0 * PAD).max(1.0);
    let mut ui = Ui { tree, state, narrow };
    let body = ui.add(body, "InspectorContent", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), absolute_pos: Some([PAD, PAD - state.insp_scroll]), gap: GAP, ..Default::default()
    });
    let draft = author::draft(state);
    let dirty = draft.is_some_and(|d| d.dirty());
    let heading = if narrow { body } else { ui.row(body, "TileAssetInspector::header", ROW, GAP) };
    let title = format!("{}{}", path.file_name().unwrap_or_default().to_string_lossy(), if dirty { " *" } else { "" });
    ui.text(heading, "TileAssetTitle", &title, if narrow { width } else { width - 132.0 }, pk::HI);
    let actions = if narrow { ui.row(body, "TileAssetInspector::actions", ROW, GAP) } else { heading };
    let button_w = if narrow { (width - GAP) * 0.5 } else { 62.0 };
    ui.button(actions, "TileAssetRevertBtn", "Revert", [button_w, ROW], draft.is_none(), pk::LINE, false);
    ui.button(actions, "TileAssetApplyBtn", "Apply", [button_w, ROW], !dirty, pk::LINE, false);
    if state.is_playing { ui.wrap(body, "TileAnimPlayNotice", author::PLAY_NOTICE, width, pk::MUTED); }
    let Some(draft) = draft else {
        ui.wrap(body, "TileAssetLoadError", state.tile_asset_draft.error.as_deref().unwrap_or("Tile asset is unavailable"), width, pk::ERR);
        return root;
    };
    let asset = &draft.asset;
    if let Some(error) = &draft.error { ui.wrap(body, "TileAssetWriteError", error, width, pk::WARN); }
    if author::atlas(state, asset).is_some() {
        ui.wrap(body, "TileAnimAtlasFallback", "Source Sprite fallback", width, pk::WARN);
        ui.action(body, "TileOpenAtlasBtn", "Open Sprite Atlas", width);
    }
    let base_ok = available(state, asset.sprite_key(), &asset.sprite_path);
    let missing = asset.animation.as_ref().map_or_else(Vec::new, |animation| {
        (0..animation.frames.len()).map(|i| {
            let frame = asset.sprite_reference(Some(i)).unwrap();
            !available(state, frame.sprite, frame.sprite_path)
        }).collect()
    });
    if !base_ok { ui.wrap(body, "TileAnimMissingBase", "Missing Base Sprite · Rebind the base to restore the tile", width, pk::ERR); }
    if missing.iter().any(|&missing| missing) {
        let text = if base_ok { "Missing frame slices use the Base Sprite" } else { "Missing frame slices require rebinding" };
        ui.wrap(body, "TileAnimBrokenBanner", text, width, pk::WARN);
    }
    if ui.fold(body, "Fold_TileBase", "Base & Shared Settings", width) { ui.base(body, asset, width, base_ok); }
    let Some(animation) = &asset.animation else {
        ui.action(body, "TileAnimAttachBtn", "+ Enable Animation", width);
        return root;
    };
    let heading = if narrow { body } else { ui.row(body, "TileAnim::header", ROW, GAP) };
    let open = ui.fold(heading, "Fold_TileAnimation", "Frame Animation", if narrow { width } else { width - 118.0 });
    ui.action(heading, "TileAnimRemoveBtn", "Remove Animation", if narrow { width } else { 114.0 });
    let Ok(sampler) = TileAnimationSampler::new(animation) else { return root };
    if open { ui.animation(body, animation, &sampler, width); }
    ui.frames(body, asset, animation, &missing, width);
    preview_ui::build(&mut ui, body, draft, &sampler, &missing, base_ok, width);
    root
}

fn available(state: &EditorState, key: SpriteKey, hint: &str) -> bool {
    crate::tile_palette::rule_sprite_available(state, key, hint)
}

fn sprite_label(state: &EditorState, key: SpriteKey, hint: &str, with_source: bool) -> String {
    let Some((_, path, name)) = crate::tile_palette::tile_sprite_details(state, key, hint) else { return format!("Missing #{}", key.slice_id) };
    if with_source { format!("{} / #{} {name}", Path::new(&path).file_stem().unwrap_or_default().to_string_lossy(), key.slice_id) }
    else { format!("#{} {name}", key.slice_id) }
}

pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [w, h]: [f32; 2]) -> bool {
    if state.open_menu != crate::state::OpenMenu::None || !author::is_selected(state) { return false; }
    let id = state.hovered.split("::").next().unwrap_or_default();
    let i = if id == "TileBaseSpritePickBtn" { None } else {
        match author::indexed(id) {
            Some(("TileFrameSlicePick" | "TileFrameSourcePick" | "TileFrameRebind" | "TileFrameLocate", i)) => Some(i),
            _ => return false,
        }
    };
    let Some(frame) = author::draft(state).and_then(|d| d.asset.sprite_reference(i)) else { return false; };
    let text = crate::tile_palette::tile_sprite_details(state, frame.sprite, frame.sprite_path).map_or_else(
        || format!("{} · Missing Slice #{}", frame.sprite_path, frame.sprite.slice_id),
        |(_, path, name)| format!("{path} · #{0} {name}", frame.sprite.slice_id)
    );
    let Some(rect) = crate::workspace::find_rect(tree, id) else { return false; };
    let width = (kit::measure(&text, 11.0, FontKind::Sans) + 16.0).min((w - 12.0).max(1.0));
    let label = kit::text(tree, "TileAssetInspector::tooltip", &text, 11.0, pk::HI, FontKind::Sans, Some(width));
    tree.set_style(label, UiStyle { absolute_pos: Some([rect.x.min((w - width - 6.0).max(0.0)), (rect.y + rect.height + 4.0).min((h - ROW).max(0.0))]),
        fill_color: pk::POPOVER, border_width: 1.0, border_color: pk::LINE, padding: 5.0, height: Some(ROW), corner_radius: 0.0, popup: true, hit_test_transparent: true, ..tree.get(label).unwrap().style });
    tree.add_child(root, label);
    true
}

struct Ui<'a> { tree: &'a mut UiTree, state: &'a EditorState, narrow: bool }

impl Ui<'_> {
    fn add(&mut self, parent: UiNodeId, id: &str, kind: WidgetKind, style: UiStyle) -> UiNodeId {
        let node = self.tree.spawn(id, kind, style);
        self.tree.add_child(parent, node);
        node
    }

    fn row(&mut self, parent: UiNodeId, id: &str, height: f32, gap: f32) -> UiNodeId {
        self.add(parent, id, WidgetKind::Panel, UiStyle { direction: FlexDir::Row, align_items: Some(Align::Center), height: Some(height), gap, flex_shrink: 0.0, ..Default::default() })
    }

    fn column(&mut self, parent: UiNodeId, id: &str, width: f32, gap: f32) -> UiNodeId {
        self.add(parent, id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(width), gap, flex_shrink: 0.0, ..Default::default() })
    }

    fn text(&mut self, parent: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4]) {
        let node = kit::text(self.tree, id, text, 11.0, color, FontKind::Sans, Some(width.max(1.0)));
        self.tree.add_child(parent, node);
    }

    fn wrap(&mut self, parent: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4]) {
        let width = (width - 4.0).max(1.0);
        let parent = self.column(parent, id, width, 0.0);
        let mut line = String::new();
        let mut index = 0;
        for word in text.split_whitespace() {
            let next = if line.is_empty() { word.into() } else { format!("{line} {word}") };
            if kit::measure(&next, 11.0, FontKind::Sans) <= width {
                line = next;
            } else {
                if !line.is_empty() { self.text(parent, &format!("{id}::line{index}"), &line, width, color); index += 1; line.clear(); }
                for ch in word.chars() {
                    line.push(ch);
                    if line.chars().count() > 1 && kit::measure(&line, 11.0, FontKind::Sans) > width {
                        line.pop();
                        self.text(parent, &format!("{id}::line{index}"), &line, width, color);
                        index += 1;
                        line.clear();
                        line.push(ch);
                    }
                }
            }
        }
        if !line.is_empty() { self.text(parent, &format!("{id}::line{index}"), &line, width, color); }
    }

    fn button(&mut self, parent: UiNodeId, id: &str, label: &str, [w, h]: [f32; 2], disabled: bool, border: [f32; 4], centered: bool) -> UiNodeId {
        let enabled = !disabled && (!self.state.is_playing || id.starts_with("Fold_") || matches!(id, "TileBasePingBtn" | "TileOpenAtlasBtn") || id.starts_with("TileFrameLocate_"));
        let hover = enabled && self.state.hovered == id;
        let node = self.add(parent, id, if enabled { WidgetKind::Button { label: String::new(), hovered: hover, pressed: false } } else { WidgetKind::Panel }, UiStyle {
            width: Some(w.max(1.0)), height: Some(h), flex_shrink: 0.0, clip_children: true, corner_radius: 0.0, border_width: 1.0, border_color: border,
            fill_color: if hover { pk::HOVER } else { pk::INPUT }, ..Default::default()
        });
        if !label.is_empty() {
            let inset = if centered { 0.0 } else { 4.0 };
            let caption = kit::text(self.tree, format!("{id}::label"), label, 11.0, if enabled { pk::TEXT } else { pk::DIM }, FontKind::Sans, Some((w - inset * 2.0).max(1.0)));
            self.tree.set_style(caption, UiStyle { absolute_pos: Some([inset, 0.0]), height: Some(h), text_align: if centered { TextAlign::Center } else { TextAlign::Left }, ..self.tree.get(caption).unwrap().style });
            self.tree.add_child(node, caption);
        }
        node
    }

    fn action(&mut self, parent: UiNodeId, id: &str, label: &str, width: f32) -> UiNodeId {
        self.button(parent, id, label, [width, ROW], false, pk::LINE, false)
    }

    fn fold(&mut self, parent: UiNodeId, id: &str, label: &str, width: f32) -> bool {
        let open = !self.state.canvas_fields_folded.contains(id);
        self.action(parent, id, &format!("{} {label}", if open { "▾" } else { "▸" }), width);
        open
    }

    fn field(&mut self, parent: UiNodeId, id: &str, width: f32) {
        let focused = self.state.focused_input == FocusedInput::InspectorCanvas && self.state.tile_asset_draft.input.as_deref() == Some(id);
        self.add(parent, id, WidgetKind::TextInput {
            value: input::display(self.state, id), placeholder: String::new(), focused, ime_preedit: if focused { self.state.ime_preedit.clone() } else { String::new() },
        }, UiStyle { width: Some(width.max(1.0)), height: Some(ROW), flex_shrink: 0.0, border_width: 1.0,
            corner_radius: 0.0, border_color: if focused { pk::PINK } else { pk::LINE }, fill_color: pk::INPUT, text_color: if self.state.is_playing { pk::DIM } else { pk::TEXT }, ..Default::default()
        });
    }

    fn property(&mut self, parent: UiNodeId, id: &str, label: &str, width: f32, scrub: bool) -> (UiNodeId, f32) {
        let row = if self.narrow { self.column(parent, &format!("{id}::field"), width, 2.0) } else { self.row(parent, &format!("{id}::row"), ROW, GAP) };
        let label_w = if self.narrow { width } else { 90.0_f32.min(width * 0.4) };
        if scrub { self.button(row, &format!("TileScrub_{id}"), label, [label_w, if self.narrow { 18.0 } else { ROW }], false, pk::LINE, false); }
        else { self.text(row, &format!("{id}::label"), label, label_w, pk::MUTED); }
        (row, if self.narrow { width } else { width - label_w - GAP })
    }

    fn numeric(&mut self, parent: UiNodeId, id: &str, label: &str, width: f32, scrub: bool) {
        let (row, field_w) = self.property(parent, id, label, width, scrub);
        self.field(row, id, field_w);
    }

    fn base(&mut self, parent: UiNodeId, asset: &TileAsset, width: f32, base_ok: bool) {
        let (row, field_w) = self.property(parent, "TileBaseSpritePickBtn", "Base Sprite", width, false);
        let source = sprite_label(self.state, asset.sprite_key(), &asset.sprite_path, true);
        let inline = !self.narrow && field_w >= 210.0;
        self.button(row, "TileBaseSpritePickBtn", &format!("{source} ▾"), [field_w - if inline { 54.0 } else { 0.0 }, ROW], false, if base_ok { pk::LINE } else { pk::ERR }, false);
        self.button(if inline { row } else { parent }, "TileBasePingBtn", "Locate", [if inline { 50.0 } else { width }, ROW], !base_ok, pk::LINE, false);
        self.wrap(parent, "TileBaseSpriteHint", "Used as static icon and missing-frame fallback", width, pk::MUTED);
        let (row, w) = self.property(parent, "OpenColor_TileTint", "Tint", width, false);
        let tint = asset.tint.map(|n| (n * 255.0).round() as u8);
        let label = format!("#{:02X}{:02X}{:02X}{:02X}", tint[0], tint[1], tint[2], tint[3]);
        let button = self.action(row, "OpenColor_TileTint", &format!("     {label}"), w);
        self.add(button, "OpenColor_TileTint::swatch", WidgetKind::Panel, UiStyle { width: Some(12.0), height: Some(12.0), absolute_pos: Some([4.0, 6.0]), fill_color: asset.tint, corner_radius: 0.0, ..Default::default() });
        let (scale, issue) = asset.effective_normal_scale();
        let (row, w) = self.property(parent, "TileNormalScaleInput", "Normal Scale", width, true);
        let fields = self.row(row, "TileNormalScaleInput::controls", ROW, GAP);
        self.slider(fields, "Slider_TileNormalScale", scale * 0.5, w - 52.0 - GAP);
        self.field(fields, "TileNormalScaleInput", 52.0);
        if let Some(issue) = issue {
            self.wrap(parent, "TileNormalScaleHint", &format!("{issue}. Effective scale: {scale:.2}. Enter 0.00 to 2.00 to repair."), width, pk::WARN);
        }
        let (row, w) = self.property(parent, "TileCollisionPickBtn", "Collider", width, false);
        self.action(row, "TileCollisionPickBtn", &format!("{} ▾", picker::collision_label(asset.collision)), w);
        self.text(parent, "TileCollisionHint", "Constant across all animation frames", width, pk::MUTED);
    }

    fn animation(&mut self, parent: UiNodeId, a: &TileAnimation, sampler: &TileAnimationSampler, width: f32) {
        self.action(parent, "TileAnimEnabledToggle", if a.enabled { "☑ Enabled" } else { "☐ Enabled" }, width);
        let (row, w) = self.property(parent, "TileAnimLoopModePickBtn", "Loop Mode", width, false);
        self.action(row, "TileAnimLoopModePickBtn", &format!("{} ▾", picker::loop_label(a.loop_mode)), w);
        self.numeric(parent, "TileAnimTpsInput", "Ticks / Sec", width, false);
        let (row, w) = self.property(parent, "TileAnimSpeedInput", "Speed", width, true);
        let fields = self.row(row, "TileAnimSpeedInput::controls", ROW, GAP);
        self.slider(fields, "Slider_TileAnimSpeed", a.speed / TileAnimation::MAX_SPEED, w - 60.0);
        self.field(fields, "TileAnimSpeedInput", 56.0);
        if !a.enabled { self.wrap(parent, "TileAnimDisabledHint", "Disabled — runtime renders Base Sprite", width, pk::MUTED); }
        else if a.speed == 0.0 { self.wrap(parent, "TileAnimFrozenHint", "Frozen at t = 0 (cell phase φ still applies)", width, pk::MUTED); }
        let (row, w) = self.property(parent, "TileAnimPhaseModePickBtn", "Cell Phase", width, false);
        self.action(row, "TileAnimPhaseModePickBtn", &format!("{} ▾", picker::phase_label(a.phase_mode)), w);
        match a.phase_mode {
            TilePhaseMode::SpatialLinear { .. } => {
                let row = if self.narrow { parent } else { self.row(parent, "TileAnim::phase_fields", ROW, GAP) };
                let width = if self.narrow { width } else { (width - GAP) * 0.5 };
                self.numeric(row, "TileAnimStepXInput", "Step X", width, true);
                self.numeric(row, "TileAnimStepYInput", "Step Y", width, true);
            }
            TilePhaseMode::CellHash { .. } => {
                self.numeric(parent, "TileAnimSeedInput", "Seed", width, false);
                self.action(parent, "TileAnimReseedBtn", "Reseed", width);
            }
            TilePhaseMode::Synchronized => self.text(parent, "TileAnimSyncHint", "φ(x,y) = 0", width, pk::MUTED),
        }
        let total = sampler.total_ticks();
        self.wrap(parent, "TileAnimCycleSummary", &format!("{} frames · D = {total} ticks ({:.2} s) · P = {} ticks", a.frames.len(), total as f64 / f64::from(a.ticks_per_second), sampler.preview_period_ticks()), width, pk::MUTED);
    }

    fn frames(&mut self, parent: UiNodeId, asset: &TileAsset, a: &TileAnimation, missing: &[bool], width: f32) {
        let len = a.frames.len();
        let full = len == TileAnimation::MAX_FRAMES;
        let header = self.row(parent, "TileFrames::header", ROW, GAP);
        let w = width - 66.0;
        let open = self.fold(header, "Fold_TileFrames", &format!("Frames ({len}/64)"), if self.narrow { w } else { w - 138.0 });
        if !open { return; }
        let batch = if self.narrow { parent } else { header };
        if self.narrow {
            self.button(header, "TileFrameAddBtn", "+ Add", [62.0, ROW], full, pk::LINE, false);
            self.batch(batch, width);
        } else {
            self.batch(batch, 134.0);
            self.button(header, "TileFrameAddBtn", "+ Add", [62.0, ROW], full, pk::LINE, false);
        }
        let label = if self.narrow { "+ Drop Sprite / Slices" } else { "+ Drop Sprite / Slices here to append frames" };
        let hot = self.state.tile_asset_draft.drop_hot;
        let zone = self.button(parent, "TileFrameDropZone", label, [width, ROW], full, if hot { pk::CLEAR } else { pk::LINE }, true);
        if hot { self.drop_outline(zone, width); }
        let insert = match &self.state.tile_asset_draft.drag { Some(input::Drag::Reorder { slot, .. }) => *slot, _ => None };
        for (i, &bad) in missing.iter().enumerate() {
            if insert == Some(i) { self.insert_line(parent, width); }
            self.frame(parent, asset, a, i, bad, width);
        }
        if insert == Some(len) { self.insert_line(parent, width); }
    }

    fn drop_outline(&mut self, zone: UiNodeId, width: f32) {
        for (side, [extent, offset]) in [[width, 0.0], [width, ROW - 1.0], [ROW, 0.0], [ROW, width - 1.0]].into_iter().enumerate() {
            let horizontal = side < 2;
            for j in 0..(extent.ceil() as u32).div_ceil(9) {
                let start = (j * 9) as f32;
                let size = (extent - start).min(5.0);
                let (pos, [w, h]) = if horizontal { ([start, offset], [size, 1.0]) } else { ([offset, start], [1.0, size]) };
                self.add(zone, &format!("TileFrameDropZone::dash{side}_{j}"), WidgetKind::Panel, UiStyle { absolute_pos: Some(pos), width: Some(w), height: Some(h), fill_color: pk::PINK, corner_radius: 0.0, ..Default::default() });
            }
        }
    }

    fn batch(&mut self, parent: UiNodeId, width: f32) {
        let row = self.row(parent, "TileFrames::batch", ROW, GAP);
        self.text(row, "TileFrameBatchDurationInput::label", "Batch", 35.0, pk::MUTED);
        self.field(row, "TileFrameBatchDurationInput", (width - 96.0).max(38.0));
        self.button(row, "TileFrameBatchApplyBtn", "Set All", [53.0, ROW], false, pk::LINE, true);
    }

    fn insert_line(&mut self, parent: UiNodeId, width: f32) {
        self.add(parent, "TileFrameInsertLine", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(2.0), fill_color: pk::PINK, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
    }

    fn frame(&mut self, parent: UiNodeId, asset: &TileAsset, a: &TileAnimation, i: usize, missing: bool, width: f32) {
        let id = format!("TileFrameRow_{i}");
        let card = self.add(parent, &id, WidgetKind::Panel, UiStyle { width: Some(width), direction: FlexDir::Column, padding: 4.0, gap: 3.0, flex_shrink: 0.0,
            border_width: 1.0, border_color: if missing { pk::WARN } else { pk::LINE }, corner_radius: 0.0, ..Default::default()
        });
        let width = width - 8.0;
        let row = self.row(card, &format!("{id}::row"), ROW, 2.0);
        self.button(row, &format!("TileFrameGrip_{i}"), &format!("≡ #{i}"), [34.0, 22.0], false, pk::LINE, true);
        let reference = asset.sprite_reference(Some(i)).unwrap();
        let display = if missing { asset.sprite_key() } else { reference.sprite };
        self.thumbnail(row, &format!("{id}::preview"), display, 24.0, false);
        let ticks_w = if self.narrow { 62.0 } else { 44.0 };
        let controls = if self.narrow { self.row(card, &format!("{id}::fields"), ROW, 2.0) } else { row };
        let choice_w = if self.narrow { width - ticks_w - 2.0 } else { width - 34.0 - 24.0 - ticks_w - 88.0 - 16.0 };
        let slice_w = if self.narrow { choice_w } else { choice_w * 0.57 };
        if !self.narrow {
            let source = if a.frames[i].sprite_guid.is_none() { "Inherit Base" } else { reference.sprite_path.rsplit('/').next().unwrap_or("Sprite") };
            self.action(controls, &format!("TileFrameSourcePick_{i}"), &format!("{source} ▾"), choice_w - slice_w);
        }
        self.action(controls, &format!("TileFrameSlicePick_{i}"), &format!("{} ▾", sprite_label(self.state, reference.sprite, reference.sprite_path, false)), slice_w);
        let field_id = format!("TileFrameTicks_{i}");
        let ticks = self.row(controls, &format!("{id}::ticks"), ROW, 0.0);
        self.field(ticks, &field_id, ticks_w);
        let scrub = self.button(ticks, &format!("TileScrub_{field_id}"), "t", [14.0, ROW], false, pk::LINE, true);
        self.tree.set_style(scrub, UiStyle { absolute_pos: Some([ticks_w - 14.0, 0.0]), ..self.tree.get(scrub).unwrap().style });
        if self.narrow {
            let spacer = (width - 34.0 - 24.0 - 88.0 - 12.0).max(0.0);
            self.add(row, &format!("{id}::spacer"), WidgetKind::Panel, UiStyle { width: Some(spacer), flex_shrink: 0.0, ..Default::default() });
        }
        for (action, label, disabled) in [("Up", "▲", i == 0), ("Down", "▼", i + 1 == a.frames.len()), ("Dup", "⧉", a.frames.len() == 64), ("Del", "✕", a.frames.len() == 1)] {
            self.button(row, &format!("TileFrame{action}_{i}"), label, [22.0; 2], disabled, pk::LINE, true);
        }
        if missing {
            self.wrap(card, &format!("{id}::warning"), &format!("⚠ Missing Slice #{}", reference.sprite.slice_id), width, pk::WARN);
            self.action(card, &format!("TileFrameRebind_{i}"), "Rebind Slice", width);
            self.button(card, &format!("TileFrameUseBase_{i}"), "Use Base", [width, ROW], !available(self.state, asset.sprite_key(), &asset.sprite_path), pk::WARN, false);
            let can_locate = crate::canvas_preview::resolve_sprite_source(self.state, Some(reference.sprite.guid), reference.sprite_path).is_some();
            self.button(card, &format!("TileFrameLocate_{i}"), "Locate Sprite", [width, ROW], !can_locate, pk::LINE, false);
        }
    }

    fn thumbnail(&mut self, parent: UiNodeId, id: &str, key: SpriteKey, size: f32, failed: bool) {
        let kind = crate::timeline_2d_panel::thumbnail_id(self.state, key.guid, key.slice_id).filter(|_| !failed)
            .map_or(WidgetKind::Panel, |view_id| WidgetKind::ViewportSlot { view_id, title: String::new() });
        self.add(parent, id, kind, UiStyle { width: Some(size), height: Some(size), flex_shrink: 0.0, corner_radius: 0.0, fill_color: if failed { pk::ERR } else { pk::INPUT }, ..Default::default() });
    }

    fn slider(&mut self, parent: UiNodeId, id: &str, t: f32, width: f32) {
        let kind = if self.state.is_playing { WidgetKind::Panel } else { WidgetKind::Slider { value: t, min: 0.0, max: 1.0, label: String::new() } };
        self.add(parent, id, kind, UiStyle {
            width: Some(width.max(1.0)), height: Some(ROW), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default()
        });
    }
}
