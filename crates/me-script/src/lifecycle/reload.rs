use super::{PlaySession, SlotKey, TrackedSlot, active_slots, world_slots};
use crate::{QuickJsVm, ScriptFault, ScriptFaultKind, ScriptFieldValue, ScriptSlot, ScriptSourceLoader, StackFrameMapper,
    callback::{FieldResolver, Hook, SlotArgs, SlotCallback},
    host_api::{ScriptTime, reload::{ReloadHostBatch, retire_read_only}},
    hot_reload::{ReloadPermit, ScriptReloadFailure, ScriptReloadPendingReason, ScriptReloadSlotReceipt, ScriptReloadStage, SwapResult, report_failure},
    session::{ScriptDiagnostics, is_unassigned, origin, slot_origin, to_fault},
    source_revision::{ScriptDependencyGraph, ScriptReloadEntry, ScriptSourceSnapshot}};
use me_ecs::World;
use std::{collections::{BTreeMap, BTreeSet, HashMap, HashSet}, rc::Rc, sync::Arc};

pub(super) struct SlotDomain {
    pub vm: QuickJsVm,
    pub mapper: Rc<dyn StackFrameMapper>,
    pub revision: Arc<ScriptSourceSnapshot>,
}

#[derive(PartialEq)]
struct SlotBefore {
    key: SlotKey,
    slot: ScriptSlot,
    active: bool,
}

fn entry(slot: &ScriptSlot) -> ScriptReloadEntry { ScriptReloadEntry::new(slot.script_guid, &slot.script_path) }

fn running_entry(slot: &TrackedSlot) -> ScriptReloadEntry { ScriptReloadEntry::new(slot.assignment.0, &slot.assignment.1) }

impl PlaySession {
    pub(crate) fn reload_entries(&self) -> Vec<ScriptReloadEntry> {
        self.slots.values().map(running_entry).collect::<BTreeSet<_>>().into_iter().collect()
    }

    pub(crate) fn reload_graph(&self, root: &QuickJsVm) -> ScriptDependencyGraph {
        self.reload_topology(root, None).0
    }

    fn reload_topology(&self, root: &QuickJsVm, excluded: Option<&BTreeSet<ScriptReloadEntry>>) -> (ScriptDependencyGraph, BTreeSet<String>) {
        let mut roots = BTreeMap::<_, Vec<_>>::new();
        for slot in self.slots.values() {
            if excluded.is_some_and(|entries| entries.contains(&running_entry(slot))) { continue; }
            roots.entry(slot.status.generation).or_default().push(slot.origin.script_path.as_str());
        }
        if self.global_path != "mengine:legacy" { roots.entry(0).or_default().push(&self.global_path); }
        let mut graph = ScriptDependencyGraph::default();
        let mut modules = BTreeSet::new();
        for (generation, paths) in roots {
            let vm = self.domains.get(&generation).map_or(root, |domain| &domain.vm);
            modules.extend(extend_reachable(&mut graph, &vm.dependency_graph(), paths));
        }
        (graph, modules)
    }

    pub(crate) fn reload_slots(&self, entries: &BTreeSet<ScriptReloadEntry>) -> Vec<ScriptReloadSlotReceipt> {
        self.order.iter().filter_map(|key| {
            let running = self.slots.get(key)?;
            entries.contains(&running_entry(running)).then(|| ScriptReloadSlotReceipt {
                slot: (*key).into(), script_path: running.origin.script_path.clone(), generation: running.status.generation, active: running.status.currently_enabled,
            })
        }).collect()
    }

    pub(super) fn release_unused_domains(&mut self) {
        self.domains.retain(|generation, _| self.slots.values().any(|slot| slot.status.generation == *generation));
    }

    pub(super) fn registration_generation(&self, slot: &ScriptSlot) -> u64 {
        let identity = entry(slot);
        let path = slot.script_path.replace('\\', "/");
        self.slots.values().filter(|running| identity == running_entry(running) || slot.script_guid.is_none() && running.origin.script_path == path)
            .map(|running| running.status.generation).max().unwrap_or_default()
    }

