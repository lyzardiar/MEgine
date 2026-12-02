//! Checked AspectRatioFitter geometry in the direct parent's layout space.

use me_scene::AspectRatioFitMode;

/// `ratio` is the result of `AspectRatioFitter::validated_ratio`.
pub(super) fn driven_size(mode: AspectRatioFitMode, input: f32, ratio: f64) -> Option<f32> {
    if !valid_size(input) || !valid_ratio(ratio) { return None; }
    let derived = match mode {
        AspectRatioFitMode::WidthControlsHeight => f64::from(input) / ratio,
        AspectRatioFitMode::HeightControlsWidth => f64::from(input) * ratio,
        _ => return None,
    };
    if input == 0.0 { Some(0.0) } else { positive_size(derived) }
}

/// Takes the parent's `[width, height]` and keeps the limiting dimension exact.
pub(super) fn parent_size(mode: AspectRatioFitMode, parent: [f32; 2], ratio: f64) -> Option<[f32; 2]> {
    let [width, height] = parent;
    if !parent.into_iter().all(valid_size) || !valid_ratio(ratio) { return None; }
    let height_at_width = f64::from(width) / ratio;
    let use_width = match mode {
        AspectRatioFitMode::FitInParent => height_at_width <= f64::from(height),
        AspectRatioFitMode::EnvelopeParent => height_at_width >= f64::from(height),
        _ => return None,
    };
    if width == 0.0 || height == 0.0 { return Some([0.0; 2]); }
    if use_width { Some([width, positive_size(height_at_width)?]) }
    else { Some([positive_size(f64::from(height) * ratio)?, height]) }
}

/// Changes an authored axis length around its original pivot. A pivot at a known
/// coordinate can be supplied as an interval with both ends at that coordinate.
pub(super) fn pivot_interval([min, max]: [f32; 2], size: f32, fraction: f32) -> Option<[f32; 2]> {
    if !min.is_finite() || !max.is_finite() || min > max || !fraction.is_finite() || !valid_size(size) { return None; }
    let (old_min, old_max, length, weight) = (f64::from(min), f64::from(max), f64::from(size), f64::from(fraction));
    if old_max - old_min == length { return Some([min, max]); }
    let opposite = 1.0 - weight;
    // Keep the new length separate from the original span, even when their scales differ greatly.
    let pivot = old_min * opposite + old_max * weight;
    let edges = [checked_f32(pivot - length * weight)?, checked_f32(pivot + length * opposite)?];
    let span = f64::from(edges[1]) - f64::from(edges[0]);
    checked_f32(span)?;
    (size == 0.0 || span > 0.0).then_some(edges)
}

pub(super) fn centered_interval(parent: [f32; 2], size: f32) -> Option<[f32; 2]> {
    pivot_interval(parent, size, 0.5)
}

fn valid_size(size: f32) -> bool { size.is_finite() && size >= 0.0 }
fn valid_ratio(ratio: f64) -> bool { ratio.is_finite() && ratio > 0.0 }
fn checked_f32(value: f64) -> Option<f32> { (value.abs() <= f64::from(f32::MAX)).then_some(value as f32) }

