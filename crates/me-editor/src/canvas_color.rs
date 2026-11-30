//! Canvas targets for the shared RGBA picker.

use me_ecs::{Entity, World};
use me_render::SpriteRenderer;
use me_scene::{UiButton, UiImage, UiText};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CanvasColor { Light2D, Sprite, Image, Text, Normal, Hover, Press, Disabled }

impl CanvasColor {
    pub(crate) fn from_trigger(id: &str) -> Option<Self> {
        [Self::Light2D, Self::Sprite, Self::Image, Self::Text, Self::Normal, Self::Hover, Self::Press, Self::Disabled].into_iter().find(|target| target.trigger() == id)
    }

    pub(crate) fn trigger(self) -> &'static str {
        match self {
            Self::Light2D => "Btn_Light2dColorSwatch",
            Self::Sprite => "OpenColor_Sprite", Self::Image => "OpenColor_UiImage", Self::Text => "OpenColor_UiText",
            Self::Normal => "OpenColor_BtnNormal", Self::Hover => "OpenColor_BtnHover", Self::Press => "OpenColor_BtnPress",
            Self::Disabled => "OpenColor_BtnDisabled",
        }
    }

    pub(crate) fn get(self, world: &World, entity: Entity) -> [f32; 4] {
        match self {
            Self::Light2D => world.get::<me_render::Light2D>(entity).map(|v| [v.color[0], v.color[1], v.color[2], 1.0]),
            Self::Sprite => world.get::<SpriteRenderer>(entity).map(|v| v.color),
            Self::Image => world.get::<UiImage>(entity).map(|v| v.color),
            Self::Text => world.get::<UiText>(entity).map(|v| v.color),
            _ => world.get::<UiButton>(entity).map(|v| match self {
                Self::Normal => v.normal_color, Self::Hover => v.hovered_color, Self::Press => v.pressed_color, _ => v.disabled_color,
            }),
        }.unwrap_or([1.0; 4])
    }

    pub(crate) fn set(self, world: &mut World, entity: Entity, color: [f32; 4]) {
        match self {
            Self::Light2D => { if let Some(mut v) = world.get_mut::<me_render::Light2D>(entity) { v.color = [color[0], color[1], color[2]]; } }
            Self::Sprite => { if let Some(mut v) = world.get_mut::<SpriteRenderer>(entity) { v.color = color; } }
            Self::Image => { if let Some(mut v) = world.get_mut::<UiImage>(entity) { v.color = color; } }
            Self::Text => { if let Some(mut v) = world.get_mut::<UiText>(entity) { v.color = color; } }
            _ => {
                if let Some(mut v) = world.get_mut::<UiButton>(entity) {
                    match self {
                        Self::Normal => v.normal_color = color, Self::Hover => v.hovered_color = color,
                        Self::Press => v.pressed_color = color, _ => v.disabled_color = color,
                    }
                }
            }
        }
    }
}
