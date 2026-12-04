use me_platform::action_model::{ActionDef, ActionMapDef};
use me_ui::icons::lucide as ic;
use super::*;

impl View<'_> {
    pub(super) fn actions(&mut self, area: Box2, bottom: f32, map: &ActionMapDef, m: usize) {
        let mut top = area.y;
        if self.size == Size::Wide {
            let (name, slot) = self.columns(area.w);
            self.label("InputActionHead::name", "ACTION (ID)", area.row(0.0).inset(4.0, name - 4.0), pk::MUTED);
            self.label("InputActionHead::primary", "PRIMARY (SLOT 0)", area.row(0.0).inset(name, slot), pk::MUTED);
            self.label("InputActionHead::secondary", "SECONDARY (SLOT 1)", area.row(0.0).inset(name + slot, slot), pk::MUTED);
            self.mark("InputActionHead::line".into(), Box2::new(area.x, area.y + ROW, area.w, 1.0), pk::LINE);
            top += ROW + GAP;
        }
        let height = (bottom - top).max(0.0);
        let list = self.panel("InputActionList", Box2::new(area.x, top, area.w, height), pk::CLEAR);
        self.parent = list;
        let row_height = match self.size { Size::Narrow => 70.0, Size::Compact => 46.0, Size::Wide => ROW };
        let conflict = self.state.conflict.as_ref().filter(|item| item.slot.map == m).map(|item| item.slot.action);
        let conflict_height = self.conflict_height(area.w);
        let count = map.actions.len();
        let error_row = self.state.edit_text.as_ref().filter(|_| self.state.draft.name_error.is_some() && self.state.authoring())
            .and_then(|(name, _)| name.strip_prefix(&format!("Inp_ActionName_{m}_"))).and_then(|index| index.parse::<usize>().ok());
        let card_height = |index| row_height + if error_row == Some(index) { 16.0 } else { 0.0 };
        let extent = |index: usize| card_height(index) + GAP + if conflict == Some(index) { conflict_height + GAP } else { 0.0 };
        let mut start = self.state.list_scroll.min(count.saturating_sub(1));
        if let Some(target) = self.state.reveal_row.take().filter(|target| *target < count) {
            start = start.min(target);
            let mut needed: f32 = (start..=target).map(extent).sum();
            while start < target && needed - GAP > height {
                needed -= extent(start);
                start += 1;
            }
        }
        self.state.list_scroll = start;
        let mut y = 0.0;
        let mut visible_count = 0;
        let mut fits = true;
        for (index, action) in map.actions.iter().enumerate() {
            self.visible = index >= start && fits && y + card_height(index) <= height;
            self.state.row_controls = Some(index);
            self.action(Box2::new(0.0, y, area.w, card_height(index)), m, index, map, action);
            if self.visible {
                y += card_height(index) + GAP;
                visible_count += 1;
            }
            if conflict == Some(index) {
                self.visible &= y + conflict_height <= height;
                self.conflict_card(Box2::new(0.0, y, area.w, conflict_height));
                if self.visible { y += conflict_height + GAP; }
            }
            if index >= start && !self.visible { fits = false; }
            self.parent = list;
        }
        self.state.row_controls = None;
        self.visible = true;
        self.parent = self.root;
        if height > 0.0 && visible_count < count {
            let thumb = (height * visible_count.max(1) as f32 / count as f32).max(3.0).min(height);
            let offset = (height - thumb) * start as f32 / count.saturating_sub(visible_count).max(1) as f32;
            self.mark("InputActionList::scroll".into(), Box2::new(area.x + area.w + 3.0, top + offset, 3.0, thumb), pk::INPUT_BORDER);
        }
    }

    fn columns(&self, w: f32) -> (f32, f32) {
        let available = w - 56.0;
        let name = (available / 3.0).min(156.0);
        (name, ((available - name) * 0.5).min(152.0))
    }

    fn action(&mut self, rect: Box2, m: usize, a: usize, map: &ActionMapDef, action: &ActionDef) {
        let parent = self.parent;
        let id = format!("InputActionRow_{m}_{a}");
        self.parent = self.panel(&id, rect, pk::ZEBRA);
        let local = Box2::new(0.0, 0.0, rect.w, ROW);
        let authoring = self.state.authoring();
        let runtime = self.state.runtime.is_some();
        let action_id = format!("{}/{}", map.name, action.name);
        let overridden = self.state.runtime.as_ref().is_some_and(|bindings| (0..2).any(|index| bindings.explicit_binding(&action_id, index).is_some()));
        let (name_width, slot_width) = self.columns(rect.w);
        let name_w = if self.size == Size::Wide { name_width - 24.0 } else { rect.w - 48.0 };
        let phase = self.state.phases.get(&action_id).copied().unwrap_or_default();
        if runtime {
            let color = if phase.just_canceled { pk::WARN } else if phase.just_pressed { pk::HI } else if phase.is_pressed { pk::OK } else if phase.just_released { pk::INFO } else { pk::DIM };
            self.mark(format!("{id}::phase"), Box2::new(2.0, 8.0, 4.0, 4.0), color);
        }
        let name_x = if runtime { 8.0 } else { 0.0 };
        self.field(format!("Inp_ActionName_{m}_{a}"), &action.name, local.inset(name_x, name_w - name_x), authoring.then_some(Control::ActionName(m, a)));
        self.button(format!("Btn_CopyActionId_{m}_{a}"), "⧉", local.inset(name_w + GAP, 20.0), Some(Control::Copy(m, a)), pk::TEXT);
        for index in 0..2 {
            let rect = match self.size {
                Size::Wide => local.inset(name_width + index as f32 * slot_width, slot_width),
                Size::Compact => local.row(24.0).inset(index as f32 * (rect.w + GAP) * 0.5, (rect.w - GAP) * 0.5),
                Size::Narrow => local.row(24.0 + index as f32 * 24.0),
            };
            self.slot(rect, Slot { map: m, action: a, index }, &action_id, action.bindings[index]);
        }
        let tail = if self.size == Size::Wide { local.inset(name_width + 2.0 * slot_width + GAP, (rect.w - name_width - 2.0 * slot_width - GAP).min(48.0)) }
            else { local.inset(rect.w - 20.0, 20.0) };
        if overridden {
            let node = self.button(format!("Btn_ResetAction_{m}_{a}"), if tail.w > 32.0 { "Reset" } else { "↺" }, tail, Some(Control::ResetAction(m, a)), pk::INFO);
            if tail.w <= 32.0 { self.icon(node, ic::ROTATE_CCW); }
            self.tip(node, format!("Restore both slots for {action_id}"));
        }
        if authoring { self.button(format!("Btn_ActionDelete_{m}_{a}"), "×", tail, Some(Control::DeleteAction(m, a)), pk::WARN); }
        if authoring {
            if let Some(error) = self.name_error(&format!("Inp_ActionName_{m}_{a}")) {
                self.label(format!("Inp_ActionName_{m}_{a}::error"), error, Box2::new(4.0, rect.h - 16.0, rect.w - 8.0, 16.0), pk::ERR);
            }
        }
        self.parent = parent;
    }

    fn slot(&mut self, rect: Box2, slot: Slot, action_id: &str, binding: InputBinding) {
        let suffix = slot.suffix();
        let id = slot.bind_id();
        let parent = self.parent;
        self.parent = self.panel(format!("InputSlot_{suffix}"), rect, pk::CLEAR);
        let lead = if self.size == Size::Wide { 4.0 } else { 18.0 };
        let bind_w = rect.w - lead - 44.0;
        let (overridden, baseline) = self.slot_values(action_id, slot.index, binding);
        let cleared = overridden && binding.trigger == InputTrigger::Unbound;
        let host = picker::host_key(binding);
        let listen = self.state.listen.as_ref().filter(|item| item.slot == slot).map(|item| item.started);
        let fraction = listen.map(|started| (1.0 - (self.state.now - started) / me_platform::action_rebind::DEFAULT_REBIND_TIMEOUT.as_secs_f64()).clamp(0.0, 1.0) as f32);
        let feedback = self.state.feedback.as_ref().filter(|feedback| feedback.slot == Some(slot)).map(|feedback| feedback.color);
        let display = if listen.is_some() {
            let prefix = picker::prefix(ModifierMask::from_held(|key| self.state.held.contains(&InputTrigger::Key(key))));
            if prefix.is_empty() { "Press key/mouse…".into() } else { format!("{prefix}…") }
        } else if cleared {
            format!("Unbound (was {})", picker::label(baseline))
        } else if binding.trigger == InputTrigger::Unbound { "— Unbound".into() } else { picker::label(binding) };
        let color = if listen.is_some() { pk::HI } else if self.state.is_listening() { pk::DIM } else if overridden { pk::HI }
            else if binding.trigger == InputTrigger::Unbound { pk::DIM } else { pk::TEXT };
        let available = self.state.can_bind() && self.state.listen.is_none();
        if lead > 4.0 { self.label(format!("{id}::slot"), if slot.index == 0 { "P" } else { "S" }, Box2::new(6.0, 0.0, 10.0, ROW), pk::MUTED); }
        if overridden { self.mark(format!("{id}::ovr_bar"), Box2::new(if lead > 4.0 { 2.0 } else { 0.0 }, 1.0, 3.0, ROW - 2.0), pk::INFO); }
        let button_rect = Box2::new(lead, 0.0, bind_w, ROW);
        let button = self.button(&id, if host && listen.is_none() { "" } else { &display }, button_rect, available.then_some(Control::Bind(slot)), color);
        let mut tip = format!("{}Project default: {}", if cleared { "Cleared locally · " } else if overridden { "Custom · " } else { "" }, picker::label(baseline));
        if host {
            tip.push_str("\nEditor Host Key · Active in Standalone Player; intercepted by MEngine Editor shortcuts during Game View Play");
        }
        let shared = if self.visible { self.shared_with(slot, binding) } else { None };
        if let Some(shared) = &shared { tip.push_str(&format!("\nShared with {shared}")); }
        if listen.is_some() { tip = "Press key/mouse · Esc cancels".into(); }
        self.tip(button, tip);
        if self.visible {
            if let Some(node) = self.tree.get_mut(button) {
                if listen.is_some() {
                    node.style.border_width = 1.5;
                    let pulse = (self.state.now * std::f64::consts::TAU).cos() as f32;
                    node.style.border_color = crate::theme_ext::with_alpha(pk::PINK, 0.86 + 0.14 * pulse);
                    node.style.fill_color = pk::SEL;
                } else if let Some(color) = feedback { node.style.border_color = color; }
            }
        }
        let group = std::mem::replace(&mut self.parent, button);
        let text_node = if host && listen.is_none() {
            let value = self.label(format!("{id}::host_value"), &display, Box2::new(6.0, 0.0, bind_w - 18.0, 11.0), color);
            self.label(format!("{id}::host_key"), "Editor Host Key", Box2::new(6.0, 10.0, bind_w - 12.0, 11.0), pk::WARN);
            Some(value)
        } else if self.visible { self.tree.get(button).and_then(|node| node.children.first()).copied() }
        else { None };
        if overridden {
            self.label(format!("{id}::custom"), "●", Box2::new(bind_w - 11.0, 0.0, 10.0, ROW), pk::INFO);
            // Keep the right-hand badge out of the value label's text budget.
            if let Some(label) = text_node.filter(|_| self.visible) {
                let mut style = self.tree.get(label).unwrap().style.clone();
                style.width = Some((bind_w - 18.0).max(0.0));
                style.font = if cleared { me_ui::FontKind::SansItalic } else { me_ui::FontKind::SansSemibold };
                self.tree.set_style(label, style);
            }
        } else if shared.is_some() && listen.is_none() && !host {
            self.label(format!("{id}::shared"), "ℹ", Box2::new(bind_w - 11.0, 0.0, 10.0, ROW), pk::INFO);
        }
        if let Some(fraction) = fraction { self.mark(format!("{id}::countdown"), Box2::new(1.0, ROW - 3.0, (bind_w - 2.0) * fraction, 2.0), pk::PINK); }
        self.parent = group;
        let dropdown = Box2::new(lead + bind_w + 2.0, 1.0, 20.0, 20.0);
        if listen.is_some() {
            self.layer = Layer::Listening;
            self.button("Btn_CancelRebind", "×", dropdown, Some(Control::CancelListen), pk::PINK);
            self.layer = Layer::Main;
        } else {
            self.button(format!("Btn_SlotDropdown_{suffix}"), "▾", dropdown, available.then_some(Control::Picker(slot)), pk::TEXT);
        }
        if overridden {
            let node = self.button(format!("Btn_ResetSlot_{suffix}"), "↺", Box2::new(rect.w - 18.0, 1.0, 18.0, 20.0),
                self.state.listen.is_none().then_some(Control::ResetSlot(slot)), pk::INFO);
            self.icon(node, ic::ROTATE_CCW);
            self.tip(node, format!("Restore project default: {}", picker::label(baseline)));
        }
        self.parent = parent;
    }

    fn slot_values(&self, action: &str, index: usize, effective: InputBinding) -> (bool, InputBinding) {
        let Some(runtime) = &self.state.runtime else { return (false, effective); };
        let baseline = runtime.baseline_binding(action, index).unwrap_or(effective);
        (runtime.explicit_binding(action, index).is_some() || baseline != effective, baseline)
    }

    fn shared_with(&self, slot: Slot, binding: InputBinding) -> Option<String> {
        if binding.trigger == InputTrigger::Unbound { return None; }
        self.state.asset().maps.iter().enumerate().filter(|(index, _)| *index != slot.map).find_map(|(_, map)| {
            map.actions.iter().find(|action| action.bindings.contains(&binding)).map(|action| format!("{}/{}", map.name, action.name))
        })
    }
}
