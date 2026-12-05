use crate::{CanvasRuntime, CanvasVirtualListScroll};
use bevy_ecs::prelude::*;

impl CanvasRuntime {
    pub(crate) fn record_virtual_script_request(&mut self, owner: Entity, target: CanvasVirtualListScroll, cause: me_script::virtual_list_api::VirtualListCallbackCause) {
        self.request_virtual_list_scroll(owner, target);
        self.virtual_lists.causes.insert(owner, cause);
    }

    pub(crate) fn virtual_script_cause(&self, owner: Entity) -> Option<&me_script::virtual_list_api::VirtualListCallbackCause> {
        self.virtual_lists.causes.get(&owner)
    }

    pub(crate) fn rebuild_virtual_frame(&mut self, world: &mut World, view: crate::CanvasView) {
        if !self.visual_subpass && (view.world_preview.is_some() || view.overlay_preview.is_some())
            && let Some(primary) = world.get_resource::<CanvasRuntime>()
            && !primary.frame.virtual_contents.is_empty()
        {
            self.frame.virtual_contents.clone_from(&primary.frame.virtual_contents);
            self.frame.fitted_scrolls.clone_from(&primary.frame.fitted_scrolls);
            self.frame.rebuild(world, view, Some(&self.inputs));
            return;
        }
        if self.visual_subpass {
            self.frame.rebuild(world, view, Some(&self.inputs));
            return;
        }
        for _ in 0..=me_script::MAX_UI_CALLBACK_DEPTH {
            let bindings = self.prepare_virtual_lists(world);
            self.frame.rebuild(world, view, Some(&self.inputs));
            let changed = self.update_virtual_lists(world, &bindings);
            let mut scripted = std::mem::take(&mut self.virtual_lists.recycle_scripted);
            for event in std::mem::take(&mut self.virtual_lists.events) {
                scripted |= self.dispatch_virtual_event(world, event);
            }
            self.virtual_lists.causes.clear();
            if changed { self.frame.rebuild(world, view, Some(&self.inputs)); }
            if !scripted {
                break;
            }
        }
    }
}
