use super::*;

const NAMES: [&str; 5] = ["Normal Color", "Highlighted Color", "Pressed Color", "Selected Color", "Disabled Color"];
const IDS: [[&str; 5]; 3] = [
    ["Color_SliderNormal", "Color_SliderHovered", "Color_SliderPressed", "Color_SliderFocused", "Color_SliderDisabled"],
    ["Color_ToggleNormal", "Color_ToggleHovered", "Color_TogglePressed", "Color_ToggleFocused", "Color_ToggleDisabled"],
    ["Color_DropdownNormal", "Color_DropdownHovered", "Color_DropdownPressed", "Color_DropdownFocused", "Color_DropdownDisabled"],
];

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) struct StandardColor { kind: Kind, channel: usize }

macro_rules! channels {
    ($value:ident) => { [&mut $value.normal_color, &mut $value.hovered_color, &mut $value.pressed_color, &mut $value.focused_color, &mut $value.disabled_color] };
}

impl std::fmt::Debug for StandardColor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { formatter.write_str(self.trigger()) }
}

impl StandardColor {
    pub(crate) fn kind(self) -> Kind { self.kind }

    pub(crate) fn editable(self, state: &EditorState, app: &App) -> bool {
        selection::editable(state, app, self.kind) && (self.kind != Kind::Toggle || state.inspected_entities().iter().all(|&e|
            app.world.get::<UiToggle>(e).is_some_and(|v| v.transition == me_scene::SelectableTransition::ColorTint)))
    }

    pub(crate) fn component(self, value: &mut crate::inspector_actions::multi_components::Value) -> Option<&mut [f32; 4]> {
        use crate::inspector_actions::multi_components::Value;
        match value {
            Value::Slider(v) => Some(channels!(v)[self.channel]),
            Value::Toggle(v) => Some(channels!(v)[self.channel]),
            Value::Dropdown(v) => Some(channels!(v)[self.channel]),
            _ => None,
        }
    }

    pub fn for_kind(kind: Kind) -> impl Iterator<Item = (Self, &'static str)> {
        NAMES.into_iter().enumerate().map(move |(channel, name)| (Self { kind, channel }, name))
    }

    pub fn from_trigger(id: &str) -> Option<Self> {
        [Kind::Slider, Kind::Toggle, Kind::Dropdown].into_iter().flat_map(Self::for_kind).map(|(color, _)| color).find(|color| color.trigger() == id)
    }

    pub fn trigger(self) -> &'static str {
        IDS[match self.kind { Kind::Slider => 0, Kind::Toggle => 1, Kind::Dropdown => 2, Kind::ToggleGroup | Kind::Scrollbar => unreachable!() }][self.channel]
    }

    fn visit<T>(self, world: &World, e: Entity, color: impl FnOnce([f32; 4]) -> T) -> Option<T> {
        macro_rules! get {
            ($ty:ty) => {{
                let v = world.get::<$ty>(e)?;
                color([v.normal_color, v.hovered_color, v.pressed_color, v.focused_color, v.disabled_color][self.channel])
            }};
        }
        Some(match self.kind {
            Kind::Slider => get!(UiSlider), Kind::Toggle => get!(UiToggle), Kind::Dropdown => get!(UiDropdown),
            Kind::ToggleGroup | Kind::Scrollbar => return None,
        })
    }

    pub fn get(self, world: &World, e: Entity) -> [f32; 4] { self.visit(world, e, |color| color).unwrap_or([1.0; 4]) }

    pub fn set(self, world: &mut World, e: Entity, color: [f32; 4]) {
        macro_rules! set {
            ($ty:ty) => { if let Some(mut v) = world.get_mut::<$ty>(e) { let value = &mut *v; *channels!(value)[self.channel] = color; } };
        }
        match self.kind {
            Kind::Slider => set!(UiSlider), Kind::Toggle => set!(UiToggle), Kind::Dropdown => set!(UiDropdown),
            Kind::ToggleGroup | Kind::Scrollbar => {}
        }
    }

    pub(crate) fn edit_op(self, world: &World, e: Entity, color: [f32; 4]) -> Option<SceneOp> {
        macro_rules! edit {
            ($ty:ty, $variant:ident) => {
                world.get::<$ty>(e).cloned().map(|mut v| { *channels!(v)[self.channel] = color; Edit::$variant(Some(v)) })
            };
        }
        if self.get(world, e) == color { return None; }
        let edit = match self.kind {
            Kind::Slider => edit!(UiSlider, Slider), Kind::Toggle => edit!(UiToggle, Toggle), Kind::Dropdown => edit!(UiDropdown, Dropdown),
            Kind::ToggleGroup | Kind::Scrollbar => None,
        };
        edit.map(|edit| crate::canvas_ops::edit_op(e, edit))
    }

    pub fn commit(self, state: &mut EditorState, app: &mut App, e: Entity, color: [f32; 4]) {
        if let Some(op) = self.edit_op(&app.world, e, color) { commit(state, app, "Change Control State Color", vec![op]); }
    }
}
