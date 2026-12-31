use crate::{ScriptPhysicsEvent3D, ScriptPhysicsEventKind3D, CanvasControlValue, ScriptFieldEntry, ScriptInputSample, ScriptSessionMode, host_api::ScriptTime};
use crate::{ScriptAnimationEventContext, ScriptAnimationEventParam, ScriptComponentType, ScriptEntityRef, ScriptFieldValue, ScriptHostAdapter, ScriptSchema};
use me_ecs::{Entity, World};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub(crate) enum Hook { Awake, Enable, Start, FixedUpdate, Update, Click, Disable, Destroy, SliderChanged, ToggleChanged, DropdownChanged, TriggerEnter2D, CanvasAction, CanvasInput, CollisionEnter3D, CollisionExit3D, TriggerEnter3D, TriggerExit3D, CanvasLinkClick, BeginDrag, Drag, EndDrag, DragCancel, DropEnter, DropOver, DropExit, Drop, CanvasDragAction, VirtualRowBind, VirtualRowRecycle, VirtualRowClick, VirtualRowValueChanged, Event, Timer, CollisionEnter2D, CollisionExit2D, TriggerExit2D }

impl Hook {
    pub const ALL: [Self; 37] = [Self::Awake, Self::Enable, Self::Start, Self::FixedUpdate, Self::Update, Self::Click, Self::Disable, Self::Destroy,
        Self::SliderChanged, Self::ToggleChanged, Self::DropdownChanged, Self::TriggerEnter2D, Self::CanvasAction, Self::CanvasInput, Self::CollisionEnter3D, Self::CollisionExit3D, Self::TriggerEnter3D, Self::TriggerExit3D, Self::CanvasLinkClick,
        Self::BeginDrag, Self::Drag, Self::EndDrag, Self::DragCancel, Self::DropEnter, Self::DropOver, Self::DropExit, Self::Drop, Self::CanvasDragAction,
        Self::VirtualRowBind, Self::VirtualRowRecycle, Self::VirtualRowClick, Self::VirtualRowValueChanged, Self::Event, Self::Timer, Self::CollisionEnter2D, Self::CollisionExit2D, Self::TriggerExit2D];

