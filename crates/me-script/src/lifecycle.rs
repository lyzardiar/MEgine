use crate::{
    PlatformScriptVm, ScriptPhysicsEventCursor3D, ScriptAssetSources, ScriptComponents, ScriptFault, ScriptFaultKind, ScriptFieldEntry, ScriptFieldValue,
    ScriptHostAdapter, ScriptLogLevel, ScriptLogOrigin, ScriptSchema, ScriptSlot, ScriptSourceLoader,
    host_api::ScriptTime,
    asset_reads::{COMPLETIONS_PER_UPDATE, CompletionPlan},
    mailbox::{Delivery, Mailbox},
    session::{ExecutionOrder, ScriptDiagnostics, fault_origin, finish_callback, is_unassigned, origin, slot_origin, stage_index, to_fault},
    vm_runtime::{Behavior, Instance},
    callback::{FieldResolver, Hook, ResolvedField, SlotArgs, SlotCallback},
};
use me_base::AssetGuid;
use me_project::script_order::ScriptLifecycleStage;
use crate::{ScriptAnimationEventDispatch, ScriptAnimationEventSlotOutcome, ScriptAnimationEventSlotResult};
use me_ecs::{Entity, HierarchyOrder, SceneHierarchy, World, bevy_ecs::system::SystemState};
use std::{collections::{HashMap, HashSet}, rc::Rc, sync::Arc};
#[cfg(not(target_arch = "wasm32"))]
#[path = "lifecycle/reload.rs"]
mod reload;

#[path = "lifecycle/drag_drop.rs"]
mod drag_drop;
#[cfg(not(target_arch = "wasm32"))]
#[path = "lifecycle/runtime_entities.rs"]
mod runtime_entities;

pub(crate) type SlotKey = (Entity, u32);

pub(crate) fn resolve_data_fields(schema: &ScriptSchema, fields: &mut [ScriptFieldEntry], sources: Option<&ScriptAssetSources>) -> Result<(), ScriptFault> {
    for (definition, field) in schema.fields.iter().zip(fields) {
        let Some(expected) = &definition.data_schema else { continue; };
        let invalid = |reason: &str| ScriptFault::new(ScriptFaultKind::ModuleEval, &schema.module_specifier, format!("Field {}: {reason}", field.name));
        let ScriptFieldValue::AssetRef { guid, path } = &mut field.value else { return Err(invalid("expected a structured data asset reference")); };
        let Some(sources) = sources else {
            if guid.is_none() && path.is_empty() { continue; }
            return Err(invalid("structured script data source is unavailable"));
        };
        let canonical = sources.resolve_data_reference(*guid, path, expected).map_err(|reason| invalid(&reason))?;
        if path.as_str() != canonical { *path = canonical.to_owned(); }
    }
    Ok(())
}

enum SlotCall {
    Skipped,
    MissingHandler,
    Committed { ops: usize, active_changed: bool },
    RolledBack { ops: usize, fault: ScriptFault },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptSlotStatus {
    pub generation: u64,
    pub awake_called: bool,
    pub currently_enabled: bool,
    pub start_called: bool,
    pub fault: Option<ScriptFault>,
    pub fault_origin: Option<ScriptLogOrigin>,
}

struct TrackedSlot {
    assignment: (Option<AssetGuid>, String),
    enabled: bool,
    execution_priority: i32,
    stage_priorities: [i32; 6],
    origin: ScriptLogOrigin,
    status: ScriptSlotStatus,
    instance: Option<(Behavior, Instance)>,
    fields: Vec<ResolvedField>,
    warnings: Vec<String>,
}

impl TrackedSlot {
    fn stage_priority(&self, stage: ScriptLifecycleStage) -> i32 {
        self.stage_priorities[stage_index(stage)]
    }

    fn mark_fault(&mut self, origin: ScriptLogOrigin, fault: ScriptFault) {
        self.status.currently_enabled = false;
        self.status.fault_origin = Some(fault_origin(origin, &fault));
        self.status.fault = Some(fault);
    }

    fn eligible(&self) -> bool {
        self.enabled && self.instance.is_some() && self.status.fault.is_none()
    }
}

pub(crate) struct PlaySession {
    pub adapter: Rc<dyn ScriptHostAdapter>,
    pub loader: Arc<dyn ScriptSourceLoader>,
    pub global_path: String,
    execution_order: ExecutionOrder,
    asset_sources: Option<crate::ScriptAssetSources>,
    asset_update: u64,
    asset_cursor: Option<SlotKey>,
    slots: HashMap<SlotKey, TrackedSlot>,
    // Persistent behavior and instance handles in `slots` drop before their VMs.
    #[cfg(not(target_arch = "wasm32"))]
    domains: HashMap<u64, reload::SlotDomain>,
    order: Vec<SlotKey>,
    reported_module_faults: HashSet<String>,
    physics_event_frame: u64,
    physics_event_cursor: crate::ScriptPhysicsEventCursor2D,
    physics_3d_cursor: ScriptPhysicsEventCursor3D,
    physics_3d_sequence: usize,
}

impl PlaySession {
    pub fn new(adapter: Rc<dyn ScriptHostAdapter>, loader: Arc<dyn ScriptSourceLoader>, execution_order: ExecutionOrder, world: &World) -> Self {
        let mut physics_3d_cursor = ScriptPhysicsEventCursor3D::default();
        adapter.physics_events_3d(world, &mut physics_3d_cursor);
        Self {
            adapter, loader, execution_order, global_path: "mengine:legacy".into(),
            asset_sources: world.get_resource::<crate::ScriptAssetSources>().cloned(), asset_update: 0, asset_cursor: None,
            slots: HashMap::new(), order: Vec::new(), reported_module_faults: HashSet::new(),
            #[cfg(not(target_arch = "wasm32"))]
            domains: HashMap::new(),
            physics_event_frame: ScriptTime::read(world).frame, physics_event_cursor: crate::ScriptPhysicsEventCursor2D::default(), physics_3d_cursor, physics_3d_sequence: 0,
        }
    }

