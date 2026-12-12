//! Canvas Virtual List authoring form and Hierarchy status.

pub(crate) mod input;
mod status;

use crate::canvas_ops::rgba;
use crate::insp_widgets::{self as widgets, field_box, picker_field};
use crate::inspector_virtual_list_actions::{self as actions, CHECK, FIELDS, FOLD, MENU, SCROLL, TEMPLATE};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_scene::{CanvasEntityBinding, RectTransform, RuntimeCanvasEntityBinding, SceneActive, SceneName, UiVirtualList, VirtualListRowBinding};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
pub(crate) use status::{diagnose, effective_count, metrics, primary_owner, template_details, text_target_count, text_targets, viewport};

const TEMPLATE_COLOR: [f32; 4] = rgba(0xD2A8FFFF);

pub(crate) fn banner(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, e: Entity, width: f32) {
    if state.is_playing { return; }
    let world = &app.world;
    let target = world.get::<UiVirtualList>(e).and_then(|list| list.row_template.resolve(world)).map(|target| (e, target))
        .or_else(|| actions::template_owner(world, e, true));
    if let Some((owner, template)) = target && world.get::<SceneActive>(template).is_none_or(|active| active.0) {
        let body = widgets::section_body(tree, "VListTemplateActiveBanner");
        tree.add_child(parent, body);
        widgets::compact_inspector_section(tree, body, width);
        let mut form = Form { tree, app, state, body, width: (width - 16.0).max(24.0), editable: actions::editable(state, world, owner) && actions::editable(state, world, template) };
        form.caption("VListTemplateActiveBanner::notice", "Row template is visible for editing", pk::WARN);
        form.buttons(&[("Btn_VListHideTemplate", "Done & Hide Template", true)]);
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, e: Entity) {
    let world = &app.world;
    let Some(value) = world.get::<UiVirtualList>(e) else { return };
    let open = !state.canvas_fields_folded.contains(FOLD);
    widgets::component_header_checkable(tree, state, parent, FOLD, CHECK, value.enabled, Some((ic::LIST, pk::IC_CANVAS)), "Virtual List", open, MENU);
    let editable = actions::editable(state, world, e);
    if !editable {
        let check = tree.iter().find_map(|(id, node)| (node.name == CHECK).then_some(id));
        if let Some(check) = check { tree.get_mut(check).unwrap().style.hit_test_transparent = true; }
    }
    if !open { return; }
    let body = widgets::section_body(tree, "Fold_UiVirtualListBody");
    tree.add_child(parent, body);
    let width = widgets::inspector_available_width(tree, parent);
    widgets::compact_inspector_section(tree, body, width);
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let mut form = Form { tree, app, state, body, width: (width - left - right).max(24.0), editable };
    let issue = value.enabled.then(|| diagnose(world, e, value)).flatten();
    if let Some(issue) = &issue { form.diagnostic(issue); }
    let scroll = actions::scroll_owner(world, e, value);
    let template = value.row_template.resolve(world);
    form.slot(e, SCROLL, value.scroll_rect, scroll, issue.as_ref().is_some_and(|issue| issue.slot == SCROLL));
    form.slot(e, TEMPLATE, value.row_template, template, issue.as_ref().is_some_and(|issue| issue.slot == TEMPLATE));
    if let Some(template) = template.filter(|_| issue.as_ref().is_none_or(|issue| issue.slot != TEMPLATE)) {
        let visible = world.get::<SceneActive>(template).is_none_or(|active| active.0);
        let show = ("Btn_VListEditTemplate", "Edit Template", actions::editable(state, world, template));
        if let Some(height) = template_height(app, state, template) {
            let label = format!("Sync H = {height:.1} px");
            let sync = ("Btn_VListSyncHeight", label.as_str(), height != value.row_height);
            if !visible && width >= 260.0 { form.buttons(&[show, sync]); }
            else {
                if !visible { form.buttons(&[show]); }
                form.buttons(&[sync]);
            }
        } else if !visible {
            form.buttons(&[show]);
        }
    }
    form.rule();
    for field in 0..2 { form.number(value, field); }
    form.caption("Lbl_VListStrideFormula", &format!("Stride S = {:.1} px (No trailing gap)", value.row_height + value.row_spacing), pk::MUTED);
    let title = form.row("VListPadding", 24.0);
    form.label(title, "VListPadding::lbl", "Padding (L / R / T / B)");
    form.button(title, "Btn_VListPadReset", "0", Some(22.0), true);
    if width < 260.0 {
        for first in [2, 4] {
            let row = form.row(&format!("VListPadding{first}"), 24.0);
            for field in first..first + 2 { form.field(row, value, field, FIELDS[field].1); }
        }
    } else {
        let row = form.row("VListPaddingValues", 24.0);
        for field in 2..6 { form.field(row, value, field, FIELDS[field].1); }
    }
    if state.is_playing && world.get::<me_scene::VirtualListRuntimeData>(e).is_some() {
        form.caption("Input_VListItemCount::status", "Author Item Count · Script Driven", pk::MUTED);
    } else { form.number(value, 6); }
    form.buttons(&[("Btn_VListCount0", "0", true), ("Btn_VListCount3", "3", true), ("Btn_VListCount20", "20", true), ("Btn_VListCount10k", "10k", true)]);
    form.number(value, 7);
    form.number(value, 8);
    form.telemetry(e, value, issue.is_none(), width >= 260.0);
    form.caption("VListBindTitle", "On Bind Row", pk::TEXT);
    let format = matches!(value.on_bind_row, VirtualListRowBinding::FormatChildText { .. });
    let row = form.row("VListBindModeRow", 24.0);
    form.pick(row, actions::BIND_MODE, None, if format { "Format Child Text" } else { "None" }, None);
    if let VirtualListRowBinding::FormatChildText { child_name, template } = &value.on_bind_row {
        form.caption("VListBindChildName", "Child Text Name", pk::MUTED);
        let row = form.row("VListBindChildRow", 24.0);
        form.field(row, value, 9, "");
        form.button(row, actions::BIND_CHILD, "▾", Some(22.0), true);
        let row = form.row("VListBindTemplateTitle", 24.0);
        form.label(row, "VListBindTemplateTitle::lbl", "Text Template");
        for (id, label) in [("Btn_VListTokKey", "+key"), ("Btn_VListTokIdx", "+idx"), ("Btn_VListTokNum", "+num")] { form.button(row, id, label, Some(30.0), true); }
        let row = form.row("VListBindTemplateRow", 24.0);
        form.field(row, value, 10, "");
        let draft = |id| (state.numeric_field.as_deref() == Some(id)).then_some(state.numeric_draft.as_str());
        let example = draft(FIELDS[10].0).unwrap_or(template).replace("{key}", "row_0000").replace("{index}", "0").replace("{number}", "1");
        form.caption("VListBindExample", &format!("Preview Row #0 → {example}"), pk::MUTED);
        let child_name = draft(FIELDS[9].0).unwrap_or(child_name);
        if let Some(root) = value.row_template.resolve(world) {
            match text_target_count(&text_targets(world, root), child_name) {
                0 => form.caption("VListBindMissingChild", &format!("No UiText named '{child_name}' found in RowTemplate"), pk::WARN),
                1 => {}
                _ => form.caption("VListBindDuplicateChild", &format!("Multiple UiText objects named '{child_name}'. Rename them or choose a unique name."), pk::WARN),
            }
        }
    }
}

fn template_height(app: &App, state: &EditorState, template: Entity) -> Option<f32> {
    state.canvas_controls.frame.borrow().as_ref().and_then(|frame| frame.node(template)).map(|node| node.local_rect.size().y)
        .or_else(|| app.world.get::<RectTransform>(template).map(|rect| rect.size_delta[1])).filter(|height| height.is_finite()).map(|height| height.clamp(1.0, 16384.0))
}

struct Form<'a> { tree: &'a mut UiTree, app: &'a App, state: &'a EditorState, body: UiNodeId, width: f32, editable: bool }