    pub fn name(self) -> &'static str {
        match self {
            Self::Awake => "onAwake", Self::Enable => "onEnable", Self::Start => "onStart", Self::FixedUpdate => "onFixedUpdate",
            Self::Update => "onUpdate", Self::Click => "onCanvasClick", Self::Disable => "onDisable", Self::Destroy => "onDestroy",
            Self::SliderChanged => "onSliderChanged", Self::ToggleChanged => "onToggleChanged", Self::DropdownChanged => "onDropdownChanged",
            Self::CollisionEnter2D => "onCollisionEnter2D", Self::CollisionExit2D => "onCollisionExit2D", Self::TriggerExit2D => "onTriggerExit2D",
            Self::TriggerEnter2D => "onTriggerEnter2D", Self::CanvasAction => "onCanvasAction", Self::CanvasInput => "onCanvasInput",
            Self::CollisionEnter3D => "onCollisionEnter3D", Self::CollisionExit3D => "onCollisionExit3D",
            Self::TriggerEnter3D => "onTriggerEnter3D", Self::TriggerExit3D => "onTriggerExit3D",
            Self::CanvasLinkClick => "onCanvasLinkClick",
            Self::BeginDrag => "onBeginDrag",
            Self::Drag => "onDrag",
            Self::EndDrag => "onEndDrag",
            Self::DragCancel => "onDragCancel",
            Self::DropEnter => "onDropEnter",
            Self::DropOver => "onDropOver",
            Self::DropExit => "onDropExit",
            Self::Drop => "onDrop",
            Self::CanvasDragAction => "onCanvasDragAction",
            Self::VirtualRowBind => "onVirtualListRowBind", Self::VirtualRowRecycle => "onVirtualListRowRecycle",
            Self::VirtualRowClick => "onVirtualListRowClick", Self::VirtualRowValueChanged => "onVirtualListRowValueChanged",
            Self::Event => "onEvent", Self::Timer => "onTimer",
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct ResolvedField {
    pub field: ScriptFieldEntry,
    pub target: FieldTarget,
}

#[derive(Clone, PartialEq)]
pub(crate) enum FieldTarget {
    None,
    Entity(Entity),
    Entities(Vec<Option<Entity>>),
    // Keep the entity generation even when the requested component is missing.
    Component { entity: Entity, attached: Option<ScriptComponentType> },
}

impl ResolvedField {
    pub fn collect(schema: &ScriptSchema, fields: Vec<ScriptFieldEntry>, mut resolve: impl FnMut(ScriptEntityRef, Option<ScriptComponentType>) -> FieldTarget) -> Vec<Self> {
        debug_assert_eq!(schema.fields.len(), fields.len());
        schema.fields.iter().zip(fields).map(|(definition, field)| {
            let target = FieldTarget::collect(&field.value, definition.component_type, &mut resolve);
            Self { field, target }
        }).collect()
    }
}

impl FieldTarget {
    pub(crate) fn collect(value: &ScriptFieldValue, kind: Option<ScriptComponentType>, mut resolve: impl FnMut(ScriptEntityRef, Option<ScriptComponentType>) -> Self) -> Self {
        match value {
            ScriptFieldValue::EntityRef(reference) => resolve(*reference, kind),
            ScriptFieldValue::EntityList(items) => Self::Entities(items.iter().map(|&reference| match resolve(reference, None) {
                Self::Entity(entity) => Some(entity),
                _ => None,
            }).collect()),
            _ => Self::None,
        }
    }
}

#[derive(Default)]
pub(crate) struct FieldResolver {
    live: Option<HashMap<u64, (Entity, bool)>>,
}

impl FieldResolver {
    pub fn resolve(&mut self, world: &mut World, adapter: &dyn ScriptHostAdapter, reference: ScriptEntityRef, component: Option<ScriptComponentType>) -> FieldTarget {
        let target = match reference {
            ScriptEntityRef::Entity(stable) => self.live.get_or_insert_with(|| live_entities(world, adapter)).get(&stable)
                .and_then(|&(entity, unique)| (unique || component.is_none()).then_some(entity)),
            _ => reference.target(world),
        };
        let Some(entity) = target else { return FieldTarget::None; };
        let Some(kind) = component else { return FieldTarget::Entity(entity); };
        let attached = adapter.has_native_component(world, entity, kind);
        FieldTarget::Component { entity, attached: attached.then_some(kind) }
    }
}

pub(crate) struct SlotCallback<'a> {
    pub args: SlotArgs<'a>,
    pub token: u32,
    pub entity: Entity,
    pub slot_id: u32,
    pub time: ScriptTime,
}

#[derive(Clone, Copy)]
pub(crate) enum SlotArgs<'a> {
    Lifecycle(Hook),
    Click(u32),
    Event(&'a crate::mailbox::Event),
    Timer(u32, &'a str),
    TimerCallback(&'a crate::mailbox::Callback),
    Asset(&'a crate::asset_reads::Completion),
    LinkClick { function: Option<&'a str>, link_id: &'a str, span_index: u32, count: u32 },
    Canvas(&'a CanvasControlValue),
    #[cfg(not(target_arch = "wasm32"))]
    VirtualRow(&'a crate::virtual_list_api::ScriptVirtualRowIdentity, crate::virtual_list_api::VirtualListRowEvent<'a>),
    Physics2D(crate::ScriptPhysicsEvent2D),
    Physics3D(ScriptPhysicsEvent3D, usize),
    CanvasAction(&'a str, Entity, u32),
    CanvasTrigger { function: &'a str, event: &'a crate::CanvasTriggerEvent, entered: &'a std::cell::Cell<bool> },
    DragDrop(&'a crate::CanvasDragEvent<'a>, Option<&'a str>),
    CanvasInput(&'a ScriptInputSample, ScriptSessionMode, Option<Entity>),
    Animation { function: &'a str, param: &'a ScriptAnimationEventParam, context: ScriptAnimationEventContext<'a> },
}

impl<'a> SlotArgs<'a> {
    pub fn name(self) -> &'a str {
        if matches!(self, Self::Asset(_)) { return "onAssetRead"; }
        if matches!(self, Self::TimerCallback(_)) { return "onTimer"; }
        self.named_function().unwrap_or_else(|| self.hook().unwrap().name())
    }

    pub fn named_function(self) -> Option<&'a str> {
        match self { Self::Animation { function, .. } | Self::LinkClick { function: Some(function), .. } | Self::CanvasTrigger { function, .. } => Some(function), _ => None }
    }

    pub fn is_drop(self) -> bool {
        matches!(self, Self::DragDrop(event, _) if event.phase == crate::CanvasDragPhase::Drop)
    }

    pub fn hook(self) -> Option<Hook> {
        Some(match self {
            Self::Lifecycle(hook) => hook,
            Self::Click(_) => Hook::Click,
            Self::Event(_) => Hook::Event,
            Self::Timer(..) => Hook::Timer,
            Self::Asset(_) | Self::TimerCallback(_) => return None,
            Self::LinkClick { function: None, .. } => Hook::CanvasLinkClick,
            Self::Physics2D(event) => match event {
                crate::ScriptPhysicsEvent2D::Collision { entered: true, .. } => Hook::CollisionEnter2D,
                crate::ScriptPhysicsEvent2D::Collision { entered: false, .. } => Hook::CollisionExit2D,
                crate::ScriptPhysicsEvent2D::Trigger { entered: true, .. } => Hook::TriggerEnter2D,
                crate::ScriptPhysicsEvent2D::Trigger { entered: false, .. } => Hook::TriggerExit2D,
            },
            Self::Physics3D(event, _) => match (event, event.kind()) {
                (ScriptPhysicsEvent3D::Collision { .. }, ScriptPhysicsEventKind3D::Enter) => Hook::CollisionEnter3D,
                (ScriptPhysicsEvent3D::Collision { .. }, ScriptPhysicsEventKind3D::Exit) => Hook::CollisionExit3D,
                (ScriptPhysicsEvent3D::Trigger { .. }, ScriptPhysicsEventKind3D::Enter) => Hook::TriggerEnter3D,
                (ScriptPhysicsEvent3D::Trigger { .. }, ScriptPhysicsEventKind3D::Exit) => Hook::TriggerExit3D,
            },
            Self::CanvasAction(..) => Hook::CanvasAction,
            Self::DragDrop(_, Some(_)) => Hook::CanvasDragAction,
            Self::DragDrop(event, None) => event.phase.hook(),
            Self::CanvasInput(..) => Hook::CanvasInput,
            Self::Canvas(CanvasControlValue::Slider(_)) => Hook::SliderChanged,
            Self::Canvas(CanvasControlValue::Toggle(_)) => Hook::ToggleChanged,
            Self::Canvas(CanvasControlValue::Dropdown { .. }) => Hook::DropdownChanged,
            #[cfg(not(target_arch = "wasm32"))]
            Self::VirtualRow(_, event) => match event {
                crate::virtual_list_api::VirtualListRowEvent::Bind { .. } => Hook::VirtualRowBind,
                crate::virtual_list_api::VirtualListRowEvent::Recycle => Hook::VirtualRowRecycle,
                crate::virtual_list_api::VirtualListRowEvent::Click { .. } => Hook::VirtualRowClick,
                crate::virtual_list_api::VirtualListRowEvent::ValueChanged { .. } => Hook::VirtualRowValueChanged,
            },
            Self::Animation { .. } | Self::LinkClick { function: Some(_), .. } | Self::CanvasTrigger { .. } => return None,
        })
    }
}

fn live_entities(world: &mut World, adapter: &dyn ScriptHostAdapter) -> HashMap<u64, (Entity, bool)> {
    let mut query = world.query::<Entity>();
    let mut live = HashMap::new();
    for entity in query.iter(world) {
        if let Some(stable) = adapter.entity_stable_id(world, entity) {
            // Preserve legacy entity lookup. A component field requires a unique target.
            live.entry(stable).and_modify(|target| *target = (entity, false)).or_insert((entity, true));
        }
    }
    live
}
