//! Scene storage for the entity Timeline. Use arrays so archives do not depend on SIMD layout.
use me_anim::{CurveInterpMode, TimelinePlayer};
use me_base::{Quat, Vec3};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedTimelinePlayer {
    pub duration: f32,
    pub time: f32,
    pub playing: bool,
    pub looping: bool,
    pub translation_keys: Vec<(f32, [f32; 3])>,
    pub rotation_keys: Vec<(f32, [f32; 4])>,
    pub scale_keys: Vec<(f32, [f32; 3])>,
    pub curve_mode: CurveInterpMode,
}

impl From<&TimelinePlayer> for SerializedTimelinePlayer {
    fn from(v: &TimelinePlayer) -> Self {
        Self {
            duration: v.duration, time: v.time, playing: v.playing, looping: v.looping, curve_mode: v.curve_mode,
            translation_keys: v.translation_keys.iter().map(|(t, p)| (*t, p.to_array())).collect(),
            rotation_keys: v.rotation_keys.iter().map(|(t, r)| (*t, r.to_array())).collect(),
            scale_keys: v.scale_keys.iter().map(|(t, s)| (*t, s.to_array())).collect(),
        }
    }
}

impl From<&SerializedTimelinePlayer> for TimelinePlayer {
    fn from(v: &SerializedTimelinePlayer) -> Self {
        Self {
            duration: v.duration, time: v.time, playing: v.playing, looping: v.looping, curve_mode: v.curve_mode,
            translation_keys: v.translation_keys.iter().map(|&(t, p)| (t, Vec3::from_array(p))).collect(),
            rotation_keys: v.rotation_keys.iter().map(|&(t, r)| (t, Quat::from_array(r))).collect(),
            scale_keys: v.scale_keys.iter().map(|&(t, s)| (t, Vec3::from_array(s))).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SceneName, SceneOp, TransactionBatch, TransactionLog, capture_scene_document, capture_scene_subtree, restore_scene_snapshot};
    use me_anim::AnimatorController;
    use me_ecs::{LocalTransform, World};

    #[test]
    fn entity_animation_survives_ron_binary_subtree_and_delete_undo() {
        let mut world = World::new();
        let mut animator = AnimatorController::default();
        animator.controller_name = "Hero Animation".into();
        let timeline = TimelinePlayer {
            duration: 6.75, time: 1.5, playing: false, looping: true, curve_mode: CurveInterpMode::Linear,
            translation_keys: vec![(0.0, Vec3::ZERO), (3.0, Vec3::X)],
            rotation_keys: vec![(1.5, Quat::from_rotation_y(0.125))],
            scale_keys: vec![(0.5, Vec3::ONE), (1.0, Vec3::splat(2.5))],
        };
        world.spawn((SceneName("Animated".into()), LocalTransform::IDENTITY, timeline.clone(), animator.clone()));
        let scene = capture_scene_document(&mut world, "Animation");
        let ron = ron::to_string(&scene).unwrap();
        assert_eq!(ron::from_str::<crate::SceneAsset>(&ron).unwrap(), scene);
        let bytes = crate::format::encode_scene_bin(&scene).unwrap();
        let decoded = crate::format::binary::decode_scene_bin(&bytes).unwrap();
        assert_eq!(decoded, scene);
        let id = decoded.entities[0].stable_id;
        let restored = restore_scene_snapshot(&mut world, &decoded)[&id];
        let check = |world: &World, entity| {
            assert_eq!(world.get::<TimelinePlayer>(entity), Some(&timeline));
            assert_eq!(world.get::<AnimatorController>(entity), Some(&animator));
        };
        check(&world, restored);
        let subtree = capture_scene_subtree(&mut world, restored).unwrap();
        let mut log = TransactionLog::default();
        let paste = SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [1.0, 0.0, 0.0] };
        let copy = log.apply(&mut world, TransactionBatch { label: "Duplicate".into(), ops: vec![paste] }).unwrap().1[0];
        check(&world, copy);
        let remove = SceneOp::Despawn { entity_bits: copy.to_bits() };
        log.apply(&mut world, TransactionBatch { label: "Delete".into(), ops: vec![remove] }).unwrap();
        assert!(world.get::<TimelinePlayer>(copy).is_none());
        log.undo(&mut world).unwrap();
        let live = world.query::<(me_ecs::Entity, &TimelinePlayer)>().iter(&world).map(|(entity, _)| entity).collect::<Vec<_>>();
        assert_eq!(live.len(), 2);
        for entity in live { check(&world, entity); }
    }
}
