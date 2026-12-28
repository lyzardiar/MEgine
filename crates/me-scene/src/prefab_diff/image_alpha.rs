//! Preserve historical Image field data through Prefab comparison and restoration.

use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Field, required}};
use crate::{EntityRecord, UI_IMAGE_LINEAR_GRADIENT_KEY, UiImage, UiImageGradientDirection, UiImageLinearGradient};
use serde::{Serialize, de::DeserializeOwned};

pub(super) type GradientBits = (UiImageGradientDirection, bool, [u32; 4], [u32; 4]);
type ImageBits = (Option<u32>, Option<GradientBits>, Option<u32>);

#[cfg(feature = "ron-format")]
pub(super) fn with_bits(value: &impl Serialize, comparable: &impl Serialize, bits: &impl Serialize) -> Result<Value, Error> {
    let mut field = Value::project(value, comparable)?;
    field.historical_bits = Some(ron::to_string(bits).map_err(|error| Error::InvalidValue(error.to_string()))?);
    Ok(field)
}

#[cfg(not(feature = "ron-format"))]
pub(super) fn with_bits(_value: &impl Serialize, _comparable: &impl Serialize, _bits: &impl Serialize) -> Result<Value, Error> {
    Err(Error::InvalidValue("RON format disabled in this build".into()))
}

#[cfg(feature = "ron-format")]
pub(super) fn parse<T: DeserializeOwned>(value: &str) -> Result<T, Error> {
    ron::from_str(value).map_err(|error| Error::InvalidValue(error.to_string()))
}

#[cfg(not(feature = "ron-format"))]
pub(super) fn parse<T: DeserializeOwned>(_value: &str) -> Result<T, Error> {
    Err(Error::InvalidValue("RON format disabled in this build".into()))
}

fn decode_threshold(value: &Value) -> Result<Option<f32>, Error> {
    if let Some(bits) = &value.historical_bits { return parse::<u32>(bits).map(|bits| Some(f32::from_bits(bits))); }
    parse(value.as_ron())
}

pub(super) fn nonfinite_gradient_bits(gradient: UiImageLinearGradient) -> Option<GradientBits> {
    gradient.start_color.iter().chain(&gradient.end_color).any(|value| !value.is_finite()).then(|| {
        (gradient.direction, gradient.reverse, gradient.start_color.map(f32::to_bits), gradient.end_color.map(f32::to_bits))
    })
}

pub(super) fn gradient_from_bits((direction, reverse, start_color, end_color): GradientBits) -> UiImageLinearGradient {
    UiImageLinearGradient { direction, reverse, start_color: start_color.map(f32::from_bits), end_color: end_color.map(f32::from_bits) }
}

fn read_image(image: &UiImage) -> Result<Value, Error> {
    let threshold = image.alpha_hit_threshold.filter(|value| !value.is_finite()).map(f32::to_bits);
    let gradient = image.linear_gradient.and_then(nonfinite_gradient_bits);
    let multiplier = image.pixels_per_unit_multiplier;
    let multiplier = (!multiplier.is_finite()).then(|| multiplier.to_bits());
    if threshold.is_none() && gradient.is_none() && multiplier.is_none() { return Value::new(image); }
    let mut comparable = image.clone();
    if threshold.is_some() { comparable.alpha_hit_threshold = None; }
    if gradient.is_some() { comparable.linear_gradient = None; }
    if multiplier.is_some() { comparable.pixels_per_unit_multiplier = 1.0; }
    let bits = (threshold, gradient, multiplier);
    with_bits(image, &(comparable, bits), &bits)
}

fn decode_image(value: &Value) -> Result<UiImage, Error> {
    let mut image: UiImage = parse(value.as_ron())?;
    if let Some(bits) = &value.historical_bits {
        let (threshold, gradient, multiplier): ImageBits = parse(bits)?;
        if let Some(threshold) = threshold { image.alpha_hit_threshold = Some(f32::from_bits(threshold)); }
        if let Some(gradient) = gradient { image.linear_gradient = Some(gradient_from_bits(gradient)); }
        if let Some(multiplier) = multiplier { image.pixels_per_unit_multiplier = f32::from_bits(multiplier); }
    }
    read_image(&image)?;
    Ok(image)
}

pub(super) const IMAGE: Field = Field {
    key: "ui_image",
    read: |record| record.ui_image.as_ref().map(read_image).transpose(),
    write: |record, value| { record.ui_image = value.map(decode_image).transpose()?; Ok(()) },
};

pub(super) const THRESHOLD: Field = Field {
    key: "ui_image.alpha_hit_threshold",
    read: |record| record.ui_image.as_ref().map(|image| {
        let threshold = image.alpha_hit_threshold;
        if let Some(value) = threshold.filter(|value| !value.is_finite()) {
            return with_bits(&threshold, &value.to_bits(), &value.to_bits());
        }
        Value::new(&threshold)
    }).transpose(),
    write: |record, value| {
        record.ui_image.as_mut().ok_or(Error::ComponentMissing)?.alpha_hit_threshold = decode_threshold(required(value)?)?;
        Ok(())
    },
};

pub(super) const MULTIPLIER_KEY: &str = "ui_image.pixels_per_unit_multiplier";

pub(super) const MULTIPLIER: Field = Field {
    key: MULTIPLIER_KEY,
    read: |record| record.ui_image.as_ref().map(|image| {
        let multiplier = image.pixels_per_unit_multiplier;
        if multiplier.is_finite() { return Value::new(&multiplier); }
        let bits = multiplier.to_bits();
        with_bits(&multiplier, &bits, &bits)
    }).transpose(),
    write: |record, value| {
        let value = required(value)?;
        let multiplier = match &value.historical_bits {
            Some(bits) => f32::from_bits(parse(bits)?),
            None => parse(value.as_ron())?,
        };
        record.ui_image.as_mut().ok_or(Error::ComponentMissing)?.pixels_per_unit_multiplier = multiplier;
        Ok(())
    },
};

pub(super) fn read_gradient(gradient: Option<UiImageLinearGradient>) -> Result<Value, Error> {
    if let Some(bits) = gradient.and_then(nonfinite_gradient_bits) {
        return with_bits(&gradient, &bits, &bits);
    }
    Value::new(&gradient)
}

pub(super) fn decode_gradient(value: &Value) -> Result<Option<UiImageLinearGradient>, Error> {
    match &value.historical_bits {
        Some(bits) => Ok(Some(gradient_from_bits(parse(bits)?))),
        None => parse(value.as_ron()),
    }
}

pub(super) const GRADIENT: Field = Field {
    key: UI_IMAGE_LINEAR_GRADIENT_KEY,
    read: |record| record.ui_image.as_ref().map(|image| read_gradient(image.linear_gradient)).transpose(),
    write: |record, value| {
        record.ui_image.as_mut().ok_or(Error::ComponentMissing)?.linear_gradient = decode_gradient(required(value)?)?;
        Ok(())
    },
};

pub(super) fn validate_edit(record: &mut EntityRecord, key: &str) -> Result<(), Error> {
    if matches!(key, "ui_image" | UI_IMAGE_LINEAR_GRADIENT_KEY)
        && let Some(image) = &mut record.ui_image
        && let Some(gradient) = image.linear_gradient {
        image.linear_gradient = Some(gradient.normalized_for_authoring().ok_or_else(|| Error::InvalidValue(UI_IMAGE_LINEAR_GRADIENT_KEY.into()))?);
    }
    Ok(())
}
