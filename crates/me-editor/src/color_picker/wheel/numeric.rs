//! Numeric representations of the same stored RGBA color.

use me_ui::text_edit::{TextEdit, TextEditOptions};
use std::cell::Cell;
use super::{RGB, RGBA, only_channel};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Byte,
    Float,
    Hsv,
}

impl Mode {
    pub(super) const OPTIONS: [(&'static str, &'static str, Self); 3] = [
        ("ColorModeByte", "RGB 255", Self::Byte),
        ("ColorModeFloat", "RGB 0–1", Self::Float),
        ("ColorModeHsv", "HSV", Self::Hsv),
    ];

    pub(super) fn channels(self) -> ([&'static str; 4], [&'static str; 4]) {
        match self {
            Self::Byte | Self::Float => (["R", "G", "B", "A"], ["Red", "Green", "Blue", "Alpha"]),
            Self::Hsv => (["H", "S", "V", "A"], ["Hue (degrees)", "Saturation (%)", "Value (%)", "Alpha (%)"]),
        }
    }

    pub(super) fn display(self, color: [f32; 4], hsv: [f32; 3], channel: usize) -> String {
        if channel == 4 { return hex(color); }
        match self {
            Self::Byte => byte(color[channel]).to_string(),
            Self::Float => decimal(color[channel], 5),
            Self::Hsv => {
                let values = [hsv[0] * 360.0, hsv[1] * 100.0, hsv[2] * 100.0, color[3] * 100.0];
                decimal(values[channel], 3)
            }
        }
    }
}

fn decimal(value: f32, precision: usize) -> String {
    format!("{value:.precision$}").trim_end_matches('0').trim_end_matches('.').to_string()
}

fn byte(value: f32) -> u8 { (255.0 * value.clamp(0.0, 1.0)).round() as u8 }

pub(super) fn hex(color: [f32; 4]) -> String {
    let [r, g, b, a] = color.map(byte);
    format!("{r:02X}{g:02X}{b:02X}{a:02X}")
}

pub(crate) fn rgb([h, s, v]: [f32; 3], alpha: f32) -> [f32; 4] {
    let ramp = |offset: f32| v * (1.0 - s * (2.0 - ((h * 6.0 + offset).rem_euclid(6.0) - 3.0).abs()).clamp(0.0, 1.0));
    [ramp(0.0), ramp(4.0), ramp(2.0), alpha]
}

pub(super) enum Edit {
    Rgba([f32; 4], [bool; 4]),
    Hsv([f32; 3], [bool; 3]),
}

pub(super) struct Draft {
    pub channel: usize,
    pub value: String,
    pub edit: TextEdit,
    pub scroll_x: Cell<f32>,
    modified: bool,
    input_error: Option<&'static str>,
}

impl Draft {
    fn options() -> TextEditOptions {
        TextEditOptions { character_limit: 64, ..Default::default() }
    }

    pub(super) fn new(channel: usize, value: String) -> Self {
        let mut edit = TextEdit::default();
        edit.select_all(&value);
        Self { channel, value, edit, scroll_x: Cell::new(0.0), modified: false, input_error: None }
    }

    pub(super) fn insert(&mut self, input: &str) {
        if input.is_empty() { return; }
        let input = if input.chars().any(char::is_control) {
            let trimmed = input.trim();
            if trimmed.chars().any(char::is_control) {
                self.input_error = Some("Enter one line.");
                return;
            }
            if trimmed.is_empty() { return; }
            trimmed
        } else { input };
        let remaining = Self::options().effective_limit() - (self.value.chars().count() - self.edit.selection().len());
        if input.chars().take(remaining + 1).count() > remaining {
            self.input_error = Some("Input is too long.");
            return;
        }
        self.modified |= self.edit.insert(&mut self.value, input, Self::options());
        self.input_error = None;
    }

    pub(super) fn erase(&mut self, backward: bool) {
        if self.edit.delete(&mut self.value, backward, Self::options()) {
            self.modified = true;
            self.input_error = None;
        }
    }

