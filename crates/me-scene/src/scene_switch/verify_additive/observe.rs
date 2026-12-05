use super::{Host, Result, check};
use crate::{SceneName, scene_switch::SceneInstance};
use bevy_ecs::resource::IsResource;
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneRecordId, World};
use me_project::ProjectError;
use me_script::{SceneSwitchQueue, ScriptHost, ScriptLog};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const API: &str = "additive-probe:api:";
pub(super) type Slot = (u16, u64);

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) struct State {
    pub main: Value,
    pub additive: Value,
    pub revision: Option<u64>,
    pub entity_count: u32,
    pub entities: BTreeMap<String, EntityEvidence>,
    pub main_script_count: Option<f32>,
    pub residency: BTreeSet<Slot>,
    pub runtime_error: Option<Value>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) struct EntityEvidence {
    pub handle: String,
    pub generation: u32,
    pub record_id: Option<u64>,
    pub instance_generation: Option<u64>,
    pub local_id: Option<u64>,
    pub parent_handle: Option<String>,
}

impl State {
    pub fn unchanged(&self, after: &Self) -> Result<()> {
        let mut before = self.clone();
        before.runtime_error.clone_from(&after.runtime_error);
        check(&before == after, "scene identities, handles, script count or residency changed")
    }

    pub fn has_paths(&self, main: &str, additive: Option<&str>) -> bool {
        self.main["path"] == main && match additive {
            Some(path) => self.additive["path"] == path,
            None => self.additive.is_null(),
        }
    }
}

pub(super) struct Report<'a, H> {
    pub host: &'a mut H,
    pub steps: Vec<Value>,
    previous: Option<State>,
}

