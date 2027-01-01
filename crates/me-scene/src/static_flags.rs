//! Unity-compatible 7-bit static object flags (`SceneStaticFlags`).

use bevy_ecs::prelude::Component;
use serde::{Deserialize, Serialize};

/// Bitfield of static baking / optimization flags synchronized with [`crate::SceneStatic`].
///
/// Kept as a separate component (and preserved in in-memory `PlayWorldSnapshot` /
/// `SceneSubtree` caches) so existing binary `.mscene.bin` `EntityRecord` wire layouts
/// remain unchanged.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SceneStaticFlags(pub u8);

impl SceneStaticFlags {
    pub const NOTHING: u8 = 0x00;
    pub const CONTRIBUTE_GI: u8 = 1 << 0;
    pub const OCCLUDER_STATIC: u8 = 1 << 1;
    pub const BATCHING_STATIC: u8 = 1 << 2;
    pub const NAVIGATION_STATIC: u8 = 1 << 3;
    pub const OCCLUDEE_STATIC: u8 = 1 << 4;
    pub const OFF_MESH_LINK_GENERATION: u8 = 1 << 5;
    pub const REFLECTION_PROBE_STATIC: u8 = 1 << 6;
    pub const EVERYTHING: u8 = 0x7F;

    pub const ALL_FLAGS: &[(u8, &str)] = &[
        (Self::CONTRIBUTE_GI, "Contribute GI"),
        (Self::OCCLUDER_STATIC, "Occluder Static"),
        (Self::BATCHING_STATIC, "Batching Static"),
        (Self::NAVIGATION_STATIC, "Navigation Static"),
        (Self::OCCLUDEE_STATIC, "Occludee Static"),
        (Self::OFF_MESH_LINK_GENERATION, "Off Mesh Link Generation"),
        (Self::REFLECTION_PROBE_STATIC, "Reflection Probe Static"),
    ];

    #[inline]
    pub const fn contains(self, flag: u8) -> bool {
        (self.0 & flag) == flag
    }

    #[inline]
    pub const fn with(self, flag: u8, enabled: bool) -> Self {
        if enabled {
            Self((self.0 | flag) & Self::EVERYTHING)
        } else {
            Self((self.0 & !flag) & Self::EVERYTHING)
        }
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        (self.0 & Self::EVERYTHING) == 0
    }

    #[inline]
    pub const fn is_all(self) -> bool {
        (self.0 & Self::EVERYTHING) == Self::EVERYTHING
    }