impl Form<'_> {
    fn row(&mut self, id: &str, height: f32) -> UiNodeId {
        let row = kit::row(self.tree, id, height, 4.0, [0.0; 2]);
        self.tree.add_child(self.body, row);
        row
    }

    fn label(&mut self, row: UiNodeId, id: &str, name: &str) {
        let label = kit::text_grow(self.tree, id, name, 11.0, pk::MUTED, FontKind::Sans);
        self.tree.add_child(row, label);
    }

    fn caption(&mut self, id: &str, title: &str, color: [f32; 4]) { self.caption_in(self.body, id, title, color, self.width); }

    fn caption_in(&mut self, parent: UiNodeId, id: &str, title: &str, color: [f32; 4], width: f32) {
        let wrapped = crate::inspector_canvas_controls::wrap_caption(title, width);
        let label = kit::text(self.tree, id, &wrapped, 11.0, color, FontKind::Sans, Some(width));
        let style = self.tree.get(label).unwrap().style;
        self.tree.set_style(label, UiStyle { height: Some(wrapped.lines().count().max(1) as f32 * 15.0), ellipsis: true, clip_children: true, ..style });
        self.tree.add_child(parent, label);
    }

    fn button(&mut self, row: UiNodeId, id: &str, label: &str, width: Option<f32>, available: bool) {
        let node = field_box(self.tree, id, self.state.hovered == id);
        let enabled = self.editable && available;
        let style = self.tree.get(node).unwrap().style;
        self.tree.set_style(node, UiStyle { width: Some(width.unwrap_or_default()), flex_grow: if width.is_none() { 1.0 } else { 0.0 }, flex_shrink: 0.0,
            pad: Some([3.0, 0.0, 3.0, 0.0]), height: Some(24.0), hit_test_transparent: !enabled, clip_children: true, ..style });
        let caption = kit::text_grow(self.tree, format!("{id}::lbl"), label, 11.0, if enabled { pk::HI } else { pk::MUTED }, FontKind::Sans);
        self.tree.add_child(node, caption);
        self.tree.add_child(row, node);
    }

    fn buttons(&mut self, buttons: &[(&str, &str, bool)]) {
        let row = self.row(&format!("{}::row", buttons[0].0), 24.0);
        for &(id, label, enabled) in buttons { self.button(row, id, label, None, enabled); }
    }

    fn pick(&mut self, row: UiNodeId, id: &str, icon: Option<(char, [f32; 4])>, value: &str, border: Option<[f32; 4]>) {
        let node = picker_field(self.tree, self.state, id, icon, value, self.state.canvas_picker.as_deref() == Some(id));
        let style = self.tree.get(node).unwrap().style;
        self.tree.set_style(node, UiStyle { height: Some(24.0), clip_children: true, hit_test_transparent: !self.editable, border_color: border.unwrap_or(style.border_color), ..style });
        self.tree.add_child(row, node);
    }

    fn slot(&mut self, owner: Entity, id: &str, binding: RuntimeCanvasEntityBinding, target: Option<Entity>, issue: bool) {
        let is_template = id == TEMPLATE;
        let caption = if is_template { "Row Template" } else { "Scroll Rect" };
        if self.width < 230.0 { self.caption(&format!("{id}::caption"), caption, pk::MUTED); }
        let row = self.row(&format!("{id}::row"), 24.0);
        if self.width >= 230.0 {
            let label = kit::text(self.tree, format!("{id}::caption"), caption, 11.0, pk::MUTED, FontKind::Sans, Some(self.width * 0.38));
            self.tree.add_child(row, label);
        }
        let world = &self.app.world;
        let status = binding.status(world);
        let label = if let Some(target) = target {
            let name = world.get::<SceneName>(target).map_or("Entity", |name| &name.0);
            if target == owner { format!("{name} (Self)") } else if let CanvasEntityBinding::Entity(id) = status { format!("{name} (#{id})") } else { name.into() }
        } else if let CanvasEntityBinding::Missing(id) = status { format!("Missing (#{id})") } else { "Unassigned".into() };
        let drag = self.state.hier_drag_entity.filter(|_| self.state.hovered == id).and_then(|target| actions::slot(id).map(|slot| slot.validate_target(world, owner, target).is_ok()));
        let border = if let Some(valid) = drag { Some(if valid { pk::OK } else { pk::ERR }) }
            else if matches!(status, CanvasEntityBinding::Missing(_)) { Some(pk::ERR) } else if issue { Some(if target.is_some() { pk::ERR } else { pk::WARN }) } else { None };
        self.pick(row, id, is_template.then_some((ic::LAYERS, TEMPLATE_COLOR)), &label, border);
        let (ping, clear) = if is_template { ("Btn_VListPingTemplate", "Btn_VListClearTemplate") } else { ("Btn_VListPingScroll", "Btn_VListClearScroll") };
        self.button(row, ping, "⌖", Some(22.0), target.is_some());
        self.button(row, clear, "×", Some(22.0), binding != RuntimeCanvasEntityBinding::Unassigned);
    }

    fn number(&mut self, value: &UiVirtualList, field: usize) {
        let (id, title) = FIELDS[field];
        let row = self.row(&format!("{id}::row"), 24.0);
        self.label(row, &format!("{id}::caption"), title);
        let col = self.tree.spawn(format!("{id}::field"), WidgetKind::Panel, UiStyle { width: Some(76.0), height: Some(24.0), flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(row, col);
        self.field(col, value, field, "");
        let clamped = self.flashing(input::HEIGHT_CLAMP_FLASH, 2.0);
        if field == 0 && (clamped || self.state.numeric_field.as_deref() == Some(id) && input::parse(field, &self.state.numeric_draft).is_some_and(|n| n < 1.0)) {
            self.caption("VListHeightClamp", "Clamped to MIN_ROW_HEIGHT (1.0 px) to prevent infinite visible rows", pk::WARN);
        }
    }

    fn field(&mut self, row: UiNodeId, value: &UiVirtualList, field: usize, axis: &str) {
        let id = FIELDS[field].0;
        let active = self.editable && self.state.numeric_field.as_deref() == Some(id);
        let node = field_box(self.tree, id, active || self.state.hovered == id);
        let style = self.tree.get(node).unwrap().style;
        let unresolved_child = field == 9 && value.row_template.resolve(&self.app.world).is_some_and(|root| {
            let name = if active { self.state.numeric_draft.clone() } else { input::display(value, field) };
            text_target_count(&text_targets(&self.app.world, root), &name) != 1
        });
        let border = if self.flashing(id, 0.2) || active && field < 9 && input::parse(field, &self.state.numeric_draft).is_none() { pk::ERR }
            else if unresolved_child { pk::WARN } else { style.border_color };
        self.tree.set_style(node, UiStyle { height: Some(24.0), gap: 3.0, pad: Some([4.0, 0.0, 4.0, 0.0]), border_color: border,
            hit_test_transparent: !self.editable, clip_children: true, ..style });
        if !axis.is_empty() {
            let label = kit::text(self.tree, format!("{id}::axis"), axis, 10.0, pk::MUTED, FontKind::Mono, Some(9.0));
            self.tree.add_child(node, label);
        }
        let child = if active {
            let mut draft = self.state.numeric_draft.clone();
            if field == 10 { draft.insert_str(self.state.virtual_list_template_caret, &format!("{}|", self.state.ime_preedit)); }
            self.tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: draft, placeholder: String::new(), focused: field != 10, ime_preedit: self.state.ime_preedit.clone() },
                UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), font_size: 11.0, text_color: pk::HI, ellipsis: true, ..Default::default() })
        } else { kit::text_grow(self.tree, format!("{id}::value"), &input::display(value, field), 11.0, pk::HI, FontKind::Sans) };
        self.tree.add_child(node, child);
        self.tree.add_child(row, node);
    }

    fn rule(&mut self) {
        let line = self.tree.spawn("Fold_UiVirtualList::divider", WidgetKind::Panel, UiStyle { height: Some(1.0), corner_radius: 0.0, fill_color: pk::INPUT_BORDER, flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(self.body, line);
    }

    fn flashing(&self, id: &str, seconds: f32) -> bool {
        self.state.inspected_entity().is_some_and(|owner| self.state.canvas_controls.flash.as_ref()
            .is_some_and(|(entity, name, time)| *entity == owner && name == id && time.elapsed().as_secs_f32() < seconds))
    }

    fn telemetry(&mut self, owner: Entity, value: &UiVirtualList, healthy: bool, wide: bool) {
        let height = self.state.canvas_controls.frame.borrow().as_ref().and_then(|frame| viewport(&self.app.world, owner, value).and_then(|e| frame.node(e))).map(|node| node.local_rect.size().y);
        let height = height.or_else(|| self.app.world.get::<RectTransform>(owner).map(|r| r.size_delta[1])).unwrap_or(0.0).max(0.0);
        let world = &self.app.world;
        let count = effective_count(world, owner, value);
        let metrics = metrics(value, count);
        let total = metrics.max_total_instances_bound(height);
        let card = self.tree.spawn("VListPoolBoundCard", WidgetKind::Panel, UiStyle { fill_color: rgba(if total <= 12 { 0x162C22FF } else { 0x1B2430FF }), gap: 2.0, corner_radius: 4.0, flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(self.body, card);
        self.caption_in(card, "VListPoolBoundCard::bound", &format!("Bound: Active ≤ {} · Free ≤ {} · Total ≤ {total}", metrics.max_active_rows_bound(height), value.max_pool_extra.min(64)), if total <= 12 { pk::OK } else { pk::MUTED }, self.width);
        if !healthy || !value.enabled { return; }
        let live = world.get_resource::<me_ui_bridge::CanvasRuntime>().and_then(|runtime| runtime.virtual_list_state(owner));
        if count != 0 && live.is_none() { return; }
        let card = self.tree.spawn("VListTelemetryCard", WidgetKind::Panel, UiStyle { fill_color: rgba(0x1B2430FF), gap: 2.0, corner_radius: 4.0, flex_shrink: 0.0, ..Default::default() });
        self.tree.add_child(self.body, card);
        if count == 0 {
            let free = live.map_or(0, |live| live.pooled_inactive_count);
            let summary = format!("Empty State (N = 0) · Content H = 0.0 px · 0 Active / {free} Free Pooled");
            let edit_mode = !self.state.is_playing;
            let inline = edit_mode && wide;
            let button_width = 120.0_f32.min(self.width);
            let row = edit_mode.then(|| kit::row(self.tree, "VListTelemetryCard::empty_row", 24.0, 4.0, [0.0; 2]));
            let summary_parent = if let Some(row) = row.filter(|_| inline) {
                self.tree.get_mut(row).unwrap().style.height = None;
                self.tree.add_child(card, row);
                row
            } else { card };
            self.caption_in(summary_parent, "Lbl_VListEmptyBanner", &summary, rgba(0x95AFC0FF), if inline { self.width - button_width - 4.0 } else { self.width });
            if let Some(row) = row {
                if !inline {
                    self.tree.get_mut(row).unwrap().style.justify = Some(Align::End);
                    self.tree.add_child(card, row);
                }
                self.button(row, "Btn_VListSetDemoRows", "Set 20 Demo Rows", Some(button_width), true);
            }
        }
        if let Some(live) = live {
            let revision = world.get::<me_scene::VirtualListRuntimeData>(owner).map_or(0, |data| data.data_revision);
            self.caption_in(card, "VListTelemetryCard::data", &format!("Revision {revision} · {count} items · Height {:.1} px", live.content_height), pk::MUTED, self.width);
            self.caption_in(card, "VListTelemetryCard::scroll", &format!("Offset {:.1} px · Y {:.6}", live.scroll_offset_y, live.normalized_y), pk::MUTED, self.width);
            self.caption_in(card, "VListTelemetryCard::range", &format!("Visible {:?} · Overscan {:?}", live.core_visible, live.instantiated), pk::MUTED, self.width);
            if !live.visible_keys.is_empty() {
                let keys = live.visible_keys.iter().take(6).map(|key| key.0.as_str()).collect::<Vec<_>>().join(" · ");
                self.caption_in(card, "VListTelemetryCard::keys", &keys, pk::MUTED, self.width);
            }
            self.caption_in(card, "VListTelemetryCard::pool", &format!("Pool {} + {} = {} / {}", live.active_count, live.pooled_inactive_count, live.total_row_instances, live.max_total_instances), pk::MUTED, self.width);
            self.caption_in(card, "VListTelemetryCard::pointer", &format!("Clicks {} · Cancels {}", live.click_count, live.cancel_count), pk::MUTED, self.width);
        }
    }

    fn diagnostic(&mut self, issue: &status::Issue) {
        let color = if issue.warning { pk::WARN } else { pk::ERR };
        let card = self.tree.spawn("VListDiagSlot", WidgetKind::Panel, UiStyle { fill_color: rgba(if issue.warning { 0x2A2115FF } else { 0x2A1619FF }),
            corner_radius: 4.0, flex_shrink: 0.0, pad: Some([6.0, 3.0, 6.0, 3.0]), ..Default::default() });
        self.tree.add_child(self.body, card);
        let accent = self.tree.spawn("VListDiagSlot::AccentBar", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(2.0), height: Some(18.0), corner_radius: 0.0, fill_color: color, hit_test_transparent: true, ..Default::default() });
        self.tree.add_child(card, accent);
        self.caption_in(card, "VListDiagSlot::message", &issue.message, color, (self.width - 12.0).max(12.0));
        let body = std::mem::replace(&mut self.body, card);
        for &(id, label) in issue.actions { self.buttons(&[(id, label, true)]); }
        self.body = body;
    }
}

pub(crate) use status::{badge, badge_width, hover_tip, templates};

#[cfg(test)]
mod tests;
