//! Effect fields can carry historical invalid values through read, merge and revert.

use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Component, Field, required}};
use crate::{EntityRecord, UiOutline, UiShadow, canvas_effects::{positive_zero, valid_color, valid_offset, valid_softness, valid_width}};
use serde::{Serialize, de::DeserializeOwned};

trait GraphicField: Serialize + DeserializeOwned + Copy {
    type Bits: Serialize + DeserializeOwned;
    fn bits(self) -> Self::Bits;
    fn from_bits(bits: Self::Bits) -> Self;
}

impl GraphicField for bool {
    type Bits = bool;
    fn bits(self) -> Self::Bits { self }
    fn from_bits(bits: Self::Bits) -> Self { bits }
}

impl GraphicField for f32 {
    type Bits = u32;
    fn bits(self) -> Self::Bits { self.to_bits() }
    fn from_bits(bits: Self::Bits) -> Self { f32::from_bits(bits) }
}

impl<const N: usize> GraphicField for [f32; N] where [f32; N]: Serialize + DeserializeOwned, [u32; N]: Serialize + DeserializeOwned {
    type Bits = [u32; N];
    fn bits(self) -> Self::Bits { self.map(f32::to_bits) }
    fn from_bits(bits: Self::Bits) -> Self { bits.map(f32::from_bits) }
}

impl GraphicField for UiShadow {
    type Bits = (bool, [u32; 4], [u32; 2], u32);
    fn bits(self) -> Self::Bits { self.bits() }
    fn from_bits((enabled, color, offset, softness): Self::Bits) -> Self {
        Self { enabled, color: color.map(f32::from_bits), offset: offset.map(f32::from_bits), softness: f32::from_bits(softness) }
    }
}

impl GraphicField for UiOutline {
    type Bits = (bool, [u32; 4], u32);
    fn bits(self) -> Self::Bits { self.bits() }
    fn from_bits((enabled, color, width): Self::Bits) -> Self { Self { enabled, color: color.map(f32::from_bits), width: f32::from_bits(width) } }
}

#[cfg(feature = "ron-format")]
fn read(value: &impl GraphicField) -> Result<Value, Error> {
    match Value::new(value) {
        Err(Error::NonFinite) => {
            let bits = value.bits();
            let mut field = Value::project(value, &bits)?;
            field.historical_bits = Some(ron::to_string(&bits).map_err(|error| Error::InvalidValue(error.to_string()))?);
            Ok(field)
        }
        result => result,
    }
}

#[cfg(not(feature = "ron-format"))]
fn read(_value: &impl GraphicField) -> Result<Value, Error> {
    Err(Error::InvalidValue("RON format disabled in this build".into()))
}

#[cfg(feature = "ron-format")]
fn decode<T: GraphicField>(field: &Value) -> Result<T, Error> {
    if let Some(bits) = &field.historical_bits {
        return ron::from_str(bits).map(T::from_bits).map_err(|error| Error::InvalidValue(error.to_string()));
    }
    field.decode()
}

#[cfg(not(feature = "ron-format"))]
fn decode<T: GraphicField>(_field: &Value) -> Result<T, Error> {
    Err(Error::InvalidValue("RON format disabled in this build".into()))
}

macro_rules! effect {
    ($component:ident: $($member:ident),+) => {
        Component {
            whole: Field {
                key: stringify!($component),
                read: |record| record.$component.as_ref().map(read).transpose(),
                write: |record, value| { record.$component = value.map(decode).transpose()?; Ok(()) },
            },
            fields: &[$(Field {
                key: concat!(stringify!($component), ".", stringify!($member)),
                read: |record| record.$component.as_ref().map(|value| read(&value.$member)).transpose(),
                write: |record, value| {
                    let value = decode(required(value)?)?;
                    record.$component.as_mut().ok_or(Error::ComponentMissing)?.$member = value;
                    Ok(())
                },
            }),+],
            present: |record| record.$component.is_some(),
            optional: true,
        }
    };
}

pub(super) const SHADOW: Component = effect!(ui_shadow: enabled, color, offset, softness);
pub(super) const OUTLINE: Component = effect!(ui_outline: enabled, color, width);

/// Validate only the authored key so pre-existing errors in other fields can be repaired independently.
pub(super) fn validate_edit(record: &mut EntityRecord, key: &str) -> Result<(), Error> {
    let valid = match key {
        "ui_shadow" => record.ui_shadow.is_none_or(UiShadow::is_valid),
        "ui_shadow.color" => record.ui_shadow.as_mut().is_none_or(|value| {
            if !valid_color(value.color) { return false; }
            value.color = value.color.map(positive_zero);
            true
        }),
        "ui_shadow.offset" => record.ui_shadow.as_mut().is_none_or(|value| {
            if !valid_offset(value.offset) { return false; }
            value.offset = value.offset.map(positive_zero);
            true
        }),
        "ui_shadow.softness" => record.ui_shadow.as_mut().is_none_or(|value| {
            if !valid_softness(value.softness) { return false; }
            value.softness = positive_zero(value.softness);
            true
        }),
        "ui_outline" => record.ui_outline.is_none_or(UiOutline::is_valid),
        "ui_outline.color" => record.ui_outline.as_mut().is_none_or(|value| {
            if !valid_color(value.color) { return false; }
            value.color = value.color.map(positive_zero);
            true
        }),
        "ui_outline.width" => record.ui_outline.as_mut().is_none_or(|value| {
            if !valid_width(value.width) { return false; }
            value.width = positive_zero(value.width);
            true
        }),
        _ => true,
    };
    if valid { Ok(()) } else { Err(Error::InvalidValue(key.into())) }
}
