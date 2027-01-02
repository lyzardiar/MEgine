//! Prefab field keys and atomic edits for ParticleSystem2D author fields.

use crate::PrefabAsset;
use crate::transaction::{NOOP_TRANSACTION_ID, ParticleEdit, SceneOp, TransactionBatch, TransactionLog, TxError};
use bevy_ecs::prelude::{Entity, World};
use me_base::AssetGuid;
use me_vfx::{ParticleSystem2D, ParticleValidationError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PrefabParticleField {
    #[serde(rename = "particle_system_2d.sprite")]
    Sprite,
    #[serde(rename = "particle_system_2d.flipbook")]
    Flipbook,
    #[serde(rename = "particle_system_2d.noise")]
    Noise,
    #[serde(rename = "particle_system_2d.prewarm")]
    Prewarm,
    #[serde(rename = "particle_system_2d.trails")]
    Trails,
    #[serde(rename = "particle_system_2d.limit_velocity")]
    LimitVelocity,
    #[serde(rename = "particle_system_2d.collision")]
    Collision,
}

impl PrefabParticleField {
    pub const ALL: [Self; 7] = [Self::Sprite, Self::Flipbook, Self::Noise, Self::Prewarm, Self::Trails, Self::LimitVelocity, Self::Collision];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Sprite => "particle_system_2d.sprite",
            Self::Flipbook => "particle_system_2d.flipbook",
            Self::Noise => "particle_system_2d.noise",
            Self::Prewarm => "particle_system_2d.prewarm",
            Self::Trails => "particle_system_2d.trails",
            Self::LimitVelocity => "particle_system_2d.limit_velocity",
            Self::Collision => "particle_system_2d.collision",
        }
    }

    pub fn canon_eq(self, a: &ParticleSystem2D, b: &ParticleSystem2D) -> bool {
        match self {
            Self::Sprite => sprite_eq((a.sprite_guid, &a.sprite_path, a.sprite_slice_id), (b.sprite_guid, &b.sprite_path, b.sprite_slice_id)),
            Self::Noise => a.noise == b.noise,
            Self::Prewarm => a.prewarm == b.prewarm,
            Self::Trails => a.trails == b.trails,
            Self::LimitVelocity => a.limit_velocity == b.limit_velocity,
            Self::Collision => a.collision == b.collision,
            Self::Flipbook => {
                let (a, b) = (&a.flipbook, &b.flipbook);
                a.enabled == b.enabled && a.mode == b.mode && a.start_phase == b.start_phase && a.wrap == b.wrap
                    && a.frames.len() == b.frames.len() && a.frames.iter().zip(&b.frames).all(|(a, b)| {
                        sprite_eq((a.sprite_guid, &a.sprite_path, a.sprite_slice_id), (b.sprite_guid, &b.sprite_path, b.sprite_slice_id))
                    })
            }
        }
    }

    fn copy(self, from: &ParticleSystem2D, to: &mut ParticleSystem2D) {
        match self {
            Self::Sprite => {
                to.sprite_guid = from.sprite_guid;
                to.sprite_path.clone_from(&from.sprite_path);
                to.sprite_slice_id = from.sprite_slice_id;
            }
            Self::Flipbook => to.flipbook.clone_from(&from.flipbook),
            Self::Noise => to.noise = from.noise,
            Self::Prewarm => to.prewarm = from.prewarm,
            Self::Trails => to.trails.clone_from(&from.trails),
            Self::LimitVelocity => to.limit_velocity = from.limit_velocity,
            Self::Collision => to.collision = from.collision,
        }
    }
}

fn sprite_eq(a: (Option<AssetGuid>, &str, u32), b: (Option<AssetGuid>, &str, u32)) -> bool {
    if a.2 != b.2 { return false; }
    match (a.0, b.0) {
        (Some(a), Some(b)) => a == b,
        _ if a.1.is_empty() || b.1.is_empty() => a.0 == b.0 && a.1 == b.1,
        _ => path_parts(a.1).eq(path_parts(b.1)),
    }
}

