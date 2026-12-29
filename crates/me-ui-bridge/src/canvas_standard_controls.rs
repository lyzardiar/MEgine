//! Shared value dispatch, modal state and frame-local observations.

use crate::canvas_actions::named_target;
use crate::canvas_dropdown::{CanvasDropdown, DropdownEvent, DropdownResult, OpenDropdownState};
use crate::canvas_input::CanvasRuntime;
use crate::canvas_slider::SliderValueChange;
use crate::canvas_toggle::{self, ToggleActivation, ToggleGroupDiagnostics};
use bevy_ecs::prelude::*;
use me_ecs::SceneActive;
use me_render::SpriteRenderer;
use me_scene::{BoolValueBinding, FloatValueBinding, IntValueBinding, SceneName, UiDropdown, UiImage, UiSlider, UiText, UiToggle};
use me_script::{CanvasControlValue, CanvasValueEvent};
use crate::canvas_a11y::replay::{CanvasA11yCallbackPayload, CanvasA11yCallbackTrace};
use std::collections::{HashMap, VecDeque};

#[derive(Default)]
pub(crate) struct StandardControls {
    pub dropdown: CanvasDropdown,
    pub playing: bool,
    groups: ToggleGroupDiagnostics,
    sliders: Vec<SliderValueChange>,
    counts: HashMap<(Entity, u8), u32>,
    logs: Vec<String>,
    popup_label: Option<String>,
}

pub(crate) fn interactable(world: &World, entity: Entity) -> Option<bool> {
    world.get::<UiSlider>(entity).map(|slider| slider.interactable)
        .or_else(|| world.get::<UiToggle>(entity).map(|toggle| toggle.interactable))
        .or_else(|| world.get::<UiDropdown>(entity).map(|dropdown| dropdown.interactable))
}

pub(crate) fn name(world: &World, entity: Entity) -> &str { world.get::<SceneName>(entity).map_or("", |name| &name.0) }

impl CanvasRuntime {
    pub fn open_dropdown(&self) -> Option<&OpenDropdownState> { self.standard.dropdown.opened() }

    pub fn take_standard_control_logs(&mut self) -> Vec<String> { std::mem::take(&mut self.standard.logs) }

    pub(crate) fn record_link_click(&mut self, world: &World, click: &crate::CanvasLinkClick) {
        #[cfg(feature = "devtools-probes")]
        self.standard.logs.push(crate::canvas_replay_trace::CanvasTrace::link_click_line(world, click));
        #[cfg(not(feature = "devtools-probes"))]
        let _ = (world, click);
    }

    pub(crate) fn start_standard_controls(&mut self, world: &mut World) {
        self.standard.playing = true;
        for mut slider in world.query::<&mut UiSlider>().iter_mut(world) { slider.value = slider.effective_values().effective_value; }
        for mut dropdown in world.query::<&mut UiDropdown>().iter_mut(world) { dropdown.value = dropdown.effective_value(); }
        canvas_toggle::reconcile_toggle_groups(world);
    }

    pub(crate) fn refresh_standard_controls(&mut self, world: &mut World) {
        if !self.standard.playing { return; }
        canvas_toggle::reconcile_toggle_groups(world);
        let result = self.standard.dropdown.reconcile(&self.frame, world);
        self.apply_dropdown(world, result);
        for issue in self.standard.groups.refresh(world) {
            let label = name(world, issue.toggle);
            self.standard.logs.push(format!("InvalidToggleGroup: entity={label:?} binding={} reason={:?}", issue.token, issue.reason));
        }
    }

    pub(crate) fn dispatch_pending_script_values(&mut self, world: &mut World) {
        if self.standard.playing && !self.nav.paused { self.standard.dispatch(world, []); }
    }

    pub(crate) fn reset_dropdown(&mut self, world: &World) {
        let result = self.standard.dropdown.reset();
        for event in result.events { self.standard.log_popup(world, event); }
        self.standard.sliders.clear();
    }

    pub(crate) fn stage_slider(&mut self, world: &mut World, change: SliderValueChange) {
        let Some(mut slider) = world.get_mut::<UiSlider>(change.receiver.entity) else { return; };
        slider.value = change.value;
        if let Some(existing) = self.standard.sliders.iter_mut().find(|existing| existing.receiver == change.receiver) {
            existing.value = change.value;
        } else {
            self.standard.sliders.push(change);
        }
    }