    pub(crate) fn swap_reload_group<'a>(&mut self, world: &mut World, root: &mut QuickJsVm, diagnostics: &mut ScriptDiagnostics,
        entries: &BTreeSet<ScriptReloadEntry>, revision: &Arc<ScriptSourceSnapshot>, author: &BTreeMap<SlotKey, ScriptSlot>, generation: u64,
        current: impl FnOnce() -> Result<ReloadPermit<'a>, ScriptReloadPendingReason>,
    ) -> SwapResult {
        let before = group_slots(world, entries);
        let expected = self.reload_slots(entries);
        if before.is_empty() || before.iter().map(|slot| crate::ScriptReloadSlotId::from(slot.key)).ne(expected.iter().map(|slot| slot.slot))
            || before.iter().any(|slot| self.slots[&slot.key].assignment != (slot.slot.script_guid, slot.slot.script_path.clone()))
        {
            return SwapResult::Pending(ScriptReloadPendingReason::SlotsChanged);
        }
        let failure = |stage, key: Option<SlotKey>, fault| SwapResult::Rejected(ScriptReloadFailure { stage, slot: key.map(Into::into), fault });
        let path = &before[0].slot.script_path;
        let frozen: Arc<dyn ScriptSourceLoader> = revision.clone();
        let mut candidate = match QuickJsVm::new_reload_candidate(frozen.clone(), root) {
            Ok(candidate) => candidate,
            Err(error) => return failure(ScriptReloadStage::PrepareSlot, None, to_fault(error, path)),
        };
        let adapter = self.adapter.clone();
        let mut batch = ReloadHostBatch::new(world, adapter.as_ref());
        let mut resolver = FieldResolver::default();
        let time = ScriptTime::read(world);
        let mut prepared = Vec::with_capacity(before.len());
        for slot in &before {
            let key = slot.key;
            let running = &self.slots[&key];
            let identity = entry(&slot.slot);
            if let Some(mut fault) = revision.entry_fault(&identity).cloned() {
                if fault.kind == ScriptFaultKind::SyntaxError { fault.map_stack(&frozen); }
                return failure(ScriptReloadStage::Source, Some(key), fault);
            }
            let saved = author.get(&key).filter(|saved| entry(saved) == identity).unwrap_or(&slot.slot);
            let previous = running.instance.as_ref().map(|(behavior, instance)| {
                let old_vm = self.domains.get(&running.status.generation).map_or(&*root, |domain| &domain.vm);
                (old_vm, behavior, instance)
            });
            let result = batch.run_module(&mut candidate, &slot.slot.script_path, |vm| {
                vm.prepare_reload_slot(key, saved, previous, self.asset_sources.as_ref(), |reference, kind| resolver.resolve(world, adapter.as_ref(), reference, kind))
            });
            let prepared_slot = match result {
                Ok(slot) => slot,
                Err(fault) => return failure(ScriptReloadStage::PrepareSlot, Some(key), fault),
            };
            prepared.push(prepared_slot);
        }

        for (slot, staged) in before.iter().zip(&prepared).filter(|(slot, _)| slot.active) {
            let (entity, slot_id) = slot.key;
            for (hook, stage) in [(Hook::Awake, ScriptReloadStage::Awake), (Hook::Enable, ScriptReloadStage::Enable), (Hook::Start, ScriptReloadStage::Start)] {
                if !staged.behavior.has_hook(hook) { continue; }
                let path = &staged.behavior.schema.module_specifier;
                let origin = origin(world, adapter.as_ref(), path, Some(entity), Some(slot_id), hook.name());
                let result = batch.run_callback(&mut candidate, origin, |vm, token| {
                    vm.script.host.set_asset_slot(slot.key, self.asset_sources.clone(), self.asset_update);
                    vm.script.host.with_raycast(world, adapter.as_ref(), || {
                        vm.call_reload_hook(staged, SlotCallback { args: SlotArgs::Lifecycle(hook), token, entity, slot_id, time })
                    })
                });
                if let Err(fault) = result { return failure(stage, Some(slot.key), fault); }
            }
        }

        if before != group_slots(world, entries) || expected != self.reload_slots(entries) {
            return SwapResult::Pending(ScriptReloadPendingReason::SlotsChanged);
        }
        // Component attachment can change without editing the serialized slot or host snapshot.
        let mut current_fields = FieldResolver::default();
        for staged in &prepared {
            for (definition, field) in staged.behavior.schema.fields.iter().zip(&staged.fields) {
                if (definition.component_type.is_some() || matches!(field.field.value, ScriptFieldValue::EntityList(_)))
                    && crate::callback::FieldTarget::collect(&field.field.value, definition.component_type,
                        |reference, kind| current_fields.resolve(world, adapter.as_ref(), reference, kind)) != field.target
                {
                    return SwapResult::Pending(ScriptReloadPendingReason::WorldChanged);
                }
            }
        }
        let mapper = candidate.reload_stack_mapper();
        let replacements: Vec<_> = before.iter().zip(prepared).map(|(slot, staged)| {
            let path = &staged.behavior.schema.module_specifier;
            let origin = slot_origin(world, adapter.as_ref(), slot.key, path);
            (slot.key, TrackedSlot {
                assignment: (slot.slot.script_guid, slot.slot.script_path.clone()), enabled: slot.slot.enabled, origin,
                execution_priority: self.execution_order.priority(&slot.slot, path),
                stage_priorities: self.execution_order.stage_priorities(&slot.slot, path),
                status: super::ScriptSlotStatus { generation, awake_called: slot.active, currently_enabled: slot.active, start_called: slot.active, ..Default::default() },
                instance: Some((staged.behavior, staged.instance)), fields: staged.fields, warnings: Vec::new(),
            })
        }).collect();
        let removed = if root.script.debug.is_some() {
            let (_, previous) = self.reload_topology(root, None);
            let (_, mut retained) = self.reload_topology(root, Some(entries));
            let paths = replacements.iter().map(|(_, slot)| slot.origin.script_path.as_str()).collect();
            retained.extend(extend_reachable(&mut ScriptDependencyGraph::default(), &candidate.dependency_graph(), paths));
            previous.difference(&retained).cloned().collect()
        } else { Vec::new() };
        let mut retired = Vec::with_capacity(replacements.len());
        if self.domains.try_reserve(1).is_err() {
            return failure(ScriptReloadStage::PrepareSlot, None, ScriptFault::new(ScriptFaultKind::OutOfMemory, path, "cannot reserve the replacement slot VM"));
        }
        let prepared_patch = match batch.prepare(world, adapter.as_ref(), path) {
            Ok(batch) => batch,
            // All stages succeeded. A changed host baseline is the only remaining failure.
            Err(_) => return SwapResult::Pending(ScriptReloadPendingReason::WorldChanged),
        };
        let permit = match current() { Ok(permit) => permit, Err(reason) => return SwapResult::Pending(reason) };
        if let Some(debug) = &root.script.debug { debug.poll(); }
        if !candidate.can_publish_reload(root) { return SwapResult::Pending(ScriptReloadPendingReason::DebuggerBusy); }

        prepared_patch.publish(diagnostics, |_| {
            self.domains.insert(generation, SlotDomain { vm: candidate, mapper, revision: revision.clone() });
            for (key, slot) in replacements {
                retired.push((key, std::mem::replace(self.slots.get_mut(&key).expect("validated slot"), slot)));
            }
            root.script.host.invalidate_snapshot();
            drop(permit);
        });
        self.domains.get_mut(&generation).expect("published slot VM").vm.publish_reload(root, &removed);
        let mut retirement_faults = Vec::new();
        for (key, old) in retired.into_iter().rev() {
            let old_vm = self.domains.get_mut(&old.status.generation).map_or(&mut *root, |domain| &mut domain.vm);
            old_vm.script.host.revoke_slot_work(key);
            old_vm.script.host.async_loads.borrow_mut().revoke_slot(key);
            if let Some(mut mailbox) = world.get_resource_mut::<crate::mailbox::Mailbox>() { mailbox.revoke_callbacks(key); }
            retire_slot(world, adapter.as_ref(), old_vm, diagnostics, key, old, &mut retirement_faults);
        }
        self.release_unused_domains();
        for fault in &retirement_faults { report_failure(world, self, diagnostics, fault); }
        SwapResult::Applied(retirement_faults)
    }
}

