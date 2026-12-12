use me_platform::{KeyCode as Key, MouseButton, action_model::{ActionDef, ActionMapDef, BindingError}, action_rebind::DEFAULT_REBIND_TIMEOUT};
use crate::theme_ext::pk;
use super::*;

impl InputActionsPanelState {
    pub(crate) fn tick(&mut self, now_seconds: f64) {
        self.now = now_seconds;
        if self.listen.as_ref().is_some_and(|listen| self.now - listen.started >= DEFAULT_REBIND_TIMEOUT.as_secs_f64()) {
            self.cancel_listen(true);
        }
        if self.feedback.as_ref().is_some_and(|feedback| self.now >= feedback.until) { self.feedback = None; }
    }

    pub(crate) fn focus_lost(&mut self) {
        self.cancel_listen(false);
        self.held.clear();
        self.activation = None;
        self.swallowed.clear();
    }

    pub(crate) fn request_close(&mut self) {
        if self.close_confirm { return; }
        if self.reload_confirm { self.cancel_reload(); }
        self.cancel_listen(false);
        self.conflict = None;
        self.picker = None;
        self.map_menu = false;
        if self.runtime.is_none() && self.draft.dirty() {
            self.close_confirm = true;
            self.close_return_focus = self.focus.replace("Btn_CloseCancel".into());
        } else {
            self.commands.push(PanelCommand::Close);
        }
    }

    /// Route wheel steps from a hit under this panel. Lists advance in complete rows.
    pub(crate) fn scroll(&mut self, steps: i32) -> bool {
        if let Some(picker) = &mut self.picker {
            if self.conflict.is_none() {
                picker.scroll = picker.scroll.saturating_add_signed(steps as isize);
                if self.focus.as_deref().is_some_and(|id| id.starts_with("Btn_TriggerOption_")) { self.focus = Some("Inp_TriggerSearch".into()); }
            }
        } else if self.layer() == Layer::Main {
            self.reveal_row = None;
            self.list_scroll = self.list_scroll.saturating_add_signed(steps as isize);
        }
        true
    }

    pub(super) fn notify(&mut self, message: impl Into<String>, color: [f32; 4], duration: f64, slot: Option<Slot>) {
        self.feedback = Some(Feedback { message: message.into(), color, until: self.now + duration, slot });
    }

    pub(super) fn set_focus(&mut self, id: Option<String>) {
        if self.focus != id { self.select_text = false; }
        self.focus = id;
    }

    fn restore_slot(&mut self, slot: Slot) {
        self.set_focus(Some(slot.bind_id()));
        self.reveal_row = Some(slot.action);
    }

    fn prior_binding_label(&self, slot: Slot) -> String {
        self.asset().maps.get(slot.map).and_then(|map| map.actions.get(slot.action))
            .map_or_else(|| "Unbound".into(), |action| picker::label(action.bindings[slot.index]))
    }

    fn cancel_listen(&mut self, timeout: bool) -> bool {
        let Some(listen) = self.listen.take() else { return false; };
        self.restore_slot(listen.slot);
        let prior = self.prior_binding_label(listen.slot);
        let (reason, color) = if timeout { ("Listening timed out (10s)", pk::WARN) } else { ("Rebind canceled", pk::MUTED) };
        self.notify(format!("{reason} — Kept '{prior}'"), color, 1.5, Some(listen.slot));
        true
    }

    fn escape(&mut self) {
        if self.cancel_listen(false) { return; }
        if let Some(conflict) = self.conflict.take() { self.restore_slot(conflict.slot); return; }
        if let Some(picker) = self.picker.take() { self.restore_slot(picker.slot); return; }
        if self.reset_confirm { self.activate(Control::CancelReset, None); return; }
        if self.reload_confirm { self.cancel_reload(); return; }
        if self.close_confirm { self.activate(Control::CloseCancel, None); return; }
        if self.map_menu { self.map_menu = false; self.focus = Some("Btn_InputMapDropdown".into()); return; }
        self.request_close();
    }

