//! Smooth cubic Bezier sampling and capsule wire drawing helpers for Shader Graph v4.
use crate::theme_ext::pk;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};

/// Evaluate a cubic Bezier curve at parameter `t` in `0.0..=1.0`.
pub(super) fn eval_cubic(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let w0 = uu * u;
    let w1 = 3.0 * uu * t;
    let w2 = 3.0 * u * tt;
    let w3 = tt * t;
    [
        w0 * p0[0] + w1 * p1[0] + w2 * p2[0] + w3 * p3[0],
        w0 * p0[1] + w1 * p1[1] + w2 * p2[1] + w3 * p3[1],
    ]
}

/// Compute horizontal tangent control points for a port-to-port wire.
/// Backward wires flare outward and slightly vertically so curves avoid folding through nodes.
pub(super) fn control_points(a: [f32; 2], b: [f32; 2], zoom: f32) -> ([f32; 2], [f32; 2]) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    if dx >= 16.0 * zoom {
        let handle = (dx * 0.5).clamp(28.0 * zoom, 180.0 * zoom);
        return ([a[0] + handle, a[1]], [b[0] - handle, b[1]]);
    }
    let back = ((-dx) * 0.35).clamp(48.0 * zoom, 160.0 * zoom);
    let lift = if dy.abs() < 24.0 * zoom { -42.0 * zoom } else { dy * 0.18 };
    ([a[0] + back, a[1] + lift], [b[0] - back, b[1] - lift])
}

/// Sample a smooth cubic Bezier polyline from `a` to `b`.
pub(super) fn sample_cubic(a: [f32; 2], b: [f32; 2], zoom: f32) -> Vec<[f32; 2]> {
    let (c1, c2) = control_points(a, b, zoom);
    let approx = (a[0] - c1[0]).hypot(a[1] - c1[1])
        + (c1[0] - c2[0]).hypot(c1[1] - c2[1])
        + (c2[0] - b[0]).hypot(c2[1] - b[1]);
    let spacing = (6.0 * zoom.max(0.6)).max(4.5);
    let steps = (approx / spacing).ceil().clamp(12.0, 36.0) as usize;
    (0..=steps)
        .map(|i| eval_cubic(a, c1, c2, b, i as f32 / steps as f32))
        .collect()
}

fn lerp_color(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

fn spawn_dot(tree: &mut UiTree, parent: UiNodeId, center: [f32; 2], size: f32, fill_color: [f32; 4]) {
    let id = tree.spawn(
        "GraphMark",
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([center[0] - size * 0.5, center[1] - size * 0.5]),
            width: Some(size),
            height: Some(size),
            fill_color,
            corner_radius: size * 0.5,
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(parent, id);
}

/// Draw a smooth anti-aliased cubic Bezier wire with a dark halo and source-to-target color blend.
pub(super) fn draw_bezier_wire(
    tree: &mut UiTree,
    canvas: UiNodeId,
    a: [f32; 2],
    b: [f32; 2],
    from_color: [f32; 4],
    to_color: [f32; 4],
    zoom: f32,
) {
    let points = sample_cubic(a, b, zoom);
    if points.len() < 2 {
        return;
    }
    let width = (2.1 * zoom).clamp(1.6, 3.2);
    let halo = width + 2.0;
    let max_idx = (points.len() - 1) as f32;
    for pair in points.windows(2) {
        let [p0, p1] = [pair[0], pair[1]];
        let mid = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
        spawn_dot(tree, canvas, mid, halo, pk::TITLE);
    }
    for (idx, pair) in points.windows(2).enumerate() {
        let [p0, p1] = [pair[0], pair[1]];
        let mid = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
        let t = idx as f32 / max_idx;
        spawn_dot(tree, canvas, mid, width, lerp_color(from_color, to_color, t));
    }
    spawn_dot(tree, canvas, a, width * 1.15, from_color);
    spawn_dot(tree, canvas, b, width * 1.15, to_color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_curve_hits_endpoints_and_stays_smooth() {
        let a = [40.0, 100.0];
        let b = [280.0, 220.0];
        let pts = sample_cubic(a, b, 1.0);
        assert!(pts.len() >= 13 && pts.len() <= 37);
        assert_eq!(pts[0], a);
        assert_eq!(*pts.last().unwrap(), b);
        for w in pts.windows(2) {
            let step = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            assert!(step < 24.0, "segment jump too large: {step}");
        }
    }

    #[test]
    fn reverse_bezier_flares_outward_from_ports() {
        let a = [320.0, 140.0];
        let b = [100.0, 140.0];
        let (c1, c2) = control_points(a, b, 1.0);
        assert!(c1[0] > a[0] && c2[0] < b[0]);
        assert!(c1[1] < a[1] && c2[1] > b[1]);
    }
}
