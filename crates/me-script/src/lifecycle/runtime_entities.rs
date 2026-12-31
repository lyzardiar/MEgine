use super::{PlaySession, PlatformScriptVm, ScriptDiagnostics, origin};
use crate::{ScriptHostAdapter, ScriptLogLevel, host_api::runtime_entities::{RuntimeEntityCommand, RuntimeEntityQueue, RuntimeEntityTarget}};
use me_ecs::{Entity, HierarchyOrder, ParentEntity, World};
use std::collections::HashMap;

pub(super) fn set_teardown(world: &mut World, tearing_down: bool) -> bool {
    world.get_resource_mut::<RuntimeEntityQueue>().is_some_and(|mut queue| std::mem::replace(&mut queue.tearing_down, tearing_down))
}

impl PlaySession {
    pub(super) fn apply_runtime_entities(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics) {
        let Some(mut queue) = world.get_resource_mut::<RuntimeEntityQueue>() else { return; };
        let mut changed = false;
        for command in std::mem::take(&mut queue.operations) {
            match command {
                RuntimeEntityCommand::Spawn(request, caller, path, spawn) => {
                    let result = spawn(world);
                    changed |= result.is_ok();
                    if let Err(reason) = &result {
                        let origin = origin(world, self.adapter.as_ref(), &self.global_path, caller, None, "instantiatePrefab");
                        diagnostics.diagnostic(origin, ScriptLogLevel::Warn, format!("Prefab {path}: {reason}"));
                    }
                    world.resource_mut::<RuntimeEntityQueue>().record(request, true, result);
                }
                RuntimeEntityCommand::Create(request, caller, parent, options) => {
                    let adapter = self.adapter.as_ref();
                    let result = resolve_parent(world, adapter, parent).and_then(|parent| {
                        let anchor = parent.or(caller);
                        if anchor.is_some_and(|entity| world.get_entity(entity).is_err()) { return Err("OwnerMissing".into()); }
                        let owner = adapter.runtime_scene_owner(world, anchor);
                        adapter.create_runtime_entity(world, owner, parent, options)
                    });
                    changed |= result.is_ok();
                    world.resource_mut::<RuntimeEntityQueue>().record(request, false, result);
                }
                RuntimeEntityCommand::Clone(request, source, parent, name) => {
                    let adapter = self.adapter.as_ref();
                    let result = resolve_target(world, adapter, source).and_then(|source| {
                        let parent = resolve_parent(world, adapter, parent)?;
                        let owner = adapter.runtime_scene_owner(world, Some(source));
                        adapter.clone_runtime_entity(world, owner, source, parent, name)
                    });
                    changed |= result.is_ok();
                    world.resource_mut::<RuntimeEntityQueue>().record(request, false, result);
                }
                RuntimeEntityCommand::Destroy(target) => {
                    let Some(entity) = target.resolve(world, self.adapter.as_ref()) else { continue; };
                    let subtree = subtree(world, entity);
                    let mut slots: Vec<_> = self.order.iter().rev().copied().filter(|key| subtree.contains_key(&key.0)).collect();
                    slots.sort_by_key(|key| std::cmp::Reverse(subtree[&key.0]));
                    let entities = subtree.into_keys().collect();
                    self.destroy_entity_slots(world, vm, diagnostics, &entities, slots);
                    self.adapter.remove_runtime_entities(world, &entities);
                    changed = true;
                }
                RuntimeEntityCommand::Reparent(target, parent) => {
                    let adapter = self.adapter.as_ref();
                    let result = resolve_target(world, adapter, target).and_then(|target| {
                        let parent = resolve_parent(world, adapter, parent)?;
                        adapter.reparent_runtime_entity(world, target, parent)
                    });
                    changed |= self.report_runtime_edit(world, diagnostics, "setEntityParent", result);
                }
                RuntimeEntityCommand::Component(target, component, add) => {
                    let adapter = self.adapter.as_ref();
                    let result = resolve_target(world, adapter, target).and_then(|target| {
                        if adapter.has_runtime_component(world, target, component) == add { return Ok(false); }
                        adapter.edit_runtime_component(world, target, component, add).map(|()| true)
                    });
                    changed |= self.report_runtime_edit(world, diagnostics, if add { "addComponent" } else { "removeComponent" }, result);
                }
            }
        }
        if changed {
            self.adapter.runtime_structure_changed(world);
            vm.script.host.invalidate_snapshot();
            for domain in self.domains.values_mut() { domain.vm.script.host.invalidate_snapshot(); }
        }
    }

    fn report_runtime_edit(&self, world: &World, diagnostics: &mut ScriptDiagnostics, op: &str, result: Result<bool, String>) -> bool {
        result.unwrap_or_else(|reason| {
            let origin = origin(world, self.adapter.as_ref(), &self.global_path, None, None, op);
            diagnostics.diagnostic(origin, ScriptLogLevel::Warn, reason);
            false
        })
    }
}

fn resolve_target(world: &World, adapter: &dyn ScriptHostAdapter, target: RuntimeEntityTarget) -> Result<Entity, String> {
    target.resolve(world, adapter).ok_or_else(|| "TargetMissing".into())
}

fn resolve_parent(world: &World, adapter: &dyn ScriptHostAdapter, parent: Option<RuntimeEntityTarget>) -> Result<Option<Entity>, String> {
    parent.map(|parent| parent.resolve(world, adapter).ok_or_else(|| "ParentMissing".into())).transpose()
}

fn subtree(world: &mut World, root: Entity) -> HashMap<Entity, usize> {
    let mut children = HashMap::<_, Vec<_>>::new();
    for (entity, parent) in world.query::<(Entity, &ParentEntity)>().iter(world) { children.entry(parent.0).or_default().push(entity); }
    let mut seen = HashMap::new();
    let mut pending = vec![root];
    while let Some(entity) = pending.pop() {
        if seen.contains_key(&entity) { continue; }
        seen.insert(entity, seen.len());
        if let Some(mut children) = children.remove(&entity) {
            children.sort_unstable_by_key(|&child| (world.get::<HierarchyOrder>(child).map_or(u32::MAX, |order| order.0), child.to_bits()));
            pending.extend(children.into_iter().rev());
        }
    }
    seen
}