    pub(crate) fn settings_tab(&mut self, backward: bool) -> bool {
        self.navigate_tab(backward, self.layer() != Layer::Main)
    }

    pub(crate) fn clear_settings_focus(&mut self) { self.set_focus(None); }

    fn tab(&mut self, backward: bool) { self.navigate_tab(backward, true); }

    fn navigate_tab(&mut self, backward: bool, wrap: bool) -> bool {
        let layer = self.layer();
        let mut entries: Vec<_> = self.controls.iter().filter(|entry| entry.layer == layer).collect();
        if backward { entries.reverse(); }
        let next = entries.iter().position(|entry| Some(entry.name.as_str()) == self.focus_id()).map_or(0, |i| i + 1);
        let Some(entry) = entries.get(next).or_else(|| wrap.then(|| entries.first()).flatten()) else {
            self.set_focus(None);
            return wrap;
        };
        let (name, row, control) = (entry.name.clone(), entry.row, entry.control.clone());
        self.set_focus(Some(name));
        self.reveal_row = row;
        if let (Some(picker), Control::Pick(trigger)) = (&mut self.picker, control) {
            // The picker list is virtualized; reveal the focused option on the next build.
            let index = picker::options(&picker.query).iter().position(|item| item.trigger == trigger).unwrap_or_default();
            if index < picker.scroll { picker.scroll = index; }
        }
        true
    }

    pub(super) fn activate_id(&mut self, id: &str, activation: Option<InputTrigger>) -> bool {
        let name = id.split_once("::").map_or(id, |(name, _)| name);
        let layer = self.layer();
        let Some(entry) = self.controls.iter().find(|entry| entry.name == name && entry.layer == layer) else {
            return self.listen.is_some();
        };
        let control = entry.control.clone();
        self.set_focus(Some(name.into()));
        self.activate(control, activation);
        true
    }