fn group_slots(world: &mut World, entries: &BTreeSet<ScriptReloadEntry>) -> Vec<SlotBefore> {
    let mut seen = HashSet::new();
    let slots: Vec<_> = world_slots(world).into_iter().filter(|(key, slot)| {
        !is_unassigned(slot) && seen.insert(*key) && entries.contains(&entry(slot))
    }).collect();
    let order: Vec<_> = slots.iter().map(|(key, _)| *key).collect();
    let active = active_slots(world, &order);
    slots.into_iter().map(|(key, slot)| SlotBefore { key, active: slot.enabled && active.contains(&key.0), slot }).collect()
}

fn extend_reachable<'a>(graph: &mut ScriptDependencyGraph, domain: &'a ScriptDependencyGraph, mut pending: Vec<&'a str>) -> BTreeSet<String> {
    let mut by_importer = HashMap::<_, Vec<_>>::new();
    for edge in domain.edges() { by_importer.entry(edge.importer.as_str()).or_default().push(edge); }
    let mut visited = HashSet::new();
    while let Some(path) = pending.pop() {
        if !visited.insert(path) { continue; }
        if let Some(edges) = by_importer.get(path) {
            for edge in edges {
                graph.record(&edge.importer, &edge.requested, edge.resolved.as_deref());
                if let Some(path) = &edge.resolved { pending.push(path); }
            }
        }
    }
    visited.into_iter().map(str::to_owned).collect()
}

