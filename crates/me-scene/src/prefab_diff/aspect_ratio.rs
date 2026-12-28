//! Historical AspectRatioFitter values use a field-local bit representation.

use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Component, Field, required}};
use crate::AspectRatioFitter;
use serde::{Serialize, de::DeserializeOwned};

pub(super) const COMPONENT_KEY: &str = "aspect_ratio_fitter";
pub(super) const RATIO_KEY: &str = "aspect_ratio_fitter.aspect_ratio";

fn snapshot<T: Serialize, C: Serialize>(value: &T, ratio: f32, comparable: impl FnOnce(u32) -> C) -> Result<Value, Error> {
    if ratio.is_finite() && ratio > 0.0 { return Value::new(value); }
    let bits = ratio.to_bits();
    let mut field = Value::project(value, &comparable(bits))?;
    field.historical_bits = Some(bits.to_string());
    Ok(field)
}

#[cfg(feature = "ron-format")]
fn decode<T: DeserializeOwned>(value: &Value) -> Result<(T, Option<f32>), Error> {
    let invalid = |error: ron::error::SpannedError| Error::InvalidValue(error.to_string());
    let parsed = ron::from_str(value.as_ron()).map_err(invalid)?;
    let ratio = value.historical_bits.as_ref().map(|bits| ron::from_str::<u32>(bits).map(f32::from_bits)).transpose().map_err(invalid)?;
    Ok((parsed, ratio))
}

#[cfg(not(feature = "ron-format"))]
fn decode<T: DeserializeOwned>(_value: &Value) -> Result<(T, Option<f32>), Error> {
    Err(Error::InvalidValue("RON format disabled in this build".into()))
}

pub(super) const FITTER: Component = Component {
    whole: Field {
        key: COMPONENT_KEY,
        read: |record| record.aspect_ratio_fitter.as_ref().map(|value| snapshot(value, value.aspect_ratio, |bits| (value.mode, bits))).transpose(),
        write: |record, value| {
            record.aspect_ratio_fitter = value.map(|value| {
                let (mut fitter, ratio) = decode::<AspectRatioFitter>(value)?;
                if let Some(ratio) = ratio { fitter.aspect_ratio = ratio; }
                Ok::<_, Error>(fitter)
            }).transpose()?;
            // Record the dependency so a Prefab inverse can remove it when it was created here.
            if record.aspect_ratio_fitter.is_some() { record.rect_transform.get_or_insert_default(); }
            Ok(())
        },
    },
    fields: &[
        Field {
            key: "aspect_ratio_fitter.mode",
            read: |record| record.aspect_ratio_fitter.as_ref().map(|value| Value::new(&value.mode)).transpose(),
            write: |record, value| {
                record.aspect_ratio_fitter.as_mut().ok_or(Error::ComponentMissing)?.mode = required(value)?.decode()?;
                Ok(())
            },
        },
        Field {
            key: RATIO_KEY,
            read: |record| record.aspect_ratio_fitter.as_ref().map(|value| snapshot(&value.aspect_ratio, value.aspect_ratio, |bits| bits)).transpose(),
            write: |record, value| {
                let (parsed, ratio) = decode::<f32>(required(value)?)?;
                record.aspect_ratio_fitter.as_mut().ok_or(Error::ComponentMissing)?.aspect_ratio = ratio.unwrap_or(parsed);
                Ok(())
            },
        },
    ],
    present: |record| record.aspect_ratio_fitter.is_some(),
    optional: true,
};
