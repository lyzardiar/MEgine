//! Undoable edits of the persistent particle configuration.

use super::{CanvasSpawn, InverseOp, TxError, entity_from_bits};
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity};
use me_vfx::ParticleSystem2D;

pub(crate) fn emitters_under(world: &mut World, root: Entity) -> Vec<Entity> {
    world.query_filtered::<Entity, With<ParticleSystem2D>>().iter(world).filter(|&emitter| {
        let mut cursor = emitter;
        for _ in 0..world.entities().len() {
            if cursor == root { return true; }
            let Some(parent) = world.get::<ParentEntity>(cursor) else { break; };
            cursor = parent.0;
        }
        false
    }).collect()
}

#[derive(Clone, Debug)]
pub enum ParticleEdit {
    Attach,
    Replace(Box<ParticleSystem2D>),
    Remove,
}

impl ParticleEdit {
    pub(super) fn validate(&self, entity: u64, present: bool) -> Result<(), TxError> {
        match self {
            Self::Attach if present => Err(TxError::ParticleAlreadyAttached(entity)),
            Self::Replace(_) | Self::Remove if !present => Err(TxError::MissingParticleComponent(entity)),
            Self::Replace(settings) => settings.validate().map_err(|source| TxError::InvalidParticleSettings { entity, source }),
            _ => Ok(()),
        }
    }
}

pub(super) fn spawn(world: &mut World, local: LocalTransform, sibling_index: u32, spawned: &mut Vec<Entity>) -> InverseOp {
    let record = CanvasSpawn { name: "Particle System 2D".into(), local, sibling_index, ..Default::default() };
    let entity = record.spawn(world, &[]);
    world.entity_mut(entity).insert(ParticleSystem2D::default());
    spawned.push(entity);
    InverseOp::DespawnSpawned(entity)
}

pub(super) fn apply(world: &mut World, entity_bits: u64, edit: &ParticleEdit) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(entity_bits)?;
    let Ok(target) = world.get_entity(entity) else { return Err(TxError::UnknownEntity(entity_bits)); };
    let previous = target.get::<ParticleSystem2D>();
    edit.validate(entity_bits, previous.is_some())?;
    let next = match edit {
        ParticleEdit::Attach => Some(ParticleSystem2D::default()),
        ParticleEdit::Replace(settings) if previous == Some(settings.as_ref()) => return Ok(InverseOp::Noop),
        ParticleEdit::Replace(settings) => {
            crate::particle_references::validate_edit(world, entity, previous, settings, |target| world.get::<ParticleSystem2D>(target))?;
            Some(settings.as_ref().clone())
        }
        ParticleEdit::Remove => None,
    };
    let previous = previous.cloned().map(Box::new);
    exchange(&mut world.entity_mut(entity), next);
    Ok(InverseOp::RestoreParticle(entity, previous))
}

pub(super) fn restore(world: &mut World, entity: Entity, previous: Option<Box<ParticleSystem2D>>) {
    if let Ok(mut target) = world.get_entity_mut(entity) { exchange(&mut target, previous.map(|settings| *settings)); }
}

