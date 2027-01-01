//! Resolve authored Canvas references after the entity ID map is complete.

use super::EntityRecord;
use crate::{CanvasEntityBinding, RuntimeCanvasEntityBinding, ScrollRect, UiCanvas, UiDropdown, UiInputField, UiNavigation, UiProgressBar, UiSlider, UiToggle};
use bevy_ecs::prelude::*;
use std::collections::HashSet;

pub(super) struct ResolvedCanvasBindings {
    canvas: Option<(RuntimeCanvasEntityBinding, RuntimeCanvasEntityBinding)>,
    navigation: Option<UiNavigation>,
    event_trigger: Option<crate::UiEventTrigger>,
    scroll: Option<ScrollRect>,
    virtual_list: Option<crate::UiVirtualList>,
    scrollbar: Option<crate::UiScrollbar>,
    progress_bar: Option<UiProgressBar>,
    input: Option<UiInputField>,
    slider: Option<UiSlider>,
    toggle: Option<UiToggle>,
    dropdown: Option<UiDropdown>,
}

pub(super) fn resolve(record: &EntityRecord, target: impl Fn(u64) -> Option<(Entity, u64)>, missing_id: impl Fn(u64) -> u64) -> ResolvedCanvasBindings {
    let binding = |value: CanvasEntityBinding| match value.resolve_with(&target) {
        RuntimeCanvasEntityBinding::Missing(id) if matches!(value, CanvasEntityBinding::Entity(_)) => RuntimeCanvasEntityBinding::Missing(missing_id(id)),
        resolved => resolved,
    };
    ResolvedCanvasBindings {
        canvas: record.ui_canvas.map(|canvas| (binding(canvas.camera_binding), binding(canvas.first_selected))),
        navigation: record.ui_navigation.map(|nav| nav.map_bindings(binding)),
        event_trigger: record.ui_event_trigger.clone().map(|trigger| trigger.map_targets(binding)),
        virtual_list: super::virtual_list::resolve(record, binding),
        scroll: record.ui_scroll_rect.map(|scroll| scroll.map_bindings(binding)),
        scrollbar: record.ui_scrollbar.map(|mut bar| {
            bar.normalize_values();
            bar.map_bindings(binding)
        }),
        progress_bar: record.ui_progress_bar.clone().map(|bar| bar.map_bindings(binding)),
        input: record.ui_input_field.clone().map(|input| input.map_bindings(binding)),
        slider: record.ui_slider.clone().map(|slider| {
            let mut slider = slider.map_bindings(binding);
            slider.normalize_values();
            slider
        }),
        toggle: record.ui_toggle.clone().map(|toggle| toggle.map_bindings(binding)),
        dropdown: record.ui_dropdown.clone().map(|dropdown| {
            let mut dropdown = dropdown.map_bindings(binding);
            dropdown.normalize_values();
            dropdown
        }),
    }
}

impl ResolvedCanvasBindings {
    pub(super) fn insert(self, owner: &mut EntityWorldMut<'_>) {
        if let Some((camera, first)) = self.canvas {
            let mut canvas = owner.get_mut::<UiCanvas>().expect("Canvas inserted in first pass");
            canvas.camera_binding = camera;
            canvas.first_selected = first;
        }
        if let Some(navigation) = self.navigation { owner.insert(navigation); }
        if let Some(trigger) = self.event_trigger { owner.insert(trigger); }
        if let Some(scroll) = self.scroll { owner.insert(scroll); }
        if let Some(list) = self.virtual_list { owner.insert(list); }
        if let Some(scrollbar) = self.scrollbar { owner.insert(scrollbar); }
        if let Some(progress_bar) = self.progress_bar { owner.insert(progress_bar); }
        if let Some(input) = self.input { owner.insert(input); }
        if let Some(slider) = self.slider { owner.insert(slider); }
        if let Some(toggle) = self.toggle { owner.insert(toggle); }
        if let Some(dropdown) = self.dropdown { owner.insert(dropdown); }
    }

    pub(super) fn apply_changes(self, owner: &mut EntityWorldMut<'_>, before: &EntityRecord, after: &EntityRecord) {
        use super::prefab_edit::put;
        if before.ui_canvas != after.ui_canvas && let Some((camera, first)) = self.canvas {
            let mut canvas = owner.get_mut::<UiCanvas>().expect("Canvas updated before bindings");
            canvas.camera_binding = camera;
            canvas.first_selected = first;
        }
        if before.ui_navigation != after.ui_navigation { put(owner, self.navigation); }
        if before.ui_event_trigger != after.ui_event_trigger { put(owner, self.event_trigger); }
        if before.ui_scroll_rect != after.ui_scroll_rect { put(owner, self.scroll); }
        if before.ui_virtual_list != after.ui_virtual_list { put(owner, self.virtual_list); }
        if before.ui_scrollbar != after.ui_scrollbar { put(owner, self.scrollbar); }
        if before.ui_progress_bar != after.ui_progress_bar { put(owner, self.progress_bar); }
        if before.ui_input_field != after.ui_input_field { put(owner, self.input); }
        if before.ui_slider != after.ui_slider { put(owner, self.slider); }
        if before.ui_toggle != after.ui_toggle { put(owner, self.toggle); }
        if before.ui_dropdown != after.ui_dropdown { put(owner, self.dropdown); }
    }
}

/// Old editor builds stored the field value in both the field and its text target.
pub(super) fn password_text_mirrors(records: &[EntityRecord]) -> impl Iterator<Item = u64> + '_ {
    let mirrors: HashSet<_> = records.iter().filter_map(|record| {
        let input = record.ui_input_field.as_ref()?;
        if input.content_type != crate::InputContentType::Password || input.text.is_empty() {
            return None;
        }
        let CanvasEntityBinding::Entity(target) = input.text_entity else { return None };
        Some((target, input.text.as_str()))
    }).collect();
    records.iter().filter_map(move |record| {
        let text = record.ui_text.as_ref()?;
        mirrors.contains(&(record.stable_id, text.text.as_str())).then_some(record.stable_id)
    })
}

pub(super) fn has_standard_control_bindings(record: &EntityRecord) -> bool {
    record.ui_scrollbar.is_some() || record.ui_progress_bar.is_some() || record.ui_slider.is_some() || record.ui_toggle.is_some() || record.ui_dropdown.is_some()
}

pub(super) fn normalize_standard_controls(records: &mut [EntityRecord]) {
    if !records.iter().any(has_standard_control_bindings) { return; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    let binding = |binding| match binding {
        CanvasEntityBinding::Entity(id) if !ids.contains(&id) => CanvasEntityBinding::Missing(id),
        binding => binding,
    };
    for record in records {
        record.ui_scrollbar = record.ui_scrollbar.take().map(|mut bar| {
            bar.normalize_values();
            bar.map_bindings(binding)
        });
        record.ui_progress_bar = record.ui_progress_bar.take().map(|bar| bar.map_bindings(binding));
        record.ui_slider = record.ui_slider.take().map(|mut slider| {
            slider.normalize_values();
            slider.map_bindings(binding)
        });
        record.ui_toggle = record.ui_toggle.take().map(|toggle| toggle.map_bindings(binding));
        record.ui_dropdown = record.ui_dropdown.take().map(|mut dropdown| {
            dropdown.normalize_values();
            dropdown.map_bindings(binding)
        });
    }
}
