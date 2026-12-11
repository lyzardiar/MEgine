//! Shared fixture observations for the Editor and Player Canvas acceptance runners.

use crate::{CanvasCancelReason, CanvasPointerEvent, CanvasRuntime, canvas_replay::{CanvasEvent, parse_event_script}};
use me_ecs::{Entity, Resource, SceneActive, World};
use me_scene::{SceneName, TransientSceneEntity, UiVirtualList, VirtualListRowInstance, VirtualListRuntimeData};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Deserialize, Serialize, PartialEq)]
pub struct Snapshot {
    pub entity: String,
    item_count: usize,
    content_height: f32,
    scroll_offset_y: f32,
    normalized_y: f32,
    core_visible: Vec<usize>,
    instantiated: Vec<usize>,
    visible_keys: Vec<String>,
    pub active_count: usize,
    pooled_inactive_count: usize,
    pub total_row_instances: usize,
    click_count: u64,
    cancel_count: u64,
    cancel_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
struct RowClick {
    key: String,
    index: usize,
}

#[derive(Deserialize)]
pub struct VirtualListCheck {
    pub expected: Snapshot,
    max_total_instances: usize,
    last_click: Option<RowClick>,
    guard_hit: Option<String>,
    pin_key: Option<String>,
    #[serde(default)]
    preserve_pin: bool,
}

#[derive(Deserialize)]
#[serde(rename = "CanvasAcceptance")]
struct Acceptance {
    frames: Vec<Frame>,
}

#[derive(Deserialize)]
pub struct Frame {
    input: String,
    pub checks: Vec<Checkpoint>,
}

#[derive(Deserialize)]
pub struct Checkpoint {
    pub id: String,
    pub virtual_list: Option<VirtualListCheck>,
    #[serde(default)]
    pub pixels: Vec<(u32, u32, [u8; 3])>,
}

pub fn load(path: &Path) -> Result<Vec<Frame>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let acceptance: Acceptance = ron::from_str(source.trim_start_matches('\u{feff}')).map_err(|err| format!("parse {}: {err}", path.display()))?;
    Ok(acceptance.frames)
}

impl Frame {
    pub fn events(&self, path: &Path) -> Result<Vec<CanvasEvent>, String> {
        Ok(parse_event_script(&self.input, path)?.into_iter().flatten().collect())
    }
}

/// Acceptance logs are collected from the actual callbacks and routed cancellation events.
#[derive(Default, Resource)]
pub struct Probe {
    last_click: Option<RowClick>,
    callback_count: u64,
    cancel_reason: Option<String>,
    pin: Option<(String, Entity, u64)>,
}

pub fn record_cancel(world: &mut World, event: &CanvasPointerEvent) {
    let reason = match event.cancel_reason {
        Some(CanvasCancelReason::RowIdentityStale) => "RowIdentityStale",
        Some(CanvasCancelReason::ScrollCapture) if event.capture.is_some_and(|target| world.get::<TransientSceneEntity>(target.entity).is_some()) => "ScrollCapture",
        _ => return,
    };
    let Some(mut probe) = world.get_resource_mut::<Probe>() else { return; };
    probe.cancel_reason = Some(reason.into());
}

/// Resolve authored controls without considering runtime clones of the row template.
pub fn named_entities(world: &mut World) -> Vec<(Entity, String)> {
    world.query_filtered::<(Entity, &SceneName), me_ecs::Without<TransientSceneEntity>>().iter(world)
        .map(|(entity, name)| (entity, name.0.clone())).collect()
}

pub fn named(world: &mut World, name: &str) -> Result<Entity, String> {
    let names = named_entities(world);
    let mut found = names.iter().filter(|(_, candidate)| candidate == name);
    match (found.next(), found.next()) {
        (Some((entity, _)), None) => Ok(*entity),
        _ => Err(format!("expected exactly one authored entity named {name}")),
    }
}