    pub(crate) fn flush_standard_values(&mut self, world: &mut World) -> bool {
        let events: Vec<_> = std::mem::take(&mut self.standard.sliders).into_iter()
            .filter(|change| (change.value - change.previous).abs() > 1e-6)
            .map(|change| CanvasValueEvent::new(change.receiver.entity, CanvasControlValue::Slider(change.value))).collect();
        for event in &events {
            if let CanvasControlValue::Slider(value) = event.value() {
                self.record_virtual_value(world, event.entity(), crate::CanvasVirtualRowControlValue::Slider(*value));
            }
        }
        self.standard.dispatch(world, events)
    }

    pub(crate) fn toggle_control(&mut self, world: &mut World, entity: Entity, activation: ToggleActivation) -> bool {
        if self.semantic_confirmed_this_tick.contains(&entity) { return false; }
        let changes = canvas_toggle::activate_toggle(world, entity, activation);
        if changes.is_empty() { return false; }
        self.record_confirmation(entity);
        for change in &changes { self.record_virtual_value(world, change.entity, crate::CanvasVirtualRowControlValue::Toggle(change.is_on)); }
        let events = changes.into_iter().map(|change| CanvasValueEvent::new(change.entity, CanvasControlValue::Toggle(change.is_on)));
        self.standard.dispatch(world, events)
    }

    pub(crate) fn open_dropdown_control(&mut self, world: &mut World, entity: Entity) -> bool {
        let result = self.standard.dropdown.open(&self.frame, world, entity);
        self.apply_dropdown(world, result)
    }

    pub(crate) fn apply_dropdown(&mut self, world: &mut World, result: DropdownResult) -> bool {
        if let Some(entity) = result.focus { self.pointer_focus(world, entity, false); }
        let changed = !result.events.is_empty();
        for event in result.events {
            if let DropdownEvent::ValueChanged { entity, value } = event {
                let option_text = world.get::<UiDropdown>(entity).and_then(|dropdown| dropdown.options.get(value as usize))
                    .map_or_else(String::new, |option| option.text.clone());
                self.record_virtual_value(world, entity, crate::CanvasVirtualRowControlValue::Dropdown { index: value, option_text: option_text.clone() });
                self.standard.dispatch(world, [CanvasValueEvent::new(entity, CanvasControlValue::Dropdown { index: value, option_text })]);
            } else {
                self.standard.log_popup(world, event);
            }
        }
        changed
    }
}

impl StandardControls {
    pub(crate) fn forget_virtual_control(&mut self, entity: Entity) {
        self.counts.retain(|(control, _), _| *control != entity);
        self.sliders.retain(|change| change.receiver.entity != entity);
    }

    pub(crate) fn slider_and_toggle_counts(&self) -> (u64, u64) {
        self.counts.iter().fold((0, 0), |(sliders, toggles), ((_, kind), count)| match kind {
            0 => (sliders + u64::from(*count), toggles),
            1 => (sliders, toggles + u64::from(*count)),
            _ => (sliders, toggles),
        })
    }

    fn log_popup(&mut self, world: &World, event: DropdownEvent) {
        let message = match event {
            DropdownEvent::Open { entity, placement, visible_items, scroll } => {
                let label = name(world, entity);
                self.popup_label = Some(label.to_owned());
                format!("Canvas popup: entity={label:?} state=Open({placement:?}) visible_items={visible_items} scroll={scroll:.1}")
            }
            DropdownEvent::Closed { entity } => {
                let saved = self.popup_label.take();
                let label = world.get::<SceneName>(entity).map_or(saved.as_deref().unwrap_or(""), |name| &name.0);
                format!("Canvas popup: entity={label:?} state=Closed visible_items=0 scroll=0.0")
            }
            DropdownEvent::ValueChanged { .. } => return,
        };
        self.logs.push(message);
    }

