//! Canvas targets for the shared RGBA picker.

use crate::inspector_standard_control_actions::StandardColor;
use crate::inspector_drag_drop_actions::ZoneColor;
use me_ecs::{Entity, World};
use me_render::SpriteRenderer;
use me_scene::{UiButton, UiImage, UiText};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CanvasColor { Light2D, Sprite, Image, RawImage, Text, Normal, Hover, Focus, Press, Disabled, Tilemap, InputNormal, InputFocused, InputDisabled, InputCaret, InputSelection, Standard(StandardColor), DropZone(ZoneColor), ShapeFill, ShapeEdge }

impl CanvasColor {
    pub(crate) fn from_trigger(id: &str) -> Option<Self> {
        [Self::Light2D, Self::Sprite, Self::Image, Self::RawImage, Self::Text, Self::Normal, Self::Hover, Self::Focus, Self::Press, Self::Disabled, Self::Tilemap, Self::InputNormal, Self::InputFocused, Self::InputDisabled, Self::InputCaret, Self::InputSelection, Self::ShapeFill, Self::ShapeEdge].into_iter().find(|target| target.trigger() == id)
            .or_else(|| StandardColor::from_trigger(id).map(Self::Standard))
            .or_else(|| ZoneColor::ALL.into_iter().find(|color| color.trigger() == id).map(Self::DropZone))
    }

    pub(crate) fn is_input(self) -> bool { matches!(self, Self::InputNormal | Self::InputFocused | Self::InputDisabled | Self::InputCaret | Self::InputSelection) }

    pub(crate) fn inspector_owned(self) -> bool {
        matches!(self, Self::Sprite | Self::Image | Self::Text | Self::Normal | Self::Hover | Self::Press | Self::Disabled | Self::Focus | Self::Tilemap) || self.is_input()
    }

    pub(crate) fn has_inspector_host(self, world: &World, entity: Entity) -> bool {
        match self {
            Self::Sprite => world.get::<SpriteRenderer>(entity).is_some(),
            Self::Normal | Self::Hover | Self::Press | Self::Disabled | Self::Focus => world.get::<UiButton>(entity).is_some(),
            Self::Image => world.get::<UiImage>(entity).is_some(),
            Self::Text => world.get::<UiText>(entity).is_some(),
            Self::Tilemap => world.get::<me_ecs::tilemap::Tilemap>(entity).is_some(),
            Self::Standard(color) => color.kind().present(world, entity),
            Self::DropZone(_) => world.get::<me_scene::UiDropZone>(entity).is_some(),
            target if target.is_input() => world.get::<me_scene::UiInputField>(entity).is_some(),
            _ => false,
        }
    }

    pub(crate) fn is_shape(self) -> bool { matches!(self, Self::ShapeFill | Self::ShapeEdge) }

    pub(crate) fn transactional(self) -> bool { self.is_input() || self.is_shape() || matches!(self, Self::Standard(_) | Self::DropZone(_) | Self::RawImage) }

