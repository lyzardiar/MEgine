//! Whitelisted UiImage fill keys shared by Prefab diff, propagation and revert.

use crate::{CanvasComponentEdit, PrefabAsset, UiImage};
use me_base::ImageFillConfig;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrefabImageFillField { Method, Origin, Amount, Clockwise }

impl PrefabImageFillField {
    pub const ALL: [Self; 4] = [Self::Method, Self::Origin, Self::Amount, Self::Clockwise];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Method => "ui_image.fill.method",
            Self::Origin => "ui_image.fill.origin",
            Self::Amount => "ui_image.fill.amount",
            Self::Clockwise => "ui_image.fill.clockwise",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> { Self::ALL.into_iter().find(|field| field.key() == key) }

    fn copy(self, source: ImageFillConfig, target: &mut ImageFillConfig) {
        match self {
            Self::Method => target.method = source.method,
            Self::Origin => target.origin = source.origin,
            Self::Amount => target.amount = source.amount,
            Self::Clockwise => target.clockwise = source.clockwise,
        }
    }

    fn differs(self, source: ImageFillConfig, instance: ImageFillConfig) -> bool {
        match self {
            Self::Method => instance.method != source.method,
            Self::Origin => instance.origin != instance.method.sanitize_origin(source.origin),
            Self::Amount => instance.amount.to_bits() != source.amount.to_bits(),
            Self::Clockwise => instance.clockwise != source.clockwise,
        }
    }
}

/// Query the current inherited differences for a pair of present Image components.
pub fn prefab_image_fill_overrides(source: ImageFillConfig, instance: ImageFillConfig) -> impl Iterator<Item = PrefabImageFillField> {
    let (source, instance) = (source.normalized(), instance.normalized());
    PrefabImageFillField::ALL.into_iter().filter(move |field| field.differs(source, instance))
}

/// Keep only the locally overridden fill values. Collapse a key when its effective value equals the source.
pub fn merge_prefab_image_fill(source: ImageFillConfig, instance: ImageFillConfig, keys: &mut BTreeSet<String>) -> ImageFillConfig {
    let (source, instance) = (source.normalized(), instance.normalized());
    let mut merged = source;
    for field in PrefabImageFillField::ALL {
        if keys.contains(field.key()) { field.copy(instance, &mut merged); }
    }
    let merged = merged.normalized();
    for field in PrefabImageFillField::ALL {
        if !field.differs(source, merged) { keys.remove(field.key()); }
    }
    merged
}

impl PrefabAsset {
    /// Apply fill overrides to an in-memory template copy by its source record ID before instantiation.
    pub fn merge_image_fill_overrides(&mut self, source_entity_id: u64, instance: ImageFillConfig, keys: &mut BTreeSet<String>) -> bool {
        let Some(image) = self.entities.iter_mut().find(|record| record.stable_id == source_entity_id).and_then(|record| record.ui_image.as_mut()) else { return false; };
        image.fill = merge_prefab_image_fill(image.fill, instance, keys);
        true
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrefabImageRevert {
    Field(PrefabImageFillField),
    Component,
}

/// Prepare the Image edit for a revert against a resolved source. The owning Prefab
/// transaction applies the edit and updates any instance link and override metadata.
pub fn revert_prefab_image(source: Option<&UiImage>, instance: Option<&UiImage>, revert: PrefabImageRevert) -> Option<CanvasComponentEdit> {
    let replacement = match revert {
        PrefabImageRevert::Field(field) => {
            let mut image = instance?.clone();
            field.copy(source?.fill.normalized(), &mut image.fill);
            Some(image.normalized())
        }
        PrefabImageRevert::Component => source.cloned().map(UiImage::normalized),
    };
    (instance != replacement.as_ref()).then_some(CanvasComponentEdit::Image(replacement))
}
