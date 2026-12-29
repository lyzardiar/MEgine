use crate::{ScriptPhysicsEvent3D, ScriptPhysicsEventKind3D, CanvasControlValue, ScriptFieldEntry, ScriptInputSample, ScriptSessionMode, host_api::ScriptTime};
use crate::{ScriptAnimationEventContext, ScriptAnimationEventParam};
use me_ecs::{Entity, World};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub(crate) enum Hook { Awake, Enable, Start, FixedUpdate, Update, Click, Disable, Destroy, SliderChanged, ToggleChanged, DropdownChanged, TriggerEnter2D, CanvasAction, CanvasInput, CollisionEnter3D, CollisionExit3D, TriggerEnter3D, TriggerExit3D, CanvasLinkClick, BeginDrag, Drag, EndDrag, DragCancel, DropEnter, DropOver, DropExit, Drop, CanvasDragAction, VirtualRowBind, VirtualRowRecycle, VirtualRowClick, VirtualRowValueChanged, Event, Timer }

impl Hook {
    pub const ALL: [Self; 34] = [Self::Awake, Self::Enable, Self::Start, Self::FixedUpdate, Self::Update, Self::Click, Self::Disable, Self::Destroy,
        Self::SliderChanged, Self::ToggleChanged, Self::DropdownChanged, Self::TriggerEnter2D, Self::CanvasAction, Self::CanvasInput, Self::CollisionEnter3D, Self::CollisionExit3D, Self::TriggerEnter3D, Self::TriggerExit3D, Self::CanvasLinkClick,
        Self::BeginDrag, Self::Drag, Self::EndDrag, Self::DragCancel, Self::DropEnter, Self::DropOver, Self::DropExit, Self::Drop, Self::CanvasDragAction,
        Self::VirtualRowBind, Self::VirtualRowRecycle, Self::VirtualRowClick, Self::VirtualRowValueChanged, Self::Event, Self::Timer];

    pub fn name(self) -> &'static str {
        match self {
            Self::Awake => "onAwake", Self::Enable => "onEnable", Self::Start => "onStart", Self::FixedUpdate => "onFixedUpdate",
            Self::Update => "onUpdate", Self::Click => "onCanvasClick", Self::Disable => "onDisable", Self::Destroy => "onDestroy",
            Self::SliderChanged => "onSliderChanged", Self::ToggleChanged => "onToggleChanged", Self::DropdownChanged => "onDropdownChanged",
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
    pub entity: Option<Entity>,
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
    Asset(&'a crate::asset_reads::Completion),
    LinkClick { function: Option<&'a str>, link_id: &'a str, span_index: u32, count: u32 },
    Canvas(&'a CanvasControlValue),
    #[cfg(not(target_arch = "wasm32"))]
    VirtualRow(&'a crate::virtual_list_api::ScriptVirtualRowIdentity, crate::virtual_list_api::VirtualListRowEvent<'a>),
    TriggerEnter2D(Entity, Entity),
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
            Self::Asset(_) => return None,
            Self::LinkClick { function: None, .. } => Hook::CanvasLinkClick,
            Self::TriggerEnter2D(..) => Hook::TriggerEnter2D,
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

pub(crate) fn live_entities(world: &mut World, adapter: &dyn crate::ScriptHostAdapter) -> HashMap<u64, Entity> {
    let mut query = world.query::<Entity>();
    query.iter(world).filter_map(|entity| adapter.entity_stable_id(world, entity).map(|stable| (stable, entity))).collect()
}