fn observe(world: &World, owner: Entity, name: &str, probe: &Probe) -> Result<Snapshot, String> {
    let status = world.resource::<CanvasRuntime>().virtual_list_state(owner).ok_or("missing virtual-list runtime state")?;
    let config = world.get::<UiVirtualList>(owner).ok_or("missing virtual-list component")?;
    let item_count = world.get::<VirtualListRuntimeData>(owner).map_or(config.item_count as usize, |data| data.items.len());
    Ok(Snapshot {
        entity: name.into(), item_count,
        content_height: status.content_height, scroll_offset_y: status.scroll_offset_y, normalized_y: status.normalized_y,
        core_visible: vec![status.core_visible.start, status.core_visible.end], instantiated: vec![status.instantiated.start, status.instantiated.end],
        visible_keys: status.visible_keys.iter().map(|key| key.0.clone()).collect(),
        active_count: status.active_count, pooled_inactive_count: status.pooled_inactive_count, total_row_instances: status.total_row_instances,
        click_count: status.click_count, cancel_count: status.cancel_count, cancel_reason: probe.cancel_reason.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_both_committed_virtual_list_replays() {
        for size in ["720p", "768p"] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../assets/canvas-virtual-list/repros/events-{size}.ron"));
            let frames = load(&path).unwrap();
            assert_eq!(frames.len(), 34);
            for (index, frame) in frames.iter().enumerate() {
                frame.events(&path).unwrap();
                assert_eq!(frame.checks.len(), 1);
                assert_eq!(frame.checks[0].id, format!("F{index:02}"));
                assert!(frame.checks[0].virtual_list.is_some());
                assert_eq!(frame.checks[0].pixels.len(), if index == 19 { 3 } else { 0 });
            }
        }
    }
}

impl VirtualListCheck {
    pub fn verify(&self, world: &mut World, id: &str) -> Result<(), String> {
        let result = world.resource_scope(|world, mut probe: me_ecs::Mut<Probe>| self.check(world, id, &mut probe));
        result.map_err(|err| format!("{id}: {err}"))
    }

    fn check(&self, world: &mut World, id: &str, probe: &mut Probe) -> Result<(), String> {
        let owner = named(world, &self.expected.entity)?;
        let logs = world.get_non_send_mut::<me_script::ScriptHost>().ok_or("missing fixture ScriptHost")?.drain_logs();
        for log in logs {
            if log.fault_kind.is_some() { return Err(log.formatted_message()); }
            if log.origin.entity_bits == Some(owner.to_bits()) && let Some(payload) = log.message.strip_prefix("VList click ") {
                probe.last_click = Some(serde_json::from_str(payload).map_err(|err| err.to_string())?);
                probe.callback_count += 1;
            }
        }
        let mut actual = observe(world, owner, &self.expected.entity, probe)?;
        let mut report = serde_json::to_value(&actual).map_err(|err| err.to_string())?;
        report["frame"] = serde_json::json!(id);
        println!("VirtualList frame {report}");
        if (actual.normalized_y - self.expected.normalized_y).abs() <= 1e-6 { actual.normalized_y = self.expected.normalized_y; }
        if actual != self.expected || actual.total_row_instances > self.max_total_instances || actual.active_count > 8 || actual.pooled_inactive_count > 4 {
            return Err(format!("expected {:?}, observed {actual:?}", self.expected));
        }
        if actual.click_count != probe.callback_count { return Err(format!("runtime reported {} row clicks and script received {}", actual.click_count, probe.callback_count)); }
        if let Some(expected) = &self.last_click {
            if probe.last_click.as_ref() != Some(expected) { return Err(format!("expected row callback {expected:?}, got {:?}", probe.last_click)); }
            println!("VirtualList row callback {}", serde_json::json!({"frame": id, "click": probe.last_click}));
        }
        if let Some(guard) = &self.guard_hit {
            let entity = named(world, guard)?;
            if world.resource::<CanvasRuntime>().click_count(entity) != 1 { return Err(format!("expected exactly one click on {guard}")); }
            println!("VirtualList guard hit {}", serde_json::json!({"frame": id, "guard_hit": guard}));
        }
        let mut identity = |key: &str| -> Result<_, String> {
            world.query::<(Entity, &VirtualListRowInstance, &SceneActive)>().iter(world)
                .find_map(|(entity, row, active)| (active.0 && row.list_owner == owner && row.bound_key.as_ref().is_some_and(|bound| bound.0 == key))
                    .then(|| (key.to_owned(), entity, row.generation)))
                .ok_or_else(|| format!("missing active row {key}"))
        };
        if self.preserve_pin {
            let saved = probe.pin.as_ref().ok_or("missing pinned row identity")?;
            if *saved != identity(&saved.0)? { return Err(format!("reorder replaced the captured row {}", saved.0)); }
        }
        if let Some(key) = &self.pin_key { probe.pin = Some(identity(key)?); }
        Ok(())
    }
}
