//! Active script callback invocation buffer and canvas layout flush helpers.

use super::{Entity, Snapshot, StagedOp};
use crate::physics_3d::RaycastScope;
use crate::scene_switch::SceneSessionValues;
use crate::{ScriptCanvasCoordinates, ScriptCanvasLayoutSource, ScriptLogLevel};
use me_ecs::LocalTransform;
use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub(crate) struct Invocation {
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::host_api) audio_owner: std::sync::Weak<()>,
    pub(super) staged_session: Option<usize>,
    pub(in crate::host_api) staged_particle_emits: usize,
    #[cfg(target_arch = "wasm32")]
    pub(in crate::host_api) staged_web_one_shots: usize,
    pub(crate) token: u32,
    pub(crate) entity: Option<Entity>,
    pub(in crate::host_api) mail_slot: Option<crate::lifecycle::SlotKey>,
    pub(crate) assets: crate::asset_reads::Transaction,
    pub(crate) snapshot: Rc<Snapshot>,
    pub(super) canvas_coordinates: Option<ScriptCanvasCoordinates>,
    pub(crate) ops: Vec<StagedOp>,
    pub(crate) invalid: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::host_api) virtual_list_keys: HashMap<Entity, HashSet<String>>,
    pub(in crate::host_api) actions: crate::host_api::actions::ActionTransaction,
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::host_api) reload: Option<crate::host_api::reload::ReloadAccess>,
    pub logs: Vec<(ScriptLogLevel, String)>,
}

impl Invocation {
    pub fn invalid(&self) -> Option<&str> { self.invalid.as_deref() }
    pub fn operation_count(&self) -> usize { self.ops.len() }

    fn scene_values(&self) -> Option<&SceneSessionValues> {
        if let Some(StagedOp::SceneSession(values)) = self.staged_session.and_then(|index| self.ops.get(index)) {
            return Some(values);
        }
        self.snapshot.session_values.as_ref()
    }

    pub(in crate::host_api) fn scene_value(&self, key: &str) -> Option<&str> {
        self.scene_values()?.get(key)
    }

    pub(in crate::host_api) fn set_scene_value(&mut self, key: &str, value: Option<&str>) -> bool {
        self.edit_scene_values(|values| values.set(key, value))
    }

    pub(in crate::host_api) fn local_value(&self, key: &str) -> Option<&str> {
        self.scene_values()?.local.get(key)
    }

    pub(in crate::host_api) fn local_keys(&self) -> Vec<String> {
        self.scene_values().map(|values| values.local.keys()).unwrap_or_default()
    }

    pub(in crate::host_api) fn set_local_value(&mut self, key: &str, value: Option<&str>) -> bool {
        self.edit_scene_values(|values| values.local.set(key, value))
    }

    pub(in crate::host_api) fn clear_local_values(&mut self) -> bool {
        self.edit_scene_values(|values| { values.local.clear(); true })
    }

    fn edit_scene_values(&mut self, change: impl FnOnce(&mut SceneSessionValues) -> bool) -> bool {
        if self.snapshot.scene_tearing_down { return false; }
        #[cfg(not(target_arch = "wasm32"))]
        if self.reload.is_some() { return false; }
        if let Some(StagedOp::SceneSession(values)) = self.staged_session.and_then(|index| self.ops.get_mut(index)) {
            return change(values);
        }
        let Some(mut values) = self.snapshot.session_values.clone() else { return false; };
        if !change(&mut values) { return false; }
        self.staged_session = Some(self.ops.len());
        self.ops.push(StagedOp::SceneSession(values));
        true
    }

    pub(in crate::host_api) fn canvas_geometry(&self, target: Option<Entity>) -> Option<(Entity, ScriptCanvasCoordinates)> {
        let entity = target.filter(|entity| self.snapshot.entities.contains_key(entity))?;
        Some((entity, self.canvas_coordinates.clone()?))
    }

    pub(in crate::host_api) fn scroll_rect(&self, scope: &RaycastScope, target: Option<Entity>) -> Option<(crate::ScriptScrollRectBinding, [f64; 2])> {
        let (entity, geometry) = self.canvas_geometry(target)?;
        let (binding, value) = geometry.scroll(entity)?;
        scope.read(|world, _| world.get_resource::<ScriptCanvasLayoutSource>()
            .is_some_and(|source| source.validate_scroll(world, binding))).filter(|valid| *valid)?;
        Some((binding, value))
    }

    pub(in crate::host_api) fn stage_scroll_rect(&mut self, scope: &RaycastScope, target: Option<Entity>, value: Option<[f64; 2]>) -> bool {
        let Some(value) = value.filter(|value| value.iter().all(|axis| axis.is_finite())) else { return false; };
        let Some((binding, _)) = self.scroll_rect(scope, target) else { return false; };
        self.ops.push(StagedOp::ScrollRect(binding, value));
        true
    }

    pub(in crate::host_api) fn request_scene_switch(&mut self, target: impl FnOnce() -> Option<crate::SceneSwitchTarget>) -> bool {
        if self.snapshot.scene_tearing_down {
            tracing::warn!("SceneSwitchIgnoredDuringTeardown");
            return false;
        }
        if self.snapshot.scene.is_none() { return false; }
        #[cfg(not(target_arch = "wasm32"))]
        if self.reload.is_some() { return false; }
        let Some(target) = target() else { return false; };
        self.ops.push(StagedOp::RequestSceneSwitch(target));
        true
    }

