use crate::{SceneOp, TransactionBatch, TransactionLog, scene_record_id};
use me_ecs::{Entity, LocalTransform, SceneRecordId, World};
use me_vfx::{ParticleRuntime2D, ParticleSystem2D};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, VecDeque}, fs, path::Path};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action { DeleteEntity, RestoreEntity, StopEmitter, DisableEmitter, DisableTrails, MoveX }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    after_frame: u64,
    action: Action,
    id: u64,
    x: Option<f32>,
}

#[derive(Serialize)]
pub struct ActionReceipt {
    after_frame: u64,
    action: Action,
    id: u64,
    record_id_before: Option<u64>,
    record_id_after: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    x: Option<f32>,
}

/// Fixed-step actions shared by the Player and Editor probes.
pub struct ReplayActions {
    pending: VecDeque<Checkpoint>,
    deleted: BTreeMap<u64, TransactionLog>,
}

impl ReplayActions {
    pub fn load(path: &Path, final_frame: u64) -> Result<Self, String> {
        let context = |error: &dyn std::fmt::Display| format!("read sub-emitter actions {}: {error}", path.display());
        let file = fs::File::open(path).map_err(|error| context(&error))?;
        let mut checkpoints: Vec<Checkpoint> = serde_json::from_reader(file).map_err(|error| context(&error))?;
        if let Some(checkpoint) = checkpoints.iter().find(|checkpoint| checkpoint.after_frame > final_frame) {
            return Err(format!("sub-emitter action after F{} exceeds final frame F{final_frame}", checkpoint.after_frame));
        }
        if checkpoints.iter().any(|row| matches!(row.action, Action::MoveX) != row.x.is_some() || row.x.is_some_and(|x| !x.is_finite())) {
            return Err("move_x requires a finite x and other replay actions do not accept x".into());
        }
        checkpoints.sort_by_key(|checkpoint| checkpoint.after_frame);
        Ok(Self { pending: checkpoints.into(), deleted: BTreeMap::new() })
    }

    /// Apply actions after the caller has sampled this frame, in file order within the frame.
    pub fn after_sample(&mut self, world: &mut World, frame: u64) -> Result<Vec<ActionReceipt>, String> {
        let mut receipts = Vec::new();
        while let Some(checkpoint) = self.pending.front() {
            if checkpoint.after_frame > frame { break; }
            if checkpoint.after_frame < frame { return Err(format!("missed sub-emitter action after F{}", checkpoint.after_frame)); }
            receipts.push(self.apply(world).map_err(|error| format!("sub-emitter action after F{frame}: {error}"))?);
            self.pending.pop_front();
        }
        Ok(receipts)
    }

    fn apply(&mut self, world: &mut World) -> Result<ActionReceipt, String> {
        let &Checkpoint { after_frame, action, id, x } = self.pending.front().unwrap();
        let before = find_record(world, id)?;
        match action {
            Action::RestoreEntity => {
                if before.is_some() { return Err(format!("cannot restore live record {id}")); }
                let log = self.deleted.get_mut(&id).ok_or_else(|| format!("record {id} was not deleted by this replay"))?;
                let (_, restored) = log.undo_with_restored(world).map_err(|error| error.to_string())?;
                if !restored.into_iter().any(|entity| scene_record_id(world, entity) == Some(id)) {
                    return Err(format!("restore did not recreate scene record {id}"));
                }
                self.deleted.remove(&id);
            }
            _ => {
                let entity = before.ok_or_else(|| format!("missing scene record {id}"))?;
                match action {
                    Action::DeleteEntity => {
                        let mut log = TransactionLog::default();
                        log.apply(world, TransactionBatch {
                            label: format!("Replay delete record {id}"), ops: vec![SceneOp::Despawn { entity_bits: entity.to_bits() }],
                        }).map_err(|error| error.to_string())?;
                        self.deleted.insert(id, log);
                    }
                    Action::StopEmitter => {
                        let mut runtime = world.get_resource_mut::<ParticleRuntime2D>().ok_or("missing ParticleRuntime2D")?;
                        if !runtime.simulation_mut().stop(entity.to_bits()) { return Err(format!("record {id} has no particle session to stop")); }
                    }
                    Action::DisableEmitter => {
                        world.get_mut::<ParticleSystem2D>(entity).ok_or_else(|| format!("record {id} has no ParticleSystem2D"))?.enabled = false;
                    }
                    Action::DisableTrails => {
                        world.get_mut::<ParticleSystem2D>(entity).ok_or_else(|| format!("record {id} has no ParticleSystem2D"))?.trails = None;
                    }
                    Action::MoveX => {
                        world.get_mut::<LocalTransform>(entity).ok_or_else(|| format!("record {id} has no LocalTransform"))?.translation[0] = x.unwrap();
                    }
                    Action::RestoreEntity => unreachable!(),
                }
            }
        }
        let after = find_record(world, id)?;
        if after.is_some() == matches!(action, Action::DeleteEntity) {
            return Err(format!("unexpected presence of scene record {id} after action"));
        }
        Ok(ActionReceipt { after_frame, action, id,
            record_id_before: before.map(|_| id), record_id_after: after.map(|_| id), x })
    }
}

fn find_record(world: &mut World, id: u64) -> Result<Option<Entity>, String> {
    let mut query = world.query::<(Entity, &SceneRecordId)>();
    let mut matches = query.iter(world).filter_map(|(entity, record)| (record.0 == id).then_some(entity));
    let entity = matches.next();
    if matches.next().is_some() { return Err(format!("ambiguous scene record {id}")); }
    Ok(entity)
}