    fn dispatch(&mut self, world: &mut World, events: impl IntoIterator<Item = CanvasValueEvent>) -> bool {
        let mut events: VecDeque<_> = events.into_iter().collect();
        if crate::SCRIPT_CALLBACKS { events.extend(me_script::drain_canvas_value_events(world)); }
        let changed = !events.is_empty();
        while let Some(event) = events.pop_front() {
            self.log_value(world, &event);
            match event.value() {
                CanvasControlValue::Slider(value) => CanvasA11yCallbackTrace::record(world, event.entity(), || CanvasA11yCallbackPayload::SliderValueChanged { value: *value }),
                CanvasControlValue::Toggle(value) => CanvasA11yCallbackTrace::record(world, event.entity(), || CanvasA11yCallbackPayload::ToggleValueChanged { value: *value }),
                CanvasControlValue::Dropdown { .. } => {}
            }
            apply_binding(world, &event);
            if crate::SCRIPT_CALLBACKS {
                me_script::call_canvas_entity_value(world, &event);
                events.extend(me_script::drain_canvas_value_events(world));
            }
        }
        changed
    }

    fn log_value(&mut self, world: &World, event: &CanvasValueEvent) {
        let entity = name(world, event.entity());
        let (kind, message) = match event.value() {
            CanvasControlValue::Slider(value) => (0, format!("Canvas slider: entity={entity:?} value={value:?}")),
            CanvasControlValue::Toggle(is_on) => (1, format!("Canvas toggle: entity={entity:?} is_on={is_on}")),
            CanvasControlValue::Dropdown { index, option_text } => (2, format!("Canvas dropdown: entity={entity:?} value={index} text={option_text:?}")),
        };
        let count = self.counts.entry((event.entity(), kind)).or_default();
        *count = count.saturating_add(1);
        self.logs.push(format!("{message} count={count}"));
    }
}

fn set_text(world: &mut World, name: &str, text: String) {
    if let Some(target) = named_target::<UiText>(world, name) { me_scene::localization::set_literal_text(world, target, text); }
}