fn exchange(target: &mut EntityWorldMut<'_>, settings: Option<ParticleSystem2D>) {
    if let Some(settings) = settings { target.insert(settings); } else { target.remove::<ParticleSystem2D>(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transaction::{NOOP_TRANSACTION_ID, SceneOp, TransactionBatch, TransactionLog};
    use me_vfx::ParticleBurst;

    fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "Particle edit".into(), ops } }

    fn edit(entity: Entity, edit: ParticleEdit) -> SceneOp {
        SceneOp::EditParticle2D { entity_bits: entity.to_bits(), edit }
    }

    fn replace(entity: Entity, settings: ParticleSystem2D) -> SceneOp {
        edit(entity, ParticleEdit::Replace(Box::new(settings)))
    }

    #[test]
    fn pst_06_and_07_component_identity_and_qualification() {
        use crate::transaction::CanvasComponentEdit;
        use me_app::{App, Time};
        use me_ecs::{SceneActive, WorldTransform};
        use me_vfx::{ParticlePlugin2D, ParticleState2D, get_particle_state_2d, initialize_particle_simulation_2d};

        let mut app = App::new();
        app.add_plugin(ParticlePlugin2D);
        app.world.resource_mut::<Time>().fixed_dt = 0.125;
        let settings = ParticleSystem2D { rate_per_second: 0.0, duration: 0.5, lifetime: [0.25; 2],
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], ..Default::default() };
        let parent = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneActive(true))).id();
        let emitter = |world: &mut World| world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(parent), settings.clone())).id();
        let first = emitter(&mut app.world);
        let state = |count, playing| Some(ParticleState2D { particle_count: count, is_playing: playing, is_paused: false });
        let mut log = TransactionLog::default();
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        app.tick_fixed_once();
        assert_eq!(get_particle_state_2d(&app.world, first), state(2, true));
        assert_eq!(get_particle_state_2d(&app.world, parent), None);

        let remove = || edit(first, ParticleEdit::Remove);
        let attach = || edit(first, ParticleEdit::Attach);
        let restore = || replace(first, settings.clone());
        assert!(log.apply(&mut app.world, batch(vec![remove(), remove()])).is_err());
        assert_eq!(get_particle_state_2d(&app.world, first), state(2, true));
        log.apply(&mut app.world, batch(vec![remove()])).unwrap();
        assert_eq!(get_particle_state_2d(&app.world, first), None);
        log.apply(&mut app.world, batch(vec![attach(), restore()])).unwrap();
        assert_eq!(get_particle_state_2d(&app.world, first), None);
        app.tick_fixed_once();
        assert_eq!(get_particle_state_2d(&app.world, first), state(2, true));
        log.apply(&mut app.world, batch(vec![remove(), attach(), restore()])).unwrap();
        assert_eq!(get_particle_state_2d(&app.world, first), None);
        app.tick_fixed_once();
        assert_eq!(get_particle_state_2d(&app.world, first), state(2, true));

        let active = |enabled| SceneOp::SetCanvasComponent { entity_bits: parent.to_bits(), component: Box::new(CanvasComponentEdit::Active(Some(SceneActive(enabled)))) };
        for (disable, enable) in [(replace(first, ParticleSystem2D { enabled: false, ..settings.clone() }), restore()), (active(false), active(true))] {
            log.apply(&mut app.world, batch(vec![disable])).unwrap();
            assert_eq!(get_particle_state_2d(&app.world, first), state(0, false));
            log.apply(&mut app.world, batch(vec![enable])).unwrap();
            assert_eq!(get_particle_state_2d(&app.world, first), state(0, false));
            app.tick_fixed_once();
            assert_eq!(get_particle_state_2d(&app.world, first), state(2, true));
        }

        log.apply(&mut app.world, batch(vec![SceneOp::Despawn { entity_bits: first.to_bits() }])).unwrap();
        assert_eq!(get_particle_state_2d(&app.world, first), None);
        // Bevy returns freed IDs to the allocator in batches.
        let placeholders: Vec<_> = (0..256).map(|_| app.world.spawn_empty().id()).collect();
        for placeholder in placeholders { app.world.despawn(placeholder); }
        let replacement = (0..256).map(|_| app.world.spawn_empty().id()).find(|entity| entity.index() == first.index())
            .expect("allocator reused the deleted emitter index");
        app.world.entity_mut(replacement).insert((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(parent), settings));
        assert_eq!(first.index(), replacement.index());
        assert_ne!(first, replacement);
        assert_eq!(get_particle_state_2d(&app.world, first), None);
        assert_eq!(get_particle_state_2d(&app.world, replacement), None);
        app.tick_fixed_once();
        assert_eq!(get_particle_state_2d(&app.world, first), None);
        assert_eq!(get_particle_state_2d(&app.world, replacement), state(2, true));
    }

    #[test]
    fn particle_emit_lifecycle_invalidates_committed_zero_step_changes_pse06() {
        use crate::{SceneActive, SceneScriptHost, transaction::CanvasComponentEdit};
        use me_script::ScriptHostAdapter;
        use me_vfx::{MAX_PARTICLE_SCRIPT_EMIT_REQUESTS_2D, ParticleScriptEmitResult2D, begin_particle_script_emit_session_2d};

        let mut world = World::new();
        let parent = world.spawn(SceneActive(true)).id();
        let settings = ParticleSystem2D::default();
        let target = world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), settings.clone())).id();
        let mut log = TransactionLog::default();
        let near_capacity = MAX_PARTICLE_SCRIPT_EMIT_REQUESTS_2D - 1;
        let host = SceneScriptHost;
        begin_particle_script_emit_session_2d(&mut world);
        let set_parent_active = |active| SceneOp::SetCanvasComponent {
            entity_bits: parent.to_bits(), component: Box::new(CanvasComponentEdit::Active(Some(SceneActive(active)))),
        };
        for changes in [
            vec![replace(target, ParticleSystem2D { enabled: false, ..settings.clone() }), replace(target, settings.clone())],
            vec![set_parent_active(false), set_parent_active(true)],
            vec![edit(target, ParticleEdit::Remove), edit(target, ParticleEdit::Attach)],
        ] {
            let stale = host.check_particle_emit_2d(&world, target, 0).unwrap();
            host.commit_particle_emit_2d(&mut world, target, stale, 2);
            assert_eq!(host.check_particle_emit_2d(&world, target, near_capacity), Err(ParticleScriptEmitResult2D::QueueFull));
            log.apply(&mut world, batch(changes)).unwrap();
            let current = host.check_particle_emit_2d(&world, target, near_capacity).unwrap();
            assert_ne!(current, stale);
            host.commit_particle_emit_2d(&mut world, target, stale, 2);
            assert_eq!(host.check_particle_emit_2d(&world, target, near_capacity), Ok(current));
        }
        let before_rollback = host.check_particle_emit_2d(&world, target, 0).unwrap();
        host.commit_particle_emit_2d(&mut world, target, before_rollback, 2);
        assert!(log.apply(&mut world, batch(vec![set_parent_active(false), edit(parent, ParticleEdit::Remove)])).is_err());
        assert_eq!(host.check_particle_emit_2d(&world, target, 0), Ok(before_rollback));
        assert_eq!(host.check_particle_emit_2d(&world, target, near_capacity), Err(ParticleScriptEmitResult2D::QueueFull));
        log.apply(&mut world, batch(vec![set_parent_active(false)])).unwrap();
        assert_eq!(host.check_particle_emit_2d(&world, target, 0), Err(ParticleScriptEmitResult2D::Inactive));
        log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: target.to_bits() }])).unwrap();
        let replacement = world.spawn(settings).id();
        assert_eq!(host.check_particle_emit_2d(&world, target, 0), Err(ParticleScriptEmitResult2D::TargetMissing));
        assert!(host.check_particle_emit_2d(&world, replacement, near_capacity).is_ok());
    }

    #[test]
    fn creation_and_component_lifecycle_are_atomic() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let local = LocalTransform { translation: [2.0, 3.0, 0.0], ..LocalTransform::IDENTITY };
        let (_, spawned) = log.apply(&mut world, batch(vec![SceneOp::SpawnParticle2D { local, sibling_index: 1 }])).unwrap();
        let emitter = spawned[0];
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&ParticleSystem2D::default()));
        let changed = ParticleSystem2D { duration: 2.0, ..Default::default() };
        log.apply(&mut world, batch(vec![replace(emitter, changed.clone())])).unwrap();
        log.undo(&mut world).unwrap();
        log.undo(&mut world).unwrap();
        assert!(world.get_entity(emitter).is_err());
        log.redo(&mut world).unwrap();
        log.redo(&mut world).unwrap();
        let (emitter, settings, transform) = world.query::<(Entity, &ParticleSystem2D, &LocalTransform)>().single(&world).unwrap();
        assert_eq!(settings, &changed);
        assert_eq!(transform.translation, local.translation);
        log.apply(&mut world, batch(vec![replace(emitter, ParticleSystem2D::default())])).unwrap();
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&changed));
        log.apply(&mut world, batch(vec![edit(emitter, ParticleEdit::Remove)])).unwrap();
        assert!(world.get::<ParticleSystem2D>(emitter).is_none());
        log.apply(&mut world, batch(vec![edit(emitter, ParticleEdit::Attach)])).unwrap();
        let duplicate = batch(vec![edit(emitter, ParticleEdit::Attach)]);
        assert!(!log.dry_run(&world, &duplicate).valid);
        assert!(matches!(log.apply(&mut world, duplicate), Err(TxError::ParticleAlreadyAttached(_))));
        log.undo(&mut world).unwrap();
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&changed));
    }

    #[test]
    fn invalid_and_equal_edits_preserve_history_and_failed_batch_rolls_back() {
        let mut world = World::new();
        let initial = ParticleSystem2D { bursts: vec![ParticleBurst { time_seconds: 0.04, count: 3 }], ..Default::default() };
        let emitter = world.spawn(initial.clone()).id();
        let mut log = TransactionLog::default();
        let changed = ParticleSystem2D { looping: false, ..initial.clone() };
        log.apply(&mut world, batch(vec![replace(emitter, changed.clone())])).unwrap();
        log.undo(&mut world).unwrap();
        assert_eq!(log.apply(&mut world, batch(vec![replace(emitter, initial.clone())])).unwrap().0, NOOP_TRANSACTION_ID);
        let invalid = ParticleSystem2D { duration: 0.03, ..initial.clone() };
        assert!(matches!(log.apply(&mut world, batch(vec![replace(emitter, changed), replace(emitter, invalid)])),
            Err(TxError::InvalidParticleSettings { source, .. }) if source.field == "bursts[0].time_seconds"));
        assert_eq!((log.undo_len(), log.redo_len()), (0, 1));
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&initial));
    }

    #[test]
    fn only_successful_edits_change_the_emitter_seen_by_preview_sync() {
        let mut world = World::new();
        let initial = ParticleSystem2D::default();
        let emitter = world.spawn(initial.clone()).id();
        let changed = |world: &World| world.entity(emitter).get_ref::<ParticleSystem2D>().unwrap().is_changed();
        let mut log = TransactionLog::default();

        world.clear_trackers();
        log.apply(&mut world, batch(vec![replace(emitter, initial.clone())])).unwrap();
        let invalid = ParticleSystem2D { duration: 0.0, ..initial.clone() };
        assert!(log.apply(&mut world, batch(vec![replace(emitter, invalid)])).is_err());
        assert!(!changed(&world));

        let updated = ParticleSystem2D { duration: 4.0, ..initial.clone() };
        log.apply(&mut world, batch(vec![replace(emitter, updated.clone())])).unwrap();
        assert!(changed(&world));
        world.clear_trackers();
        log.undo(&mut world).unwrap();
        assert!(changed(&world));
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&initial));
        world.clear_trackers();
        log.redo(&mut world).unwrap();
        assert!(changed(&world));
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&updated));
    }

    #[test]
    fn collision_toggle_restores_the_preconfigured_emitter_in_one_undo_and_redo() {
        let mut world = World::new();
        let mut initial = ParticleSystem2D::default();
        initial.collision.collides_with = 1 << 31;
        initial.collision.restitution = 0.8;
        let emitter = world.spawn(initial.clone()).id();
        let mut enabled = initial.clone();
        enabled.collision.enabled = true;
        let mut log = TransactionLog::default();

        let apply = |settings| batch(vec![replace(emitter, settings)]);
        assert_ne!(log.apply(&mut world, apply(enabled.clone())).unwrap().0, NOOP_TRANSACTION_ID);
        assert_eq!((log.undo_len(), log.redo_len()), (1, 0));
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&enabled));

        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&initial));
        assert_eq!(log.apply(&mut world, apply(initial.clone())).unwrap().0, NOOP_TRANSACTION_ID);
        let mut invalid = initial.clone();
        invalid.collision.max_bounces_per_step = 0;
        assert!(matches!(log.apply(&mut world, apply(invalid)),
            Err(TxError::InvalidParticleSettings { source, .. }) if source.field == "collision.max_bounces_per_step"));
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&initial));
        assert_eq!((log.undo_len(), log.redo_len()), (0, 1));

        log.redo(&mut world).unwrap();
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&enabled));
        assert_eq!((log.undo_len(), log.redo_len()), (1, 0));
    }

    #[test]
    fn repair_undo_restores_the_invalid_loaded_values() {
        let mut world = World::new();
        let emitter = world.spawn(ParticleSystem2D { duration: f64::NAN, rate_per_second: 100_001.0, ..Default::default() }).id();
        let mut log = TransactionLog::default();
        log.apply(&mut world, batch(vec![replace(emitter, ParticleSystem2D::default())])).unwrap();
        log.undo(&mut world).unwrap();
        let restored = world.get::<ParticleSystem2D>(emitter).unwrap();
        assert!(restored.duration.is_nan());
        assert_eq!(restored.rate_per_second, 100_001.0);
        log.redo(&mut world).unwrap();
        assert_eq!(world.get::<ParticleSystem2D>(emitter), Some(&ParticleSystem2D::default()));
    }
}
