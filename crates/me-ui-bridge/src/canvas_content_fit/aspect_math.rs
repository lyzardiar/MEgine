//! Aspect rectangles use f64 intermediates and commit only representable geometry.

fn dimension(value: f64) -> Option<f32> {
    let size = value as f32;
    ((0.0..=f64::from(f32::MAX)).contains(&value) && (value == 0.0 || size > 0.0)).then_some(size)
}

pub(super) fn width_from_height(height: f32, ratio: f64) -> Option<f32> { dimension(f64::from(height) * ratio) }

pub(super) fn height_from_width(width: f32, ratio: f64) -> Option<f32> { dimension(f64::from(width) / ratio) }

pub(super) fn fit_parent([width, height]: [f32; 2], ratio: f64, envelope: bool) -> Option<[f32; 2]> {
    let [width, height] = [width, height].map(f64::from);
    if ![width, height].into_iter().all(|size| size.is_finite() && size >= 0.0) { return None; }
    if width == 0.0 || height == 0.0 { return Some([0.0; 2]); }
    let by_width = width / ratio;
    if (by_width > height) == envelope { Some([dimension(width)?, dimension(by_width)?]) }
    else { Some([dimension(height * ratio)?, dimension(height)?]) }
}

pub(super) fn around_anchor(anchor: f64, size: f32, fraction: f32) -> Option<[f32; 2]> {
    let [size64, fraction] = [size, fraction].map(f64::from);
    let edges = [anchor - fraction * size64, anchor + (1.0 - fraction) * size64];
    if !edges.into_iter().all(|edge| edge.abs() <= f64::from(f32::MAX)) { return None; }
    let [min, max] = edges.map(|edge| edge as f32);
    let extent = max - min;
    (extent.is_finite() && (size == 0.0 || extent > 0.0)).then_some([min, max])
}

pub(super) fn anchored_to([min, max]: [f32; 2], size: f32, fraction: f32) -> Option<[f32; 2]> {
    let [min, max] = [min, max].map(f64::from);
    around_anchor(min + (max - min) * f64::from(fraction), size, fraction)
}
