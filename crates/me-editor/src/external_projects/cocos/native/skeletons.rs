//! Opt-in native playback of default, looping Spine attachments. The original
//! component index and skeleton UUID must both resolve before creating assets.
use super::super::{
    Scene,
    preview::native_spine::{self, Attachment},
};
use super::{catalog::Catalog, convert::attachment_id, motion::save_clip};
use me_anim::{AnimationClip2D, Key2D, SpriteFrameRef, Track2D, TrackKind2D, WrapMode2D};
use me_scene::{
    AnimationDriver2D, AnimationTarget2D, SerializedAnimationBinding2D, SerializedAnimationPlayer2D,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct SkeletonClip {
    pub owner_component: usize,
    skeleton_uuid: String,
    animation: String,
    fps: u32,
}
pub(super) struct Playback {
    pub parts: Vec<Attachment>,
    pub player: SerializedAnimationPlayer2D,
}

impl SkeletonClip {
    pub(super) fn bake(
        &self,
        project: &Path,
        catalog: &Catalog,
        src: &Scene,
        remaining: &mut u64,
    ) -> Result<(Playback, Value), String> {
        let i = self.owner_component;
        let invalid = || {
            format!(
                "Expected enabled looping Spine attachment {i} / {} in {}",
                self.animation, src.path
            )
        };
        let owner = src
            .component(i)
            .filter(|c| c.enabled && c.raw_type == "sp.Skeleton")
            .ok_or_else(invalid)?;
        let raw = &src.objects[i];
        if self.animation.trim().is_empty()
            || self.animation.len() > 256
            || !(1..=60).contains(&self.fps)
            || raw["defaultAnimation"] != self.animation
            || raw["_skeletonData"]["__uuid__"] != self.skeleton_uuid
            || raw["loop"] != true
            || !raw["_customMaterial"].is_null()
            || raw["_srcBlendFactor"].as_u64().unwrap_or(2) != 2
            || raw["_dstBlendFactor"].as_u64().unwrap_or(4) != 4
        {
            return Err(invalid());
        }
        let speed = raw["_timeScale"].as_f64().unwrap_or(1.) as f32;
        if !speed.is_finite() || !(0.0..=16.0).contains(&speed) || speed == 0.0 {
            return Err(invalid());
        }
        let mut key = blake3::Hasher::new();
        key.update(src.path.as_bytes());
        key.update(&(i as u64).to_le_bytes());
        key.update(self.skeleton_uuid.as_bytes());
        let hash = key.finalize().to_hex();
        let baked = native_spine::bake_slots(
            project,
            &catalog.source,
            &catalog.assets,
            raw,
            &self.animation,
            self.fps,
            &hash,
            remaining,
        )?;
        let mut tracks = Vec::new();
        let mut bindings = Vec::new();
        for (index, part) in baked.parts.iter().enumerate() {
            let slot = index as u32 + 1;
            let sprite_guid = part.image.sprite_guid.ok_or_else(invalid)?;
            let keys = (0..baked.frames)
                .map(|tick| Key2D {
                    tick,
                    value: SpriteFrameRef {
                        sprite_guid,
                        sprite_path: part.image.sprite_path.clone(),
                        sprite_slice_id: tick + 1,
                    },
                })
                .collect();
            tracks.push(Track2D {
                slot,
                kind: TrackKind2D::ImageFrame { keys },
            });
            bindings.push(SerializedAnimationBinding2D {
                slot,
                target: AnimationTarget2D::Entity(attachment_id(i, index)?),
            });
        }
        let relative = format!("assets/animations/Spine_{}.anim2d.ron", &hash[..28]);
        let clip = AnimationClip2D {
            name: self.animation.clone(),
            ticks_per_second: self.fps,
            duration_ticks: baked.frames,
            wrap_mode: WrapMode2D::Loop,
            tracks,
            ..Default::default()
        };
        let reference = save_clip(project, &clip.to_ron().map_err(super::error)?, &relative)?;
        let player = SerializedAnimationPlayer2D {
            driver: AnimationDriver2D::Timeline(reference),
            bindings,
            speed,
            ..Default::default()
        };
        let result = json!({"type":"spineLoop","ownerComponent":i,"sourceNode":owner.node_index,"skeletonUuid":self.skeleton_uuid,
            "animation":self.animation,"frames":baked.frames,"sourceDuration":baked.duration,"fps":self.fps,
            "slotCount":baked.parts.len(),"clip":relative});
        Ok((
            Playback {
                parts: baked.parts,
                player,
            },
            result,
        ))
    }
}
