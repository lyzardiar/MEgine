//! Opt-in translation of a staggered label animation to a native Timeline clip.
use super::super::{Scene, references::local_index};
use super::convert::{blank_record, entity_id};
use me_anim::{AnimationClip2D, ClipRef, CurveInterpMode, Key2D, Track2D, TrackKind2D, WrapMode2D};
use me_asset::{AssetMeta, ImporterKind};
use me_scene::{
    AnimationDriver2D, AnimationTarget2D, RectTransform, SceneAsset, SerializedAnimationBinding2D,
    SerializedAnimationPlayer2D,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, fs, io::Write, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct TextWave {
    owner_component: usize,
    reference: String,
    rise: f32,
    half_duration_ticks: u32,
    stagger_ticks: u32,
    duration_ticks: u32,
}

impl TextWave {
    fn track(&self, index: u32) -> Result<Track2D, String> {
        let invalid = || "Text wave keys must fit inside its loop".to_owned();
        let start = self.stagger_ticks.checked_mul(index).ok_or_else(invalid)?;
        let peak = start
            .checked_add(self.half_duration_ticks)
            .ok_or_else(invalid)?;
        let end = peak
            .checked_add(self.half_duration_ticks)
            .ok_or_else(invalid)?;
        if !self.rise.is_finite() || self.half_duration_ticks == 0 || end > self.duration_ticks {
            return Err(invalid());
        }
        let mut keys = vec![Key2D {
            tick: 0,
            value: [0.0; 2],
        }];
        if start > 0 {
            keys.push(Key2D {
                tick: start,
                value: [0.0; 2],
            });
        }
        keys.push(Key2D {
            tick: peak,
            value: [0.0, self.rise],
        });
        keys.push(Key2D {
            tick: end,
            value: [0.0; 2],
        });
        // Linear sampling holds the last value through the end of the loop.
        Ok(Track2D::new(
            index + 1,
            TrackKind2D::AnchoredPosition {
                interpolation: CurveInterpMode::Linear,
                keys,
            },
        ))
    }
}

pub(super) fn attach(
    project: &Path,
    src: &Scene,
    scene: &mut SceneAsset,
    motion: &TextWave,
) -> Result<Value, String> {
    let invalid = || {
        format!(
            "Invalid text wave {}.{} in {}",
            motion.owner_component, motion.reference, src.path
        )
    };
    let owner = src
        .component(motion.owner_component)
        .filter(|owner| owner.enabled)
        .ok_or_else(invalid)?;
    let root = src.objects[owner.object_index]
        .get(&motion.reference)
        .and_then(local_index)
        .and_then(|index| src.node(index))
        .filter(|node| !node.children.is_empty())
        .ok_or_else(invalid)?;
    let ids: HashMap<_, _> = scene
        .entities
        .iter()
        .enumerate()
        .map(|(i, e)| (e.stable_id, i))
        .collect();
    let root_id = entity_id(root.object_index);
    let root_index = *ids.get(&root_id).ok_or_else(invalid)?;
    let host = &scene.entities[root_index];
    let pivot = host.rect_transform.ok_or_else(invalid)?.pivot;
    if host.animation_player_2d.is_some() || host.layout_group.is_some() {
        return Err(format!(
            "Text wave conflicts with the animation or layout on {}",
            root.name
        ));
    }

    let mut tracks = Vec::new();
    let mut bindings = Vec::new();
    let mut children = Vec::new();
    let mut glyphs = Vec::new();
    let template = blank_record();
    for (index, &source_index) in root.children.iter().enumerate() {
        let node = src
            .node(source_index)
            .filter(|n| n.parent == Some(root.object_index))
            .ok_or_else(invalid)?;
        let glyph_id = entity_id(source_index);
        let glyph_index = *ids.get(&glyph_id).ok_or_else(invalid)?;
        let glyph = &scene.entities[glyph_index];
        if glyph.parent_id != Some(root_id)
            || glyph.ui_text.is_none()
            || glyph.rect_transform.is_none()
        {
            return Err(format!(
                "Text wave child {} needs an imported UiText and RectTransform",
                node.name
            ));
        }
        // 2^49 is disjoint from source IDs and the 2^48 Spine attachment range.
        let offset_id =
            (1u64 << 49) | u64::from(u32::try_from(source_index).map_err(|_| invalid())?);
        if ids.contains_key(&offset_id) {
            return Err(format!("Duplicate text wave entity {offset_id}"));
        }
        let track = motion.track(u32::try_from(index).map_err(|_| invalid())?)?;
        bindings.push(SerializedAnimationBinding2D {
            slot: track.slot,
            target: AnimationTarget2D::Entity(offset_id),
        });
        tracks.push(track);
        let mut offset = template.clone();
        offset.stable_id = offset_id;
        offset.name = format!("{} Motion", node.name);
        offset.parent_id = Some(root_id);
        offset.sibling_index = glyph.sibling_index;
        offset.layer = glyph.layer;
        // Identical parent-local coordinates at rest preserve the authored glyph
        // rectangle, including non-centred anchors, text edits and script bindings.
        offset.rect_transform = Some(RectTransform {
            anchor_min: [0.0; 2],
            anchor_max: [1.0; 2],
            size_delta: [0.0; 2],
            pivot,
            ..Default::default()
        });
        glyphs.push(json!({"sourceNode":source_index,"entity":glyph_id,"motionEntity":offset_id}));
        children.push((glyph_index, offset));
    }
    let clip = AnimationClip2D {
        name: format!("{} Text Wave", root.name),
        ticks_per_second: 60,
        duration_ticks: motion.duration_ticks,
        wrap_mode: WrapMode2D::Loop,
        tracks,
        ..Default::default()
    };
    let content = clip.to_ron().map_err(super::error)?;
    let mut hash = blake3::Hasher::new();
    hash.update(src.path.as_bytes());
    hash.update(&root_id.to_le_bytes());
    hash.update(content.as_bytes());
    let relative = format!(
        "assets/animations/TextWave_{}.anim2d.ron",
        hash.finalize().to_hex()
    );
    let reference = save_clip(project, &content, &relative)?;

    for (glyph_index, offset) in children {
        scene.entities[glyph_index].parent_id = Some(offset.stable_id);
        scene.entities[glyph_index].sibling_index = 0;
        scene.entities.push(offset);
    }
    scene.entities[root_index].animation_player_2d = Some(SerializedAnimationPlayer2D {
        driver: AnimationDriver2D::Timeline(reference),
        bindings,
        ..Default::default()
    });
    Ok(
        json!({"type":"textWave","ownerComponent":owner.object_index,"reference":motion.reference,
        "sourceNode":root.object_index,"entity":root_id,"clip":relative,"glyphs":glyphs}),
    )
}

pub(super) fn save_clip(project: &Path, content: &str, relative: &str) -> Result<ClipRef, String> {
    let meta = AssetMeta::for_path(relative, ImporterKind::Animation2DClip);
    let path = project.join(relative);
    fs::create_dir_all(project.join("assets/animations")).map_err(super::error)?;
    fs::File::create_new(&path)
        .and_then(|mut f| f.write_all(content.as_bytes()))
        .map_err(super::error)?;
    meta.write(&path).map_err(super::error)?;
    crate::inspector_anim2d::events::invalidate_clip_cache(&path);
    Ok(ClipRef {
        guid: meta.guid,
        path: relative.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_anim::TrackValue2D;

    #[test]
    fn native_wave_holds_then_rises_and_returns_before_loop() {
        let wave = TextWave {
            owner_component: 1,
            reference: "labels".into(),
            rise: 12.0,
            half_duration_ticks: 3,
            stagger_ticks: 6,
            duration_ticks: 18,
        };
        let track = wave.track(1).unwrap();
        assert_eq!(track.slot, 2);
        for (tick, y) in [
            (0.0, 0.0),
            (6.0, 0.0),
            (7.5, 6.0),
            (9.0, 12.0),
            (12.0, 0.0),
            (18.0, 0.0),
        ] {
            assert_eq!(
                track.kind.sample_at_tick(tick),
                Some(TrackValue2D::AnchoredPosition([0.0, y]))
            );
        }
        assert!(wave.track(3).is_err());
        assert!(wave.track(u32::MAX).is_err());
    }
}