    fn activate(&mut self, control: Control, activation: Option<InputTrigger>) {
        match control {
            Control::Bind(slot) if self.can_bind() => {
                self.listen = Some(Listen { slot, started: self.now, solo: None });
                self.activation = activation;
                self.feedback = None;
                self.restore_slot(slot);
                self.commands.push(PanelCommand::CaptureStarted);
            }
            Control::Picker(slot) if self.can_bind() => {
                self.picker = Some(Picker { slot, query: String::new(), modifiers: ModifierMask::NONE, scroll: 0 });
                self.focus = Some("Inp_TriggerSearch".into());
            }
            Control::Modifier(index) => {
                if let Some(picker) = &mut self.picker {
                    let bit = match index { 0 => &mut picker.modifiers.ctrl, 1 => &mut picker.modifiers.shift, _ => &mut picker.modifiers.alt };
                    *bit = !*bit;
                }
            }
            Control::Pick(trigger) => {
                if let Some(picker) = &self.picker {
                    self.bind(picker.slot, InputBinding { trigger, modifiers: picker.modifiers }.normalized(), ConflictPolicy::Reject);
                }
            }
            Control::CancelListen => { self.cancel_listen(false); }
            Control::Conflict(policy) => {
                if let Some(conflict) = self.conflict.take() {
                    if let Some(policy) = policy { self.bind(conflict.slot, conflict.binding, policy); }
                    else { self.restore_slot(conflict.slot); }
                }
            }
            Control::MapMenu => { self.map_menu = !self.map_menu; self.focus = Some(format!("MapRow_{}", self.map)); }
            Control::Map(map) => {
                self.map = map;
                self.map_menu = false;
                self.list_scroll = 0;
                self.reveal_row = None;
                self.focus = Some(if self.controls.iter().any(|entry| matches!(entry.control, Control::MapMenu)) { "Btn_InputMapDropdown".into() } else { format!("MapRow_{map}") });
            }
            Control::Copy(map, action) => {
                if let Some(id) = (Slot { map, action, index: 0 }).action_id(self.asset()) {
                    self.notify(format!("Copied '{id}'"), pk::INFO, 2.5, None);
                    self.commands.push(PanelCommand::Copy(id));
                }
            }
            Control::ResetSlot(slot) => {
                if let Some(action) = slot.action_id(self.asset()) {
                    self.runtime_command(RuntimeCommand::ResetSlot { action, slot: slot.index });
                    self.restore_slot(slot);
                }
            }
            Control::ResetAction(map, action) => {
                let slot = Slot { map, action, index: 0 };
                if let Some(id) = slot.action_id(self.asset()) {
                    self.runtime_command(RuntimeCommand::ResetAction(id));
                    self.restore_slot(slot);
                }
            }
            Control::ResetMap(map) => {
                if let Some(map) = self.asset().maps.get(map) {
                    self.runtime_command(RuntimeCommand::ResetMap(map.name.clone()));
                    self.runtime_command(RuntimeCommand::Save);
                    self.focus = Some("Btn_ResetAllDefaults".into());
                }
            }
            Control::ResetAll => { self.reset_confirm = true; self.focus = Some("Btn_ConfirmReset".into()); }
            Control::ConfirmReset => {
                self.runtime_command(RuntimeCommand::ResetAll);
                self.runtime_command(RuntimeCommand::Save);
                self.activate(Control::CancelReset, None);
            }
            Control::CancelReset => { self.reset_confirm = false; self.focus = Some("Btn_ResetAllDefaults".into()); }
            Control::CloseCancel => { self.close_confirm = false; self.focus = self.close_return_focus.take(); }
            Control::CloseDiscard if !self.sandbox && self.runtime.is_none() => {
                self.draft.revert();
                self.edit_text = None;
                self.close_confirm = false;
                self.commands.push(PanelCommand::Close);
            }
            Control::Save if self.runtime.is_some() => self.runtime_command(RuntimeCommand::Save),
            Control::Create if self.runtime.is_none() && !self.sandbox && self.draft.legacy => self.save(false),
            Control::Reload if self.runtime.is_none() && !self.sandbox => {
                if self.draft.dirty() {
                    self.reload_confirm = true;
                    self.set_focus(Some("Btn_CancelInputReload".into()));
                } else {
                    self.reload();
                }
            }
            Control::ConfirmReload if self.reload_confirm => self.reload(),
            Control::CancelReload => self.cancel_reload(),
            control if self.authoring() => self.author_control(control),
            _ => {}
        }
    }

    fn author_control(&mut self, control: Control) {
        match control {
            Control::Save => self.save(false),
            Control::CloseSave => self.save(true),
            Control::Undo | Control::Redo | Control::Revert => {
                match control {
                    Control::Undo => self.draft.undo(),
                    Control::Redo => self.draft.redo(),
                    _ => self.draft.revert(),
                }
                self.edit_text = None;
                self.clamp_map();
                self.controls.clear();
            }
            Control::AddMap => {
                let name = unique("Map", |name| self.draft.asset.maps.iter().any(|map| map.name == name));
                self.map = self.draft.asset.maps.len();
                self.draft.edit(|asset| asset.maps.push(ActionMapDef { name, default_enabled: true, actions: Vec::new() }));
                self.focus = Some(format!("Inp_MapName_{}", self.map));
                self.list_scroll = 0;
            }
            Control::DeleteMap(map) => {
                self.draft.edit(|asset| { asset.maps.remove(map); });
                self.clamp_map();
                self.list_scroll = 0;
                self.clear_name_edit();
                self.controls.clear();
                self.focus = Some("Btn_InputAddMap".into());
            }
            Control::ToggleMap(map) => self.draft.edit(|asset| asset.maps[map].default_enabled ^= true),
            Control::AddAction(map) => {
                let actions = &self.draft.asset.maps[map].actions;
                let name = unique("Action", |name| actions.iter().any(|action| action.name == name));
                let row = actions.len();
                self.draft.edit(|asset| asset.maps[map].actions.push(ActionDef { name, bindings: [InputBinding::UNBOUND; 2] }));
                self.focus = Some(format!("Inp_ActionName_{map}_{row}"));
                self.reveal_row = Some(row);
            }
            Control::DeleteAction(map, action) => {
                self.draft.edit(|asset| { asset.maps[map].actions.remove(action); });
                self.clear_name_edit();
                self.controls.clear();
                self.focus = Some(format!("Btn_InputAddAction_{map}"));
            }
            Control::ActionName(..) | Control::MapName(..) | Control::Search => {}
            _ => {}
        }
    }

