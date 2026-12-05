use crate::*;
use bevy_ecs::prelude::*;
use me_script::virtual_list_api::{VirtualListScriptQueue, VirtualListScrollAlign, VirtualListScrollTarget};

impl CanvasRuntime {
    pub(crate) fn collect_virtual_script_requests(&mut self, world: &mut World) {
        let Some(mut queue) = world.get_resource_mut::<VirtualListScriptQueue>() else { return; };
        for request in queue.drain_scrolls() {
            let target = match request.target {
                VirtualListScrollTarget::Offset(offset) => CanvasVirtualListScroll::Offset(offset),
                VirtualListScrollTarget::Index(index, align) => CanvasVirtualListScroll::Index(index, convert_align(align)),
                VirtualListScrollTarget::Key(key, align) => CanvasVirtualListScroll::Key(me_scene::VirtualRowKey(key), convert_align(align)),
            };
            self.record_virtual_script_request(request.list, target, request.cause);
        }
    }

    pub(crate) fn dispatch_virtual_event(&mut self, world: &mut World, event: CanvasVirtualListEvent) -> bool {
        #[cfg(target_arch = "wasm32")]
        { let _ = (world, event); false }
        #[cfg(not(target_arch = "wasm32"))]
        {
            use me_script::virtual_list_api::{ScriptVirtualRowIdentity, VirtualListControlValue, VirtualListRowEvent, dispatch_virtual_list_row};
            let fields;
            let (row, event, inherited) = match &event {
                CanvasVirtualListEvent::Bind { row, record } => {
                    fields = record.fields.iter().map(|(key, value)| (key.clone(), script_field(value))).collect();
                    (row, VirtualListRowEvent::Bind { interactable: record.interactable, fields: &fields }, true)
                }
                CanvasVirtualListEvent::Recycle(row) => (row, VirtualListRowEvent::Recycle, true),
                CanvasVirtualListEvent::Click { row, control_entity, control_name, click_count } => {
                    (row, VirtualListRowEvent::Click { control: *control_entity, control_name, click_count: *click_count }, false)
                }
                CanvasVirtualListEvent::ValueChanged { row, control_entity, control_name, value } => {
                    let value = match value {
                        CanvasVirtualRowControlValue::Toggle(value) => VirtualListControlValue::Toggle(*value),
                        CanvasVirtualRowControlValue::Slider(value) => VirtualListControlValue::Slider(*value),
                        CanvasVirtualRowControlValue::Dropdown { index, option_text } => VirtualListControlValue::Dropdown { index: *index, option_text },
                        CanvasVirtualRowControlValue::InputText(value) => VirtualListControlValue::InputText(value),
                    };
                    (row, VirtualListRowEvent::ValueChanged { control: *control_entity, control_name, value }, false)
                }
            };
            let identity = ScriptVirtualRowIdentity { list_entity: row.list_entity, row_entity: row.row_entity, key: row.key.0.clone(), index: row.index, generation: row.generation };
            let cause = inherited.then(|| self.virtual_script_cause(row.list_entity)).flatten();
            dispatch_virtual_list_row(world, &identity, event, cause)
        }
    }
}

fn convert_align(align: VirtualListScrollAlign) -> CanvasVirtualListAlign {
    match align {
        VirtualListScrollAlign::Nearest => CanvasVirtualListAlign::Nearest,
        VirtualListScrollAlign::Start => CanvasVirtualListAlign::Start,
        VirtualListScrollAlign::Center => CanvasVirtualListAlign::Center,
        VirtualListScrollAlign::End => CanvasVirtualListAlign::End,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn script_field(value: &me_scene::VirtualRowValue) -> me_script::virtual_list_api::ScriptVirtualRowValue {
    use me_scene::VirtualRowValue as Scene;
    use me_script::virtual_list_api::ScriptVirtualRowValue as Script;
    match value {
        Scene::Bool(value) => Script::Bool(*value),
        Scene::I32(value) => Script::I32(*value),
        Scene::F32(value) => Script::F32(*value),
        Scene::Text(value) => Script::Text(value.clone()),
        Scene::Color(value) => Script::Color(*value),
        Scene::Sprite { guid, path, slice_id } => Script::Sprite { guid: *guid, path: path.clone(), slice_id: *slice_id },
    }
}
