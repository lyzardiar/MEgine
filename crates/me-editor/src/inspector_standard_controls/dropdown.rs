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
        self.standard_options(value);
        self.standard_colors(Kind::Dropdown);
        self.standard_pick("Drop_DropdownOnChanged", "On Value Changed (Int32)", actions::enum_labels("Drop_DropdownOnChanged").unwrap()[actions::int_choice(&value.on_value_changed)], true);
        match value.on_value_changed {
            Int::SyncText { use_option_text, .. } => {
                self.field("Input_DropdownTarget", "Target");
                self.field("Input_DropdownPrefix", "Prefix");
                self.bool_row("Chk_DropdownSyncUseText", "Use Option Text", use_option_text);
            }
            Int::ScriptCallback { .. } => self.field("Input_DropdownScript", "Function"),
            Int::None => {}
        }
    }

    fn standard_options(&mut self, value: &UiDropdown) {
        let options = &value.options[..value.options.len().min(DROPDOWN_MAX_OPTIONS)];
        self.caption("DropdownOptions::Title", &format!("Options ({} / {DROPDOWN_MAX_OPTIONS})", options.len()), pk::TEXT);
        let page = actions::page(self.state, self.e, options.len());
        let last = options.len().saturating_sub(1) / actions::PAGE_SIZE;
        let row = self.row("DropdownOptions", "", 24.0, false);
        let add = kit::text_btn(self.tree, self.state, "Btn_DropdownAddOpt", Some(ic::PLUS), "Add Option", false, 22.0, false, false, pk::TEXT);
        if options.len() >= DROPDOWN_MAX_OPTIONS { self.disable(add); }
        self.tree.add_child(row, add);
        self.option_icon(row, "Btn_DropdownOptPrev", ic::ARROW_LEFT, page > 0);
        self.option_icon(row, "Btn_DropdownOptNext", ic::CHEVRON_RIGHT, page < last);
        if last > 0 {
            let counter = kit::text_grow(self.tree, "DropdownOptions::Page", &format!("{}/{}", page + 1, last + 1), 11.0, pk::MUTED, FontKind::Sans);
            self.tree.add_child(row, counter);
        }
        if options.is_empty() { self.caption("DropdownOptions::Empty", "No options. Showing Placeholder.", pk::MUTED); }
        for (i, option) in options.iter().enumerate().skip(page * actions::PAGE_SIZE).take(actions::PAGE_SIZE) {
            self.option_row(i, option, options.len());
        }
    }

    fn option_row(&mut self, i: usize, option: &DropdownOption, count: usize) {
        let card = self.tree.spawn(format!("DropdownOptRow_{i}"), WidgetKind::Panel, UiStyle {
            gap: 2.0, flex_shrink: 0.0, pad: Some([2.0, 2.0, 2.0, 2.0]), corner_radius: 3.0, fill_color: pk::INPUT, ..Default::default()
        });
        self.tree.add_child(self.body, card);
        let row = kit::row(self.tree, format!("DropdownOptRow_{i}::Main"), widgets::FIELD_H, 3.0, [0.0; 2]);
        self.tree.add_child(card, row);
        let check = format!("Chk_DropdownOptInteractable_{i}");
        let checkbox = widgets::checkbox_box(self.tree, &check, option.interactable);
        crate::inspector_canvas_controls::highlight_check(self.tree, self.state, &check);
        self.tree.add_child(row, checkbox);
        let index = kit::text(self.tree, format!("DropdownOptRow_{i}::Label"), &format!("#{i}"), 10.0, pk::MUTED, FontKind::Mono, None);
        self.tree.add_child(row, index);
        self.field_box(row, &format!("Input_DropdownOptText_{i}"), "", None, None, 22.0);
        let pick_id = format!("Pick_DropdownOptSprite_{i}");
        let sprite = sprite_title(option);
        // At intermediate widths the text editor fits beside the actions but not beside a second flexible field.
        let separate_sprite = self.width < 300.0;
        if !separate_sprite { self.standard_pick_in(row, &pick_id, &sprite); }
        let actions = if self.narrow() {
            let buttons = kit::row(self.tree, format!("DropdownOptRow_{i}::Actions"), 22.0, 3.0, [0.0; 2]);
            self.tree.add_child(card, buttons);
            buttons
        } else { row };
        for (action, icon, enabled) in [("Up", ic::CHEVRON_UP, i > 0), ("Down", ic::CHEVRON_DOWN, i + 1 < count), ("Del", ic::X, true)] {
            self.option_icon(actions, &format!("Btn_DropdownOpt{action}_{i}"), icon, enabled);
        }
        if separate_sprite {
            let sprite_row = kit::row(self.tree, format!("DropdownOptRow_{i}::Sprite"), widgets::FIELD_H, 0.0, [0.0; 2]);
            self.tree.add_child(card, sprite_row);
            self.standard_pick_in(sprite_row, &pick_id, &sprite);
        }
        crate::localization_ui::dropdown(self.tree, self.app, self.state, card, self.e, i, option);
    }

    fn option_icon(&mut self, row: UiNodeId, id: &str, icon: char, enabled: bool) {
        let button = kit::icon_btn(self.tree, self.state, id, icon, 20.0, 12.0, false, pk::TEXT);
        let style = self.tree.get(button).unwrap().style;
        self.tree.set_style(button, UiStyle { height: Some(22.0), flex_shrink: 0.0, ..style });
        if !enabled { self.disable(button); }
        self.tree.add_child(row, button);
    }
}

fn sprite_title(option: &DropdownOption) -> String {
    if option.sprite_guid.is_none() && option.sprite_path.is_empty() { return "Sprite (Optional)".into(); }
    let name = option.sprite_path.rsplit('/').next().filter(|name| !name.is_empty());
    let name = name.map(str::to_owned).or_else(|| option.sprite_guid.map(|id| id.to_string())).unwrap_or_default();
    if option.sprite_slice_id == 0 { name } else { format!("{name} #{}", option.sprite_slice_id) }
}
