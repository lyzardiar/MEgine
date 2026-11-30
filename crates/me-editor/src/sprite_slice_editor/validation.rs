//! Validate candidate slice edits before replacing the last usable geometry.

use super::{BORDER_FIELDS, PIVOT_FIELDS, RECT_FIELDS};
use me_asset::SpriteImportSettings;

pub(super) fn edit(settings: &mut SpriteImportSettings, id: u32, field: &str, raw: &str, source: [u32; 2]) -> Result<(), String> {
    let value = raw.trim();
    let index = settings.slices.iter().position(|slice| slice.id == id).ok_or("Select a slice before editing.")?;
    if field == "SliceName" {
        if value.is_empty() { return Err("Name cannot be blank.".into()); }
        if settings.slices.iter().any(|slice| slice.id != id && slice.name.trim() == value) {
            return Err(format!("Name {value:?} is already in use."));
        }
        settings.slices[index].name = value.into();
        return Ok(());
    }
    let slice = &mut settings.slices[index];
    if let Some(axis) = RECT_FIELDS.iter().position(|name| *name == field) {
        let axis_label = ["X", "Y", "Width", "Height"][axis];
        slice.rect_px[axis] = value.parse::<u32>().map_err(|_| format!("Rect {axis_label} requires a nonnegative integer in px."))?;
    } else if let Some(edge) = BORDER_FIELDS.iter().position(|name| *name == field) {
        let edge_label = ["Left", "Bottom", "Right", "Top"][edge];
        slice.border.get_or_insert(settings.border)[edge] = value.parse::<f32>().ok().filter(|number| number.is_finite() && *number >= 0.0)
            .ok_or_else(|| format!("Border {edge_label} requires a finite nonnegative value in px."))?;
    } else if let Some(axis) = PIVOT_FIELDS.iter().position(|name| *name == field) {
        slice.pivot.get_or_insert(settings.pivot)[axis] = value.parse::<f32>().ok().filter(|number| (0.0..=1.0).contains(number))
            .ok_or_else(|| format!("Pivot {} requires a value in 0–1.", ["X", "Y"][axis]))?;
    }
    geometry(settings, id, source)
}

pub(super) fn geometry(settings: &SpriteImportSettings, id: u32, source: [u32; 2]) -> Result<(), String> {
    settings.region(source, id).map(|_| ()).map_err(|err| err.to_string())
}
