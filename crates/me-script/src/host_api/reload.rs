//! Host transaction for one dependency group. The swap owner checks its session,
//! revision and slot membership before preparing this batch for publication.

#[cfg(test)]
mod tests;

use super::{Invocation, LOGS_PER_FRAME, MAX_TEXT_BYTES, ScriptHostAdapter, ScriptTime, Snapshot, StagedOp};
use crate::{QuickJsVm, ScriptFault, ScriptFaultKind, ScriptLogLevel, ScriptLogOrigin, session::ScriptDiagnostics};
use me_ecs::{Entity, LocalTransform, World, bevy_ecs::world::WorldId};
use rquickjs::{Runtime, promise::PromiseHookType};
use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc};

const MAX_BATCH_ENTRIES: usize = 4096;
const MAX_BATCH_BYTES: usize = 1024 * 1024;

#[derive(Default)]
pub(super) struct ReloadValues {
    pub(super) transform: Option<LocalTransform>,
    pub(super) text: Option<String>,
    pub(super) order: Option<i32>,
    pub(super) color: Option<[f32; 4]>,
}

#[derive(Default)]
pub(super) struct Overlay {
    pub(super) particle_emits: usize,
    values: HashMap<Entity, ReloadValues>,
    entries: usize,
    bytes: usize,
}

impl Overlay {
    pub(super) fn get(&self, entity: Entity) -> Option<&ReloadValues> { self.values.get(&entity) }

    fn reserve(&mut self, bytes: usize) -> Result<(), &'static str> {
        if self.entries >= MAX_BATCH_ENTRIES || bytes > MAX_BATCH_BYTES - self.bytes {
            return Err("reload host batch exceeds its entry or byte limit");
        }
        self.entries += 1;
        self.bytes += bytes;
        Ok(())
    }

    pub(super) fn stage(&mut self, op: &StagedOp, snapshot: &Snapshot) -> Result<(), &'static str> {
        let target = op.target().ok_or("reload write requires a live entity target")?;
        let baseline = snapshot.entities.get(&target).ok_or("reload write target no longer exists")?;
        let bytes = match op {
            StagedOp::Position(..) | StagedOp::Transform(..) if baseline.transform.is_some() => 0,
            StagedOp::Text(_, text) if baseline.text.is_some() => text.len(),
            StagedOp::SpriteOrder(..) if baseline.sprite_order.is_some() => 0,
            StagedOp::SpriteColor(..) if baseline.sprite_color.is_some() => 0,
            _ => return Err("reload write target is missing the required component"),
        };
        self.reserve(bytes)?;
        let pending = self.values.entry(target).or_default();
        match *op {
            StagedOp::Position(_, position) => {
                let mut transform = pending.transform.or(baseline.transform).expect("transform was validated");
                transform.translation = position;
                pending.transform = Some(transform);
            }
            StagedOp::Transform(_, transform) => pending.transform = Some(transform),
            StagedOp::Text(_, ref text) => pending.text = Some(text.clone()),
            StagedOp::SpriteOrder(_, order) => pending.order = Some(order),
            StagedOp::SpriteColor(_, color) => pending.color = Some(color),
            _ => unreachable!("reload operation was validated"),
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(super) enum ReloadAccess {
    Candidate(Rc<RefCell<Overlay>>),
    Module,
    Retirement,
}

impl ReloadAccess {
    pub(super) fn overlay(&self) -> Option<&RefCell<Overlay>> {
        match self { Self::Candidate(overlay) => Some(overlay), _ => None }
    }

    pub(super) fn check(&self, op: &str, write: bool) -> Result<(), &'static str> {
        if matches!(op, "raycast2D" | "raycast3D") { return Err("reload callbacks require snapshot reads; live raycasts are unavailable"); }
        if matches!(op, "getGravity2D" | "getGravity3D" | "getBodyVelocity3D") {
            return Err("reload callbacks require snapshot reads; live physics reads are unavailable");
        }
        if matches!(op, "shapeCast3D" | "overlapShape3D" | "hasCharacterController3D" | "getCharacterMovement3D") {
            return Err("reload callbacks require snapshot reads; live 3D physics reads are unavailable");
        }
        if op == "boxCast2D" { return Err("reload callbacks require snapshot reads; live box casts are unavailable"); }
        if op == "overlapCapsule2D" { return Err("reload callbacks require snapshot reads; live capsule overlaps are unavailable"); }
        if op == "capsuleCast2D" { return Err("reload callbacks require snapshot reads; live capsule casts are unavailable"); }
        if matches!(op, "colliderDistanceRef2D" | "colliderDistance2D") { return Err("reload callbacks require snapshot reads; live collider distance queries are unavailable"); }
        if op == "overlapPoint2D" { return Err("reload callbacks require snapshot reads; live point overlaps are unavailable"); }
        if op == "getContacts2D" { return Err("reload callbacks require snapshot reads; live contacts are unavailable"); }
        if op == "getColliderRef2D" { return Err("reload callbacks require snapshot reads; live collider references are unavailable"); }
        if op == "hasComponent" { return Err("UnavailableDuringReload"); }
        if crate::wave12_api::handles(op) { return Err("live AI/vehicle/cloth/soft-body APIs are unavailable during hot reload"); }
        if crate::wave13_api::handles(op) { return Err("live multiplayer/DLC APIs are unavailable during hot reload"); }
        if op.starts_with("audio.") && !write { return Err("live audio reads are unavailable during hot reload"); }
        let log = matches!(op, "info" | "warn" | "error");
        if !write && !log { return Ok(()); }
        match self {
            Self::Module => Err("host writes and logs are disabled during reload module preparation"),
            Self::Retirement => Err("host writes and logs are disabled during reload retirement"),
            Self::Candidate(_) if log || matches!(op, "emitParticles2D" | "setPosition" | "setTransform" | "setText" | "setSpriteOrder" | "setSpriteColor") => Ok(()),
            Self::Candidate(_) => Err("operation is not supported in a reload host batch"),
        }
    }
}