fn path_parts(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter(|part| !part.is_empty() && *part != ".")
}

#[derive(Debug, thiserror::Error)]
pub enum PrefabParticleOverrideError {
    #[error("Prefab source entity {0} has no ParticleSystem2D")]
    MissingSourceParticle(u64),
    #[error(transparent)]
    InvalidParticle(#[from] ParticleValidationError),
    #[error(transparent)]
    Transaction(#[from] TxError),
}

impl PrefabAsset {
    pub fn particle_overrides(&self, source_id: u64, instance: &ParticleSystem2D) -> Result<Vec<PrefabParticleField>, PrefabParticleOverrideError> {
        let source = self.entities.iter().find(|record| record.stable_id == source_id).and_then(|record| record.particle_system_2d.as_ref())
            .ok_or(PrefabParticleOverrideError::MissingSourceParticle(source_id))?;
        Ok(PrefabParticleField::ALL.into_iter().filter(|field| !field.canon_eq(source, instance)).collect())
    }

    /// Revert a single compound field as one undoable authoring transaction.
    pub fn revert_particle_override(&self, source_id: u64, field: PrefabParticleField, world: &mut World, entity: Entity,
        log: &mut TransactionLog) -> Result<u64, PrefabParticleOverrideError>
    {
        let source = self.entities.iter().find(|record| record.stable_id == source_id).and_then(|record| record.particle_system_2d.as_ref())
            .ok_or(PrefabParticleOverrideError::MissingSourceParticle(source_id))?;
        let instance = world.get::<ParticleSystem2D>(entity).ok_or(TxError::MissingParticleComponent(entity.to_bits()))?;
        if field.canon_eq(source, instance) { return Ok(NOOP_TRANSACTION_ID); }
        let mut replacement = instance.clone();
        field.copy(source, &mut replacement);
        let batch = TransactionBatch { label: format!("Revert Prefab {}", field.key()), ops: vec![
            SceneOp::EditParticle2D { entity_bits: entity.to_bits(), edit: ParticleEdit::Replace(Box::new(replacement)) },
        ] };
        Ok(log.apply(world, batch)?.0)
    }

    /// Apply a single compound field to the authoring asset, ready for the caller to save.
    pub fn apply_particle_override(&mut self, source_id: u64, field: PrefabParticleField, instance: &ParticleSystem2D)
        -> Result<bool, PrefabParticleOverrideError>
    {
        let source = self.entities.iter_mut().find(|record| record.stable_id == source_id).and_then(|record| record.particle_system_2d.as_mut())
            .ok_or(PrefabParticleOverrideError::MissingSourceParticle(source_id))?;
        if field.canon_eq(source, instance) { return Ok(false); }
        let mut replacement = source.clone();
        field.copy(instance, &mut replacement);
        replacement.validate()?;
        *source = replacement;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_vfx::{ParticleFlipbookFrame2D, ParticleFlipbookMode2D, ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D};

    #[test]
    fn particle_prefab_3d_module_edits_preserve_other_overrides() {
        use crate::{PrefabInstanceNode, PrefabSourceRef, prefab_diff::PrefabFieldValue};
        use me_vfx::{ParticleSystem3D, SerializedParticleModules3D};
        use std::collections::BTreeSet;

        let mut prefab: PrefabAsset = ron::from_str(&format!(r#"(
            schema_version: {}, name: "Particle",
            entities: [(stable_id: 42, name: "Emitter", tag: "", parent_id: None,
                translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            )],
        )"#, crate::SCENE_SCHEMA_VERSION)).unwrap();
        prefab.entities[0].particle_system_3d = Some(ParticleSystem3D::default());
        let mut original = SerializedParticleModules3D::default();
        original.flipbook.mode = ParticleFlipbookMode2D::Static;
        prefab.entities[0].particle_modules_3d = Some(original.clone());
        let source = PrefabSourceRef { guid: None, path: "assets/Emitter.prefab.ron".into() };
        let mut world = World::new();
        let owner = crate::instantiate_linked_prefab(&mut world, &prefab, source.clone(), me_base::Vec3::NEG_X).unwrap()[0];
        let peer = crate::instantiate_linked_prefab(&mut world, &prefab, source, me_base::Vec3::X).unwrap()[0];
        let entity_bits = owner.to_bits();
        let mut log = TransactionLog::default();
        let batch = |op| TransactionBatch { label: "Particle modules".into(), ops: vec![op] };
        let stretch = "particle_modules_3d.stretch";
        let collision = "particle_modules_3d.collision";
        let mut changed = SerializedParticleModules3D { stretch: 0.25, ..original.clone() };
        log.apply(&mut world, batch(SceneOp::SetParticleModules3D { entity_bits, settings: Some(Box::new(changed.clone())) })).unwrap();
        assert_eq!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields, BTreeSet::from([stretch.to_owned()]));
        changed.collision.enabled = true;
        log.apply(&mut world, batch(SceneOp::SetPrefabField { entity_bits, field_key: collision.into(), value: Some(PrefabFieldValue::new(&changed.collision).unwrap()) })).unwrap();
        assert_eq!(world.get::<SerializedParticleModules3D>(owner), Some(&changed));
        assert_eq!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields, BTreeSet::from([stretch.to_owned(), collision.to_owned()]));
        assert_eq!(world.get::<SerializedParticleModules3D>(peer), Some(&original));

        log.apply(&mut world, batch(SceneOp::RevertPrefabField { entity_bits, field_key: stretch.into() })).unwrap();
        assert_eq!(world.get::<SerializedParticleModules3D>(owner), Some(&SerializedParticleModules3D { stretch: original.stretch, ..changed.clone() }));
        assert_eq!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields, BTreeSet::from([collision.to_owned()]));
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<SerializedParticleModules3D>(owner), Some(&changed));
    }

