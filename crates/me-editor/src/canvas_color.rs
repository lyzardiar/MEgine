//! Canvas targets for the shared RGBA picker.

use me_ecs::{Entity, World};
use me_render::SpriteRenderer;
use me_scene::{UiButton, UiImage, UiText};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CanvasColor { Sprite, Image, Text, Normal, Hover, Focus, Press, Disabled, Tilemap, InputNormal, InputFocused, InputDisabled }

impl CanvasColor {
    pub(crate) fn from_trigger(id: &str) -> Option<Self> {
        [Self::Sprite, Self::Image, Self::Text, Self::Normal, Self::Hover, Self::Focus, Self::Press, Self::Disabled, Self::Tilemap, Self::InputNormal, Self::InputFocused, Self::InputDisabled].into_iter().find(|target| target.trigger() == id)
    }

    pub(crate) fn is_input(self) -> bool { matches!(self, Self::InputNormal | Self::InputFocused | Self::InputDisabled) }

    pub(crate) fn trigger(self) -> &'static str {
        match self {
            Self::Tilemap => "OpenColor_Tilemap",
            Self::Sprite => "OpenColor_Sprite", Self::Image => "OpenColor_UiImage", Self::Text => "OpenColor_UiText",
            Self::Normal => "OpenColor_BtnNormal", Self::Hover => "OpenColor_BtnHover", Self::Focus => "OpenColor_BtnFocus", Self::Press => "OpenColor_BtnPress",
            Self::Disabled => "OpenColor_BtnDisabled",
            Self::InputNormal => "Color_InputNormal", Self::InputFocused => "Color_InputFocused", Self::InputDisabled => "Color_InputDisabled",
        }
    }

    pub(crate) fn get(self, world: &World, entity: Entity) -> [f32; 4] {
        match self {
            Self::Sprite => world.get::<SpriteRenderer>(entity).map(|v| v.color),
            Self::Tilemap => world.get::<me_ecs::tilemap::Tilemap>(entity).map(|v| v.color),
            Self::Image => world.get::<UiImage>(entity).map(|v| v.color),
            Self::Text => world.get::<UiText>(entity).map(|v| v.color),
            target if target.is_input() => world.get::<me_scene::UiInputField>(entity).map(|v| match target {
                Self::InputNormal => v.normal_color, Self::InputFocused => v.focused_color, _ => v.disabled_color,
            }),
            _ => world.get::<UiButton>(entity).map(|v| match self {
                Self::Normal => v.normal_color, Self::Hover => v.hovered_color, Self::Focus => v.focused_color, Self::Press => v.pressed_color, _ => v.disabled_color,
            }),
        }.unwrap_or([1.0; 4])
    }

    pub(crate) fn set(self, world: &mut World, entity: Entity, color: [f32; 4]) {
        match self {
            Self::Sprite => { if let Some(mut v) = world.get_mut::<SpriteRenderer>(entity) { v.color = color; } }
            Self::Tilemap => { if let Some(mut v) = world.get_mut::<me_ecs::tilemap::Tilemap>(entity) { v.color = color; } }
            Self::Image => { if let Some(mut v) = world.get_mut::<UiImage>(entity) { v.color = color; } }
            Self::Text => { if let Some(mut v) = world.get_mut::<UiText>(entity) { v.color = color; } }
            target if target.is_input() => {
                if let Some(mut v) = world.get_mut::<me_scene::UiInputField>(entity) {
                    match target { Self::InputNormal => v.normal_color = color, Self::InputFocused => v.focused_color = color, _ => v.disabled_color = color }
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
