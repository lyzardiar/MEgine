//! Preserve authored alpha thresholds when Prefab snapshots carry historical non-finite values.

use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Field, required}};
use crate::UiImage;
use serde::{Serialize, de::DeserializeOwned};

fn with_bits(value: &impl Serialize, comparable: &impl Serialize, bits: u32) -> Result<Value, Error> {
    let mut field = Value::project(value, comparable)?;
    field.historical_bits = Some(bits.to_string());
    Ok(field)
}

fn parse<T: DeserializeOwned>(value: &str) -> Result<T, Error> {
    ron::from_str(value).map_err(|error| Error::InvalidValue(error.to_string()))
}

fn decode_threshold(value: &Value) -> Result<Option<f32>, Error> {
    if let Some(bits) = &value.historical_bits { return parse::<u32>(bits).map(|bits| Some(f32::from_bits(bits))); }
    parse(value.as_ron())
}

fn read_image(image: &UiImage) -> Result<Value, Error> {
    let Some(threshold) = image.alpha_hit_threshold.filter(|value| !value.is_finite()) else { return Value::new(image); };
    let comparable = UiImage { alpha_hit_threshold: None, ..image.clone() };
    with_bits(image, &(comparable, threshold.to_bits()), threshold.to_bits())
}

fn decode_image(value: &Value) -> Result<UiImage, Error> {
    let mut image: UiImage = parse(value.as_ron())?;
    if let Some(bits) = &value.historical_bits { image.alpha_hit_threshold = Some(f32::from_bits(parse(bits)?)); }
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
            return with_bits(&threshold, &value.to_bits(), value.to_bits());
        }
        Value::new(&threshold)
    }).transpose(),
    write: |record, value| {
        record.ui_image.as_mut().ok_or(Error::ComponentMissing)?.alpha_hit_threshold = decode_threshold(required(value)?)?;
        Ok(())
    },
};