    #[test]
    fn particle_prefab_flipbook_overrides_are_compound_and_undoable() {
        let mut prefab: PrefabAsset = ron::from_str(&format!(r#"(
            schema_version: {}, name: "Particle",
            entities: [(stable_id: 42, name: "Emitter", tag: "", parent_id: None,
                translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                particle_system_2d: Some(()),
            )],
        )"#, crate::SCENE_SCHEMA_VERSION)).unwrap();
        let source = prefab.entities[0].particle_system_2d.as_mut().unwrap();
        let guid = AssetGuid::from_bytes([5; 16]);
        source.sprite_guid = Some(guid);
        source.sprite_path = "assets/Old.png".into();
        source.flipbook.frames = vec![
            ParticleFlipbookFrame2D { sprite_guid: Some(guid), sprite_path: "assets/Old.png".into(), sprite_slice_id: 5 },
            ParticleFlipbookFrame2D { sprite_path: "assets/Path.png".into(), ..Default::default() },
        ];
        let source = source.clone();
        let mut instance = source.clone();
        instance.sprite_path = "assets/Moved.png".into();
        instance.flipbook.frames[0].sprite_path = "assets/Moved.png".into();
        instance.flipbook.frames[1].sprite_path = "assets//./Path.png".into();
        assert!(prefab.particle_overrides(42, &instance).unwrap().is_empty());
        assert!(!prefab.apply_particle_override(42, PrefabParticleField::Flipbook, &instance).unwrap());

        instance.flipbook.frames[0].sprite_slice_id = 8;
        instance.flipbook.mode = ParticleFlipbookMode2D::Static;
        assert_eq!(prefab.particle_overrides(42, &instance).unwrap(), [PrefabParticleField::Flipbook]);
        instance.sprite_slice_id = 10;
        let mut world = World::new();
        let entity = world.spawn(instance.clone()).id();
        let mut log = TransactionLog::default();
        assert_ne!(prefab.revert_particle_override(42, PrefabParticleField::Flipbook, &mut world, entity, &mut log).unwrap(), NOOP_TRANSACTION_ID);
        assert_eq!(log.undo_len(), 1);
        let reverted = world.get::<ParticleSystem2D>(entity).unwrap();
        assert_eq!(reverted.flipbook, source.flipbook);
        assert_eq!(prefab.particle_overrides(42, reverted).unwrap(), [PrefabParticleField::Sprite]);
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<ParticleSystem2D>(entity), Some(&instance));

        assert!(prefab.apply_particle_override(42, PrefabParticleField::Flipbook, &instance).unwrap());
        let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
        let applied = prefab.entities[0].particle_system_2d.as_ref().unwrap();
        assert_eq!(applied.flipbook, instance.flipbook);
        assert_eq!(applied.sprite_path, source.sprite_path);
        assert_eq!(prefab.particle_overrides(42, &instance).unwrap(), [PrefabParticleField::Sprite]);
        assert_eq!(PrefabParticleField::Flipbook.key(), "particle_system_2d.flipbook");
        let key = ron::to_string(&PrefabParticleField::Flipbook).unwrap();
        assert_eq!(ron::from_str::<PrefabParticleField>(&key).unwrap(), PrefabParticleField::Flipbook);
    }