    #[inline]
    pub const fn from_bool(is_static: bool) -> Self {
        if is_static {
            Self(Self::EVERYTHING)
        } else {
            Self(Self::NOTHING)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CanvasComponentEdit, PlayWorldSnapshot, SceneName, SceneOp, SceneStatic,
        TransactionBatch, TransactionLog,
    };
    use bevy_ecs::prelude::World;
    use me_ecs::{LocalTransform, WorldTransform};

    fn apply_op(world: &mut World, log: &mut TransactionLog, entity: bevy_ecs::prelude::Entity, edit: CanvasComponentEdit) {
        let batch = TransactionBatch {
            label: "static flags edit".into(),
            ops: vec![SceneOp::SetCanvasComponent {
                entity_bits: entity.to_bits(),
                component: Box::new(edit),
            }],
        };
        log.apply(world, batch).expect("apply edit");
    }

    #[test]
    fn flag_bit_helpers_cover_all_seven_unity_flags() {
        assert_eq!(SceneStaticFlags::ALL_FLAGS.len(), 7);
        let mut flags = SceneStaticFlags::default();
        assert!(flags.is_empty());
        assert!(!flags.is_all());

        for &(bit, _) in SceneStaticFlags::ALL_FLAGS {
            assert!(!flags.contains(bit));
            flags = flags.with(bit, true);
            assert!(flags.contains(bit));
        }
        assert!(flags.is_all());
        assert_eq!(flags.0, SceneStaticFlags::EVERYTHING);

        flags = flags.with(SceneStaticFlags::OCCLUDER_STATIC, false);
        assert!(!flags.contains(SceneStaticFlags::OCCLUDER_STATIC));
        assert!(!flags.is_all());
        assert!(!flags.is_empty());

        assert_eq!(SceneStaticFlags::from_bool(true).0, SceneStaticFlags::EVERYTHING);
        assert_eq!(SceneStaticFlags::from_bool(false).0, SceneStaticFlags::NOTHING);
    }

    #[test]
    fn undo_redo_syncs_scene_static_and_static_flags_bidirectionally() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let entity = world
            .spawn((
                SceneName("Crate".into()),
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
            ))
            .id();

        // 1. StaticFlags(partial) -> sets SceneStatic(true)
        let partial = SceneStaticFlags(SceneStaticFlags::CONTRIBUTE_GI | SceneStaticFlags::NAVIGATION_STATIC);
        apply_op(&mut world, &mut log, entity, CanvasComponentEdit::StaticFlags(Some(partial)));
        assert_eq!(world.get::<SceneStaticFlags>(entity).copied(), Some(partial));
        assert_eq!(world.get::<SceneStatic>(entity).copied(), Some(SceneStatic(true)));

        // 2. StaticFlags(NOTHING) -> sets SceneStatic(false)
        apply_op(&mut world, &mut log, entity, CanvasComponentEdit::StaticFlags(Some(SceneStaticFlags(SceneStaticFlags::NOTHING))));
        assert_eq!(world.get::<SceneStaticFlags>(entity).copied(), Some(SceneStaticFlags(0)));
        assert_eq!(world.get::<SceneStatic>(entity).copied(), Some(SceneStatic(false)));

        // 3. Static(true) -> syncs SceneStaticFlags(EVERYTHING)
        apply_op(&mut world, &mut log, entity, CanvasComponentEdit::Static(Some(SceneStatic(true))));
        assert_eq!(world.get::<SceneStatic>(entity).copied(), Some(SceneStatic(true)));
        assert_eq!(world.get::<SceneStaticFlags>(entity).copied(), Some(SceneStaticFlags(SceneStaticFlags::EVERYTHING)));

        // 4. Static(false) -> syncs SceneStaticFlags(NOTHING)
        apply_op(&mut world, &mut log, entity, CanvasComponentEdit::Static(Some(SceneStatic(false))));
        assert_eq!(world.get::<SceneStatic>(entity).copied(), Some(SceneStatic(false)));
        assert_eq!(world.get::<SceneStaticFlags>(entity).copied(), Some(SceneStaticFlags(SceneStaticFlags::NOTHING)));

        // Undo 4 -> back to EVERYTHING / true
        log.undo(&mut world).expect("undo 4");
        assert_eq!(world.get::<SceneStatic>(entity).copied(), Some(SceneStatic(true)));
        assert_eq!(world.get::<SceneStaticFlags>(entity).copied(), Some(SceneStaticFlags(SceneStaticFlags::EVERYTHING)));

        // Undo 3 -> back to NOTHING / false
        log.undo(&mut world).expect("undo 3");
        assert_eq!(world.get::<SceneStatic>(entity).copied(), Some(SceneStatic(false)));
        assert_eq!(world.get::<SceneStaticFlags>(entity).copied(), Some(SceneStaticFlags(SceneStaticFlags::NOTHING)));

        // Undo 2 -> back to partial / true
        log.undo(&mut world).expect("undo 2");
        assert_eq!(world.get::<SceneStatic>(entity).copied(), Some(SceneStatic(true)));
        assert_eq!(world.get::<SceneStaticFlags>(entity).copied(), Some(partial));

        // Undo 1 -> back to neither component present
        log.undo(&mut world).expect("undo 1");
        assert!(world.get::<SceneStatic>(entity).is_none());
        assert!(world.get::<SceneStaticFlags>(entity).is_none());

        // Redo 1 -> partial / true
        log.redo(&mut world).expect("redo 1");
        assert_eq!(world.get::<SceneStatic>(entity).copied(), Some(SceneStatic(true)));
        assert_eq!(world.get::<SceneStaticFlags>(entity).copied(), Some(partial));
    }

    #[test]
    fn play_snapshot_and_scene_copy_preserve_static_flags() {
        let mut world = World::new();
        let flags = SceneStaticFlags(SceneStaticFlags::BATCHING_STATIC | SceneStaticFlags::REFLECTION_PROBE_STATIC);
        let entity = world
            .spawn((
                SceneName("Statue".into()),
                SceneStatic(true),
                flags,
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
            ))
            .id();

        let snap = PlayWorldSnapshot::capture(&mut world, "StaticFlagsTest");
        world.entity_mut(entity).insert(SceneStaticFlags(SceneStaticFlags::NOTHING));
        let map = snap.try_restore(&mut world).expect("restore");
        let restored = *map.values().next().expect("restored entity");
        assert_eq!(world.get::<SceneStaticFlags>(restored).copied(), Some(flags));
        assert_eq!(world.get::<SceneStatic>(restored).copied(), Some(SceneStatic(true)));

        // SceneSubtree copy preserves SceneStaticFlags too.
        let subtree = crate::capture_scene_subtree(&mut world, restored).expect("capture subtree");
        let batch = TransactionBatch {
            label: "paste".into(),
            ops: vec![SceneOp::PasteSubtree {
                subtree: Box::new(subtree),
                parent: None,
                root_offset: [1.0, 0.0, 0.0],
            }],
        };
        let mut log = TransactionLog::default();
        let (_, spawned) = log.apply(&mut world, batch).expect("paste");
        let pasted = spawned[0];
        assert_eq!(world.get::<SceneStaticFlags>(pasted).copied(), Some(flags));
    }
}
