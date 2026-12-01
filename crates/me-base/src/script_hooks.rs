//! Pure names shared by script hooks and animation event authoring.

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub enum ScriptHook { Awake, Enable, Start, FixedUpdate, Update, Click, Disable, Destroy, SliderChanged, ToggleChanged, DropdownChanged, TriggerEnter2D, CanvasAction, CanvasInput }

impl ScriptHook {
    pub const ALL: [Self; 14] = [Self::Awake, Self::Enable, Self::Start, Self::FixedUpdate, Self::Update, Self::Click, Self::Disable, Self::Destroy,
        Self::SliderChanged, Self::ToggleChanged, Self::DropdownChanged, Self::TriggerEnter2D, Self::CanvasAction, Self::CanvasInput];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Awake => "onAwake", Self::Enable => "onEnable", Self::Start => "onStart", Self::FixedUpdate => "onFixedUpdate",
            Self::Update => "onUpdate", Self::Click => "onCanvasClick", Self::Disable => "onDisable", Self::Destroy => "onDestroy",
            Self::SliderChanged => "onSliderChanged", Self::ToggleChanged => "onToggleChanged", Self::DropdownChanged => "onDropdownChanged",
            Self::TriggerEnter2D => "onTriggerEnter2D", Self::CanvasAction => "onCanvasAction", Self::CanvasInput => "onCanvasInput",
        }
    }
}

pub fn is_reserved_animation_event_function(name: &str) -> bool {
    name == "fields" || ScriptHook::ALL.iter().any(|hook| hook.name() == name)
}
