use super::{AspectRatioProbeFrame, FixtureNames};
use bevy_ecs::prelude::{Entity, World};
use me_ecs::LocalTransform;
use me_scene::{AspectRatioFitMode, AspectRatioFitter, ContentSizeFitter, LayoutGroupKind, RectMask2D, RectTransform, UiLayoutElement, UiLayoutGroup};
use serde::Deserialize;

/// Operations available to a fixture before the host advances one frame.
#[derive(Deserialize)]
pub enum AspectRatioProbeEdit {
    SizeDelta(String, [f32; 2]),
    Anchors(String, [f32; 2], [f32; 2]),
    AnchoredPosition(String, [f32; 2]),
    RectRotation(String, f32),
    /// Change projection scale through the normal transform propagation.
    LocalScale(String, [f32; 3]),
    GroupEnabled(String, bool),
    GroupControlAxes(String, [bool; 2]),
    IgnoreLayout(String, bool),
    ContentFit(String, Option<ContentSizeFitter>),
    RectClip(String, bool),
    AspectMode(String, AspectRatioFitMode),
    /// Raw ratio so the fixture can exercise invalid author values.
    AspectRatio(String, f32),
}

impl AspectRatioProbeFrame {
    pub fn apply_before(&self, world: &mut World) -> Result<(), String> {
        if self.before.is_empty() { return Ok(()); }
        let names = FixtureNames::new(world);
        // Resolve and check the entire list before writing any author values.
        let targets = self.before.iter().enumerate().map(|(index, edit)| {
            edit.resolve(world, &names).map_err(|err| format!("AspectRatioProbe frame {:?} before #{}: {err}", self.id, index + 1))
        }).collect::<Result<Vec<_>, _>>()?;
        for (edit, entity) in self.before.iter().zip(targets) { edit.apply(world, entity); }
        Ok(())
    }
}

impl AspectRatioProbeEdit {
    fn resolve(&self, world: &World, names: &FixtureNames<'_>) -> Result<Entity, String> {
        let name = match self {
            Self::SizeDelta(name, _) | Self::Anchors(name, ..) | Self::AnchoredPosition(name, _) | Self::RectRotation(name, _) | Self::LocalScale(name, _)
            | Self::GroupEnabled(name, _) | Self::GroupControlAxes(name, _) | Self::IgnoreLayout(name, _) | Self::ContentFit(name, _) | Self::RectClip(name, _)
            | Self::AspectMode(name, _) | Self::AspectRatio(name, _) => name,
        };
        let entity = names.resolve(name)?;
        let required = match self {
            Self::SizeDelta(..) | Self::Anchors(..) | Self::AnchoredPosition(..) | Self::RectRotation(..)
            | Self::RectClip(..) | Self::ContentFit(..) | Self::IgnoreLayout(..) => world.get::<RectTransform>(entity).is_none().then_some("RectTransform"),
            Self::LocalScale(..) => world.get::<LocalTransform>(entity).is_none().then_some("LocalTransform"),
            Self::GroupEnabled(..) => world.get::<UiLayoutGroup>(entity).is_none().then_some("UiLayoutGroup"),
            Self::GroupControlAxes(..) => (!world.get::<UiLayoutGroup>(entity).is_some_and(|g| matches!(g.kind, LayoutGroupKind::Horizontal(_) | LayoutGroupKind::Vertical(_))))
                .then_some("linear UiLayoutGroup"),
            Self::AspectMode(..) | Self::AspectRatio(..) => world.get::<AspectRatioFitter>(entity).is_none().then_some("AspectRatioFitter"),
        };
        match required {
            Some(component) => Err(format!("fixture node {name:?} requires {component}")),
            None => Ok(entity),
        }
    }

    fn apply(&self, world: &mut World, entity: Entity) {
        match *self {
            Self::SizeDelta(_, size) => world.get_mut::<RectTransform>(entity).unwrap().size_delta = size,
            Self::Anchors(_, min, max) => {
                let mut rect = world.get_mut::<RectTransform>(entity).unwrap();
                rect.anchor_min = min;
                rect.anchor_max = max;
            }
            Self::AnchoredPosition(_, position) => world.get_mut::<RectTransform>(entity).unwrap().anchored_position = position,
            Self::RectRotation(_, degrees) => world.get_mut::<RectTransform>(entity).unwrap().rotation_degrees = degrees,
            Self::LocalScale(_, scale) => world.get_mut::<LocalTransform>(entity).unwrap().scale = scale,
            Self::GroupEnabled(_, enabled) => world.get_mut::<UiLayoutGroup>(entity).unwrap().enabled = enabled,
            Self::GroupControlAxes(_, axes) => {
                let mut group = world.get_mut::<UiLayoutGroup>(entity).unwrap();
                match &mut group.kind {
                    LayoutGroupKind::Horizontal(linear) | LayoutGroupKind::Vertical(linear) => {
                        [linear.child_control_width, linear.child_control_height] = axes;
                    }
                    LayoutGroupKind::Grid(_) => unreachable!("probe edit requires a linear group"),
                }
            }
            Self::IgnoreLayout(_, ignore_layout) => {
                let element = world.get::<UiLayoutElement>(entity).copied().unwrap_or_default();
                world.entity_mut(entity).insert(UiLayoutElement { ignore_layout, ..element });
            }
            Self::ContentFit(_, Some(fitter)) => { world.entity_mut(entity).insert(fitter); }
            Self::ContentFit(_, None) => { world.entity_mut(entity).remove::<ContentSizeFitter>(); }
            Self::RectClip(_, enabled) => {
                let mask = world.get::<RectMask2D>(entity).copied().unwrap_or_default();
                world.entity_mut(entity).insert(RectMask2D { enabled, ..mask });
            }
            Self::AspectMode(_, mode) => world.get_mut::<AspectRatioFitter>(entity).unwrap().mode = mode,
            Self::AspectRatio(_, ratio) => world.get_mut::<AspectRatioFitter>(entity).unwrap().aspect_ratio = ratio,
        }
    }
}
