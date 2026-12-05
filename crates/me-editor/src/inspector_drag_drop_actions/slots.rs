use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Slot { Preview, Graphic, DragEvent, DropEvent }

impl Slot {
    const ALL: [Self; 4] = [Self::Preview, Self::Graphic, Self::DragEvent, Self::DropEvent];
    pub(crate) fn id(self) -> &'static str {
        match self { Self::Preview => "Slot_DragPreviewEntity", Self::Graphic => "Slot_DropTargetGraphic", Self::DragEvent => "Slot_DragEventTarget", Self::DropEvent => "Slot_DropEventTarget" }
    }
    pub(crate) fn from_id(id: &str) -> Option<Self> { Self::ALL.into_iter().find(|slot| slot.id() == id) }
    pub(crate) fn binding(self, world: &World, e: Entity) -> Option<Binding> {
        Some(match self {
            Self::Preview => world.get::<UiDragSource>(e).filter(|v| v.preview_mode == DragPreviewMode::CustomEntity)?.preview_entity,
            Self::Graphic => world.get::<UiDropZone>(e)?.target_graphic,
            Self::DragEvent => *world.get::<UiDragSource>(e)?.on_drag_event.target()?,
            Self::DropEvent => *world.get::<UiDropZone>(e)?.on_drop_event.target()?,
        })
    }
    pub(crate) fn valid(self, world: &World, e: Entity, target: Entity) -> bool {
        world.get_entity(target).is_ok() && match self {
            Self::Preview | Self::Graphic => {
                let same_canvas = canvas_ancestor(world, e).is_some_and(|canvas| canvas_ancestor(world, target) == Some(canvas));
                same_canvas && (world.get::<UiImage>(target).is_some() || matches!(self, Self::Preview) && world.get::<UiText>(target).is_some())
            }
            Self::DragEvent => match world.get::<UiDragSource>(e).map(|v| &v.on_drag_event) {
                Some(SourceEvent::SetText { .. }) => world.get::<UiText>(target).is_some(),
                Some(SourceEvent::SetCanvasGroupAlpha { .. }) => world.get::<me_scene::CanvasGroup>(target).is_some(),
                Some(SourceEvent::SetEntityActive { .. } | SourceEvent::ScriptCallback { .. }) => true,
                _ => false,
            },
            Self::DropEvent => match world.get::<UiDropZone>(e).map(|v| &v.on_drop_event) {
                Some(ZoneEvent::SyncPayloadText { .. }) => world.get::<UiText>(target).is_some(),
                Some(ZoneEvent::ReparentSourceToZone { .. }) => world.get::<RectTransform>(target).is_some() && canvas_ancestor(world, e).is_some_and(|canvas| canvas_ancestor(world, target) == Some(canvas)),
                Some(ZoneEvent::SetEntityActive { .. } | ZoneEvent::ScriptCallback { .. }) => true,
                _ => false,
            }
        }
    }

    pub(super) fn bind(self, state: &mut EditorState, app: &mut App, e: Entity, target: Option<Entity>) {
        if self.binding(&app.world, e).is_none() || target.is_some_and(|target| !self.valid(&app.world, e, target)) { return; }
        let binding = target.map_or(Binding::Unassigned, |target| Binding::bind_in_world(&app.world, target));
        match self {
            Self::Preview => edit_source(state, app, e, |v| v.preview_entity = binding),
            Self::Graphic => edit_zone(state, app, e, |v| v.target_graphic = binding),
            Self::DragEvent => edit_source(state, app, e, |v| { if let Some(target) = v.on_drag_event.target_mut() { *target = binding; } }),
            Self::DropEvent => edit_zone(state, app, e, |v| { if let Some(target) = v.on_drop_event.target_mut() { *target = binding; } }),
        }
    }
}

pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, id: &str, target: Entity) -> bool {
    let Some(slot) = Slot::from_id(id) else { return false };
    if let Some(e) = state.inspected_entity().filter(|&e| editable(state, e)) { slot.bind(state, app, e, Some(target)); }
    true
}

pub(super) fn locate(state: &mut EditorState, app: &mut App, target: Entity) {
    let mut parent = app.world.get::<ParentEntity>(target).map(|p| p.0);
    while let Some(entity) = parent {
        state.collapsed_nodes.remove(&entity.to_bits());
        parent = app.world.get::<ParentEntity>(entity).map(|p| p.0);
    }
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
    state.select_entity(Some(target), app);
}

pub(super) fn handle(name: &str, state: &mut EditorState, app: &mut App, e: Entity) -> bool {
    if let Some(id) = name.strip_prefix("DragDropLocate_").and_then(Slot::from_id) {
        if let Some(target) = id.binding(&app.world, e).and_then(|b| b.resolve(&app.world)) { locate(state, app, target); }
    } else if let Some(id) = name.strip_prefix("DragDropClear_").and_then(Slot::from_id) {
        id.bind(state, app, e, None);
    } else { return false; }
    true
}

pub(super) fn picker_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    let slot = Slot::from_id(id)?;
    let owner = state.inspected_entity()?;
    let world = &app.world;
    let mut candidates: Vec<_> = world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id()).filter(|&e| slot.valid(world, owner, e))
        .map(|e| (crate::inspector_canvas_control_actions::path(world, e), e.to_bits())).collect();
    candidates.sort_unstable();
    const PAGE: usize = 14;
    let page = state.canvas_picker_page.min(candidates.len().saturating_sub(1) / PAGE);
    let mut entries: Vec<_> = candidates.iter().skip(page * PAGE).take(PAGE).map(|(path, bits)| item(format!("DragDropPick_{id}_{bits}"), None, path, "")).collect();
    if (page + 1) * PAGE < candidates.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if entries.is_empty() { entries.push(item_ex("DragDropNoCandidates", None, "No compatible entities", "", false, false)); }
    Some(entries)
}
