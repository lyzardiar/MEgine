//! Effective values for exactly the channels owned by 2D animation.

use crate::{EntityRecord, RectTransform, UiImage, UiText};
use bevy_ecs::prelude::*;
use me_anim::anim2d::{TrackProperty2D, TrackValue2D};
use me_base::JointPose2D;
use me_ecs::LocalTransform;
use me_render::{SpriteRenderer, sprite_assets::SpriteReference};
use super::{property_generic, sprite_reference_2d};

#[derive(Clone, Debug, PartialEq)]
pub enum AnimationValue2D {
    Sprite(SpriteReference),
    Rgb([f32; 3]),
    Opacity(f32),
    Position([f32; 2]),
    Translation([f32; 3]),
    BonePose2D(JointPose2D),
    FillAmount(f32),
    Scalar(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
}

impl From<TrackValue2D> for AnimationValue2D {
    fn from(value: TrackValue2D) -> Self {
        match value {
            TrackValue2D::SpriteFrame(reference) => Self::Sprite(sprite_reference_2d(&reference)),
            TrackValue2D::Rgb(rgb) => Self::Rgb(rgb),
            TrackValue2D::Opacity(alpha) => Self::Opacity(alpha),
            TrackValue2D::ImageFillAmount(amount) => Self::FillAmount(amount),
            TrackValue2D::AnchoredPosition(position) => Self::Position(position),
            TrackValue2D::LocalTranslation(translation) => Self::Translation(translation),
            TrackValue2D::BonePose2D(pose) => Self::BonePose2D(pose),
            TrackValue2D::Scalar(scalar) => Self::Scalar(scalar),
            TrackValue2D::Vec2(vec) => Self::Vec2(vec),
            TrackValue2D::Vec3(vec) => Self::Vec3(vec),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AnimationChannel2D {
    pub target: Entity,
    pub property: TrackProperty2D,
}

impl AnimationChannel2D {
    pub(super) fn read(self, world: &World) -> Option<AnimationValue2D> {
        use TrackProperty2D::*;
        let sprite = |guid, path: &String, slice_id| AnimationValue2D::Sprite(SpriteReference { guid, path: path.clone(), slice_id });
        let rgb = |[r, g, b, _]: [f32; 4]| AnimationValue2D::Rgb([r, g, b]);
        Some(match self.property {
            SpriteFrame => {
                let s = world.get::<SpriteRenderer>(self.target)?;
                sprite(s.sprite_guid, &s.sprite_path, s.sprite_slice_id)
            }
            ImageFrame => {
                let i = world.get::<UiImage>(self.target)?;
                sprite(i.sprite_guid, &i.sprite_path, i.sprite_slice_id)
            }
            SpriteRgb => rgb(world.get::<SpriteRenderer>(self.target)?.color),
            ImageRgb => rgb(world.get::<UiImage>(self.target)?.color),
            TextRgb => rgb(world.get::<UiText>(self.target)?.color),
            SpriteOpacity => AnimationValue2D::Opacity(world.get::<SpriteRenderer>(self.target)?.color[3]),
            ImageFillAmount => AnimationValue2D::FillAmount(world.get::<UiImage>(self.target)?.fill.amount),
            ImageOpacity => AnimationValue2D::Opacity(world.get::<UiImage>(self.target)?.color[3]),
            TextOpacity => AnimationValue2D::Opacity(world.get::<UiText>(self.target)?.color[3]),
            AnchoredPosition => AnimationValue2D::Position(world.get::<RectTransform>(self.target)?.anchored_position),
            LocalTranslation => AnimationValue2D::Translation(world.get::<LocalTransform>(self.target)?.translation),
            Generic(prop) => return property_generic::read(world, self.target, prop),
            BonePose2D(_) => return None,
        })
    }

    pub(super) fn write_record(self, record: &mut EntityRecord, value: &AnimationValue2D) {
        use AnimationValue2D::*;
        use TrackProperty2D::*;
        match (self.property, value) {
            (SpriteFrame, Sprite(frame)) => {
                if let Some(sprite) = &mut record.sprite {
                    sprite.sprite_guid = frame.guid;
                    sprite.sprite_path.clone_from(&frame.path);
                    sprite.sprite_slice_id = frame.slice_id;
                }
            }
            (ImageFrame, Sprite(frame)) => {
                if let Some(image) = &mut record.ui_image {
                    image.sprite_guid = frame.guid;
                    image.sprite_path.clone_from(&frame.path);
                    image.sprite_slice_id = frame.slice_id;
                }
            }
            (ImageFillAmount, FillAmount(amount)) => {
                if let Some(image) = &mut record.ui_image { image.fill.amount = *amount; }
            }
            (AnchoredPosition, Position(position)) => {
                if let Some(rect) = &mut record.rect_transform { rect.anchored_position = *position; }
            }
            (LocalTranslation, Translation(translation)) => record.translation = *translation,
            (Generic(prop), value) => property_generic::write_record(record, prop, value),
            (property, value) => {
                let color = match property {
                    SpriteRgb | SpriteOpacity => record.sprite.as_mut().map(|sprite| &mut sprite.color),
                    ImageRgb | ImageOpacity => record.ui_image.as_mut().map(|image| &mut image.color),
                    TextRgb | TextOpacity => record.ui_text.as_mut().map(|text| &mut text.color),
                    _ => None,
                };
                if let Some(color) = color {
                    match value {
                        Rgb(rgb) => color[..3].copy_from_slice(rgb),
                        Opacity(alpha) => color[3] = *alpha,
                        _ => {}
                    }
                }
            }
        }
    }

    pub(super) fn write(self, world: &mut World, value: &AnimationValue2D) {
        use AnimationValue2D::*;
        use TrackProperty2D::*;
        if let Generic(prop) = self.property {
            property_generic::write(world, self.target, prop, value);
            return;
        }
        let Some(current) = self.read(world) else { return };
        let unchanged = match (&current, value) {
            (FillAmount(before), FillAmount(after)) => before.to_bits() == after.to_bits(),
            _ => current == *value,
        };
        if unchanged { return; }
        let e = self.target;
        match (self.property, value) {
            (SpriteFrame, Sprite(reference)) => {
                let mut item = world.get_mut::<SpriteRenderer>(e).unwrap();
                item.sprite_guid = reference.guid;
                item.sprite_path.clone_from(&reference.path);
                item.sprite_slice_id = reference.slice_id;
            }
            (ImageFrame, Sprite(reference)) => {
                let mut item = world.get_mut::<UiImage>(e).unwrap();
                item.sprite_guid = reference.guid;
                item.sprite_path.clone_from(&reference.path);
                item.sprite_slice_id = reference.slice_id;
            }
            (SpriteRgb, Rgb(rgb)) => world.get_mut::<SpriteRenderer>(e).unwrap().color[..3].copy_from_slice(rgb),
            (ImageRgb, Rgb(rgb)) => world.get_mut::<UiImage>(e).unwrap().color[..3].copy_from_slice(rgb),
            (TextRgb, Rgb(rgb)) => world.get_mut::<UiText>(e).unwrap().color[..3].copy_from_slice(rgb),
            (SpriteOpacity, Opacity(alpha)) => world.get_mut::<SpriteRenderer>(e).unwrap().color[3] = *alpha,
            (ImageFillAmount, FillAmount(amount)) => world.get_mut::<UiImage>(e).unwrap().fill.amount = *amount,
            (ImageOpacity, Opacity(alpha)) => world.get_mut::<UiImage>(e).unwrap().color[3] = *alpha,
            (TextOpacity, Opacity(alpha)) => world.get_mut::<UiText>(e).unwrap().color[3] = *alpha,
            (AnchoredPosition, Position(position)) => world.get_mut::<RectTransform>(e).unwrap().anchored_position = *position,
            (LocalTranslation, Translation(translation)) => world.get_mut::<LocalTransform>(e).unwrap().translation = *translation,
            _ => {}
        }
    }
}