fn retire_slot(world: &mut World, adapter: &dyn crate::ScriptHostAdapter, vm: &mut QuickJsVm, diagnostics: &mut ScriptDiagnostics, (entity, slot_id): SlotKey, old: TrackedSlot,
    faults: &mut Vec<ScriptReloadFailure>,
) {
    let Some((behavior, instance)) = old.instance else { return; };
    let time = ScriptTime::read(world);
    let path = &old.origin.script_path;
    for (needed, hook, stage) in [(old.status.currently_enabled, Hook::Disable, ScriptReloadStage::RetireDisable), (old.status.awake_called, Hook::Destroy, ScriptReloadStage::RetireDestroy)] {
        if !needed || !behavior.has_hook(hook) { continue; }
        let origin = origin(world, adapter, path, Some(entity), Some(slot_id), hook.name());
        match retire_read_only(vm, world, adapter, &origin, |vm, token| {
            vm.call_behavior(&instance, &behavior, SlotCallback { args: SlotArgs::Lifecycle(hook), token, entity, slot_id, time })
        }) {
            Ok(true) => super::trace_teardown(world, diagnostics, origin, old.status.generation, true),
            Ok(false) => {}
            Err(mut fault) => {
                fault.map_stack(vm.reload_stack_mapper().as_ref());
                faults.push(ScriptReloadFailure { stage, slot: Some((entity, slot_id).into()), fault });
            }
        }
    }
    if let Err(fault) = vm.detach_component(&behavior, &instance, entity, slot_id) {
        faults.push(ScriptReloadFailure { stage: ScriptReloadStage::RetireDestroy, slot: Some((entity, slot_id).into()), fault });
    }
}
