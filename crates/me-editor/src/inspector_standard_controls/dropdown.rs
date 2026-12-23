use super::*;
use me_scene::{DROPDOWN_MAX_OPTIONS, DropdownOption};

impl Form<'_> {
    pub(super) fn standard_dropdown(&mut self, value: &UiDropdown) {
        let caption = self.standard_slot(6, "Caption Text");
        let _ = self.standard_slot(7, "Caption Image");
        let _ = self.standard_slot(8, "Target Graphic");
        if caption.is_err() { self.buttons(&[("Btn_DropdownCreateCaption", "Create Caption Text")]); }
        let index = value.effective_value();
        let selected = value.options.get(index as usize).map(|option| format!("{index}  {}", option.text));
        self.standard_pick("Drop_DropdownValue", "Value", selected.as_deref().unwrap_or("-1 (Empty — Showing Placeholder)"), selected.is_some());
        self.field("Input_DropdownPlaceholder", "Placeholder");
        self.field("Input_DropdownMaxVisible", "Max Visible Items");
        self.field("Input_DropdownItemHeight", "Item Height");
        self.standard_options(&[value]);
        self.standard_colors(Kind::Dropdown);
        let mut event = self.event_form("Drop_DropdownOnChanged", "On Value Changed (Int32)");
        event.standard_pick("Drop_DropdownOnChanged", "", actions::enum_labels("Drop_DropdownOnChanged").unwrap()[actions::int_choice(&value.on_value_changed)], true);
        match value.on_value_changed {
            Int::SyncText { use_option_text, .. } => {
                event.field("Input_DropdownTarget", "Target");
                event.field("Input_DropdownPrefix", "Prefix");
                event.bool_row("Chk_DropdownSyncUseText", "Use Option Text", use_option_text);
            }
            Int::ScriptCallback { .. } => event.field("Input_DropdownScript", "Function"),
            Int::None => {}
        }
    }

    pub(crate) fn standard_options(&mut self, values: &[&UiDropdown]) {
        let len = values.iter().map(|v| v.options.len()).min().unwrap_or(0).min(DROPDOWN_MAX_OPTIONS);
        let longest = values.iter().map(|v| v.options.len()).max().unwrap_or(0);
        let title = if len == longest { format!("Options ({len} / {DROPDOWN_MAX_OPTIONS})") } else { format!("Options ({len} shared, up to {longest})") };
        self.caption("DropdownOptions::Title", &title, pk::TEXT);
        if len != longest { self.caption("DropdownOptions::Shared", "Only shared rows are shown. Add inserts before extra options.", pk::MUTED); }
        let page = actions::page(self.state, self.e, len);
        let last = len.saturating_sub(1) / actions::PAGE_SIZE;
        let row = self.row("DropdownOptions", "", 24.0, false);
        let add = kit::text_btn(self.tree, self.state, "Btn_DropdownAddOpt", Some(ic::PLUS), "Add Option", false, 22.0, false, false, pk::TEXT);
        if longest >= DROPDOWN_MAX_OPTIONS { self.disable(add); }
        self.tree.add_child(row, add);
        self.option_icon(row, "Btn_DropdownOptPrev", ic::ARROW_LEFT, page > 0);
        self.option_icon(row, "Btn_DropdownOptNext", ic::CHEVRON_RIGHT, page < last);
        if last > 0 {
            let counter = kit::text_grow(self.tree, "DropdownOptions::Page", &format!("{}/{}", page + 1, last + 1), 11.0, pk::MUTED, FontKind::Sans);
            self.tree.add_child(row, counter);
        }
        if longest == 0 { self.caption("DropdownOptions::Empty", "No options. Showing Placeholder.", pk::MUTED); }
        for i in (page * actions::PAGE_SIZE..len).take(actions::PAGE_SIZE) {
            self.option_row(i, values, len);
        }
    }

    fn option_row(&mut self, i: usize, values: &[&UiDropdown], count: usize) {
        let option = &values[0].options[i];
        let card = self.tree.spawn(format!("DropdownOptRow_{i}"), WidgetKind::Panel, UiStyle {
            gap: 2.0, flex_shrink: 0.0, pad: Some([2.0, 2.0, 2.0, 2.0]), corner_radius: 3.0, fill_color: pk::INPUT, ..Default::default()
        });
        self.tree.add_child(self.body, card);
        let row = kit::row(self.tree, format!("DropdownOptRow_{i}::Main"), 22.0, 2.0, [0.0; 2]);
        self.tree.add_child(card, row);
        let check = format!("Chk_DropdownOptInteractable_{i}");
        let checked = values.iter().all(|v| v.options[i].interactable == option.interactable).then_some(option.interactable);
        let checkbox = widgets::checkbox_value(self.tree, &check, checked, true);
        crate::inspector_canvas_controls::highlight_check(self.tree, self.state, &check);
        self.tree.add_child(row, checkbox);
        let index = kit::text(self.tree, format!("DropdownOptRow_{i}::Label"), &format!("#{i}"), 10.0, pk::MUTED, FontKind::Mono, Some(25.0));
        self.tree.add_child(row, index);
        self.field_box(row, &format!("Input_DropdownOptText_{i}"), "", None, None, 22.0);
        let pick_id = format!("Pick_DropdownOptSprite_{i}");
        let sprite = if values.iter().all(|v| same_sprite(&v.options[i], option)) { sprite_title(option) } else { "—".into() };
        if !self.narrow() { self.standard_pick_in(row, &pick_id, &sprite); }
        for (action, icon, enabled) in [("Up", ic::CHEVRON_UP, i > 0), ("Down", ic::CHEVRON_DOWN, i + 1 < count), ("Del", ic::X, true)] {
            self.option_icon(row, &format!("Btn_DropdownOpt{action}_{i}"), icon, enabled);
        }
        if self.narrow() {
            let sprite_row = kit::row(self.tree, format!("DropdownOptRow_{i}::Sprite"), 22.0, 0.0, [0.0; 2]);
            self.tree.add_child(card, sprite_row);
            self.standard_pick_in(sprite_row, &pick_id, &sprite);
        }
        crate::localization_ui::dropdown(self.tree, self.app, self.state, card, i);
    }

    fn option_icon(&mut self, row: UiNodeId, id: &str, icon: char, enabled: bool) {
        let button = kit::icon_btn(self.tree, self.state, id, icon, 20.0, 12.0, false, pk::TEXT);
        let style = self.tree.get(button).unwrap().style;
        self.tree.set_style(button, UiStyle { height: Some(22.0), flex_shrink: 0.0, ..style });
        if !enabled { self.disable(button); }
        self.tree.add_child(row, button);
    }
}

fn same_sprite(a: &DropdownOption, b: &DropdownOption) -> bool {
    a.sprite_guid == b.sprite_guid && a.sprite_path == b.sprite_path && a.sprite_slice_id == b.sprite_slice_id
}

fn sprite_title(option: &DropdownOption) -> String {
    if option.sprite_guid.is_none() && option.sprite_path.is_empty() { return "Sprite (Optional)".into(); }
    let name = option.sprite_path.rsplit('/').next().filter(|name| !name.is_empty());
    let name = name.map(str::to_owned).or_else(|| option.sprite_guid.map(|id| id.to_string())).unwrap_or_default();
    if option.sprite_slice_id == 0 { name } else { format!("{name} #{}", option.sprite_slice_id) }
}