    fn clear_name_edit(&mut self) { self.edit_text = None; self.draft.name_error = None; }

    pub(crate) fn save_authoring_draft(&mut self) -> Result<(), String> {
        let result = self.draft.save();
        match &result {
            Ok(()) => self.disk_error = None,
            Err(error) if self.draft.name_error.is_some() => self.notify(error.clone(), pk::ERR, 2.5, None),
            Err(error) => {
                self.feedback = None;
                self.disk_error = Some(error.clone());
            }
        }
        result
    }

    fn save(&mut self, close: bool) {
        if self.save_authoring_draft().is_err() { return; }
        if close {
            self.close_confirm = false;
            self.commands.push(PanelCommand::Close);
        } else {
            self.notify("Saved InputActions.ron", pk::OK, 2.5, None);
        }
    }

    fn cancel_reload(&mut self) {
        self.reload_confirm = false;
        self.set_focus(Some("Btn_InputReload".into()));
    }

    fn reload(&mut self) {
        self.cancel_reload();
        match self.draft.reload() {
            Ok(()) => {
                self.disk_error = None;
                self.edit_text = None;
                self.list_scroll = 0;
                self.reveal_row = None;
                self.clamp_map();
                self.controls.clear();
                let message = if self.draft.legacy { "InputActions.ron is missing. Showing built-in defaults." }
                    else { "Reloaded InputActions.ron" };
                self.notify(message, pk::OK, 2.5, None);
            }
            Err(error) => {
                self.feedback = None;
                self.disk_error = Some(format!("Reload failed. {error}"));
            }
        }
    }

    fn runtime_command(&mut self, command: RuntimeCommand) {
        let Some(runtime) = &mut self.runtime else { return; };
        let before = runtime.effective().clone();
        let result = match &command {
            RuntimeCommand::Bind { action, slot, binding, policy } => runtime.bind_action(action, *slot, *binding, *policy),
            RuntimeCommand::ResetSlot { action, slot } => runtime.reset_binding_slot(action, *slot),
            RuntimeCommand::ResetAction(action) => runtime.reset_action_bindings(action),
            RuntimeCommand::ResetMap(map) => runtime.reset_all_bindings(Some(map)),
            RuntimeCommand::ResetAll => runtime.reset_all_bindings(None),
            RuntimeCommand::Save => Ok(()),
        };
        match result {
            Ok(()) => {
                let feedback = match &command {
                    RuntimeCommand::ResetSlot { action, slot } => {
                        let restored = runtime.effective_binding(action, *slot).unwrap_or(InputBinding::UNBOUND);
                        let others = changed_slots(&before, runtime.effective(), action, *slot);
                        Some(format!("Restored '{action}' to {}{others}", picker::label(restored)))
                    }
                    RuntimeCommand::ResetAction(action) => Some(format!("Restored '{action}' to project defaults")),
                    RuntimeCommand::ResetMap(map) => Some(format!("Restored '{map}' to project defaults")),
                    RuntimeCommand::ResetAll => Some("Restored all controls to project defaults".into()),
                    _ => None,
                };
                if let Some(message) = feedback { self.notify(message, pk::INFO, 2.5, None); }
                self.commands.push(PanelCommand::Runtime(command));
            }
            Err(err) => self.report_runtime_error(err.to_string()),
        }
    }

