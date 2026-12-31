pub(crate) fn overlapping_insets(size: [f64; 2], edges: [f64; 4], [x, y, width, height]: [f64; 4]) -> [f64; 4] {
    if width <= 0.0 || height <= 0.0 || size[0] <= 0.0 || size[1] <= 0.0 { return [0.0; 4]; }
    let [left, top, right, bottom] = edges;
    // Only intersect unsafe strips that the browser exposes. Offscreen scroll
    // clipping is independent of safe-area layout on edges with no inset.
    let fraction = |inset: f64, overlap: f64, extent: f64| if inset > 0.0 { (overlap / extent).clamp(0.0, 1.0) } else { 0.0 };
    [fraction(left, left - x, width), fraction(top, top - y, height),
        fraction(right, x + width - (size[0] - right), width), fraction(bottom, y + height - (size[1] - bottom), height)]
}

#[cfg(test)]
mod tests {
    use super::overlapping_insets;

    #[test]
    fn safe_area_only_insets_embedded_canvas_edges_that_overlap() {
        let viewport = [400.0, 800.0];
        let edges = [10.0, 40.0, 20.0, 30.0];
        assert_eq!(overlapping_insets(viewport, edges, [0.0, 0.0, 400.0, 800.0]), [0.025, 0.05, 0.05, 0.0375]);
        let local = overlapping_insets(viewport, edges, [30.0, 20.0, 200.0, 400.0]);
        assert_eq!(local, [0.0, 0.05, 0.0, 0.0]);
        assert_eq!(local[1] * 800.0, 40.0);
        assert_eq!(overlapping_insets(viewport, edges, [30.0, 60.0, 200.0, 400.0]), [0.0; 4]);
        assert_eq!(overlapping_insets(viewport, [0.0; 4], [-5.0, -10.0, 40.0, 40.0]), [0.0; 4]);
    }

    #[test]
    fn safe_area_is_empty_for_a_zero_extent_window() {
        let edges = [10.0, 40.0, 20.0, 30.0];
        let canvas = [0.0, 0.0, 200.0, 100.0];
        assert_eq!(overlapping_insets([0.0, 400.0], edges, canvas), [0.0; 4]);
        assert_eq!(overlapping_insets([800.0, 0.0], edges, canvas), [0.0; 4]);
    }

    #[test]
    fn safe_area_insets_right_and_bottom_overlaps_in_landscape() {
        let viewport = [800.0, 400.0];
        let edges = [10.0, 40.0, 20.0, 30.0];
        assert_eq!(overlapping_insets(viewport, edges, [390.0, 290.0, 400.0, 100.0]), [0.0, 0.0, 0.025, 0.2]);
    }
}
