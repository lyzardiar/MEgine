//! Text gradients can carry historical colors through Prefab comparison and restoration.

use super::{
    PrefabDiffError as Error, PrefabFieldValue as Value,
    fields::{Field, required},
    image_alpha::{
        decode_gradient, gradient_from_bits, nonfinite_gradient_bits, parse, read_gradient,
        with_bits,
    },
};
use crate::UiText;

pub(super) const GRADIENT_KEY: &str = "ui_text.linear_gradient";

fn read_text(text: &UiText) -> Result<Value, Error> {
    let Some(bits) = text.linear_gradient.and_then(nonfinite_gradient_bits) else {
        return Value::new(text);
    };
    let mut comparable = text.clone();
    comparable.linear_gradient = None;
    with_bits(text, &(comparable, bits), &bits)
}

fn decode_text(value: &Value) -> Result<UiText, Error> {
    let mut text: UiText = parse(value.as_ron())?;
    if let Some(bits) = &value.historical_bits {
        text.linear_gradient = Some(gradient_from_bits(parse(bits)?));
    }
    read_text(&text)?;
    Ok(text)
}

pub(super) const TEXT: Field = Field {
    key: "ui_text",
    read: |record| record.ui_text.as_ref().map(read_text).transpose(),
    write: |record, value| {
        record.ui_text = value.map(decode_text).transpose()?;
        Ok(())
    },
};

pub(super) const GRADIENT: Field = Field {
    key: GRADIENT_KEY,
    read: |record| {
        record
            .ui_text
            .as_ref()
            .map(|text| read_gradient(text.linear_gradient))
            .transpose()
    },
    write: |record, value| {
        record
            .ui_text
            .as_mut()
            .ok_or(Error::ComponentMissing)?
            .linear_gradient = decode_gradient(required(value)?)?;
        Ok(())
    },
};