    pub fn status(&self, entity: Entity, slot_id: u32) -> Option<&ScriptSlotStatus> {
        self.slots.get(&(entity, slot_id)).map(|slot| &slot.status)
    }

    pub fn lifecycle_counts(&self) -> (usize, usize) {
        self.slots.values().filter(|slot| slot.instance.is_some()).fold((0, 0), |(instances, running), slot| {
            (instances + 1, running + usize::from(slot.status.start_called && slot.status.currently_enabled && slot.status.fault.is_none()))
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn accumulate_memory_sample(&self, sample: &mut crate::QuickJsMemorySample) {
        for domain in self.domains.values() { domain.vm.accumulate_memory_sample(sample); }
    }

    fn asset_vm<'a>(&'a self, vm: &'a PlatformScriptVm, _generation: u64) -> &'a PlatformScriptVm {
        #[cfg(not(target_arch = "wasm32"))]
        return self.domains.get(&_generation).map_or(vm, |domain| &domain.vm);
        #[cfg(target_arch = "wasm32")]
        vm
    }

    pub(crate) fn debugger_stopped(&self, vm: &PlatformScriptVm) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.domains.values().any(|domain| domain.vm.debugger_stopped()) { return true; }
        vm.debugger_stopped()
    }

    pub fn initialization_fault(&self) -> Option<&ScriptFault> {
        self.order.iter().filter_map(|key| self.slots.get(key)).find_map(|slot| {
            let origin = slot.status.fault_origin.as_ref()?;
            match origin.hook.as_str() {
                "load" | "fields" | "onAwake" | "onEnable" | "onStart" => slot.status.fault.as_ref(),
                _ => None,
            }
        })
    }

    pub fn synchronize(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics) {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.debugger_stopped(vm) { self.apply_runtime_entities(world, vm, diagnostics); }
        self.synchronize_slots(world, vm, diagnostics, None);
    }

    fn synchronize_slots(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entities: Option<&HashSet<Entity>>) {
        if self.debugger_stopped(vm) { return; }
        let selected = |key: SlotKey| entities.is_none_or(|entities| entities.contains(&key.0));
        let slots = world_slots(world);
        let present: HashMap<_, _> = slots.iter().filter(|(_, slot)| !is_unassigned(slot)).map(|(key, slot)| (*key, slot)).collect();
        let previous = self.order.clone();
        for &key in previous.iter().rev().filter(|&&key| selected(key)) {
            let keep = present.get(&key).is_some_and(|slot| {
                self.slots.get(&key).is_some_and(|running| running.assignment.0 == slot.script_guid && running.assignment.1 == slot.script_path)
            });
            if !keep {
                self.destroy(world, vm, diagnostics, key);
                if self.debugger_stopped(vm) {
                    self.order.retain(|key| self.slots.contains_key(key));
                    return;
                }
            }
        }
        self.order.retain(|key| self.slots.contains_key(key));

        let mut resolver = FieldResolver::default();
        let mut seen = HashSet::new();
        let mut order = Vec::new();
        for (key, slot) in slots {
            if !selected(key) {
                if self.slots.contains_key(&key) && seen.insert(key) { order.push(key); }
                continue;
            }
            if is_unassigned(&slot) || !seen.insert(key) { continue; }
            #[cfg(target_arch = "wasm32")]
            if !slot.enabled && !self.slots.contains_key(&key) { continue; }
            if !self.slots.contains_key(&key) { self.register(world, vm, diagnostics, key, &slot); }
            if self.debugger_stopped(vm) {
                let tracked: HashSet<_> = self.order.iter().copied().collect();
                self.order.extend(order.into_iter().filter(|key| !tracked.contains(key)));
                return;
            }
            order.push(key);
            let running = self.slots.get_mut(&key).unwrap();
            running.enabled = slot.enabled;
            running.execution_priority = self.execution_order.priority(&slot, &running.origin.script_path);
            running.stage_priorities = self.execution_order.stage_priorities(&slot, &running.origin.script_path);
            if running.status.fault.is_some() { continue; }
            let Some((behavior, instance)) = &running.instance else { continue; };
            let (mut fields, warnings) = behavior.schema.merged(&slot.fields);
            if warnings != running.warnings {
                for message in &warnings {
                    if !running.warnings.contains(message) {
                        diagnostics.diagnostic(slot_origin(world, self.adapter.as_ref(), key, &running.origin.script_path), ScriptLogLevel::Warn, message.clone());
                    }
                }
                running.warnings = warnings;
            }
            let validation = behavior.schema.validate_data_overrides(&slot.fields)
                .and_then(|()| resolve_data_fields(&behavior.schema, &mut fields, self.asset_sources.as_ref()));
            let valid_data = validation.is_ok();
            let fields = ResolvedField::collect(&behavior.schema, fields, |reference, kind| resolver.resolve(world, self.adapter.as_ref(), reference, kind));
            let changed: Vec<_> = fields.iter().enumerate().filter(|(index, field)| running.fields.get(*index) != Some(*field))
                .map(|(_, field)| field.clone()).collect();
            if !valid_data || !changed.is_empty() {
                let path = &running.origin.script_path;
                #[cfg(not(target_arch = "wasm32"))]
                let (slot_vm, mapper) = self.domains.get(&running.status.generation)
                    .map_or((&*vm, None), |domain| (&domain.vm, Some(domain.mapper.clone())));
                #[cfg(target_arch = "wasm32")]
                let (slot_vm, mapper) = (&*vm, None);
                if let Err(fault) = validation.and_then(|()| slot_vm.inject_fields(instance, path, &changed)) {
                    let origin = origin(world, self.adapter.as_ref(), path, Some(key.0), Some(key.1), "fields");
                    let fault = diagnostics.with_mapper(mapper, |diagnostics| diagnostics.fault(origin.clone(), fault, true, true));
                    running.mark_fault(origin, fault);
                    slot_vm.script.host.revoke_slot_work(key);
                    if let Some(mut mailbox) = world.get_resource_mut::<Mailbox>() { mailbox.revoke(key, true); }
                }
            }
            if valid_data { running.fields = fields; }
        }
        order.extend(previous.into_iter().filter(|&key| !selected(key) && !seen.contains(&key) && self.slots.contains_key(&key)));
        self.order = order;
        self.reconcile_slots(world, vm, diagnostics, entities);
        #[cfg(not(target_arch = "wasm32"))]
        self.release_unused_domains();
    }

    fn register(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, key: SlotKey, slot: &ScriptSlot) {
        #[cfg(not(target_arch = "wasm32"))]
        let generation = self.registration_generation(slot);
        #[cfg(not(target_arch = "wasm32"))]
        let (vm, loader, mapper) = self.domains.get_mut(&generation).map_or((&mut *vm, self.loader.as_ref(), None), |domain| {
            (&mut domain.vm, domain.revision.as_ref() as &dyn ScriptSourceLoader, Some(domain.mapper.clone()))
        });
        #[cfg(target_arch = "wasm32")]
        let (loader, mapper, generation) = (self.loader.as_ref(), None, 0);
        let mut running = TrackedSlot {
            assignment: (slot.script_guid, slot.script_path.clone()), enabled: slot.enabled,
            execution_priority: slot.execution_priority,
            stage_priorities: [slot.execution_priority; 6],
            origin: slot_origin(world, self.adapter.as_ref(), key, &slot.script_path), status: ScriptSlotStatus { generation, ..Default::default() },
            instance: None, fields: Vec::new(), warnings: Vec::new(),
        };
        diagnostics.with_mapper(mapper, |diagnostics| match loader.load(slot.script_guid, &slot.script_path) {
            Ok(module) => {
                let path = module.module_specifier.clone();
                running.origin.script_path = path.clone();
                if slot.script_guid.is_some() && !slot.script_path.is_empty() && slot.script_path.replace('\\', "/") != path {
                    diagnostics.diagnostic(running.origin.clone(), ScriptLogLevel::Info, format!("Moved -> {path} (updates on Save)"));
                }
                let (result, _) = vm.load_behavior(module);
                if vm.debugger_stopped() { return; }
                match result {
                    Ok(behavior) => {
                        let result = (|| {
                            behavior.schema.validate_data_overrides(&slot.fields)?;
                            if behavior.schema.fields.iter().any(|field| field.data_schema.is_some()) {
                                let (mut fields, _) = behavior.schema.merged(&slot.fields);
                                resolve_data_fields(&behavior.schema, &mut fields, self.asset_sources.as_ref())?;
                            }
                            let instance = vm.instantiate(&behavior)?;
                            vm.attach_component(&behavior, &instance, key.0, key.1)?;
                            Ok(instance)
                        })();
                        match result {
                            Ok(instance) => running.instance = Some((behavior, instance)),
                            Err(fault) => {
                                let fault = diagnostics.fault(running.origin.clone(), fault, true, false);
                                running.mark_fault(running.origin.clone(), fault);
                            }
                        }
                    }
                    Err(fault) => {
                        let emit = self.reported_module_faults.insert(path);
                        let fault = diagnostics.fault(running.origin.clone(), fault, emit, false);
                        running.mark_fault(running.origin.clone(), fault);
                    }
                }
            }
            Err(error) => {
                let fault = diagnostics.fault(running.origin.clone(), to_fault(error, &slot.script_path), true, false);
                running.mark_fault(running.origin.clone(), fault);
            }
        });
        if !vm.debugger_stopped() {
            self.slots.insert(key, running);
            if let Some(mut mailbox) = world.get_resource_mut::<Mailbox>() { mailbox.register(key); }
        }
    }

    fn reconcile(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics) {
        self.reconcile_slots(world, vm, diagnostics, None);
    }

    fn reconcile_slots(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entities: Option<&HashSet<Entity>>) {
        if self.debugger_stopped(vm) { return; }
        let mut disabled = HashSet::new();
        let mut enabled = HashSet::new();
        let order: Vec<_> = self.order.iter().copied().filter(|key| entities.is_none_or(|entities| entities.contains(&key.0))).collect();
        let mut active = active_slots(world, &order);
        loop {
            let mut changed = false;
            for &key in order.iter().rev() {
                if self.debugger_stopped(vm) { return; }
                let slot = &self.slots[&key];
                if slot.status.currently_enabled && (!slot.eligible() || !active.contains(&key.0)) && disabled.insert(key) {
                    let generation = slot.status.generation;
                    self.slots.get_mut(&key).unwrap().status.currently_enabled = false;
                    self.asset_vm(vm, generation).script.host.revoke_slot_work(key);
                    if let Some(mut mailbox) = world.get_resource_mut::<Mailbox>() { mailbox.revoke(key, true); }
                    if self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(Hook::Disable)) {
                        active = active_slots(world, &order);
                        changed = true;
                    }
                }
            }
            let candidates: Vec<_> = order.iter().copied().filter(|key| {
                let slot = &self.slots[key];
                !slot.status.currently_enabled && slot.eligible() && active.contains(&key.0) && !enabled.contains(key)
            }).collect();
            let mut awake_order = candidates.clone();
            awake_order.sort_by_key(|key| self.slots[key].stage_priority(ScriptLifecycleStage::Awake));
            let mut enable_order = candidates;
            enable_order.sort_by_key(|key| self.slots[key].stage_priority(ScriptLifecycleStage::OnEnable));
            if awake_order != enable_order {
                for &key in &awake_order {
                    if self.debugger_stopped(vm) { return; }
                    if self.slots[&key].status.awake_called || !self.slots[&key].eligible() || !active.contains(&key.0) { continue; }
                    self.slots.get_mut(&key).unwrap().status.awake_called = true;
                    if self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(Hook::Awake)) {
                        active = active_slots(world, &order);
                        changed = true;
                    }
                }
                for &key in &enable_order {
                    if self.debugger_stopped(vm) { return; }
                    let slot = &self.slots[&key];
                    if slot.status.currently_enabled || !slot.eligible() || !active.contains(&key.0) || !enabled.insert(key) { continue; }
                    self.slots.get_mut(&key).unwrap().status.currently_enabled = true;
                    if self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(Hook::Enable)) {
                        active = active_slots(world, &order);
                        changed = true;
                    }
                }
            } else {
                for &key in &awake_order {
                    if self.debugger_stopped(vm) { return; }
                    let slot = &self.slots[&key];
                    if slot.status.currently_enabled || !slot.eligible() || !active.contains(&key.0) || !enabled.insert(key) { continue; }
                    if !slot.status.awake_called {
                        self.slots.get_mut(&key).unwrap().status.awake_called = true;
                        if self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(Hook::Awake)) {
                            active = active_slots(world, &order);
                            changed = true;
                        }
                    }
                    if self.slots[&key].eligible() && active.contains(&key.0) {
                        self.slots.get_mut(&key).unwrap().status.currently_enabled = true;
                        if self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(Hook::Enable)) {
                            active = active_slots(world, &order);
                            changed = true;
                        }
                    }
                }
            }
            // A callback can trigger a second pass. Each slot gets at most one enable and
            // one disable at this boundary, so mutually toggling scripts cannot stall a frame.
            if !changed { break; }
        }
    }

    #[allow(dead_code)]
    pub(crate) fn stage_order(&self, stage: ScriptLifecycleStage) -> Vec<SlotKey> {
        let mut order = self.order.clone();
        order.sort_by_key(|key| self.slots[key].stage_priority(stage));
        order
    }

    pub fn activate_entities(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entities: &HashSet<Entity>) {
        self.synchronize_slots(world, vm, diagnostics, Some(entities));
        let mut order: Vec<_> = self.order.iter().copied().filter(|key| entities.contains(&key.0)).collect();
        order.sort_by_key(|key| self.slots[key].stage_priority(ScriptLifecycleStage::Start));
        let mut active = active_slots(world, &order);
        loop {
            let mut changed = false;
            for &key in &order {
                if self.debugger_stopped(vm) { return; }
                if self.slots[&key].status.currently_enabled && active.contains(&key.0) && self.start(world, vm, diagnostics, key) {
                    self.reconcile_slots(world, vm, diagnostics, Some(entities));
                    active = active_slots(world, &order);
                    changed = true;
                }
            }
            if !changed { break; }
        }
    }

    fn start(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, key: SlotKey) -> bool {
        if self.slots[&key].status.start_called { return false; }
        self.slots.get_mut(&key).unwrap().status.start_called = true;
        self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(Hook::Start))
    }

    fn run_phase(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, hook: Hook) {
        let deferred = matches!(hook, Hook::Update);
        if deferred && !self.debugger_stopped(vm) {
            let time = ScriptTime::read(world);
            self.asset_update = self.asset_update.saturating_add(1);
            if let Some(mut mailbox) = world.get_resource_mut::<Mailbox>() {
                mailbox.advance(f64::from(time.dt), f64::from(time.unscaled_dt), time.dt == 0.0 && time.scale == 0.0);
            }
        }
        self.synchronize(world, vm, diagnostics);
        if self.debugger_stopped(vm) { return; }
        let phase_stage = match hook {
            Hook::FixedUpdate => ScriptLifecycleStage::FixedUpdate,
            _ => ScriptLifecycleStage::Update,
        };
        let mut order = self.order.clone();
        // Stable ties retain hierarchy, runtime entity key and original vector position.
        order.sort_by_key(|key| self.slots[key].stage_priority(phase_stage));
        let mut active = active_slots(world, &self.order);
        let pending_starts: Vec<_> = order.iter().copied()
            .filter(|key| self.slots[key].status.currently_enabled && !self.slots[key].status.start_called && active.contains(&key.0))
            .collect();
        let mut start_order = pending_starts.clone();
        start_order.sort_by_key(|key| self.slots[key].stage_priority(ScriptLifecycleStage::Start));
        if start_order != pending_starts {
            for &key in &start_order {
                if self.debugger_stopped(vm) { return; }
                if !self.slots[&key].status.currently_enabled || !active.contains(&key.0) { continue; }
                if self.start(world, vm, diagnostics, key) {
                    if !deferred { self.reconcile(world, vm, diagnostics); }
                    active = active_slots(world, &self.order);
                }
            }
        }
        let mut ready = if deferred {
            world.get_resource_mut::<Mailbox>().map_or_else(HashMap::new, |mut mailbox| {
                mailbox.take_ready(|key| self.mail_enabled(key, &active))
            })
        } else { HashMap::new() };
        let mut asset_budget = if deferred && self.has_pending_reads(vm) { COMPLETIONS_PER_UPDATE } else { 0 };
        // Reserve callback turns across VM domains while retaining the lifecycle order of each slot.
        let mut asset_plan = if asset_budget > 0 {
            let plan = CompletionPlan::new(&order, self.asset_cursor, |key, reserved| {
                self.mail_enabled(key, &active) && self.asset_vm(vm, self.slots[&key].status.generation).script.host
                    .asset_reads.borrow_mut().has_ready(key, self.asset_update, reserved)
            });
            self.asset_cursor = plan.last().or(self.asset_cursor);
            plan
        } else { CompletionPlan::default() };
        for &key in &order {
            if self.debugger_stopped(vm) { return; }
            if asset_plan.remaining() != 0 { asset_plan.release(key); }
            if !self.slots[&key].status.currently_enabled || !active.contains(&key.0) { continue; }
            let changed_start = self.start(world, vm, diagnostics, key);
            if changed_start {
                if !deferred { self.reconcile(world, vm, diagnostics); }
                active = active_slots(world, &self.order);
            }
            for delivery in ready.remove(&key).into_iter().flatten() {
                if self.debugger_stopped(vm) { return; }
                if !self.mail_enabled(key, &active) { break; }
                let changed = match delivery {
                    Delivery::Event(event) => {
                        let valid = self.mail_enabled(event.source.key, &active) && world.get_resource::<Mailbox>()
                            .is_some_and(|mailbox| mailbox.valid(event.source) && mailbox.valid(event.target));
                        valid && self.call(world, vm, diagnostics, key, SlotArgs::Event(&event))
                    }
                    Delivery::Timer(id) => {
                        let timer = world.get_resource_mut::<Mailbox>().and_then(|mut mailbox| mailbox.take_timer(id));
                        match timer {
                            Some((Some(data), _)) => self.call(world, vm, diagnostics, key, SlotArgs::Timer(id, &data)),
                            Some((None, repeat)) => {
                                let mut callbacks = self.asset_vm(vm, self.slots[&key].status.generation).script.host.timer_callbacks.borrow_mut();
                                let callback = if repeat { callbacks.get(&id).cloned() } else { callbacks.remove(&id) };
                                drop(callbacks);
                                callback.is_some_and(|(owner, callback)| owner == key && self.call(world, vm, diagnostics, key, SlotArgs::TimerCallback(&callback)))
                            }
                            None => false,
                        }
                    }
                };
                if changed { active = active_slots(world, &self.order); }
            }
            while asset_budget > asset_plan.remaining() && self.mail_enabled(key, &active) && !self.debugger_stopped(vm) {
                let generation = self.slots[&key].status.generation;
                let completion = self.asset_vm(vm, generation).script.host.asset_reads.borrow_mut().take_ready(key, self.asset_update);
                let Some(completion) = completion else { break; };
                asset_budget -= 1;
                if self.call(world, vm, diagnostics, key, SlotArgs::Asset(&completion)) {
                    active = active_slots(world, &self.order);
                }
            }
            if self.slots[&key].status.currently_enabled && active.contains(&key.0) && self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(hook)) {
                if !deferred { self.reconcile(world, vm, diagnostics); }
                active = active_slots(world, &self.order);
            }
        }
    }

    fn mail_enabled(&self, key: SlotKey, active: &HashSet<Entity>) -> bool {
        active.contains(&key.0) && self.slots.get(&key).is_some_and(|slot| slot.status.currently_enabled && slot.eligible())
    }

    fn has_pending_reads(&self, vm: &PlatformScriptVm) -> bool {
        if vm.script.host.asset_reads.borrow().has_pending() { return true; }
        #[cfg(not(target_arch = "wasm32"))]
        if self.domains.values().any(|domain| domain.vm.script.host.asset_reads.borrow().has_pending()) { return true; }
        false
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn fail_pending_asset_reads_for_test(&self, vm: &PlatformScriptVm, key: SlotKey) {
        self.asset_vm(vm, self.slots[&key].status.generation).script.host.asset_reads.borrow_mut().fail_pending_for_test(key);
    }

    pub fn fixed_update(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics) {
        self.run_phase(world, vm, diagnostics, Hook::FixedUpdate);
    }

    pub fn update(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics) -> crate::ScriptTickMetrics {
        self.run_phase(world, vm, diagnostics, Hook::Update);
        if self.debugger_stopped(vm) { return Default::default(); }
        self.deliver_async_loads(world, vm, diagnostics);
        if self.debugger_stopped(vm) { return Default::default(); }
        let origin = origin(world, self.adapter.as_ref(), &self.global_path, None, None, "onBatchUpdate");
        let dt = ScriptTime::read(world).dt;
        let metrics = match vm.tick_batch(world, dt, self.adapter.as_ref(), &self.global_path, |invocation| diagnostics.callback_logs(&origin, invocation)) {
            Ok((metrics, outcome)) => {
                diagnostics.canvas_group_warnings(&origin, outcome.missing_canvas_groups);
                metrics
            },
            Err(error) => {
                if !vm.debugger_stopped() { diagnostics.fault(origin, to_fault(error, &self.global_path), true, false); }
                crate::ScriptTickMetrics::default()
            }
        };
        self.reconcile(world, vm, diagnostics);
        metrics
    }

    pub(crate) fn deliver_async_loads(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics) {
        if !vm.script.host.async_loads.borrow().has_pending() {
            return;
        }
        let deliveries = {
            let mut scene_queue = world.get_resource_mut::<crate::AsyncSceneLoadQueue>();
            vm.script.host.async_loads.borrow_mut().drain_deliveries(scene_queue.as_deref_mut())
        };
        if deliveries.is_empty() {
            return;
        }
        let active = active_slots(world, &self.order);
        let time = ScriptTime::read(world);
        for delivery in deliveries {
            if self.debugger_stopped(vm) { return; }
            if let Some(key) = delivery.owner && !self.mail_enabled(key, &active) {
                continue;
            }
            let log_origin = match delivery.owner {
                Some(key) => self.slots.get(&key).map(|slot| slot.origin.clone()).unwrap_or_else(|| origin(world, self.adapter.as_ref(), &self.global_path, Some(key.0), Some(key.1), "asyncLoad")),
                None => origin(world, self.adapter.as_ref(), &self.global_path, None, None, "asyncLoad"),
            };
            let entity = delivery.owner.map(|key| key.0);
            let token = vm.script.host.begin(world, self.adapter.as_ref(), entity);
            if let Some(key) = delivery.owner {
                vm.script.host.set_mail_slot(key);
            }
            let result = vm.script.host.with_raycast(world, self.adapter.as_ref(), || {
                vm.call_async_load(&delivery.callback, &delivery.event, token, delivery.owner, time, &log_origin.script_path)
            });
            let mut invocation = vm.script.host.finish();
            diagnostics.callback_logs(&log_origin, &mut invocation);
            match result {
                Ok(()) if invocation.invalid().is_none() => {
                    let outcome = vm.script.host.commit(invocation, world, self.adapter.as_ref(), delivery.owner.map(|(entity, slot)| (entity.to_bits(), slot)));
                    diagnostics.canvas_group_warnings(&log_origin, outcome.missing_canvas_groups);
                }
                Ok(()) => {
                    let reason = invocation.invalid().unwrap_or("invalid async load write").to_owned();
                    diagnostics.fault(log_origin, ScriptFault::new(ScriptFaultKind::RuntimeException, &self.global_path, reason), true, false);
                }
                Err(fault) => {
                    if !vm.debugger_stopped() {
                        diagnostics.fault(log_origin, fault, true, false);
                    }
                }
            }
        }
        self.reconcile(world, vm, diagnostics);
    }

    pub fn physics_events(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics) {
        let frame = ScriptTime::read(world).frame;
        if frame != self.physics_event_frame {
            self.physics_event_frame = frame;
            self.physics_event_cursor = crate::ScriptPhysicsEventCursor2D::default();
            self.physics_3d_cursor = ScriptPhysicsEventCursor3D::default();
            self.physics_3d_sequence = 0;
        }
        for event in self.adapter.physics_events_2d(world, &mut self.physics_event_cursor) {
            let (first, second) = event.endpoints();
            if first == second { continue; }
            let args = SlotArgs::Physics2D(event);
            for entity in [first, second] { self.canvas_callback(world, vm, diagnostics, entity, args); }
        }
        let events = self.adapter.physics_events_3d(world, &mut self.physics_3d_cursor);
        if events.is_empty() { return; }
        if events.iter().any(|event| {
            let (first, second) = event.endpoints();
            world.get::<ScriptComponents>(first).is_some() || world.get::<ScriptComponents>(second).is_some()
        }) {
            self.synchronize(world, vm, diagnostics);
        }
        for event in events {
            let (first, second) = event.endpoints();
            if first == second { continue; }
            let args = SlotArgs::Physics3D(event, self.physics_3d_sequence);
            self.physics_3d_sequence += 1;
            for entity in [first, second] {
                if world.get::<ScriptComponents>(entity).is_some() { self.call_entity_hooks(world, vm, diagnostics, entity, args); }
            }
        }
    }

    pub fn canvas_callback(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entity: Entity, args: SlotArgs<'_>) -> bool {
        self.synchronize(world, vm, diagnostics);
        self.call_entity_hooks(world, vm, diagnostics, entity, args)
    }

    fn call_entity_hooks(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entity: Entity, args: SlotArgs<'_>) -> bool {
        let mut handled = false;
        let hook = args.hook();
        for key in self.order.iter().copied().filter(|key| key.0 == entity).collect::<Vec<_>>() {
            let slot = &self.slots[&key];
            if !slot.status.currently_enabled || hook.is_some_and(|hook| !slot.instance.as_ref().is_some_and(|(behavior, _)| behavior.has_hook(hook))) { continue; }
            handled = true;
            if self.call(world, vm, diagnostics, key, args) { self.reconcile(world, vm, diagnostics); }
        }
        handled
    }

    pub(crate) fn canvas_trigger(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, key: SlotKey, method: &str, event: &crate::CanvasTriggerEvent) -> crate::CanvasTriggerDispatch {
        use crate::{CanvasTriggerDispatch as Dispatch, CanvasTriggerSkipReason as Skip};
        self.synchronize(world, vm, diagnostics);
        if self.debugger_stopped(vm) { return Dispatch::Skipped(Skip::SessionInactive); }
        if world.get_entity(key.0).is_err() { return Dispatch::Skipped(Skip::TargetMissing); }
        let mut state: SystemState<SceneHierarchy> = SystemState::new(world);
        if !state.get(world).expect("scene hierarchy query is available").is_active(key.0) { return Dispatch::Skipped(Skip::TargetInactive); }
        let Some(slot) = world.get::<ScriptComponents>(key.0).and_then(|component| component.slots.iter().find(|slot| slot.slot_id == key.1)) else {
            return Dispatch::Skipped(Skip::SlotMissing);
        };
        if !slot.enabled { return Dispatch::Skipped(Skip::SlotDisabled); }
        if is_unassigned(slot) { return Dispatch::Skipped(Skip::SlotUnassigned); }
        let Some(running) = self.slots.get(&key) else { return Dispatch::Skipped(Skip::SlotInactive); };
        if running.status.fault.is_some() { return Dispatch::Skipped(Skip::SlotFaulted); }
        if !running.status.currently_enabled { return Dispatch::Skipped(Skip::SlotInactive); }
        if method.is_empty() { return Dispatch::Skipped(Skip::MethodMissing); }

        let entered = std::cell::Cell::new(false);
        match self.invoke_slot(world, vm, diagnostics, key, SlotArgs::CanvasTrigger { function: method, event, entered: &entered }) {
            SlotCall::MissingHandler => Dispatch::Skipped(Skip::MethodMissing),
            SlotCall::Committed { active_changed, .. } => {
                if active_changed { self.reconcile(world, vm, diagnostics); }
                Dispatch::Succeeded
            }
            SlotCall::RolledBack { fault, .. } if entered.get() => Dispatch::Failed(fault),
            SlotCall::RolledBack { fault, .. } => Dispatch::Skipped(Skip::PreparationFailed(fault)),
            SlotCall::Skipped if entered.get() => Dispatch::Interrupted,
            SlotCall::Skipped => Dispatch::Skipped(Skip::SlotInactive),
        }
    }

    pub fn animation_callback(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entity: Entity, args: SlotArgs<'_>) -> ScriptAnimationEventDispatch {
        use ScriptAnimationEventSlotOutcome as Outcome;
        self.synchronize(world, vm, diagnostics);
        let Some(component) = world.get::<ScriptComponents>(entity) else { return ScriptAnimationEventDispatch::default(); };
        let slots: Vec<_> = component.slots.iter().map(|slot| (slot.slot_id, slot.enabled, is_unassigned(slot))).collect();
        let mut seen = HashSet::new();
        let mut results = Vec::with_capacity(slots.len());
        for (slot_index, (slot_id, enabled, unassigned)) in slots.into_iter().enumerate() {
            if self.debugger_stopped(vm) { break; }
            if !unassigned && !seen.insert(slot_id) { continue; }
            let key = (entity, slot_id);
            let running = self.slots.get(&key);
            let generation = running.filter(|_| !unassigned).map(|slot| slot.status.generation);
            let outcome = if unassigned {
                Outcome::SkippedUnassigned
            } else if !enabled {
                Outcome::SkippedDisabled
            } else if running.is_some_and(|slot| slot.status.fault.is_some()) {
                Outcome::SkippedFaulted
            } else if running.is_some_and(|slot| slot.status.currently_enabled) {
                match self.invoke_slot(world, vm, diagnostics, key, args) {
                    SlotCall::MissingHandler => Outcome::MissingHandler,
                    SlotCall::Committed { ops, active_changed } => {
                        if active_changed { self.reconcile(world, vm, diagnostics); }
                        Outcome::Committed { ops }
                    }
                    SlotCall::RolledBack { ops, fault } => Outcome::RolledBack { ops, fault },
                    SlotCall::Skipped => Outcome::SkippedInactive,
                }
            } else {
                Outcome::SkippedInactive
            };
            results.push(ScriptAnimationEventSlotResult { slot_index, slot_id, generation, outcome });
        }
        ScriptAnimationEventDispatch::from_slots(results)
    }

    fn call(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, key: SlotKey, args: SlotArgs<'_>) -> bool {
        matches!(self.invoke_slot(world, vm, diagnostics, key, args), SlotCall::Committed { active_changed: true, .. })
    }

    fn invoke_slot(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, key: SlotKey, args: SlotArgs<'_>) -> SlotCall {
        self.invoke_slot_transaction(world, vm, diagnostics, key, args, None)
    }

    fn invoke_slot_transaction(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, key: SlotKey, args: SlotArgs<'_>, pending: Option<&mut Vec<(ScriptLogOrigin, crate::host_api::Invocation)>>) -> SlotCall {
        if self.debugger_stopped(vm) { return SlotCall::Skipped; }
        let slot = self.slots.get_mut(&key).unwrap();
        if slot.status.fault.is_some() && !matches!(args, SlotArgs::Lifecycle(Hook::Destroy)) { return SlotCall::Skipped; }
        let Some((behavior, instance)) = &slot.instance else { return SlotCall::Skipped; };
        if args.hook().is_some_and(|hook| !behavior.has_hook(hook)) { return SlotCall::Skipped; }

        let time = ScriptTime::read(world);
        let (entity, slot_id) = key;
        let adapter = self.adapter.as_ref();
        let mut origin = origin(world, adapter, &slot.origin.script_path, Some(entity), Some(slot_id), args.name());
        if origin.entity_name.is_none() { origin.entity_name.clone_from(&slot.origin.entity_name); }
        if origin.entity_stable_id.is_none() { origin.entity_stable_id = slot.origin.entity_stable_id; }
        #[cfg(not(target_arch = "wasm32"))]
        let domain = self.domains.get_mut(&slot.status.generation);
        #[cfg(not(target_arch = "wasm32"))]
        let (slot_vm, mapper) = domain.map_or((&mut *vm, None), |domain| {
            domain.vm.script.host.invalidate_snapshot();
            (&mut domain.vm, Some(domain.mapper.clone()))
        });
        #[cfg(target_arch = "wasm32")]
        let (slot_vm, mapper) = (&mut *vm, None);
        let token = slot_vm.script.host.begin(world, adapter, Some(entity));
        if !matches!(args, SlotArgs::Lifecycle(Hook::Disable | Hook::Destroy)) {
            slot_vm.script.host.set_mail_slot(key);
            slot_vm.script.host.set_asset_slot(key, self.asset_sources.clone(), self.asset_update);
        }
        let result = slot_vm.script.host.with_raycast(world, adapter, || slot_vm.call_behavior(instance, behavior, SlotCallback { args, token, entity, slot_id, time }));
        let mut invocation = slot_vm.script.host.finish();
        if slot_vm.debugger_stopped() { return SlotCall::Skipped; }
        // An accessor may run during lookup. A missing handler owns no transaction.
        if matches!(result, Ok(false)) { return SlotCall::MissingHandler; }
        let ops = invocation.operation_count();
        if let Some(pending) = pending && result.is_ok() && invocation.invalid().is_none() {
            diagnostics.callback_logs(&origin, &mut invocation);
            pending.push((origin, invocation));
            return SlotCall::Committed { ops, active_changed: false };
        }
        // All domains publish ordinary callbacks through the session's Canvas queue.
        match diagnostics.with_mapper(mapper, |diagnostics| finish_callback(world, vm, diagnostics, adapter, origin.clone(), invocation, result.map(|_| ()), !args.is_drop())) {
            Ok(active_changed) => {
                if matches!(args, SlotArgs::Lifecycle(Hook::Disable | Hook::Destroy)) {
                    trace_teardown(world, diagnostics, origin, slot.status.generation, false);
                }
                SlotCall::Committed { ops, active_changed }
            }
            Err(fault) => {
                let generation = slot.status.generation;
                slot.mark_fault(origin, fault.clone());
                self.asset_vm(vm, generation).script.host.revoke_slot_work(key);
                vm.script.host.async_loads.borrow_mut().revoke_slot(key);
                if let Some(mut mailbox) = world.get_resource_mut::<Mailbox>() { mailbox.revoke(key, true); }
                SlotCall::RolledBack { ops, fault }
            }
        }
    }

    fn destroy(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, key: SlotKey) {
        let Some(slot) = self.slots.get_mut(&key) else { return; };
        let should_destroy = slot.status.awake_called && slot.status.fault.is_none();
        let generation = slot.status.generation;
        let was_enabled = slot.status.currently_enabled;
        slot.status.currently_enabled = false;
        self.asset_vm(vm, generation).script.host.revoke_slot_work(key);
        vm.script.host.async_loads.borrow_mut().revoke_slot(key);
        if let Some(mut mailbox) = world.get_resource_mut::<Mailbox>() { mailbox.revoke(key, false); }
        #[cfg(not(target_arch = "wasm32"))]
        let previous_runtime_guard = runtime_entities::set_teardown(world, true);
        let previous_guard = world.get_resource_mut::<crate::SceneSwitchQueue>().map(|mut queue| {
            let previous = queue.is_tearing_down();
            queue.set_tearing_down(true);
            previous
        });
        vm.script.host.invalidate_snapshot();
        if was_enabled {
            self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(Hook::Disable));
        }
        if should_destroy {
            self.call(world, vm, diagnostics, key, SlotArgs::Lifecycle(Hook::Destroy));
        }
        if let Some(slot) = self.slots.remove(&key) && let Some((behavior, instance)) = slot.instance {
            #[cfg(not(target_arch = "wasm32"))]
            let slot_vm = self.domains.get(&slot.status.generation).map_or(&*vm, |domain| &domain.vm);
            #[cfg(target_arch = "wasm32")]
            let slot_vm = &*vm;
            if let Err(fault) = slot_vm.detach_component(&behavior, &instance, key.0, key.1) {
                diagnostics.fault(slot.origin, fault, true, false);
            }
        }
        if let Some((previous, mut queue)) = previous_guard.zip(world.get_resource_mut::<crate::SceneSwitchQueue>()) {
            queue.set_tearing_down(previous);
        }
        #[cfg(not(target_arch = "wasm32"))]
        runtime_entities::set_teardown(world, previous_runtime_guard);
        vm.script.host.invalidate_snapshot();
    }

    pub fn destroy_entities(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entities: &HashSet<Entity>) {
        let order: Vec<_> = self.order.iter().rev().copied().filter(|key| entities.contains(&key.0)).collect();
        self.destroy_entity_slots(world, vm, diagnostics, entities, order);
    }

    fn destroy_entity_slots(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entities: &HashSet<Entity>, order: Vec<SlotKey>) {
        if order.is_empty() { return; }
        for key in order { self.destroy(world, vm, diagnostics, key); }
        self.order.retain(|key| !entities.contains(&key.0));
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.release_unused_domains();
            vm.run_gc();
            for domain in self.domains.values() { domain.vm.run_gc(); }
        }
    }

    pub fn stop(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics) {
        if self.debugger_stopped(vm) { return; }
        let current: Vec<_> = world_slots(world).into_iter().map(|(key, _)| key).collect();
        let present: HashSet<_> = current.iter().copied().collect();
        for key in std::mem::take(&mut self.order).into_iter().rev().filter(|key| !present.contains(key)).chain(current.into_iter().rev()) {
            self.destroy(world, vm, diagnostics, key);
        }
    }
}

