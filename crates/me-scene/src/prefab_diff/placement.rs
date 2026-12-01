use crate::{EntityRecord, RectTransform};
use me_base::{Mat3, Mat4, Quat, Vec2, Vec3};
use me_ui::rect_layout::{CanvasRect, RectTransformSpec};

/// Bake the removed local chain into the surviving attachment.
pub(super) fn preserve_attachment(record: &mut EntityRecord, parents: &[&EntityRecord], parent_size: Vec2) {
    let transform = parents.iter().rev().fold(Mat4::IDENTITY, |matrix, parent| matrix * local_matrix(parent)) * local_matrix(record);
    if transform.is_finite() {
        record.translation = transform.w_axis.truncate().to_array();
        if transform.determinant().is_finite() && transform.determinant() != 0.0 {
            let (scale, rotation, _) = transform.to_scale_rotation_translation();
            if scale.is_finite() && rotation.is_finite() {
                record.scale = scale.to_array();
                record.rotation = rotation.normalize().to_array();
            }
        } else {
            for parent in parents {
                record.rotation = (Quat::from_array(parent.rotation) * Quat::from_array(record.rotation)).to_array();
                record.scale = (Vec3::from_array(parent.scale) * Vec3::from_array(record.scale)).to_array();
            }
        }
    }
    if let Some(rect) = &mut record.rect_transform {
        let rects: Vec<_> = parents.iter().rev().filter_map(|parent| parent.rect_transform).chain(std::iter::once(*rect)).collect();
        if rects.len() > 1 {
            *rect = if rects.iter().all(|rect| rect.rotation_degrees.rem_euclid(360.0) == 0.0) {
                collapse_axis_aligned(rects, *rect)
            } else {
                collapse_rotated(rects, *rect, parent_size)
            };
        }
    }
}

fn local_matrix(record: &EntityRecord) -> Mat4 {
    Mat4::from_scale_rotation_translation(Vec3::from_array(record.scale), Quat::from_array(record.rotation), Vec3::from_array(record.translation))
}

fn collapse_axis_aligned(rects: Vec<RectTransform>, mut result: RectTransform) -> RectTransform {
    // Compose bounds as a function of the new parent's size, retaining stretch anchors.
    let (mut anchor, mut span, mut origin, mut delta) = (Vec2::ZERO, Vec2::ONE, Vec2::ZERO, Vec2::ZERO);
    for rect in rects {
        let min = Vec2::from_array(rect.anchor_min);
        let width = (Vec2::from_array(rect.anchor_max) - min).max(Vec2::ZERO);
        let size_delta = Vec2::from_array(rect.size_delta);
        origin += min * delta - Vec2::from_array(rect.pivot) * size_delta + Vec2::from_array(rect.anchored_position);
        anchor += min * span;
        span *= width;
        delta = width * delta + size_delta;
    }
    result.anchor_min = anchor.to_array();
    result.anchor_max = (anchor + span).to_array();
    result.size_delta = delta.to_array();
    result.anchored_position = (origin + Vec2::from_array(result.pivot) * delta).to_array();
    result
}

pub(super) fn rect_spec(rect: RectTransform) -> RectTransformSpec {
    RectTransformSpec { anchor_min: rect.anchor_min, anchor_max: rect.anchor_max, pivot: rect.pivot,
        anchored_position: rect.anchored_position, size_delta: rect.size_delta }
}

fn collapse_rotated(rects: Vec<RectTransform>, mut result: RectTransform, parent_size: Vec2) -> RectTransform {
    let mut parent = CanvasRect { min: [0.0; 2], max: parent_size.to_array() };
    let mut pose = Mat3::IDENTITY;
    let mut angle = 0.0;
    for rect in rects {
        let placed = rect_spec(rect).solve(parent);
        let size = placed.size();
        let pivot = Vec2::from_array(rect.pivot) * size;
        let origin = Vec2::from_array(placed.min) + pivot;
        pose *= Mat3::from_scale_angle_translation(Vec2::ONE, rect.rotation_degrees.to_radians(), origin);
        parent = CanvasRect { min: (-pivot).to_array(), max: (size - pivot).to_array() };
        angle += rect.rotation_degrees;
    }
    result.size_delta = (parent.size() - (Vec2::from_array(result.anchor_max) - Vec2::from_array(result.anchor_min)).max(Vec2::ZERO) * parent_size).to_array();
    result.anchored_position = [0.0; 2];
    let baseline = rect_spec(result).solve(CanvasRect { min: [0.0; 2], max: parent_size.to_array() });
    let pivot = Vec2::from_array(baseline.min) + Vec2::from_array(result.pivot) * baseline.size();
    result.anchored_position = (pose.transform_point2(Vec2::ZERO) - pivot).to_array();
    result.rotation_degrees = angle;
    result.normalized()
}
