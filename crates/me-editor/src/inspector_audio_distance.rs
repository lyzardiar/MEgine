//! Distance editing shared by Inspector fields and Scene handles.

use super::{App, EditorState, Entity, Owner, Source, importer};
use me_audio::{AudioClipRef, AudioSource};
use me_scene::{SceneOp, SerializedAudioSource, TransactionBatch};

pub(in crate::state::audio) fn effective_range(source: &Source) -> (f32, f32) {
    normalized_distance(source.min, source.max)
}

pub(crate) fn normalized_distance(min: f32, max: f32) -> (f32, f32) {
    let min = min_distance(min);
    (min, max_distance(min, max))
}

fn min_distance(value: f32) -> f32 { if value.is_finite() { value.clamp(0.01, 100_000.0) } else { 1.0 } }

fn max_distance(min: f32, value: f32) -> f32 { if value.is_finite() { value.clamp(min + 0.01, 100_000.01) } else { 40.0_f32.max(min + 0.01) } }

pub(in crate::state::audio) fn valid_distance(source: &Source) -> bool { (source.min, source.max) == effective_range(source) }

pub(super) fn same_source_with_dirty_range(old: &Source, new: &Source) -> bool {
    (old.min.is_nan() || old.max.is_nan()) && old.min.to_bits() == new.min.to_bits() && old.max.to_bits() == new.max.to_bits()
        && Source { min: 0.0, max: 0.0, ..old.clone() } == Source { min: 0.0, max: 0.0, ..new.clone() }
}

/// Apply one finite edit to the authored pair. The other bound moves only as needed.
pub(crate) fn adjust_distance(source: &mut Source, edit_min: bool, value: f32) -> bool {
    if !value.is_finite() { return false; }
    (source.min, source.max) = normalized_distance(if edit_min { value } else { source.min }, if edit_min { source.max } else { value });
    true
}

/// Commit only the range so a Scene drag cannot overwrite unrelated authoring or Mixer changes.
pub(crate) fn commit_distance(state: &mut EditorState, app: &mut App, entity: Entity, source: Source) -> bool {
    if state.is_playing || state.is_paused || state.locked_entities.contains(&entity.to_bits()) || !valid_distance(&source) { return false; }
    let Some(current) = app.world.get::<AudioSource>(entity).filter(|current| current.spatial) else { return false; };
    if (current.min_distance, current.max_distance) == (source.min, source.max) { return false; }
    let Some(mut value) = authored_source(app, entity) else { return false; };
    (value.min_distance, value.max_distance) = (source.min, source.max);
    commit_source(state, app, entity, value, "Edit Audio Distance")
}

pub(crate) fn authored_source(app: &App, entity: Entity) -> Option<SerializedAudioSource> {
    let current = app.world.get::<AudioSource>(entity)?;
    let mut value = SerializedAudioSource::from(current);
    if value.clip == AudioClipRef::None && !current.clip_id.is_empty() { value.clip = AudioClipRef::BuiltIn(current.clip_id.clone()); }
    Some(value)
}

pub(super) fn paste_source(state: &mut EditorState, app: &mut App, entity: Entity) {
    if state.is_playing || state.is_paused || state.locked_entities.contains(&entity.to_bits()) { return; }
    let (Some(old), Some(value)) = (authored_source(app, entity), state.audio.copied_source.clone()) else { return; };
    if old == value { return; }
    if old.clip != value.clip || old.output_group != value.output_group || old.bus != value.bus { importer::invalidate_preview(state, app); }
    commit_source(state, app, entity, value, "Paste Audio Source");
}

pub(crate) fn sync_source_edit(state: &mut EditorState, app: &mut App, entity: Entity, old: &SerializedAudioSource) {
    if state.audio.preview_owner != Some(Owner::Source(entity)) { return; }
    let Some(value) = authored_source(app, entity) else { return; };
    if old.clip != value.clip || old.output_group != value.output_group || old.bus != value.bus {
        importer::invalidate_preview(state, app);
    } else {
        super::super::production::sync_source_preview(app, entity, state.audio.preview_spatial);
    }
}

fn commit_source(state: &mut EditorState, app: &mut App, entity: Entity, value: SerializedAudioSource, label: &str) -> bool {
    let op = SceneOp::SetAudioSource { entity_bits: entity.to_bits(), value: Some(value) };
    let committed = state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }).is_some();
    if committed && state.audio.preview_owner == Some(Owner::Source(entity)) {
        super::super::production::sync_source_preview(app, entity, state.audio.preview_spatial);
    }
    committed
}