impl<'a, H: Host> Report<'a, H> {
    pub fn new(host: &'a mut H) -> Self { Self { host, steps: Vec::new(), previous: None } }

    pub fn last_state(&self) -> Result<&State> { self.previous.as_ref().ok_or_else(|| "missing previous step evidence".into()) }

    pub fn step(
        &mut self, case: &str, name: &str, action: impl FnOnce(&mut H) -> Result<()>,
        verify: impl FnOnce(Option<&State>, &State, &[ScriptLog]) -> Result<()>,
    ) -> Result<()> {
        let before = self.previous.take();
        let action_result = action(self.host);
        let (after, events, observation_result) = observe(self.host);
        let result = action_result.and(observation_result).and_then(|()| verify(before.as_ref(), &after, &events));
        self.steps.push(row(case, name, &before, &after, &events, after.runtime_error.as_ref(), &result));
        self.previous = Some(after);
        result.map_err(|error| format!("{case}/{name}: {error}").into())
    }

    pub fn stop(&mut self, role: &str, verify: impl FnOnce(&Value, &Value, &State, &[ScriptLog]) -> Result<()>) -> Result<()> {
        let runtime_before = self.previous.as_ref().ok_or("missing pre-Stop evidence")?;
        let mut before = json!({ "runtime": runtime_before });
        let mut after = Value::Null;
        let stop = self.host.stop();
        let events = drain(&mut self.host.app().world);
        let result = stop.and_then(|edit| match edit {
            Some(edit) if role.eq_ignore_ascii_case("editor") => {
                before["edit"] = edit["editBefore"].clone();
                after = json!({ "edit": edit["editAfter"], "runtimeActive": self.host.app().world.contains_resource::<SceneSwitchQueue>() });
                check(after["runtimeActive"] == false, "Editor Stop left the runtime scene queue active")?;
                verify(&before["edit"], &after["edit"], runtime_before, &events)
            }
            None if role.eq_ignore_ascii_case("player") => {
                after = json!({ "applicable": false, "reason": "Player has no edit session" });
                Ok(())
            }
            _ => Err(format!("invalid Stop evidence for {role}").into()),
        });
        let mut step = row("A5", "editor-stop", &before, &after, &events, None, &result);
        step["applicable"] = json!(role.eq_ignore_ascii_case("editor"));
        self.steps.push(step);
        result.map_err(|error| format!("A5/editor-stop: {error}").into())
    }

    pub fn record_setup_failure(&mut self, error: &dyn std::error::Error) {
        if self.steps.last().is_none_or(|step| step["ok"] == true) {
            self.steps.push(setup_failure(error));
        }
    }
}

pub(super) fn setup_failure(error: &dyn std::error::Error) -> Value {
    json!({
        "case": "A1", "step": "setup", "ok": false, "before": null, "after": null,
        "error": { "assertion": error.to_string() }, "events": []
    })
}

fn row(case: &str, name: &str, before: &impl Serialize, after: &impl Serialize, events: &[ScriptLog], runtime: Option<&Value>, result: &Result<()>) -> Value {
    let error = match result {
        Ok(()) => json!(runtime),
        Err(error) => json!({ "assertion": error.to_string(), "runtime": runtime }),
    };
    json!({
        "case": case, "step": name, "ok": result.is_ok(), "before": before, "after": after,
        "error": error, "events": events.iter().map(|log| json!({
            "frame": log.origin.frame, "hook": log.origin.hook, "message": log.message, "entity": log.origin.entity_name,
            "handle": log.origin.entity_bits.map(|bits| format!("{bits:016x}")), "slotId": log.origin.slot_id,
            "level": format!("{:?}", log.level), "faultKind": log.fault_kind.map(|kind| format!("{kind:?}")),
        })).collect::<Vec<_>>(),
    })
}

fn runtime_error(error: &ProjectError) -> Value {
    json!({ "code": error.code, "message": error.message, "path": error.path })
}

pub(super) fn live_entity_count(world: &World) -> u32 {
    world.iter_entities().filter(|entity| !entity.contains::<IsResource>()).count() as u32
}

fn observe(host: &mut impl Host) -> (State, Vec<ScriptLog>, Result<()>) {
    let world = &mut host.app().world;
    let mut state = State { entity_count: live_entity_count(world), ..State::default() };
    if let Some(queue) = world.get_resource::<SceneSwitchQueue>() {
        let current = &queue.current;
        state.main = json!({ "name": current.name, "path": current.path, "buildIndex": current.build_index, "enabledCount": current.enabled_count });
        state.revision = Some(queue.revision);
        state.runtime_error = queue.last_error.as_ref().map(runtime_error);
    }
    let mut main_probe = None;
    for (entity, name, id, instance, parent, transform) in world.query::<(Entity, &SceneName, Option<&SceneRecordId>, Option<&SceneInstance>, Option<&ParentEntity>, Option<&LocalTransform>)>().iter(world) {
        state.entities.insert(name.0.clone(), EntityEvidence {
            handle: handle(entity), generation: entity.generation().to_bits(),
            record_id: id.map(|id| id.0), instance_generation: instance.map(|scene| scene.generation),
            local_id: instance.map(|scene| scene.local_id), parent_handle: parent.map(|parent| handle(parent.0)),
        });
        if state.main["name"] == name.0 {
            main_probe = Some(entity);
            state.main_script_count = transform.map(|transform| transform.translation[0]);
        }
    }
    let api_result = main_probe.ok_or_else(|| "missing active main probe".into())
        .and_then(|entity| invoke(world, entity, "probeSceneApi"));
    let events = drain(world);
    let api_result = api_result.and_then(|()| {
        let raw = events.iter().rev().find_map(|event| event.message.strip_prefix(API)).ok_or("missing script scene API observation")?;
        let api: Value = serde_json::from_str(raw)?;
        state.additive = api["additive"].clone();
        check(api["main"] == state.main && api["error"] == state.runtime_error.as_ref().map_or(Value::Null, |error| error["code"].clone()),
            "script current/lastError disagreed with the runtime scene queue")
    });
    let residency_result = host.residency().and_then(|value| {
        let slots = serde_json::from_value::<Vec<Slot>>(value)?;
        state.residency = slots.iter().copied().collect();
        check(state.residency.len() == slots.len(), "renderer reported duplicate resident texture handles")
    });
    (state, events, api_result.and(residency_result))
}

fn handle(entity: Entity) -> String { format!("{:016x}", entity.to_bits()) }

pub(super) fn drain(world: &mut World) -> Vec<ScriptLog> {
    world.get_non_send_mut::<ScriptHost>().map_or_else(Vec::new, |mut host| host.drain_logs())
}

pub(super) fn invoke(world: &mut World, entity: Entity, name: &str) -> Result<()> {
    me_script::call_canvas_global_callback(world, entity, name, 1).map_err(Into::into)
}

pub(super) fn active_probe(world: &mut World) -> Result<Entity> {
    let name = world.get_resource::<SceneSwitchQueue>().ok_or("missing runtime scene queue")?.current.name.clone();
    world.query::<(Entity, &SceneName)>().iter(world).find_map(|(entity, entry)| (entry.0 == name).then_some(entity)).ok_or_else(|| format!("missing {name} probe").into())
}
