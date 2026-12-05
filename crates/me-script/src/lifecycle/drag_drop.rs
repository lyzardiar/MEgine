use super::{PlaySession, SlotCall};
use crate::{CanvasDragDispatch, CanvasDragEvent, PlatformScriptVm, callback::SlotArgs, session::{ScriptDiagnostics, finish_callback}};
use me_ecs::{Entity, World};

impl PlaySession {
    pub(crate) fn drag_callback(&mut self, world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics, entity: Entity, route: Option<(Entity, &str)>, event: &CanvasDragEvent<'_>) -> CanvasDragDispatch {
        use CanvasDragDispatch::{Accepted, RejectedByScript};
        self.synchronize(world, vm, diagnostics);
        let component = SlotArgs::DragDrop(event, None);
        let route = route.filter(|(_, name)| !name.trim().is_empty())
            .map(|(target, name)| (target, SlotArgs::DragDrop(event, Some(name))));
        let calls = route.into_iter().chain([(entity, component)]);
        if !component.is_drop() {
            for (target, args) in calls { self.call_entity_hooks(world, vm, diagnostics, target, args); }
            return Accepted;
        }

        let mut pending = Vec::new();
        let mut rejected = false;
        for (target, args) in calls {
            for key in self.order.iter().copied().filter(|key| key.0 == target).collect::<Vec<_>>() {
                if !self.slots[&key].status.currently_enabled { continue; }
                let result = self.invoke_slot_transaction(world, vm, diagnostics, key, args, Some(&mut pending));
                rejected |= matches!(result, SlotCall::RolledBack { .. });
            }
        }
        rejected |= self.debugger_stopped(vm);
        if rejected { return RejectedByScript; }
        let mut active_changed = false;
        for (origin, invocation) in pending {
            match finish_callback(world, vm, diagnostics, self.adapter.as_ref(), origin, invocation, Ok(()), false) {
                Ok(changed) => active_changed |= changed,
                Err(_) => return RejectedByScript,
            }
        }
        if active_changed { self.reconcile(world, vm, diagnostics); }
        Accepted
    }
}
