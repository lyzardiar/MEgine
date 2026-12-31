//! `HostBridge` snapshot lifecycle, invocation bracketing, and staged commit.

use super::{Entity, Invocation, ScriptHostAdapter, Snapshot, SnapshotScratch, StagedOp, World};
use crate::canvas_controls::CanvasDispatch;
use crate::canvas_group::CanvasGroupLayoutChanged;
use crate::canvas_sibling_order::canvas_sibling_order_revision;
use crate::host_api::CanvasControlCommand;
use crate::physics_3d::RaycastScope;
use crate::runtime_api::CanvasLinkLayoutChanged;
use crate::{CanvasValueEvent, MAX_UI_CALLBACK_DEPTH, ScriptCanvasCoordinates};
#[cfg(not(target_arch = "wasm32"))]
use std::cell::Cell;
use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
use std::collections::HashSet;
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct HostBridge {
    #[cfg(not(target_arch = "wasm32"))]
    audio_owner: std::sync::Arc<()>,
    pub(in crate::host_api) current: Rc<RefCell<Option<Invocation>>>,
    pub(crate) asset_reads: Rc<RefCell<crate::asset_reads::Queue>>,
    pub(crate) timer_callbacks: Rc<RefCell<crate::mailbox::Callbacks>>,
    pub(crate) async_loads: Rc<RefCell<crate::async_load::Queue>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::host_api) read_only: Rc<Cell<bool>>,
    pub(in crate::host_api) raycast_scope: Rc<RaycastScope>,
    pub(in crate::host_api) snapshot: Option<Rc<Snapshot>>,
    recycled_snapshot: Option<Snapshot>,
    scratch: SnapshotScratch,
    next_token: u32,
    canvas_dispatch: Option<CanvasDispatch>,
    canvas_events: Vec<CanvasValueEvent>,
    warned_canvas_groups: HashSet<(Option<(u64, u32)>, u64)>,
}

#[derive(Default)]
pub(crate) struct CommitOutcome {
    pub active_changed: bool,
    pub canvas_depth_exceeded: bool,
    pub missing_canvas_groups: Vec<Entity>,
}

impl HostBridge {
    pub(crate) fn with_raycast<R>(&self, world: &World, adapter: &dyn ScriptHostAdapter, run: impl FnOnce() -> R) -> R {
        self.raycast_scope.run(world, adapter, run)
    }

    pub fn invalidate_snapshot(&mut self) {
        if let Some(snapshot) = self.snapshot.take()
            && let Ok(mut recycled) = Rc::try_unwrap(snapshot)
        {
            recycled.clear_for_reuse();
            self.recycled_snapshot = Some(recycled);
        }
    }

    pub fn replace_canvas_dispatch(&mut self, dispatch: Option<CanvasDispatch>) -> Option<CanvasDispatch> {
        std::mem::replace(&mut self.canvas_dispatch, dispatch)
    }

    pub fn drain_canvas_events(&mut self) -> Vec<CanvasValueEvent> { std::mem::take(&mut self.canvas_events) }

    pub fn begin(&mut self, world: &mut World, adapter: &dyn ScriptHostAdapter, entity: Option<Entity>) -> u32 {
        let canvas_rev = world.get_resource::<crate::ScriptCanvasCoordinates>().map(ScriptCanvasCoordinates::revision);
        let queue = world.get_resource::<crate::SceneSwitchQueue>();
        if self.snapshot.as_ref().is_some_and(|snapshot| match (queue, &snapshot.session_values) {
            (Some(q), Some(values)) => q.is_tearing_down() != snapshot.scene_tearing_down || !q.session_values.same_snapshot(values),
            (None, None) => false,
            _ => true,
        }) {
            self.invalidate_snapshot();
        }
        if self.snapshot.as_ref().is_some_and(|snapshot| snapshot.canvas_coordinates.as_ref().map(ScriptCanvasCoordinates::revision) != canvas_rev || snapshot.sibling_revision != canvas_sibling_order_revision(world)) {
            self.invalidate_snapshot();
        }
        let snapshot = match self.snapshot.as_ref() {
            Some(existing) => existing.clone(),
            None => {
                let mut next = self.recycled_snapshot.take().unwrap_or_default();
                next.capture_into(world, adapter, &mut self.scratch);
                let rc = Rc::new(next);
                self.snapshot = Some(rc.clone());
                rc
            }
        };
        let token = self.begin_snapshot(snapshot, entity);
        self.capture_actions(world);
        token
    }