    #[test]
    fn particle_prefab_collision_override_is_validated_and_keeps_sub_emitter_slot() {
        let mut prefab: PrefabAsset = ron::from_str(&format!(r#"(
            schema_version: {}, name: "Particle",
            entities: [(stable_id: 42, name: "Emitter", tag: "", parent_id: None,
                translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                particle_system_2d: Some(()),
            )],
        )"#, crate::SCENE_SCHEMA_VERSION)).unwrap();
        let field = PrefabParticleField::Collision;
        let source = prefab.entities[0].particle_system_2d.as_ref().unwrap().clone();
        let mut instance = source.clone();
        instance.sub_emitters.on_collision = Some(ParticleSubEmitterSlot2D::new(ParticleSubEmitterTarget2D::Missing(83)));
        assert!(prefab.particle_overrides(42, &instance).unwrap().is_empty());
        instance.collision.enabled = true;
        instance.collision.restitution = 1.25;
        assert!(matches!(prefab.apply_particle_override(42, field, &instance), Err(PrefabParticleOverrideError::InvalidParticle(_))));
        assert_eq!(prefab.entities[0].particle_system_2d.as_ref(), Some(&source));
        instance.collision.restitution = 0.75;
        assert_eq!(prefab.particle_overrides(42, &instance).unwrap(), [field]);

        let mut world = World::new();
        let entity = world.spawn(instance.clone()).id();
        let mut log = TransactionLog::default();
        assert_ne!(prefab.revert_particle_override(42, field, &mut world, entity, &mut log).unwrap(), NOOP_TRANSACTION_ID);
        let reverted = ParticleSystem2D { collision: source.collision, ..instance.clone() };
        assert_eq!(world.get::<ParticleSystem2D>(entity), Some(&reverted));
        assert_eq!(prefab.revert_particle_override(42, field, &mut world, entity, &mut log).unwrap(), NOOP_TRANSACTION_ID);
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<ParticleSystem2D>(entity), Some(&instance));
        log.redo(&mut world).unwrap();
        assert_eq!(world.get::<ParticleSystem2D>(entity), Some(&reverted));

        assert!(prefab.apply_particle_override(42, field, &instance).unwrap());
        assert_eq!(prefab.entities[0].particle_system_2d, Some(ParticleSystem2D { collision: instance.collision, ..source }));
        assert!(!prefab.apply_particle_override(42, field, &instance).unwrap());
        assert_eq!(field.key(), "particle_system_2d.collision");
        assert_eq!(ron::from_str::<PrefabParticleField>(&ron::to_string(&field).unwrap()).unwrap(), field);
    }
}