fn apply_binding(world: &mut World, event: &CanvasValueEvent) {
    let entity = event.entity();
    let callback = match event.value() {
        CanvasControlValue::Slider(value) => match world.get::<UiSlider>(entity).map(|slider| slider.on_value_changed.clone()).unwrap_or_default() {
            FloatValueBinding::None => None,
            FloatValueBinding::ScriptCallback { fn_name } => Some(fn_name),
            FloatValueBinding::SyncText { target_name, prefix, decimals } => {
                set_text(world, &target_name, format!("{prefix}{value:.precision$}", precision = usize::from(decimals.min(6))));
                None
            }
            FloatValueBinding::SetCanvasGroupAlpha { target_name } => {
                me_scene::apply_canvas_group_overrides(world, &target_name, Some(*value), None, None, None);
                None
            }
            FloatValueBinding::SetSpriteAlpha { target_name } => {
                let alpha = value.clamp(0.0, 1.0);
                if let Some(target) = named_target::<SpriteRenderer>(world, &target_name) { world.get_mut::<SpriteRenderer>(target).unwrap().color[3] = alpha; }
                else if let Some(target) = named_target::<UiImage>(world, &target_name) { world.get_mut::<UiImage>(target).unwrap().color[3] = alpha; }
                None
            }
        },
        CanvasControlValue::Toggle(is_on) => match world.get::<UiToggle>(entity).map(|toggle| toggle.on_value_changed.clone()).unwrap_or_default() {
            BoolValueBinding::None => None,
            BoolValueBinding::ScriptCallback { fn_name } => Some(fn_name),
            BoolValueBinding::SyncText { target_name, on_text, off_text } => {
                set_text(world, &target_name, if *is_on { on_text } else { off_text });
                None
            }
            BoolValueBinding::SetCanvasGroupInteractable { target_name, invert } => {
                me_scene::apply_canvas_group_overrides(world, &target_name, None, Some(*is_on ^ invert), None, None);
                None
            }
            BoolValueBinding::SetCanvasGroupBlocksRaycasts { target_name, invert } => {
                me_scene::apply_canvas_group_overrides(world, &target_name, None, None, Some(*is_on ^ invert), None);
                None
            }
            BoolValueBinding::SetEntityActive { target_name, invert } => {
                if let Some(target) = named_target::<SceneName>(world, &target_name) {
                    world.entity_mut(target).insert(SceneActive(*is_on ^ invert));
                    canvas_toggle::reconcile_toggle_groups(world);
                    if crate::SCRIPT_CALLBACKS { me_script::sync_canvas_value_session(world, event); }
                }
                None
            }
        },
        CanvasControlValue::Dropdown { index, option_text } => match world.get::<UiDropdown>(entity).map(|dropdown| dropdown.on_value_changed.clone()).unwrap_or_default() {
            IntValueBinding::None => None,
            IntValueBinding::ScriptCallback { fn_name } => Some(fn_name),
            IntValueBinding::SyncText { target_name, prefix, use_option_text } => {
                let value = if !use_option_text { format!("{prefix}{index}") }
                    else if *index >= 0 { format!("{prefix}{option_text}") }
                    else { format!("{prefix}{}", world.get::<UiDropdown>(entity).map_or("", |dropdown| &dropdown.placeholder_text)) };
                set_text(world, &target_name, value);
                None
            }
        },
    };
    if crate::SCRIPT_CALLBACKS && let Some(callback) = callback { let _ = me_script::call_canvas_global_value(world, event, &callback); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::ParentEntity;
    use me_scene::{RuntimeCanvasEntityBinding, SceneScriptHost, UiCanvas, UiToggleGroup};
    use me_script::{ScriptHost, ScriptSessionOptions, begin_play_session};
    use std::path::Path;

    #[test]
    fn production_host_dispatches_atomic_group_before_script_cascade() {
        let mut world = World::new();
        let canvas = world.spawn(UiCanvas::default()).id();
        let group = world.spawn((ParentEntity(canvas), UiToggleGroup::default())).id();
        let toggle = |is_on, callback: &str| UiToggle { is_on, group: RuntimeCanvasEntityBinding::bind(group),
            on_value_changed: BoolValueBinding::ScriptCallback { fn_name: callback.into() }, ..Default::default() };
        world.spawn((SceneName("Old".into()), ParentEntity(canvas), toggle(true, "oldChanged")));
        let next = world.spawn((SceneName("Next".into()), ParentEntity(canvas), toggle(false, "nextChanged"))).id();
        let slider = world.spawn((SceneName("Slider".into()), ParentEntity(canvas), UiSlider { max_value: 1.0, ..Default::default() })).id();
        let dropdown = world.spawn((SceneName("Dropdown".into()), ParentEntity(canvas), UiDropdown {
            on_value_changed: IntValueBinding::ScriptCallback { fn_name: "selected".into() }, ..Default::default()
        })).id();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        begin_play_session(&mut world, ScriptSessionOptions::editor(&root, None).with_adapter(SceneScriptHost)).unwrap();
        world.non_send_mut::<ScriptHost>().load_module(r#"
            globalThis.events = [];
            globalThis.oldChanged = (id, on) => {
                if (on || ME.getToggleOn(id) !== false || ME.getToggleOn(ME.findEntityByName('Next')) !== true) throw Error('non-atomic group');
                events.push('old');
                ME.setSliderValue(ME.findEntityByName('Slider'), 9);
                const dropdown = ME.findEntityByName('Dropdown');
                ME.setDropdownOptions(dropdown, ['One', 'Two']);
                ME.setDropdownValue(dropdown, 1.9, true);
            };
            globalThis.nextChanged = (_, on) => { if (on) events.push('next'); };
            globalThis.selected = (_, index, text) => { events.push(`${index}:${text}`); };
        "#).unwrap();
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        assert!(runtime.toggle_control(&mut world, next, ToggleActivation::PointerRelease));
        assert_eq!(world.get::<UiSlider>(slider).unwrap().value, 1.0);
        assert_eq!(world.get::<UiDropdown>(dropdown).unwrap().value, 1);
        assert_eq!(runtime.take_standard_control_logs(), [
            r#"Canvas toggle: entity="Old" is_on=false count=1"#,
            r#"Canvas toggle: entity="Next" is_on=true count=1"#,
            r#"Canvas dropdown: entity="Dropdown" value=1 text="Two" count=1"#,
        ]);
        world.non_send_mut::<ScriptHost>().load_module("if (events.join(',') !== 'old,next,1:Two') throw Error(events.join(','));").unwrap();
    }
}