    pub(in crate::host_api) fn begin_snapshot(&mut self, snapshot: Rc<Snapshot>, entity: Option<Entity>) -> u32 {
        let token = self.next_token.checked_add(1).expect("script bridge token exhausted");
        self.next_token = token;
        let invocation = Invocation {
            #[cfg(not(target_arch = "wasm32"))]
            audio_owner: std::sync::Arc::downgrade(&self.audio_owner),
            staged_session: None,
            #[cfg(target_arch = "wasm32")]
            staged_web_one_shots: 0,
            token, entity, mail_slot: None, assets: Default::default(), canvas_coordinates: snapshot.canvas_coordinates.clone(), snapshot, ops: Vec::new(), invalid: None, logs: Vec::new(), staged_particle_emits: 0,
            #[cfg(not(target_arch = "wasm32"))]
            virtual_list_keys: HashMap::new(),
            actions: crate::host_api::actions::ActionTransaction::default(),
            #[cfg(not(target_arch = "wasm32"))]
            reload: None,
        };
        debug_assert!(self.current.borrow().is_none());
        *self.current.borrow_mut() = Some(invocation);
        token
    }

    pub fn commit(&mut self, invocation: Invocation, world: &mut World, adapter: &dyn ScriptHostAdapter, slot_key: Option<(u64, u32)>) -> CommitOutcome {
        invocation.actions.commit(world);
        let Invocation { snapshot, ops, assets, .. } = invocation;
        assets.commit();
        drop(snapshot);
        if ops.is_empty() { return CommitOutcome::default(); }
        let mut outcome = CommitOutcome::default();
        let mut dispatch = self.canvas_dispatch.clone();
        let mut cached = self.snapshot.as_mut().and_then(Rc::get_mut);
        let mut invalidate_snapshot = cached.is_none();
        let mut canvas_group_changed = false;
        let mut layout_changed = world.get_resource::<CanvasLinkLayoutChanged>().map(|changed| changed.0);
        for op in ops {
            #[cfg(not(target_arch = "wasm32"))]
            if let StagedOp::FramePacing(settings) = op {
                if let Some(mut runtime) = world.get_resource_mut::<crate::frame_pacing_api::FramePacingRuntime>() {
                    runtime.0 = settings;
                    if let Some(snapshot) = cached.as_deref_mut() { snapshot.frame_pacing = Some(settings); }
                }
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let StagedOp::QualityLevel(level) = op {
                let updated = world
                    .get_resource_mut::<crate::quality_api::QualityRuntime>()
                    .and_then(|mut runtime| runtime.0.set_active_level(level).then(|| runtime.0.clone()));
                if let Some(settings) = updated {
                    if let Some(snapshot) = cached.as_deref_mut() {
                        snapshot.quality = Some(settings.clone());
                    }
                    adapter.apply_quality_level(world, &settings);
                }
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let StagedOp::VirtualList(list, command) = op {
                use crate::virtual_list_api::{VirtualListCallbackCause, VirtualListCommand, VirtualListScriptQueue, VirtualListScrollRequest};
                let cause = VirtualListCallbackCause(dispatch.clone().unwrap_or_default());
                if let VirtualListCommand::Scroll(target) = command {
                    world.get_resource_or_init::<VirtualListScriptQueue>().record_scroll(VirtualListScrollRequest { list, target, cause });
                } else if adapter.apply_virtual_list(world, list, command) {
                    world.get_resource_or_init::<VirtualListScriptQueue>().record_data_change(list, cause);
                }
                continue;
            }
            if let StagedOp::SceneSession(values) = op {
                if let Some(mut queue) = world.get_resource_mut::<crate::SceneSwitchQueue>() && !queue.is_tearing_down() {
                    if let Some(snapshot) = cached.as_deref_mut() { snapshot.session_values = Some(values.clone()); }
                    queue.commit_values(values);
                }
            } else if let StagedOp::Locale(tag) = op {
                if let Some(mut runtime) = world.get_resource_mut::<crate::localization_api::LocalizationRuntime>() {
                    runtime.set_locale(&tag);
                    if let Some(snapshot) = cached.as_deref_mut() { snapshot.language = runtime.snapshot(); }
                }
            } else if let StagedOp::MoveSibling(command) = op {
                if command.commit(world, adapter) {
                    cached = None;
                    invalidate_snapshot = true;
                    if let Some(changed) = &mut layout_changed { *changed = true; }
                }
            } else if let StagedOp::Canvas(entity, command, notify) = op {
                let replaces_options = matches!(command, CanvasControlCommand::SetDropdownOptions(_));
                let changes = adapter.apply_canvas_control(world, entity, command);
                if let Some(changed) = &mut layout_changed { *changed |= replaces_options || !changes.is_empty(); }
                // A group write can change controls other than the command's target.
                cached = None;
                invalidate_snapshot = true;
                if !notify || changes.is_empty() { continue; }
                let parent = dispatch.get_or_insert_with(CanvasDispatch::default);
                if parent.depth >= MAX_UI_CALLBACK_DEPTH {
                    outcome.canvas_depth_exceeded |= parent.first_overflow();
                } else {
                    let child = CanvasDispatch { depth: parent.depth + 1, warned: parent.warned.clone() };
                    self.canvas_events.extend(changes.into_iter().map(|change| CanvasValueEvent::with_dispatch(change, child.clone())));
                }
            } else if let StagedOp::CanvasGroup(entity, write) = op {
                match adapter.apply_canvas_group(world, entity, write) {
                    Some(true) => {
                        canvas_group_changed = true;
                        if let Some(state) = cached.as_deref_mut().and_then(|snapshot| snapshot.entities.get_mut(&entity)) {
                            state.canvas_group = adapter.get_canvas_group(world, entity);
                        }
                    }
                    Some(false) => {}
                    None if world.get_entity(entity).is_ok() && self.warned_canvas_groups.insert((slot_key, entity.to_bits())) => outcome.missing_canvas_groups.push(entity),
                    None => {}
                }
            } else {
                let entity = cached.as_deref_mut().and_then(|snapshot| snapshot.entities.get_mut(&op.target()?));
                outcome.active_changed |= op.commit(world, adapter, entity, layout_changed.as_mut().filter(|changed| !**changed));
            }
        }
        if canvas_group_changed { world.get_resource_or_init::<CanvasGroupLayoutChanged>().0 = true; }
        if let Some(changed) = layout_changed {
            world.resource_mut::<CanvasLinkLayoutChanged>().0 = changed || canvas_group_changed || outcome.active_changed;
        }
        if outcome.active_changed || invalidate_snapshot { self.invalidate_snapshot(); }
        outcome
    }

    pub(crate) fn revoke_slot_work(&self, key: crate::lifecycle::SlotKey) {
        self.asset_reads.borrow_mut().revoke(key);
        self.timer_callbacks.borrow_mut().retain(|_, (owner, _)| *owner != key);
    }

    pub(crate) fn set_asset_slot(&mut self, key: crate::lifecycle::SlotKey, sources: Option<crate::ScriptAssetSources>, update: u64) {
        if let Some(invocation) = self.current.borrow_mut().as_mut() { invocation.assets.set_scope(&self.asset_reads, key, sources, update); }
    }

    pub(crate) fn set_mail_slot(&mut self, key: crate::lifecycle::SlotKey) {
        if let Some(invocation) = self.current.borrow_mut().as_mut() { invocation.mail_slot = Some(key); }
    }

    pub fn finish(&self) -> Invocation {
        self.current.borrow_mut().take().expect("script invocation was started")
    }

    pub(in crate::host_api) fn capture_actions(&self, world: &World) {
        if let Some(state) = world.get_resource::<crate::ScriptActionState>() {
            self.current.borrow_mut().as_mut().expect("active invocation").actions.capture(state);
        }
    }
}