    pub(crate) fn trigger(self) -> &'static str {
        match self {
            Self::ShapeFill => "OpenColor_ShapeFill", Self::ShapeEdge => "OpenColor_ShapeEdge",
            Self::Standard(color) => color.trigger(),
            Self::DropZone(color) => color.trigger(),
            Self::Light2D => "Btn_Light2dColorSwatch",
            Self::Tilemap => "OpenColor_Tilemap",
            Self::RawImage => "OpenColor_UiRawImage",
            Self::Sprite => "OpenColor_Sprite", Self::Image => "OpenColor_UiImage", Self::Text => "OpenColor_UiText",
            Self::Normal => "OpenColor_BtnNormal", Self::Hover => "OpenColor_BtnHover", Self::Focus => "OpenColor_BtnFocus", Self::Press => "OpenColor_BtnPress",
            Self::Disabled => "OpenColor_BtnDisabled",
            Self::InputNormal => "Color_InputNormal", Self::InputFocused => "Color_InputFocused", Self::InputDisabled => "Color_InputDisabled",
            Self::InputCaret => "Color_InputCaret", Self::InputSelection => "Color_InputSelection",
        }
    }

    pub(crate) fn get(self, world: &World, entity: Entity) -> [f32; 4] {
        match self {
            Self::ShapeFill | Self::ShapeEdge => world.get::<me_render::SpriteShape2D>(entity).map(|v| if self == Self::ShapeFill { v.fill_color } else { v.edge_color }),
            Self::Standard(color) => return color.get(world, entity),
            Self::DropZone(color) => world.get::<me_scene::UiDropZone>(entity).map(|zone| color.get(zone)),
            Self::Light2D => world.get::<me_render::Light2D>(entity).map(|v| [v.color[0], v.color[1], v.color[2], 1.0]),
            Self::Sprite => world.get::<SpriteRenderer>(entity).map(|v| v.color),
            Self::Tilemap => world.get::<me_ecs::tilemap::Tilemap>(entity).map(|v| v.color),
            Self::Image => world.get::<UiImage>(entity).map(|v| v.color),
            Self::RawImage => world.get::<me_scene::UiRawImage>(entity).map(|v| v.tint),
            Self::Text => world.get::<UiText>(entity).map(|v| v.color),
            target if target.is_input() => world.get::<me_scene::UiInputField>(entity).map(|v| match target {
                Self::InputNormal => v.normal_color, Self::InputFocused => v.focused_color,
                Self::InputCaret => v.effective_edit_style().caret_color,
                Self::InputSelection => v.effective_edit_style().selection_color,
                _ => v.disabled_color,
            }),
            _ => world.get::<UiButton>(entity).map(|v| match self {
                Self::Normal => v.normal_color, Self::Hover => v.hovered_color, Self::Focus => v.focused_color, Self::Press => v.pressed_color, _ => v.disabled_color,
            }),
        }.unwrap_or([1.0; 4])
    }

    pub(crate) fn write_input(self, field: &mut me_scene::UiInputField, color: [f32; 4]) {
        match self {
            Self::InputNormal => field.normal_color = color,
            Self::InputFocused => field.focused_color = color,
            Self::InputDisabled => field.disabled_color = color,
            Self::InputCaret | Self::InputSelection => {
                let mut style = field.effective_edit_style();
                if self == Self::InputCaret { style.caret_color = color; } else { style.selection_color = color; }
                field.set_edit_style(style);
            }
            _ => {}
        }
    }

    pub(crate) fn write_shape(self, shape: &mut me_render::SpriteShape2D, color: [f32; 4]) {
        if self == Self::ShapeFill { shape.fill_color = color; } else { shape.edge_color = color; }
    }

    pub(crate) fn set(self, world: &mut World, entity: Entity, color: [f32; 4]) {
        match self {
            Self::ShapeFill | Self::ShapeEdge => { if let Some(mut shape) = world.get_mut::<me_render::SpriteShape2D>(entity) { self.write_shape(&mut shape, color); } }
            Self::Standard(target) => target.set(world, entity, color),
            Self::DropZone(target) => { if let Some(mut zone) = world.get_mut::<me_scene::UiDropZone>(entity) { target.set(&mut zone, color); } }
            Self::Light2D => { if let Some(mut v) = world.get_mut::<me_render::Light2D>(entity) { v.color = [color[0], color[1], color[2]]; } }
            Self::Sprite => { if let Some(mut v) = world.get_mut::<SpriteRenderer>(entity) { v.color = color; } }
            Self::Tilemap => { if let Some(mut v) = world.get_mut::<me_ecs::tilemap::Tilemap>(entity) { v.color = color; } }
            Self::Image => { if let Some(mut v) = world.get_mut::<UiImage>(entity) { v.color = color; } }
            Self::RawImage => { if let Some(mut v) = world.get_mut::<me_scene::UiRawImage>(entity) { v.tint = color; } }
            Self::Text => { if let Some(mut v) = world.get_mut::<UiText>(entity) { v.color = color; } }
            target if target.is_input() => {
                if let Some(mut v) = world.get_mut::<me_scene::UiInputField>(entity) {
                    target.write_input(&mut v, color);
                }
            }
            _ => {
                if let Some(mut v) = world.get_mut::<UiButton>(entity) {
                    match self {
                        Self::Normal => v.normal_color = color, Self::Hover => v.hovered_color = color, Self::Focus => v.focused_color = color,
                        Self::Press => v.pressed_color = color, _ => v.disabled_color = color,
                    }
                }
            }
        }
    }
}