impl Invocation {
    pub(crate) fn is_reload_candidate(&self) -> bool { matches!(self.reload, Some(ReloadAccess::Candidate(_))) }

    pub(super) fn stage_reload_write(&mut self, op: Option<&StagedOp>) -> Result<(), &'static str> {
        let Some(overlay) = self.reload.as_ref().and_then(ReloadAccess::overlay) else { return Ok(()); };
        overlay.borrow_mut().stage(op.ok_or("reload write requires a live entity target")?, &self.snapshot)
    }

    pub(super) fn stage_reload_log(&self, bytes: usize) -> Result<(), &'static str> {
        let Some(overlay) = self.reload.as_ref().and_then(ReloadAccess::overlay) else { return Ok(()); };
        if bytes > MAX_TEXT_BYTES || self.logs.len() >= LOGS_PER_FRAME { return Err("reload callback exceeds its log limit"); }
        overlay.borrow_mut().reserve(bytes)
    }
}

/// Owns the baseline, ordered patches and logs. A failed stage poisons the
/// entire batch, even if the caller catches the fault and attempts publication.
#[allow(dead_code, reason = "consumed by the companion hot-reload slot swap")]
pub(crate) struct ReloadHostBatch {
    world_id: WorldId,
    time: ScriptTime,
    baseline: Rc<Snapshot>,
    overlay: Rc<RefCell<Overlay>>,
    writes: Vec<StagedOp>,
    assets: Vec<crate::asset_reads::Transaction>,
    logs: Vec<(ScriptLogOrigin, Vec<(ScriptLogLevel, String)>)>,
    failure: Option<ScriptFault>,
}

#[allow(dead_code, reason = "consumed by the companion hot-reload slot swap")]
impl ReloadHostBatch {
    pub(crate) fn new(world: &mut World, adapter: &dyn ScriptHostAdapter) -> Self {
        Self { world_id: world.id(), time: ScriptTime::read(world), baseline: Rc::new(Snapshot::capture(world, adapter)),
            overlay: Rc::default(), writes: Vec::new(), assets: Vec::new(), logs: Vec::new(), failure: None }
    }

    /// Run module evaluation, schema extraction or instance preparation with
    /// only snapshot reads available. A caught host-write error still fails.
    pub(crate) fn run_module<T>(&mut self, vm: &mut QuickJsVm, path: &str, run: impl FnOnce(&mut QuickJsVm) -> Result<T, ScriptFault>) -> Result<T, ScriptFault> {
        self.run(vm, path, None, ReloadAccess::Module, |vm, _| run(vm)).map(|(value, _)| value)
    }

    /// Stage one initialization callback, preserving its original log metadata.
    pub(crate) fn run_callback<T>(&mut self, vm: &mut QuickJsVm, origin: ScriptLogOrigin, run: impl FnOnce(&mut QuickJsVm, u32) -> Result<T, ScriptFault>) -> Result<T, ScriptFault> {
        let (value, invocation) = self.run(vm, &origin.script_path, origin.entity(), ReloadAccess::Candidate(self.overlay.clone()), run)?;
        self.writes.extend(invocation.ops);
        if !invocation.assets.is_empty() { self.assets.push(invocation.assets); }
        if !invocation.logs.is_empty() { self.logs.push((origin, invocation.logs)); }
        Ok(value)
    }

    fn run<T>(&mut self, vm: &mut QuickJsVm, path: &str, entity: Option<Entity>, access: ReloadAccess, run: impl FnOnce(&mut QuickJsVm, u32) -> Result<T, ScriptFault>) -> Result<(T, Invocation), ScriptFault> {
        if let Some(fault) = &self.failure { return Err(fault.clone()); }
        let result = guarded(vm, self.baseline.clone(), path, entity, access, run);
        if let Err(fault) = &result { self.failure = Some(fault.clone()); }
        result
    }

