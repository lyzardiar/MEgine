//! Transform parent-relative cc.Widget rules into native anchors. Infer fixed
//! margins from the saved geometry to avoid snapping on first open.
use super::super::{Node, Scene};
use super::components::{component, rect};
use me_scene::{EntityRecord, RectTransform};
use serde_json::Value;

pub(super) fn apply(
    scene: &Scene,
    node: &Node,
    raw: &Value,
    record: &mut EntityRecord,
    design: [f32; 2],
) -> Result<&'static str, &'static str> {
    if record.ui_canvas.is_some() {
        // The native root canvas already spans its viewport.
        return Ok("ViewportCanvas");
    }
    if !matches!(raw["_alignMode"].as_u64(), Some(1 | 2)) {
        return Err("Widget saved pose retained for one-shot or unknown alignment");
    }
    if !raw["_target"].is_null()
        && (node.parent.is_none()
            || raw["_target"]["__id__"].as_u64() != node.parent.map(|n| n as u64))
    {
        return Err("Widget target is not the direct parent");
    }
    let (size, pivot) = if let Some(parent) = node.parent.and_then(|id| scene.node(id)) {
        if component(scene, parent, "cc.Canvas").is_some() {
            (design, [0.5; 2])
        } else {
            if component(scene, parent, "cc.UITransform").is_none()
                || component(scene, parent, "cc.Layout").is_some()
            {
                return Err("Widget parent has a dynamic layout or no UI rectangle");
            }
            let rect = rect(scene, parent, [0.5; 2]);
            (rect.size_delta, rect.pivot)
        }
    } else if record.parent_id == Some(super::convert::HOST_CANVAS) {
        (design, [0.5; 2])
    } else {
        return Err("Widget has no native parent reference size");
    };
    let current = record
        .rect_transform
        .ok_or("Widget has no native rectangle")?;
    let next = anchored(raw, current, size, pivot, [node.scale[0], node.scale[1]])?;
    if record.content_size_fitter.is_some() && next.anchor_min != next.anchor_max {
        return Err("Widget stretch conflicts with dynamic label size");
    }
    record.rect_transform = Some(next);
    Ok("WidgetAnchors")
}

fn anchored(
    raw: &Value,
    mut rect: RectTransform,
    size: [f32; 2],
    parent_pivot: [f32; 2],
    scale: [f32; 2],
) -> Result<RectTransform, &'static str> {
    let flags = raw["_alignFlags"]
        .as_u64()
        .filter(|f| *f > 0 && *f < 64)
        .ok_or("Unknown Widget alignment flags")?;
    let fraction = |edge: &str, absolute: &str| -> Result<f32, &'static str> {
        match raw[absolute].as_bool() {
            Some(false) => raw[edge]
                .as_f64()
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
                .ok_or("Invalid relative Widget margin"),
            _ => Ok(0.0),
        }
    };
    for axis in 0..2 {
        let (bits, low, center, high) = if axis == 0 {
            (
                (flags >> 3) & 7,
                ("_left", "_isAbsLeft"),
                ("_horizontalCenter", "_isAbsHorizontalCenter"),
                ("_right", "_isAbsRight"),
            )
        } else {
            // Vertical flags are TOP=1, CENTER=2, BOTTOM=4. Reorder for Y-up.
            (
                ((flags & 1) << 2) | (flags & 2) | ((flags & 4) >> 2),
                ("_bottom", "_isAbsBottom"),
                ("_verticalCenter", "_isAbsVerticalCenter"),
                ("_top", "_isAbsTop"),
            )
        };
        if bits == 0 {
            continue;
        }
        let d = size[axis];
        if !d.is_finite() || d <= 0.0 {
            return Err("Widget parent reference size is invalid");
        }
        let [a, b] = match bits {
            1 => [fraction(low.0, low.1)?; 2],
            2 => [0.5 + fraction(center.0, center.1)?; 2],
            4 => [1.0 - fraction(high.0, high.1)?; 2],
            5 | 7 if scale[axis] == 1.0 => {
                [fraction(low.0, low.1)?, 1.0 - fraction(high.0, high.1)?]
            }
            _ => return Err("Widget has scaled stretch or conflicting alignment flags"),
        };
        if !(0.0..=1.0).contains(&a) || !(a..=1.0).contains(&b) {
            return Err("Widget margins produce invalid anchor limits");
        }
        // Native size=(b-a)*D+delta. Local pivot position relative to
        // parent pivot q is (a+(b-a)*p-q)*D+offset. Solve both at D0.
        rect.anchor_min[axis] = a;
        rect.anchor_max[axis] = b;
        rect.anchored_position[axis] -= (a + (b - a) * rect.pivot[axis] - parent_pivot[axis]) * d;
        rect.size_delta[axis] -= (b - a) * d;
        if !rect.anchored_position[axis].is_finite() || !rect.size_delta[axis].is_finite() {
            return Err("Widget computed an invalid native rectangle");
        }
    }
    Ok(rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn widget_preserves_noncentral_pivots_and_proportional_margins_at_design_size() {
        let widget = json!({"_alignFlags":41,"_isAbsLeft":false,"_left":0.1,"_isAbsRight":false,"_right":0.2,"_isAbsTop":false,"_top":0.05});
        let q = [0.3, 0.6];
        let raw = RectTransform {
            anchor_min: q,
            anchor_max: q,
            pivot: [0.4, 0.75],
            size_delta: [620., 90.],
            anchored_position: [77., 421.],
            ..Default::default()
        };
        let r = anchored(&widget, raw, [1000., 1200.], q, [1., -1.]).unwrap();
        assert_eq!(r.anchor_min, [0.1, 0.95]);
        assert_eq!(r.anchor_max, [0.8, 0.95]);
        for (axis, d) in [1000., 1200.].into_iter().enumerate() {
            let span = r.anchor_max[axis] - r.anchor_min[axis];
            let local = (r.anchor_min[axis] + span * r.pivot[axis] - q[axis]) * d
                + r.anchored_position[axis];
            assert!((local - raw.anchored_position[axis]).abs() < 0.001);
            assert!((span * d + r.size_delta[axis] - raw.size_delta[axis]).abs() < 0.001);
        }
        assert!(
            (r.size_delta[0] + (r.anchor_max[0] - r.anchor_min[0]) * 1200. - 760.).abs() < 0.001
        );
    }

    #[test]
    fn widget_stretches_pair_root_and_preserves_unaligned_axes_or_rejects_unsafe_geometry() {
        let size = [750., 1334.];
        let raw = RectTransform {
            size_delta: size,
            ..Default::default()
        };
        let root = json!({"_alignFlags":45});
        let r = anchored(&root, raw, size, [0.5; 2], [1.; 2]).unwrap();
        assert_eq!(
            (r.anchor_min, r.anchor_max, r.size_delta),
            ([0.; 2], [1.; 2], [0.; 2])
        );
        let bottom = anchored(
            &json!({"_alignFlags":4,"_isAbsBottom":false,"_bottom":0.08}),
            raw,
            size,
            [0.5; 2],
            [-1.; 2],
        )
        .unwrap();
        assert_eq!(bottom.anchor_min, [0.5, 0.08]);
        assert_eq!(bottom.anchor_max, bottom.anchor_min);
        for (w, s, k) in [
            (root.clone(), size, [0.55, 1.]),
            (root, [750., 0.], [1.; 2]),
            (
                json!({"_alignFlags":40,"_isAbsLeft":false,"_left":1.1}),
                size,
                [1.; 2],
            ),
        ] {
            assert!(anchored(&w, raw, s, [0.5; 2], k).is_err());
        }
    }
}