fn trace_teardown(world: &World, diagnostics: &mut ScriptDiagnostics, origin: ScriptLogOrigin, generation: u64, retired: bool) {
    if world.contains_resource::<crate::ScriptTeardownTrace>() {
        let kind = if retired { "retired" } else { "live" };
        diagnostics.diagnostic(origin, ScriptLogLevel::Info, format!("ScriptTeardown {kind} {generation}"));
    }
}

pub(crate) fn world_slots(world: &mut World) -> Vec<(SlotKey, ScriptSlot)> {
    let mut query = world.query::<(Entity, Option<&HierarchyOrder>, &ScriptComponents)>();
    let mut entities: Vec<_> = query.iter(world).collect();
    entities.sort_unstable_by_key(|(entity, order, _)| (order.map_or(u32::MAX, |order| order.0), entity.to_bits()));
    entities.into_iter().flat_map(|(entity, _, component)| component.slots.iter().map(move |slot| ((entity, slot.slot_id), slot.clone()))).collect()
}

fn active_slots(world: &mut World, order: &[SlotKey]) -> HashSet<Entity> {
    let mut state: SystemState<SceneHierarchy> = SystemState::new(world);
    let hierarchy = state.get(world).expect("scene hierarchy query is available");
    let mut active = HashSet::new();
    let mut previous = None;
    for &(entity, _) in order {
        if previous == Some(entity) { continue; }
        previous = Some(entity);
        if hierarchy.is_active(entity) { active.insert(entity); }
    }
    active
}