    pub(super) fn copy(&self) -> Option<&str> {
        self.edit.copy_selection(&self.value, Self::options())
    }

    pub(super) fn parse(&self, mode: Mode, mut color: [f32; 4], mut hsv: [f32; 3]) -> Result<Option<Edit>, &'static str> {
        if let Some(error) = self.input_error { return Err(error); }
        if !self.modified { return Ok(None); }
        let input = self.value.trim();
        if self.channel == 4 {
            let digits = input.strip_prefix('#').unwrap_or(input);
            if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err("Enter 6 or 8 hex digits.");
            }
            for (index, channel) in color.iter_mut().take(digits.len() / 2).enumerate() {
                let value = u8::from_str_radix(&digits[index * 2..index * 2 + 2], 16).map_err(|_| "Enter 6 or 8 hex digits.")?;
                *channel = f32::from(value) / 255.0;
            }
            return Ok(Some(Edit::Rgba(color, if digits.len() == 6 { RGB } else { RGBA })));
        }
        let channel = self.channel;
        if mode == Mode::Hsv && channel < 3 {
            hsv[channel] = if channel == 0 { parse_range(input, 360.0, "Enter hue from 0 to 360°.")?.rem_euclid(1.0) }
                else { parse_range(input, 100.0, "Enter a number from 0 to 100%.")? };
            return Ok(Some(Edit::Hsv(hsv, only_channel(channel))));
        }
        color[channel] = match mode {
            Mode::Byte => f32::from(input.parse::<u8>().map_err(|_| "Enter an integer from 0 to 255.")?) / 255.0,
            Mode::Float => parse_range(input, 1.0, "Enter a number from 0 to 1.")?,
            Mode::Hsv => parse_range(input, 100.0, "Enter alpha from 0 to 100%.")?,
        };
        Ok(Some(Edit::Rgba(color, only_channel(channel))))
    }
}

fn parse_range(input: &str, max: f32, message: &'static str) -> Result<f32, &'static str> {
    let value: f32 = input.parse().map_err(|_| message)?;
    (0.0..=max).contains(&value).then_some(value / max).ok_or(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_color_modes_round_trip_rgba() {
        let source = [18., 115., 192., 64.].map(|value| value / 255.);
        for mode in [Mode::Byte, Mode::Float] {
            let mut result = [0.0; 4];
            for channel in 0..4 {
                let mut draft = Draft::new(channel, String::new());
                draft.insert(&mode.display(source, [0.0; 3], channel));
                let Some(Edit::Rgba(color, _)) = draft.parse(mode, result, [0.0; 3]).unwrap() else { panic!("Expected RGBA"); };
                result = color;
            }
            for (actual, expected) in result.into_iter().zip(source) {
                assert!((actual - expected).abs() < 0.000_01);
            }
        }
        let mut draft = Draft::new(4, String::new());
        draft.insert(&hex(source));
        let Some(Edit::Rgba(color, _)) = draft.parse(Mode::Hsv, [0.0; 4], [0.0; 3]).unwrap() else { panic!("Expected RGBA"); };
        assert_eq!(color, source);

        let hsv = [315.0 / 360.0, 0.8, 0.65];
        let expected = rgb(hsv, 0.5);
        let mut result = [0.0; 4];
        let mut current_hsv = [0.0; 3];
        for channel in 0..4 {
            let mut draft = Draft::new(channel, String::new());
            draft.insert(&Mode::Hsv.display(expected, hsv, channel));
            match draft.parse(Mode::Hsv, result, current_hsv).unwrap().unwrap() {
                Edit::Hsv(hsv, channels) => {
                    assert_eq!(channels, only_channel(channel));
                    current_hsv = hsv;
                    result = rgb(hsv, result[3]);
                }
                Edit::Rgba(color, channels) => {
                    assert_eq!(channels, only_channel(3));
                    result = color;
                }
            }
        }
        assert_eq!(result, expected);
    }
}
