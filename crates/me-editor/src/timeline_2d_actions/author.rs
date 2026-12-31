//! Record explicit edits from the existing Sprite and Canvas inspectors.
use super::*;
use me_anim::anim2d::{SpriteFrameRef, Track2D};
use me_scene::{RectTransform, UiImage, UiText};
use me_render::SpriteRenderer;

pub(crate) fn linear(channel: f32) -> f32 {
    let channel = channel.clamp(0.0, 1.0);
    if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
}

pub(crate) fn display(channel: f32) -> f32 {
    if channel <= 0.0031308 { channel * 12.92 } else { 1.055 * channel.powf(1.0 / 2.4) - 0.055 }
}

pub(crate) fn author_value(world: &World, entity: Entity, property: TrackProperty2D) -> Option<TrackValue2D> {
    use TrackProperty2D::*;
    let frame = |guid: Option<AssetGuid>, path: &str, slice| Some(TrackValue2D::SpriteFrame(SpriteFrameRef { sprite_guid: guid?, sprite_path: path.to_owned(), sprite_slice_id: slice }));
    let rgb = |[r, g, b, _]: [f32; 4]| Some(TrackValue2D::Rgb([r, g, b].map(linear)));
    match property {
        SpriteFrame => { let s = world.get::<SpriteRenderer>(entity)?; frame(s.sprite_guid, &s.sprite_path, s.sprite_slice_id) }
        ImageFrame => { let s = world.get::<UiImage>(entity)?; frame(s.sprite_guid, &s.sprite_path, s.sprite_slice_id) }
        SpriteRgb => rgb(world.get::<SpriteRenderer>(entity)?.color),
        ImageRgb => rgb(world.get::<UiImage>(entity)?.color),
        TextRgb => rgb(world.get::<UiText>(entity)?.color),
        SpriteOpacity => Some(TrackValue2D::Opacity(world.get::<SpriteRenderer>(entity)?.color[3])),
        ImageFillAmount => Some(TrackValue2D::ImageFillAmount(world.get::<UiImage>(entity)?.fill.amount)),
        ImageOpacity => Some(TrackValue2D::Opacity(world.get::<UiImage>(entity)?.color[3])),
        TextOpacity => Some(TrackValue2D::Opacity(world.get::<UiText>(entity)?.color[3])),
        BonePose2D(id) => {
            let rig = me_render::sprite_skin::resolved_sprite_rig_2d(world, entity)?;
            Some(TrackValue2D::BonePose2D(rig.asset().skeleton.joints[rig.joint_index(id)?].bind_pose))
        }
        LocalTranslation => Some(TrackValue2D::LocalTranslation(world.get::<me_ecs::LocalTransform>(entity)?.translation)),
        AnchoredPosition => Some(TrackValue2D::AnchoredPosition(world.get::<RectTransform>(entity)?.anchored_position)),
        Generic(prop) => generic_props::author_value(world, entity, prop),
    }
}

pub(crate) fn component(property: TrackProperty2D) -> &'static str {
    use TrackProperty2D::*;
    match property {
        SpriteFrame | SpriteRgb | SpriteOpacity => "SpriteRenderer",
        ImageFrame | ImageRgb | ImageOpacity | ImageFillAmount => "UiImage",
        TextRgb | TextOpacity => "UiText",
        AnchoredPosition => "RectTransform",
        LocalTranslation => "LocalTransform",
        BonePose2D(_) => "SpriteSkin2D",
        Generic(prop) => prop.component_name(),
    }
}

pub(super) fn add_missing_component(state: &mut EditorState, app: &mut App, index: usize) {
    let Some(track) = clip(state).and_then(|c| c.tracks.get(index)) else { return };
    let property = track.kind.property();
    let Some(target) = state.anim2d.owner.and_then(|e| slot_target(&app.world, e, track.slot)) else { return };
    generic_props::add_missing_component(state, app, target, property);
}

pub(crate) fn recording_slot(state: &EditorState, world: &World, entity: Entity) -> Option<(PreviewSession2D, u32)> {
    if state.is_playing || !state.anim2d.auto_key { return None; }
    let preview = state.anim2d.preview?;
    let player = world.get::<AnimationPlayer2D>(preview.owner)?;
    let slot = if entity == preview.owner { 0 } else {
        *player.bindings().iter().find(|(_, target)| target.target(world) == Some(entity))?.0
    };
    Some((preview, slot))
}

pub(crate) fn record_value(clip: &mut AnimationClip2D, slot: u32, tick: u32, property: TrackProperty2D, value: TrackValue2D) {
    let index = clip.tracks.iter().position(|track| track.slot == slot && track.kind.property() == property).unwrap_or_else(|| {
        clip.tracks.push(Track2D::new(slot, property.empty_kind()));
        clip.tracks.len() - 1
    });
    clip.tracks[index].kind.upsert_key(tick.min(clip.duration_ticks), value);
}

pub(crate) fn auto_record(state: &mut EditorState, world: &World, entity: Entity, values: impl IntoIterator<Item = (TrackProperty2D, TrackValue2D)>) -> bool {
    let Some((preview, slot)) = recording_slot(state, world, entity) else { return false };
    let values: Vec<_> = values.into_iter().filter(|(kind, _)| *kind != TrackProperty2D::AnchoredPosition
        || (world.get::<me_scene::UiCanvas>(entity).is_none() && crate::canvas_ops::canvas_ancestor(world, entity).is_some())).collect();
    if values.is_empty() { return false; }
    let Some(doc) = state.anim2d.documents.get_mut(&preview.guid) else { return false };
    let edit = |clip: &mut AnimationClip2D| {
        for (property, value) in values {
            record_value(clip, slot, preview.tick, property, value);
        }
    };
    if state.anim2d.key_edit_drag.as_ref().is_some_and(|(guid, _)| *guid == preview.guid) { edit(&mut doc.value); }
    else { doc.edit(edit); }
    true
}