    fn bind(&mut self, slot: Slot, binding: InputBinding, policy: ConflictPolicy) {
        self.listen = None;
        self.activation = None;
        if !self.can_bind() { return; }
        let Some(id) = slot.action_id(self.asset()) else { return; };
        let result = if let Some(runtime) = &self.runtime {
            runtime.clone().bind_action(&id, slot.index, binding, policy)
        } else {
            self.draft.bind(slot, binding, policy)
        };
        match result {
            Ok(()) => {
                if self.runtime.is_some() { self.runtime_command(RuntimeCommand::Bind { action: id, slot: slot.index, binding, policy }); }
                self.picker = None;
                self.restore_slot(slot);
                self.notify(format!("Bound {}", picker::label(binding)), pk::OK, 0.3, Some(slot));
            }
            Err(BindingError::SameMapExactConflict { conflicting_action, conflicting_slot }) => {
                self.conflict = Some(Conflict { slot, binding, action: conflicting_action, index: conflicting_slot });
                self.focus = Some("Btn_ConflictSwap".into());
                self.reveal_row = Some(slot.action);
            }
            Err(err) => { self.restore_slot(slot); self.report_runtime_error(err.to_string()); }
        }
    }

    /// Handles committed text from the host (including IME commits).
    pub(crate) fn text_input(&mut self, text: &str) -> bool { self.edit_text_input(text, false) }

    fn edit_text_input(&mut self, text: &str, backspace: bool) -> bool {
        let Some(id) = self.focus.clone() else { return false; };
        let Some(control) = self.controls.iter().find(|entry| entry.name == id && entry.layer == self.layer()).map(|entry| entry.control.clone()) else { return false; };
        if matches!(control, Control::Search) {
            if let Some(picker) = &mut self.picker {
                if std::mem::take(&mut self.select_text) { picker.query.clear(); }
                if backspace { picker.query.pop(); } else { picker.query.extend(text.chars().filter(|ch| !ch.is_control())); }
                picker.scroll = 0;
            }
            return true;
        }
        if !self.authoring() { return false; }
        let current = match control {
            Control::ActionName(m, a) => &self.draft.asset.maps[m].actions[a].name,
            Control::MapName(m) => &self.draft.asset.maps[m].name,
            _ => return false,
        };
        let mut value = self.edit_text.as_ref().filter(|(name, _)| *name == id).map_or_else(|| current.clone(), |(_, value)| value.clone());
        if std::mem::take(&mut self.select_text) { value.clear(); }
        if backspace { value.pop(); } else { value.extend(text.chars().filter(|ch| !ch.is_control())); }
        self.draft.rename(&control, &value);
        self.edit_text = Some((id, value));
        true
    }

