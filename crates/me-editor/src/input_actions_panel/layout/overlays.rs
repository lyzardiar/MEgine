use super::*;

impl View<'_> {
    pub(super) fn conflict_height(&self, w: f32) -> f32 {
        let Some(conflict) = &self.state.conflict else { return 0.0; };
        let title = conflict_title(conflict);
        let lines = wrap(&title, w - 12.0, 3).len();
        let count = match self.size { Size::Narrow => 3, Size::Compact => 2, Size::Wide => 1 };
        12.0 + lines as f32 * 14.0 + count as f32 * ROW + (count - 1) as f32 * GAP
    }

    pub(super) fn conflict_card(&mut self, rect: Box2) {
        let Some(conflict) = &self.state.conflict else { return; };
        let title = conflict_title(conflict);
        let panel = self.node("InputConflictCard", WidgetKind::Panel, rect, UiStyle { fill_color: pk::INPUT, border_color: pk::WARN, border_width: 1.0, corner_radius: 3.0, ..Default::default() });
        let previous = std::mem::replace(&mut self.parent, panel);
        self.layer = Layer::Conflict;
        let title_h = self.message("InputConflictCard", &title, Box2::new(0.0, 0.0, rect.w, rect.h), pk::WARN, 3);
        let w = rect.w - 12.0;
        let first = Box2::new(6.0, title_h, w, ROW);
        let half = (w - GAP) * 0.5;
        let third = (w - 2.0 * GAP) / 3.0;
        let [swap, replace, cancel] = match self.size {
            Size::Narrow => [first, first.row(ROW + GAP), first.row(2.0 * (ROW + GAP))],
            Size::Compact => [first.inset(0.0, half), first.inset(half + GAP, half), first.row(ROW + GAP)],
            Size::Wide => [first.inset(0.0, third), first.inset(third + GAP, third), first.inset(2.0 * (third + GAP), third)],
        };
        self.button("Btn_ConflictSwap", "Swap Keys", swap, Some(Control::Conflict(Some(ConflictPolicy::Swap))), pk::PINK);
        self.button("Btn_ConflictReplace", "Unbind Other & Bind", replace, Some(Control::Conflict(Some(ConflictPolicy::UnbindExisting))), pk::TEXT);
        self.button("Btn_ConflictCancel", "Cancel / Retry", cancel, Some(Control::Conflict(None)), pk::TEXT);
        self.layer = Layer::Main;
        self.parent = previous;
    }

    pub(super) fn overlays(&mut self, area: Box2, h: f32, asset: &InputActionAsset) {
        match self.state.layer() {
            Layer::Picker => self.trigger_picker(area, h),
            Layer::Maps => self.map_picker(area, h, asset),
            Layer::Confirm => self.confirmation(area, h),
            _ => {}
        }
    }

    fn popup(&mut self, id: &str, rect: Box2, layer: Layer) {
        self.parent = self.root;
        self.parent = self.node(id, WidgetKind::Panel, rect, UiStyle {
            popup: true, fill_color: pk::POPOVER, border_width: 1.0, border_color: pk::INPUT_BORDER,
            corner_radius: 3.0, clip_children: true, ..Default::default()
        });
        self.layer = layer;
    }

    fn trigger_picker(&mut self, area: Box2, h: f32) {
        let Some(picker) = &self.state.picker else { return; };
        let query = picker.query.clone();
        let options = picker::options(&query);
        let mods = picker.modifiers;
        let focused_index = self.state.focus_id().and_then(|id| id.strip_prefix("Btn_TriggerOption_")).and_then(|id| id.parse::<usize>().ok());
        let focused = focused_index.and_then(|index| options.iter().position(|option| option.index == index));
        let preview = focused.map_or(InputTrigger::Unbound, |i| options[i].trigger);
        let start = picker.scroll.min(options.len().saturating_sub(1));
        let width = (if self.size == Size::Narrow { 192.0_f32 } else { 260.0 }).min(area.w + 8.0);
        let height = (h - 16.0).min(320.0).max(0.0);
        let x = area.x + (area.w - width).max(-8.0) * 0.5;
        self.popup("InputTriggerPickerPopup", Box2::new(x, (h - height) * 0.5, width, height), Layer::Picker);
        let inner = width - 12.0;
        let row = Box2::new(6.0, 6.0, inner, ROW);
        let modifiers_w = (inner - 2.0 * GAP) / 3.0;
        let is_self = |index| matches!((index, preview),
            (0, InputTrigger::Key(me_platform::KeyCode::ControlLeft | me_platform::KeyCode::ControlRight))
            | (1, InputTrigger::Key(me_platform::KeyCode::ShiftLeft | me_platform::KeyCode::ShiftRight))
            | (2, InputTrigger::Key(me_platform::KeyCode::AltLeft | me_platform::KeyCode::AltRight)));
        for (index, (name, set)) in [("Ctrl", mods.ctrl), ("Shift", mods.shift), ("Alt", mods.alt)].into_iter().enumerate() {
            let disabled = is_self(index);
            let label = if set && !disabled { format!("✓ {name}") } else { name.into() };
            self.button(format!("Btn_TriggerModifier_{index}"), &label, row.inset(index as f32 * (modifiers_w + GAP), modifiers_w),
                (!disabled).then_some(Control::Modifier(index)), if disabled { pk::DIM } else if set { pk::INFO } else { pk::TEXT });
        }
        self.field("Inp_TriggerSearch".into(), &query, row.row(ROW + GAP), Some(Control::Search));
        let first_y = 6.0 + 2.0 * (ROW + GAP);
        let mut start = start;
        if let Some(focused) = focused {
            start = start.min(focused);
            while focused > start && first_y + options_height(&options[start..=focused]) > height - 6.0 { start += 1; }
        }
        self.state.picker.as_mut().unwrap().scroll = start;
        let mut y = first_y;
        let mut category = "";
        for (index, item) in options.iter().enumerate() {
            let new_group = item.category != category;
            self.visible = index >= start && y + ROW + if new_group { 15.0 } else { 0.0 } <= height - 6.0;
            if self.visible && new_group {
                self.label(format!("InputTriggerPickerPopup::category_{index}"), item.category, Box2::new(6.0, y, inner, 15.0), pk::MUTED);
                category = item.category;
                y += 15.0;
            }
            self.button(format!("Btn_TriggerOption_{}", item.index), &item.name, Box2::new(6.0, y, inner - 4.0, ROW), Some(Control::Pick(item.trigger)), pk::TEXT);
            if self.visible { y += ROW + 2.0; }
        }
        self.visible = true;
        if options.is_empty() {
            self.label("InputTriggerPickerPopup::empty", "No matching triggers", Box2::new(6.0, y, inner, ROW), pk::MUTED);
        } else {
            let track = (height - first_y - 6.0).max(0.0);
            let thumb = (track * 0.25).max(3.0).min(track);
            let offset = (track - thumb) * start as f32 / options.len().saturating_sub(1).max(1) as f32;
            self.mark("InputTriggerPickerPopup::scroll".into(), Box2::new(width - 7.0, first_y + offset, 3.0, thumb), pk::INPUT_BORDER);
        }
    }

    fn map_picker(&mut self, area: Box2, h: f32, asset: &InputActionAsset) {
        let max_count = ((h - 64.0) / (ROW + GAP)).floor().max(0.0) as usize;
        let count = asset.maps.len().min(max_count);
        let height = (12.0 + count.max(1) as f32 * (ROW + GAP)).min(h);
        let focused = self.state.focus_id().and_then(|id| id.strip_prefix("MapRow_")).and_then(|id| id.parse::<usize>().ok()).unwrap_or(self.state.map);
        let start = focused.saturating_sub(count.saturating_sub(1));
        self.popup("InputMapPickerPopup", Box2::new(area.x, (h - height) * 0.5, area.w, height), Layer::Maps);
        for (i, map) in asset.maps.iter().enumerate() {
            self.visible = i >= start && i - start < count;
            self.map_row(Box2::new(6.0, 6.0 + i.saturating_sub(start) as f32 * (ROW + GAP), area.w - 12.0, ROW), i, map);
        }
        self.visible = true;
        if asset.maps.is_empty() {
            self.label("InputMapPickerPopup::empty", "No action maps", Box2::new(6.0, 6.0, area.w - 12.0, ROW), pk::MUTED);
        }
    }

    fn confirmation(&mut self, area: Box2, h: f32) {
        let (id, title, options) = if self.state.close_confirm {
            ("InputDraftCloseConfirm", "Save changes to InputActions.ron?",
                vec![("Btn_CloseSave", "Save & Close", self.state.draft.name_error.is_none().then_some(Control::CloseSave), pk::PINK),
                    ("Btn_CloseDiscard", "Discard", Some(Control::CloseDiscard), pk::WARN), ("Btn_CloseCancel", "Cancel", Some(Control::CloseCancel), pk::TEXT)])
        } else if self.state.reload_confirm {
            ("InputDraftReloadConfirm", "Reload from disk and discard unsaved edits?",
                vec![("Btn_ConfirmInputReload", "Reload & Discard", Some(Control::ConfirmReload), pk::WARN),
                    ("Btn_CancelInputReload", "Cancel", Some(Control::CancelReload), pk::TEXT)])
        } else {
            ("InputRestoreDefaultsConfirm", "Restore all controls to project defaults?",
                vec![("Btn_ConfirmReset", "Confirm Reset", Some(Control::ConfirmReset), pk::PINK), ("Btn_CancelReset", "Cancel", Some(Control::CancelReset), pk::TEXT)])
        };
        let stacked = self.size == Size::Narrow;
        let width = area.w.min(400.0);
        let title_h = 6.0 + wrap(title, width - 12.0, 3).len() as f32 * 14.0;
        let height = title_h + 6.0 + if stacked { options.len() as f32 * (ROW + GAP) - GAP } else { ROW };
        self.popup(id, Box2::new(area.x + (area.w - width) * 0.5, (h - height - PAD).max(0.0), width, height), Layer::Confirm);
        self.message(id, title, Box2::new(0.0, 0.0, width, title_h), pk::WARN, 3);
        let inner = width - 12.0;
        let button_w = if stacked { inner } else { (inner - GAP * (options.len() - 1) as f32) / options.len() as f32 };
        for (index, (id, label, control, color)) in options.into_iter().enumerate() {
            let offset = index as f32 * (button_w + GAP);
            let rect = if stacked { Box2::new(6.0, title_h + index as f32 * (ROW + GAP), button_w, ROW) }
                else { Box2::new(6.0 + offset, title_h, button_w, ROW) };
            self.button(id, label, rect, control, color);
        }
    }
}

fn options_height(options: &[picker::OptionItem]) -> f32 {
    let mut previous = "";
    options.iter().map(|item| {
        let caption = if item.category == previous { 0.0 } else { 15.0 };
        previous = item.category;
        ROW + 2.0 + caption
    }).sum()
}

fn conflict_title(conflict: &Conflict) -> String {
    format!("'{}' is already used by {} (Slot {})", picker::label(conflict.binding), conflict.action, conflict.index)
}