pub(crate) fn record_color(state: &mut EditorState, world: &World, entity: Entity, target: crate::canvas_color::CanvasColor, rgba: [f32; 4]) -> bool {
    let Some((rgb, opacity)) = color_properties(target) else { return false };
    let [r, g, b, a] = rgba;
    auto_record(state, world, entity, [(rgb, TrackValue2D::Rgb([r, g, b].map(linear))), (opacity, TrackValue2D::Opacity(a.clamp(0.0, 1.0)))])
}

pub(crate) fn driven(state: &EditorState, world: &World, entity: Entity, properties: &[TrackProperty2D]) -> bool {
    let Some(preview) = state.anim2d.preview else { return false };
    state.anim2d.documents.get(&preview.guid).is_some_and(|doc| doc.value.tracks.iter().any(|track| {
        properties.contains(&track.kind.property()) && slot_target(world, preview.owner, track.slot) == Some(entity)
            && !track.kind.key_ticks().is_empty()
    }))
}


fn color_properties(target: crate::canvas_color::CanvasColor) -> Option<(TrackProperty2D, TrackProperty2D)> {
    use crate::canvas_color::CanvasColor;
    use TrackProperty2D::*;
    match target {
        CanvasColor::Sprite => Some((SpriteRgb, SpriteOpacity)),
        CanvasColor::Image => Some((ImageRgb, ImageOpacity)),
        CanvasColor::Text => Some((TextRgb, TextOpacity)),
        _ => None,
    }
}

pub(crate) fn recorded_color(state: &EditorState, world: &World, entity: Entity, target: crate::canvas_color::CanvasColor) -> [f32; 4] {
    let mut baseline = target.get(world, entity);
    if !state.anim2d.auto_key { return baseline; }
    let Some((rgb, opacity)) = color_properties(target) else { return baseline };
    let Some(preview) = state.anim2d.preview else { return baseline };
    let Some(doc) = state.anim2d.documents.get(&preview.guid) else { return baseline };
    for track in &doc.value.tracks {
        let property = track.kind.property();
        if (property == rgb || property == opacity) && slot_target(world, preview.owner, track.slot) == Some(entity) {
            match track.sample_value_at_tick(f64::from(preview.tick), doc.value.ticks_per_second) {
                Some(TrackValue2D::Rgb(value)) => baseline[..3].copy_from_slice(&value.map(display)),
                Some(TrackValue2D::Opacity(value)) => baseline[3] = value,
                _ => {}
            }
        }
    }
    baseline
}

pub(crate) fn key_color(state: &EditorState) -> Option<[f32; 4]> {
    let (index, tick) = state.anim2d.selected_key()?;
    let active_clip = clip(state)?;
    let track = active_clip.tracks.get(index)?;
    match track.sample_value_at_tick(f64::from(tick), active_clip.ticks_per_second)? {
        TrackValue2D::Rgb([r, g, b]) => Some([display(r), display(g), display(b), 1.0]),
        TrackValue2D::Vec3([r, g, b]) if matches!(track.kind.property(), TrackProperty2D::Generic(p) if p.is_color()) => {
            Some([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), 1.0])
        }
        _ => None,
    }
}

pub(crate) fn set_key_color(state: &mut EditorState, [r, g, b, _]: [f32; 4]) {
    if let Some((index, tick)) = state.anim2d.selected_key() {
        let generic = clip(state).and_then(|c| c.tracks.get(index)).and_then(|t| match t.kind.property() {
            TrackProperty2D::Generic(p) if p.is_color() => Some(p),
            _ => None,
        });
        let value = match generic {
            Some(prop) => TrackValue2D::Vec3([r, g, b].map(|v| prop.clamp_scalar(v))),
            None => TrackValue2D::Rgb([r, g, b].map(linear)),
        };
        state.anim2d.write_key(index, tick, value);
    }
}

pub(crate) fn begin_color_drag(state: &mut EditorState) {
    use crate::state::ColorTarget;
    if !matches!(state.color_target, Some(ColorTarget::Timeline2dRgb)) && !(state.anim2d.auto_key && matches!(state.color_target, Some(ColorTarget::Canvas(_)))) { return; }
    state.anim2d.begin_key_edit_drag();
}

impl Timeline2D {
    pub(crate) fn begin_key_edit_drag(&mut self) {
        self.key_edit_drag = self.active.as_ref().and_then(|r| self.documents.get(&r.guid).map(|doc| (r.guid, doc.value.clone())));
    }
}

pub(crate) fn finish_color_drag(state: &mut EditorState) { state.anim2d.finish_key_edit_drag(true); }

impl Timeline2D {
    pub(crate) fn finish_key_edit_drag(&mut self, accept: bool) {
        if let Some((guid, before)) = self.key_edit_drag.take() && let Some(doc) = self.documents.get_mut(&guid) && before != doc.value {
            if accept { doc.checkpoint(before); } else { doc.value = before; }
        }
    }
}
