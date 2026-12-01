use crate::{CanvasControlValue, ScriptFieldEntry, ScriptInputSample, ScriptSessionMode, host_api::ScriptTime};
use me_ecs::{Entity, World};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub(crate) enum Hook { Awake, Enable, Start, FixedUpdate, Update, Click, Disable, Destroy, SliderChanged, ToggleChanged, DropdownChanged, TriggerEnter2D, CanvasAction, CanvasInput }

impl Hook {
    pub const ALL: [Self; 14] = [Self::Awake, Self::Enable, Self::Start, Self::FixedUpdate, Self::Update, Self::Click, Self::Disable, Self::Destroy,
        Self::SliderChanged, Self::ToggleChanged, Self::DropdownChanged, Self::TriggerEnter2D, Self::CanvasAction, Self::CanvasInput];

    pub fn name(self) -> &'static str {
        match self {
            Self::Awake => "onAwake", Self::Enable => "onEnable", Self::Start => "onStart", Self::FixedUpdate => "onFixedUpdate",
            Self::Update => "onUpdate", Self::Click => "onCanvasClick", Self::Disable => "onDisable", Self::Destroy => "onDestroy",
            Self::SliderChanged => "onSliderChanged", Self::ToggleChanged => "onToggleChanged", Self::DropdownChanged => "onDropdownChanged",
            Self::TriggerEnter2D => "onTriggerEnter2D", Self::CanvasAction => "onCanvasAction", Self::CanvasInput => "onCanvasInput",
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
    Canvas(&'a CanvasControlValue),
    TriggerEnter2D(Entity, Entity),
    CanvasAction(&'a str, Entity, u32),
    CanvasInput(&'a ScriptInputSample, ScriptSessionMode, Option<Entity>),
}

impl SlotArgs<'_> {
    pub fn hook(self) -> Hook {
        match self {
            Self::Lifecycle(hook) => hook,
            Self::Click(_) => Hook::Click,
            Self::TriggerEnter2D(..) => Hook::TriggerEnter2D,
            Self::CanvasAction(..) => Hook::CanvasAction,
            Self::CanvasInput(..) => Hook::CanvasInput,
            Self::Canvas(CanvasControlValue::Slider(_)) => Hook::SliderChanged,
            Self::Canvas(CanvasControlValue::Toggle(_)) => Hook::ToggleChanged,
            Self::Canvas(CanvasControlValue::Dropdown { .. }) => Hook::DropdownChanged,
        }
    }
}

pub(crate) fn live_entities(world: &mut World, adapter: &dyn crate::ScriptHostAdapter) -> HashMap<u64, Entity> {
    let mut query = world.query::<Entity>();
    query.iter(world).filter_map(|entity| adapter.entity_stable_id(world, entity).map(|stable| (stable, entity))).collect()
}
