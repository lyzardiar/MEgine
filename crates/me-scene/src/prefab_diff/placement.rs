use super::PrefabDiffError;
use crate::{CanvasScaler, EntityRecord, RectTransform, UiCanvas};
use me_base::{Mat3, Mat4, Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, World};
use me_base::rect_layout::{CanvasRect, RectTransformSpec};

/// Validate the complete Canvas transform before changing any authored fields.
pub(super) fn preserve_attachment(record: &mut EntityRecord, parents: &[&EntityRecord], parent_size: Vec2) -> Result<(), PrefabDiffError> {
    let placement = record.rect_transform.map(|rect| {
        collapse_attachment(rect, record.scale, parents, parent_size, record.ui_canvas.is_some())
    }).transpose().map_err(|reason| PrefabDiffError::InvalidValue(format!("cannot reparent attachment {}: {reason}", record.stable_id)))?;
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
    if let Some((rect, scale)) = placement {
        record.rect_transform = Some(rect);
        // Canvas roots continue to use the engine's 3D transform.
        if record.ui_canvas.is_none() {
            record.scale[..2].copy_from_slice(&scale.to_array());
        }
    }
    Ok(())
}

fn local_matrix(record: &EntityRecord) -> Mat4 {
    Mat4::from_scale_rotation_translation(Vec3::from_array(record.scale), Quat::from_array(record.rotation), Vec3::from_array(record.translation))
}


fn xy(scale: [f32; 3]) -> Vec2 { Vec2::new(scale[0], scale[1]) }

fn collapse_attachment(
    rect: RectTransform, scale: [f32; 3], parents: &[&EntityRecord], parent_size: Vec2, canvas_root: bool,
) -> Result<(RectTransform, Vec2), &'static str> {
    if !canvas_root && parents.iter().any(|parent| parent.ui_canvas.is_some()) {
        return Err("removing the owning Canvas changes the coordinate space");
    }
    let mut chain: Vec<_> = parents.iter().rev().filter_map(|parent| {
        Some((parent.rect_transform?, if canvas_root { Vec2::ONE } else { xy(parent.scale) }))
    }).collect();
    if chain.is_empty() { return Ok((rect, xy(scale))); }
    chain.push((rect, if canvas_root { Vec2::ONE } else { xy(scale) }));
    let parent = CanvasRect { min: [0.0; 2], max: parent_size.to_array() };
    let mut pose = RectPose::new(parent);
    for &(node, scale) in &chain { pose.append(node, scale)?; }
    // With no rotation, the pivot and unscaled extent are affine functions of
    // the parent size. Keep that responsiveness unless a clamped extent broke it.
    if !pose.clamped && chain.iter().all(|(rect, _)| rect.rotation_degrees % 360.0 == 0.0) {
        return collapse_axis_aligned(chain, rect);
    }
    pose.relative_to(RectPose::new(parent), rect)
}

fn collapse_axis_aligned(chain: Vec<(RectTransform, Vec2)>, mut result: RectTransform) -> Result<(RectTransform, Vec2), &'static str> {
    let (mut anchor, mut span, mut offset, mut delta) = (Vec2::ZERO, Vec2::ONE, Vec2::ZERO, Vec2::ZERO);
    let (mut parent_pivot, mut scale) = (Vec2::ZERO, Vec2::ONE);
    for (rect, local_scale) in chain {
        let min = Vec2::from_array(rect.anchor_min);
        let width = (Vec2::from_array(rect.anchor_max) - min).max(Vec2::ZERO);
        let pivot = Vec2::from_array(rect.pivot);
        let relative = min + pivot * width - parent_pivot;
        anchor += scale * (relative * span);
        offset += scale * (relative * delta + Vec2::from_array(rect.anchored_position));
        span *= width;
        delta = width * delta + Vec2::from_array(rect.size_delta);
        scale *= local_scale;
        parent_pivot = pivot;
    }
    let min = anchor - parent_pivot * span;
    result.anchor_min = min.to_array();
    result.anchor_max = (min + span).to_array();
    result.size_delta = delta.to_array();
    result.anchored_position = offset.to_array();
    checked(result, scale)
}

pub(super) fn rect_spec(rect: RectTransform) -> RectTransformSpec {
    RectTransformSpec { anchor_min: rect.anchor_min, anchor_max: rect.anchor_max, pivot: rect.pivot,
        anchored_position: rect.anchored_position, size_delta: rect.size_delta }
}

fn checked(rect: RectTransform, scale: Vec2) -> Result<(RectTransform, Vec2), &'static str> {
    if scale.is_finite() && rect.rotation_degrees.is_finite() &&
        [rect.anchor_min, rect.anchor_max, rect.size_delta, rect.anchored_position, rect.pivot].into_iter().flatten().all(f32::is_finite) {
        Ok((rect.normalized(), scale))
    } else { Err("non-finite RectTransform placement") }
}

struct RectPose {
    local: CanvasRect,
    plane: Mat3,
    signs: Vec2,
    angle: f32,
    clamped: bool,
}

impl RectPose {
    fn new(local: CanvasRect) -> Self {
        Self { local, plane: Mat3::IDENTITY, signs: Vec2::ONE, angle: 0.0, clamped: false }
    }

