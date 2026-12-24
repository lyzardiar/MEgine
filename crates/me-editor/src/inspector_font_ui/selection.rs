//! Common font slots and atomic per-object edits for the inspected UiText selection.
use super::*;

pub(super) struct Shared {
    pub primary_mixed: bool,
    pub mixed: Vec<bool>,
    pub longest: usize,
}

impl Shared {
    pub(super) fn read(state: &EditorState, app: &App, current: &FontStack, project: bool) -> Self {
        let mut shared = Self { primary_mixed: false, mixed: vec![false; current.fallback.len()], longest: current.fallback.len() };
        if project || state.inspected_entities().len() < 2 { return shared; }
        for &e in state.inspected_entities() {
            let Some(text) = app.world.get::<UiText>(e) else { continue; };
            shared.primary_mixed |= match (&current.primary, &text.font) {
                (Some(a), Some(b)) => !same_font(a, b),
                (None, None) => false,
                _ => true,
            };
            shared.longest = shared.longest.max(text.fallback_fonts.len());
            shared.mixed.truncate(text.fallback_fonts.len());
            for ((mixed, a), b) in shared.mixed.iter_mut().zip(&current.fallback).zip(&text.fallback_fonts) { *mixed |= !same_font(a, b); }
        }
        shared
    }

    pub(super) fn allows(&self, place: Placement, stack: &FontStack) -> bool {
        match place {
            Placement::Primary => true,
            Placement::Rebind => !self.primary_mixed && stack.primary.is_some(),
            Placement::Add => self.longest < MAX_FALLBACKS,
            Placement::Replace(index) => index < self.mixed.len(),
        }
    }
}

pub(super) fn writable(state: &EditorState, app: &App, entity: Entity) -> bool {
    state.active_inspected_entity() == Some(entity) && !state.is_playing && !state.is_paused && state.inspected_entities().iter()
        .all(|&e| !state.locked_entities.contains(&e.to_bits()) && app.world.get::<UiText>(e).is_some())
}

pub(super) fn edit(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, change: impl Fn(&App, &mut FontStack) -> bool) {
    if !writable(state, app, entity) { return; }
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        let Some(mut stack) = bridge::text_stack(app, e) else { return; };
        if !change(app, &mut stack) { return; }
        let Some(text) = app.world.get::<UiText>(e) else { return; };
        if text.font == stack.primary && text.fallback_fonts == stack.fallback { continue; }
        let Some(edit) = bridge::text_edit(app, e, stack) else { return; };
        ops.push(crate::canvas_ops::edit_op(e, edit));
    }
    if !ops.is_empty() { state.commit_tx(app, me_scene::TransactionBatch { label: label.into(), ops }); }
}