    /// Run all other fallible swap checks before this call. The returned value
    /// keeps the verified world exclusively borrowed until publication.
    pub(crate) fn prepare<'a>(self, world: &'a mut World, adapter: &'a dyn ScriptHostAdapter, path: &str) -> Result<PreparedReloadHostBatch<'a>, ScriptFault> {
        if let Some(fault) = self.failure { return Err(fault); }
        if world.id() != self.world_id || ScriptTime::read(world) != self.time || Snapshot::capture(world, adapter) != *self.baseline {
            return Err(ScriptFault::new(ScriptFaultKind::RuntimeException, path, "reload host world baseline changed"));
        }
        Ok(PreparedReloadHostBatch { world, adapter, writes: self.writes, assets: self.assets, logs: self.logs })
    }
}

#[allow(dead_code, reason = "consumed by the companion hot-reload slot swap")]
pub(crate) struct PreparedReloadHostBatch<'a> {
    world: &'a mut World,
    adapter: &'a dyn ScriptHostAdapter,
    writes: Vec<StagedOp>,
    assets: Vec<crate::asset_reads::Transaction>,
    logs: Vec<(ScriptLogOrigin, Vec<(ScriptLogLevel, String)>)>,
}

impl PreparedReloadHostBatch<'_> {
    /// Patches and slot table publish on the owning thread without callbacks in
    /// between. Invalidate any live VM snapshot caches in `replace_slots`.
    #[allow(dead_code, reason = "consumed by the companion hot-reload slot swap")]
    pub(crate) fn publish(self, diagnostics: &mut ScriptDiagnostics, replace_slots: impl FnOnce(&mut World)) {
        for write in self.writes { write.commit(self.world, self.adapter, None, None); }
        replace_slots(self.world);
        for transaction in self.assets { transaction.commit(); }
        for (origin, logs) in self.logs { diagnostics.publish_callback_logs(&origin, logs); }
    }
}

/// Retire after publication using a fresh world snapshot. The caller reports
/// faults without changing the published generation or requesting a pause.
#[allow(dead_code, reason = "consumed by the companion hot-reload slot swap")]
pub(crate) fn retire_read_only<T>(vm: &mut QuickJsVm, world: &mut World, adapter: &dyn ScriptHostAdapter, origin: &ScriptLogOrigin, run: impl FnOnce(&mut QuickJsVm, u32) -> Result<T, ScriptFault>) -> Result<T, ScriptFault> {
    guarded(vm, Rc::new(Snapshot::capture(world, adapter)), &origin.script_path, origin.entity(), ReloadAccess::Retirement, run).map(|(value, _)| value)
}

fn guarded<T>(vm: &mut QuickJsVm, snapshot: Rc<Snapshot>, path: &str, entity: Option<Entity>, access: ReloadAccess, run: impl FnOnce(&mut QuickJsVm, u32) -> Result<T, ScriptFault>) -> Result<(T, Invocation), ScriptFault> {
    let host = &mut vm.script.host;
    assert!(host.current.borrow().is_none(), "reload host scope must start outside a callback");
    let token = host.begin_snapshot(snapshot, entity);
    host.current.borrow_mut().as_mut().expect("active reload scope").reload = Some(access.clone());
    let scope = InvocationScope(host.current.clone());
    let pending_before = matches!(access, ReloadAccess::Retirement) && vm.is_job_pending();
    let promises = PromiseScope::new(vm.runtime());
    let result = run(vm, token);
    let invocation = scope.0.borrow_mut().take().expect("reload scope must own its invocation");
    // Synchronous module evaluation creates and fulfills internal promises.
    // Initialization and retirement callbacks have no such internal promises.
    let async_work = promises.observed(matches!(access, ReloadAccess::Module)) || (!pending_before && vm.is_job_pending());
    let value = result?;
    let fault_kind = if matches!(access, ReloadAccess::Module) { ScriptFaultKind::ModuleEval } else { ScriptFaultKind::RuntimeException };
    if let Some(reason) = invocation.invalid() { return Err(ScriptFault::new(fault_kind, path, reason)); }
    if async_work { return Err(ScriptFault::new(fault_kind, path, "asynchronous work is forbidden during hot reload")); }
    Ok((value, invocation))
}

struct InvocationScope(Rc<RefCell<Option<Invocation>>>);

impl Drop for InvocationScope {
    fn drop(&mut self) { self.0.borrow_mut().take(); }
}

struct PromiseScope {
    runtime: Runtime,
    activity: Rc<Cell<(bool, usize)>>,
}

impl PromiseScope {
    fn new(runtime: &Runtime) -> Self {
        let activity = Rc::new(Cell::new((false, 0usize)));
        let listener = activity.clone();
        runtime.set_promise_hook(Some(Box::new(move |_, event, _, _| {
            let (_, unresolved) = listener.get();
            let unresolved = match event {
                PromiseHookType::Init => unresolved + 1,
                PromiseHookType::Resolve => unresolved.saturating_sub(1),
                _ => unresolved,
            };
            listener.set((true, unresolved));
        })));
        Self { runtime: runtime.clone(), activity }
    }

    fn observed(&self, module: bool) -> bool {
        let (observed, unresolved) = self.activity.get();
        if module { unresolved != 0 } else { observed }
    }
}

impl Drop for PromiseScope {
    fn drop(&mut self) { self.runtime.set_promise_hook(None); }
}