    pub(super) fn physical(&mut self, edge: InputEdge, repeat: bool, mods: ModifierMask) -> bool {
        let (trigger, pressed) = match edge {
            InputEdge::Key { key, pressed } => (InputTrigger::Key(key), pressed),
            InputEdge::Mouse { button, pressed } => (InputTrigger::Mouse(button), pressed),
        };
        let fresh = if pressed { self.held.insert(trigger) && !repeat } else { self.held.remove(&trigger); false };
        if self.activation == Some(trigger) {
            if !pressed { self.activation = None; self.swallowed.remove(&trigger); }
            return true;
        }
        // The cancel button may be routed from its pointer hit before physical capture.
        if self.listen.is_some() {
            if pressed { self.swallowed.insert(trigger); } else { self.swallowed.remove(&trigger); }
            self.capture(trigger, pressed, fresh, mods);
            return true;
        }
        if self.swallowed.contains(&trigger) {
            if !pressed { self.swallowed.remove(&trigger); }
            return true;
        }
        let InputTrigger::Key(key) = trigger else { return self.layer() != Layer::Main && self.layer() != Layer::Maps && trigger != InputTrigger::Mouse(MouseButton::Left); };
        if !fresh { return false; }
        let focused = self.controls.iter().find(|entry| Some(entry.name.as_str()) == self.focus.as_deref() && entry.layer == self.layer()).map(|entry| entry.control.clone());
        let text_focused = matches!(focused, Some(Control::Search | Control::MapName(_) | Control::ActionName(..)));
        let consumed = match key {
            Key::Escape if mods == ModifierMask::NONE => { self.escape(); true }
            Key::Tab if !mods.ctrl && !mods.alt => { self.tab(mods.shift); true }
            Key::Z | Key::Y | Key::S if mods.ctrl && !mods.alt => {
                if self.layer() == Layer::Main && (self.authoring() || key == Key::S && self.runtime.is_some()) {
                    self.activate(match key { Key::Z => Control::Undo, Key::Y => Control::Redo, _ => Control::Save }, None);
                }
                true
            }
            Key::Backspace if self.edit_text_input("", true) => true,
            Key::A if mods.ctrl && !mods.alt && text_focused => { self.select_text = true; true }
            Key::Delete if self.select_text && text_focused => self.edit_text_input("", false),
            Key::Delete | Key::Backspace if matches!(focused, Some(Control::Bind(_))) => {
                if let Some(Control::Bind(slot)) = focused { self.bind(slot, InputBinding::UNBOUND, ConflictPolicy::Reject); }
                true
            }
            Key::Enter | Key::NumpadEnter | Key::Space if mods == ModifierMask::NONE => {
                if let Some(control) = focused.filter(|control| !matches!(control, Control::Search | Control::MapName(_) | Control::ActionName(..))) {
                    self.activate(control, Some(trigger));
                    true
                } else { text_focused }
            }
            _ => text_focused,
        };
        if consumed { self.swallowed.insert(trigger); }
        consumed
    }

    fn capture(&mut self, trigger: InputTrigger, pressed: bool, fresh: bool, mods: ModifierMask) {
        let Some(listen) = &mut self.listen else { return; };
        let slot = listen.slot;
        if !pressed {
            if listen.solo == Some(trigger) { self.bind(slot, InputBinding::new(trigger), ConflictPolicy::Reject); }
            return;
        }
        if !fresh { return; }
        listen.solo = None;
        if !trigger.is_supported() {
            self.notify("System / unknown key is not supported — Press another key", pk::WARN, 1.5, Some(slot));
        } else if trigger == InputTrigger::Key(Key::Escape) && mods == ModifierMask::NONE {
            self.cancel_listen(false);
        } else if trigger.is_modifier() {
            if self.held.len() == 1 && mods.without_trigger(trigger) == ModifierMask::NONE { listen.solo = Some(trigger); }
        } else {
            self.bind(slot, InputBinding { trigger, modifiers: mods }.normalized(), ConflictPolicy::Reject);
        }
    }
}

fn unique(stem: &str, exists: impl Fn(&str) -> bool) -> String {
    (1..).map(|index| format!("{stem}{index}")).find(|name| !exists(name)).expect("unbounded name sequence")
}

fn changed_slots(before: &InputActionAsset, after: &InputActionAsset, target: &str, slot: usize) -> String {
    let mut changed = Vec::new();
    for map in &after.maps {
        for action in &map.actions {
            let id = format!("{}/{}", map.name, action.name);
            if let Some(previous) = before.action(&id) {
                for (index, binding) in action.bindings.iter().enumerate() {
                    if (id != target || index != slot) && *binding != previous.bindings[index] {
                        changed.push(format!("'{id}' back to {}", picker::label(*binding)));
                    }
                }
            }
        }
    }
    if changed.is_empty() { String::new() } else { format!(" (also reset {})", changed.join(", ")) }
}
