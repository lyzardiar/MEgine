//! Pure names shared by script hooks and animation event authoring.

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub enum ScriptHook { Awake, Enable, Start, FixedUpdate, Update, Click, Disable, Destroy, SliderChanged, ToggleChanged, DropdownChanged, TriggerEnter2D, CanvasAction, CanvasInput, CollisionEnter3D, CollisionExit3D, TriggerEnter3D, TriggerExit3D }

impl ScriptHook {
    pub const ALL: [Self; 18] = [Self::Awake, Self::Enable, Self::Start, Self::FixedUpdate, Self::Update, Self::Click, Self::Disable, Self::Destroy,
        Self::SliderChanged, Self::ToggleChanged, Self::DropdownChanged, Self::TriggerEnter2D, Self::CanvasAction, Self::CanvasInput, Self::CollisionEnter3D, Self::CollisionExit3D, Self::TriggerEnter3D, Self::TriggerExit3D];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Awake => "onAwake", Self::Enable => "onEnable", Self::Start => "onStart", Self::FixedUpdate => "onFixedUpdate",
            Self::Update => "onUpdate", Self::Click => "onCanvasClick", Self::Disable => "onDisable", Self::Destroy => "onDestroy",
            Self::SliderChanged => "onSliderChanged", Self::ToggleChanged => "onToggleChanged", Self::DropdownChanged => "onDropdownChanged",
            Self::TriggerEnter2D => "onTriggerEnter2D", Self::CanvasAction => "onCanvasAction", Self::CanvasInput => "onCanvasInput",
            Self::CollisionEnter3D => "onCollisionEnter3D", Self::CollisionExit3D => "onCollisionExit3D",
            Self::TriggerEnter3D => "onTriggerEnter3D", Self::TriggerExit3D => "onTriggerExit3D",
        }
    }
}

pub fn is_reserved_animation_event_function(name: &str) -> bool {
    name == "fields" || ScriptHook::ALL.iter().any(|hook| hook.name() == name)
}