fn positive_size(value: f64) -> Option<f32> {
    let narrowed = checked_f32(value)?;
    (narrowed > 0.0).then_some(narrowed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::{AspectRatioFitMode::{EnvelopeParent, FitInParent, HeightControlsWidth, None as NoFit, WidthControlsHeight}, AspectRatioFitter};

    fn fixture_ratio() -> f64 { AspectRatioFitter { aspect_ratio: 16.0 / 9.0, ..Default::default() }.validated_ratio().unwrap() }

    fn close<const N: usize>(actual: [f32; N], expected: [f32; N]) {
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!((actual - expected).abs() <= 0.001, "{actual} != {expected}");
        }
    }

    #[test]
    fn ar01_width_drives_height_around_authored_pivot() {
        let height = driven_size(WidthControlsHeight, 320.0, fixture_ratio()).unwrap();
        close([height], [180.0]);
        close(pivot_interval([82.5, 172.5], height, 0.75).unwrap(), [15.0, 195.0]);
        let stretched = driven_size(WidthControlsHeight, 400.0, fixture_ratio()).unwrap();
        close([stretched], [225.0]);
    }

    #[test]
    fn ar02_height_drives_width_around_authored_pivot() {
        let width = driven_size(HeightControlsWidth, 180.0, fixture_ratio()).unwrap();
        close([width], [320.0]);
        close(pivot_interval([120.0, 280.0], width, 0.25).unwrap(), [80.0, 400.0]);
    }

    #[test]
    fn ar03_and_ar04_fit_and_envelope_resize_around_parent_center() {
        for (mode, parent, expected) in [
            (FitInParent, [400.0, 300.0], [0.0, 37.5, 400.0, 225.0]),
            (FitInParent, [300.0, 400.0], [0.0, 115.625, 300.0, 168.75]),
            (FitInParent, [300.0, 100.0], [61.111111, 0.0, 177.777778, 100.0]),
            (EnvelopeParent, [400.0, 300.0], [-66.666667, 0.0, 533.333333, 300.0]),
            (EnvelopeParent, [300.0, 400.0], [-205.555556, 0.0, 711.111111, 400.0]),
            (EnvelopeParent, [300.0, 100.0], [0.0, -34.375, 300.0, 168.75]),
        ] {
            let [width, height] = parent_size(mode, parent, fixture_ratio()).unwrap();
            let [x, right] = centered_interval([0.0, parent[0]], width).unwrap();
            let [y, top] = centered_interval([0.0, parent[1]], height).unwrap();
            close([x, y, width, height], expected);
            close([right - x, top - y], [width, height]);
        }
        assert_eq!(centered_interval([25.0, 125.0], 60.0), Some([45.0, 105.0]));
    }

    #[test]
    fn zero_sizes_collapse_at_the_pivot_or_parent_center() {
        for mode in [WidthControlsHeight, HeightControlsWidth] {
            assert_eq!(driven_size(mode, 0.0, fixture_ratio()), Some(0.0));
        }
        for mode in [FitInParent, EnvelopeParent] {
            for parent in [[0.0, 200.0], [300.0, 0.0], [0.0; 2]] {
                assert_eq!(parent_size(mode, parent, fixture_ratio()), Some([0.0; 2]));
            }
        }
        assert_eq!(pivot_interval([82.5, 172.5], 0.0, 0.75), Some([150.0; 2]));
        assert_eq!(centered_interval([-45.0, 155.0], 0.0), Some([55.0; 2]));
    }

    #[test]
    fn rejects_invalid_inputs_and_modes() {
        for ratio in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(driven_size(WidthControlsHeight, 0.0, ratio), None);
            assert_eq!(parent_size(FitInParent, [0.0, 1.0], ratio), None);
        }
        for input in [-1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(driven_size(HeightControlsWidth, input, 1.0), None);
            assert_eq!(parent_size(EnvelopeParent, [0.0, input], 1.0), None);
        }
        assert_eq!(driven_size(NoFit, 1.0, 1.0), None);
        assert_eq!(driven_size(FitInParent, 0.0, 1.0), None);
        assert_eq!(parent_size(NoFit, [1.0; 2], 1.0), None);
        assert_eq!(parent_size(WidthControlsHeight, [0.0; 2], 1.0), None);
    }

    #[test]
    fn rejects_overflow_and_positive_sizes_that_round_to_zero() {
        let tiny = f32::from_bits(1);
        for (mode, input, ratio) in [
            (WidthControlsHeight, f32::MAX, 0.5), (HeightControlsWidth, f32::MAX, 2.0),
            (WidthControlsHeight, tiny, 2.0), (HeightControlsWidth, tiny, 0.5),
        ] {
            assert_eq!(driven_size(mode, input, ratio), None);
        }
        assert_eq!(driven_size(WidthControlsHeight, tiny, 1.0), Some(tiny));
        assert_eq!(parent_size(FitInParent, [tiny, 1.0], 2.0), None);
        assert_eq!(parent_size(FitInParent, [1.0, tiny], 0.5), None);
        assert_eq!(parent_size(EnvelopeParent, [1.0, f32::MAX], 2.0), None);
        assert_eq!(parent_size(EnvelopeParent, [f32::MAX, 1.0], 0.5), None);
        assert_eq!(parent_size(FitInParent, [f32::MAX; 2], f64::from(f32::MAX)), Some([f32::MAX, 1.0]));
    }

    #[test]
    fn rejects_invalid_or_unrepresentable_intervals() {
        assert_eq!(pivot_interval([1.0, 0.0], 1.0, 0.5), None);
        assert_eq!(pivot_interval([0.0, f32::INFINITY], 1.0, 0.5), None);
        assert_eq!(pivot_interval([0.0, 1.0], -1.0, 0.5), None);
        assert_eq!(pivot_interval([0.0, 1.0], 1.0, f32::NAN), None);
        assert_eq!(pivot_interval([f32::MAX; 2], 1.0e38, 0.0), None);
        assert_eq!(centered_interval([-f32::MAX; 2], 1.0e38), None);
        assert_eq!(centered_interval([16_777_216.0; 2], 1.0), None);
        assert_eq!(pivot_interval([0.0; 2], f32::from_bits(1), 0.0), Some([0.0, f32::from_bits(1)]));
    }

    #[test]
    fn representable_small_interval_keeps_its_pivot_with_wide_input_edges() {
        let edge = f32::MAX / 2.0;
        assert_eq!(centered_interval([-edge, edge], 1.0), Some([-0.5, 0.5]));
        assert_eq!(pivot_interval([-edge, 8.0], 4.0, 1.0), Some([4.0, 8.0]));
        assert_eq!(pivot_interval([-1.0, 1.0], 2.0, f32::MAX), Some([-1.0, 1.0]));
    }
}
