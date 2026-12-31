//! Pure names shared by script hooks and animation event authoring.

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub enum ScriptHook { Awake, Enable, Start, FixedUpdate, Update, Click, Disable, Destroy, SliderChanged, ToggleChanged, DropdownChanged, TriggerEnter2D, CanvasAction, CanvasInput, CollisionEnter3D, CollisionExit3D, TriggerEnter3D, TriggerExit3D, BeginDrag, Drag, EndDrag, DragCancel, DropEnter, DropOver, DropExit, Drop, CanvasDragAction, CollisionEnter2D, CollisionExit2D, TriggerExit2D }

impl ScriptHook {
    pub const ALL: [Self; 30] = [Self::Awake, Self::Enable, Self::Start, Self::FixedUpdate, Self::Update, Self::Click, Self::Disable, Self::Destroy,
        Self::SliderChanged, Self::ToggleChanged, Self::DropdownChanged, Self::TriggerEnter2D, Self::CanvasAction, Self::CanvasInput, Self::CollisionEnter3D, Self::CollisionExit3D, Self::TriggerEnter3D, Self::TriggerExit3D,
        Self::BeginDrag, Self::Drag, Self::EndDrag, Self::DragCancel, Self::DropEnter, Self::DropOver, Self::DropExit, Self::Drop, Self::CanvasDragAction, Self::CollisionEnter2D, Self::CollisionExit2D, Self::TriggerExit2D];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Awake => "onAwake", Self::Enable => "onEnable", Self::Start => "onStart", Self::FixedUpdate => "onFixedUpdate",
            Self::Update => "onUpdate", Self::Click => "onCanvasClick", Self::Disable => "onDisable", Self::Destroy => "onDestroy",
            Self::SliderChanged => "onSliderChanged", Self::ToggleChanged => "onToggleChanged", Self::DropdownChanged => "onDropdownChanged",
            Self::CollisionEnter2D => "onCollisionEnter2D", Self::CollisionExit2D => "onCollisionExit2D", Self::TriggerExit2D => "onTriggerExit2D",
            Self::TriggerEnter2D => "onTriggerEnter2D", Self::CanvasAction => "onCanvasAction", Self::CanvasInput => "onCanvasInput",
            Self::CollisionEnter3D => "onCollisionEnter3D", Self::CollisionExit3D => "onCollisionExit3D",
            Self::TriggerEnter3D => "onTriggerEnter3D", Self::TriggerExit3D => "onTriggerExit3D",
            Self::BeginDrag => "onBeginDrag",
            Self::Drag => "onDrag",
            Self::EndDrag => "onEndDrag",
            Self::DragCancel => "onDragCancel",
            Self::DropEnter => "onDropEnter",
            Self::DropOver => "onDropOver",
            Self::DropExit => "onDropExit",
            Self::Drop => "onDrop",
            Self::CanvasDragAction => "onCanvasDragAction",
        }
    }
}

pub fn is_reserved_animation_event_function(name: &str) -> bool {
    name == "fields" || ScriptHook::ALL.iter().any(|hook| hook.name() == name)
}