    pub fn stage_pod(&mut self, bytes: &[u8]) -> Result<usize, crate::ScriptError> {
        use me_ecs::{OP_SET_LOCAL_POSITION, OP_SET_LOCAL_TRANSFORM, SetPositionCommand, SetTransformCommand};
        let mut reader = me_base::PodCommandReader::new(bytes);
        let mut count = 0;
        while let Some((header, payload)) = reader.next_frame()? {
            let entity = |lo, hi| Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32));
            let (target, operation) = match header.opcode {
                OP_SET_LOCAL_POSITION => {
                    let cmd = me_base::PodCommandReader::decode_pod::<SetPositionCommand>(payload)?;
                    validate_transform(cmd.translation)?;
                    let Some(target) = entity(cmd.entity_lo, cmd.entity_hi) else { continue; };
                    (target, StagedOp::Position(target, cmd.translation))
                }
                OP_SET_LOCAL_TRANSFORM => {
                    let cmd = me_base::PodCommandReader::decode_pod::<SetTransformCommand>(payload)?;
                    validate_transform(cmd.transform.translation.into_iter().chain(cmd.transform.rotation).chain(cmd.transform.scale))?;
                    let Some(target) = entity(cmd.entity_lo, cmd.entity_hi) else { continue; };
                    let transform = LocalTransform { _pad0: 0.0, _pad1: 0.0, ..cmd.transform };
                    (target, StagedOp::Transform(target, transform))
                }
                _ => continue,
            };
            if self.snapshot.entities.get(&target).is_some_and(|entity| entity.transform.is_some()) {
                self.ops.push(operation);
                count += 1;
            }
        }
        Ok(count)
    }
}

impl Snapshot {
    pub(in crate::host_api) fn canvas_raycast_all(&self, point: Option<[f64; 2]>) -> Vec<crate::CanvasRaycastHit> {
        // Invocation.canvas_coordinates may have been replaced by a temporary layout flush.
        self.canvas_coordinates.as_ref().zip(finite_canvas_point(point))
            .map_or_else(Vec::new, |(geometry, point)| geometry.raycast_all(point))
    }
}

fn finite_canvas_point(point: Option<[f64; 2]>) -> Option<[f32; 2]> {
    let point = point?.map(|value| value as f32);
    point.into_iter().all(f32::is_finite).then_some(point)
}

pub(in crate::host_api) fn canvas_point(geometry: Option<(Entity, ScriptCanvasCoordinates)>, point: Option<[f64; 2]>) -> Option<([f32; 2], bool)> {
    let (entity, geometry) = geometry?;
    geometry.query(entity, finite_canvas_point(point)?)
}

pub(in crate::host_api) fn flush_canvas_layout(current: &RefCell<Option<Invocation>>, token: u32, scope: &RaycastScope, allow: bool) -> Option<&'static str> {
    let flush = || solve_canvas_layout(current, token, scope, allow);
    #[cfg(feature = "canvas-layout-replay")]
    return crate::canvas_layout_replay::record_flush(flush, |target| {
        let active = current.borrow();
        let (entity, geometry) = active.as_ref().filter(|invocation| token == 0 || invocation.token == token)?.canvas_geometry(Some(target))?;
        geometry.rect(entity)
    });
    #[cfg(not(feature = "canvas-layout-replay"))]
    flush()
}

fn solve_canvas_layout(current: &RefCell<Option<Invocation>>, token: u32, scope: &RaycastScope, allow: bool) -> Option<&'static str> {
    let token = {
        let active = current.borrow();
        let invocation = active.as_ref().filter(|invocation| token == 0 || invocation.token == token)?;
        #[cfg(not(target_arch = "wasm32"))]
        if invocation.reload.is_some() { return Some("unavailable"); }
        invocation.token
    };
    if !allow { return Some("unavailable"); }
    Some(scope.read(|world, _| {
        if world.get_resource::<crate::SceneSwitchQueue>().is_some_and(|queue| queue.is_tearing_down()) { return "unavailable"; }
        let Some(source) = world.get_resource::<ScriptCanvasLayoutSource>() else { return "unavailable"; };
        let Some(_guard) = source.try_enter() else { return "reentrant"; };
        let (text, previous) = {
            let active = current.borrow();
            let invocation = active.as_ref().expect("the synchronous callback is active");
            let text = invocation.ops.iter().filter_map(|op| match op {
                StagedOp::Text(entity, text) => Some((*entity, text.clone())),
                _ => None,
            }).collect::<Vec<_>>();
            (text, invocation.canvas_coordinates.clone())
        };
        // A nested query observes the completed version while the candidate is being solved.
        match source.solve(world, &text, previous.as_ref()) {
            Ok(Some(candidate)) => {
                let mut active = current.borrow_mut();
                let invocation = active.as_mut().filter(|invocation| invocation.token == token)
                    .expect("the synchronous callback is active");
                invocation.canvas_coordinates = Some(candidate);
                "fresh"
            }
            Ok(None) => "unchanged",
            Err(()) => "failed",
        }
    }).unwrap_or("unavailable"))
}

fn validate_transform(values: impl IntoIterator<Item = f32>) -> Result<(), crate::ScriptError> {
    if values.into_iter().all(f32::is_finite) { return Ok(()); }
    Err(crate::ScriptError::Js("non-finite transform".into()))
}