    fn append(&mut self, rect: RectTransform, scale: Vec2) -> Result<(), &'static str> {
        let (rect, scale) = checked(rect, scale)?;
        let spec = rect_spec(rect);
        self.clamped |= Vec2::from_array(spec.unclamped_size(self.local)).min_element() < 0.0;
        let placed = spec.solve(self.local);
        let size = placed.size();
        let pivot = Vec2::from_array(rect.pivot) * size;
        let origin = Vec2::from_array(placed.min) + pivot;
        // Exact right angles avoid artificial shear for very unequal X and Y scales.
        let x = match rect.rotation_degrees {
            0.0 => Vec2::X,
            90.0 => Vec2::Y,
            -90.0 => Vec2::NEG_Y,
            -180.0 => Vec2::NEG_X,
            angle => Vec2::from_angle(angle.to_radians()),
        };
        self.plane *= Mat3::from_cols((x * scale.x).extend(0.0), (x.perp() * scale.y).extend(0.0), origin.extend(1.0));
        self.local = CanvasRect { min: (-pivot).to_array(), max: (size - pivot).to_array() };
        self.signs *= scale.signum();
        self.angle += rect.rotation_degrees;
        if !self.plane.is_finite() || !size.is_finite() { return Err("non-finite Canvas pose"); }
        Ok(())
    }

    fn relative_to(self, parent: Self, mut rect: RectTransform) -> Result<(RectTransform, Vec2), &'static str> {
        let inverse = parent.plane.try_inverse().filter(Mat3::is_finite).ok_or("new Canvas parent has singular scale")?;
        let pose = inverse * self.plane;
        let x = pose.x_axis.truncate();
        let y = pose.y_axis.truncate();
        let scale = Vec2::new(x.x.hypot(x.y), y.x.hypot(y.y)) * self.signs * parent.signs;
        if !scale.is_finite() || !pose.is_finite() { return Err("non-finite relative Canvas pose"); }
        let direction = if scale.x != 0.0 {
            let unit = x / scale.x;
            if scale.y != 0.0 && (unit.perp() - y / scale.y).length() > 1e-5 {
                return Err("shear cannot be represented by a RectTransform rotation and scale");
            }
            Some(unit)
        } else if scale.y != 0.0 {
            Some(-(y / scale.y).perp())
        } else { None };
        rect.rotation_degrees = direction.map_or(self.angle - parent.angle, |v| v.y.atan2(v.x).to_degrees());
        let width = (Vec2::from_array(rect.anchor_max) - Vec2::from_array(rect.anchor_min)).max(Vec2::ZERO);
        rect.size_delta = (self.local.size() - width * parent.local.size()).to_array();
        rect.anchored_position = [0.0; 2];
        let baseline = rect_spec(rect).solve(parent.local);
        let pivot = Vec2::from_array(baseline.min) + Vec2::from_array(rect.pivot) * baseline.size();
        rect.anchored_position = (pose.z_axis.truncate() - pivot).to_array();
        checked(rect, scale)
    }
}

/// Solve an authored hierarchy move within one Canvas. The live root bounds
/// account for the editor's viewport. Headless callers can use the scaler fallback.
/// Changing canvases or detaching retains the local UI values (no shared plane).
pub fn reparent_canvas_rect(
    world: &World, entity: Entity, new_parent: Option<Entity>,
    root_bounds: impl FnOnce(Entity) -> Option<CanvasRect>,
) -> Result<Option<(RectTransform, [f32; 2])>, &'static str> {
    let Some(&rect) = world.get::<RectTransform>(entity) else { return Ok(None); };
    if world.get::<UiCanvas>(entity).is_some() { return Ok(None); }
    let scale = |e| world.get::<LocalTransform>(e).map_or(Vec2::ONE, |local| xy(local.scale));
    let path = |mut cursor: Option<Entity>| {
        let mut chain = Vec::new();
        for _ in 0..=world.entities().len() {
            let Some(node) = cursor else { return Ok((None, chain)); };
            if world.get::<UiCanvas>(node).is_some() { return Ok((Some(node), chain)); }
            if let Some(&rect) = world.get::<RectTransform>(node) { chain.push((rect, scale(node))); }
            cursor = world.get::<ParentEntity>(node).map(|parent| parent.0);
        }
        Err("cyclic Canvas hierarchy")
    };
    let (source, old_path) = path(Some(entity))?;
    let (target, new_path) = path(new_parent)?;
    let Some(root) = source.filter(|_| source == target) else {
        return Ok(Some((rect, scale(entity).to_array())));
    };
    let bounds = root_bounds(root).unwrap_or_else(|| CanvasRect {
        min: [0.0; 2], max: world.get::<CanvasScaler>(root).copied().unwrap_or_default().reference_resolution,
    });
    let mut old = RectPose::new(bounds);
    let mut parent = RectPose::new(bounds);
    for (rect, scale) in old_path.into_iter().rev() { old.append(rect, scale)?; }
    for (rect, scale) in new_path.into_iter().rev() { parent.append(rect, scale)?; }
    let (rect, scale) = old.relative_to(parent, rect)?;
    Ok(Some((rect, scale.to_array())))
}
