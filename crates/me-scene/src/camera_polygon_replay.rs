//! Input and frame evidence for the Editor and native Player polygon confiner replay.

use me_app::Time;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_render::{Camera3D, CameraFollow2D, CameraFollowBoundsShape, CameraFollowRuntimeState2D, CameraPolygonStatus2D, CameraStackMember2D, FrameCamera, RuntimeEntityBinding, VirtualCameraRig2D};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone, Copy, Default, Deserialize)]
pub enum Tick {
    #[default]
    DisplayOnly,
    Paused,
    Update,
    Fixed,
}

#[derive(Deserialize)]
pub struct Plan {
    pub initial_size: [u32; 2],
    pub stages: Vec<Stage>,
}

#[derive(Deserialize)]
pub struct Stage {
    pub label: String,
    pub size: [u32; 2],
    #[serde(default)]
    pub tick: Tick,
    #[serde(default)]
    pub capture: bool,
    #[serde(default)]
    pub half_height: Option<f32>,
    #[serde(default)]
    pub target: Option<[f32; 2]>,
    #[serde(default)]
    pub vertices: Option<Vec<[f32; 2]>>,
    #[serde(default)]
    pub shape: Option<CameraFollowBoundsShape>,
    #[serde(default)]
    pub snap: bool,
    #[serde(default)]
    pub virtual_enabled: Option<bool>,
}

impl Plan {
    pub fn load(path: &Path) -> Result<Self, String> {
        let source = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let plan: Self = ron::from_str(&source).map_err(|error| format!("{}: {error}", path.display()))?;
        if plan.initial_size.contains(&0) { return Err("polygon replay requires a nonzero initial output".into()); }
        if plan.stages.iter().any(|stage| stage.capture && stage.size.contains(&0)) {
            return Err("polygon replay cannot capture an empty output".into());
        }
        Ok(plan)
    }
}

impl Stage {
    pub fn apply(&self, world: &mut World, camera: Entity) -> Result<(), String> {
        if let Some(half_height) = self.half_height {
            world.get_mut::<Camera3D>(camera).ok_or("missing replay camera")?.orthographic_size = half_height;
        }
        if let Some(enabled) = self.virtual_enabled {
            world.get_mut::<VirtualCameraRig2D>(camera).ok_or("missing replay virtual camera rig")?.enabled = enabled;
        }
        let binding = {
            let mut follow = world.get_mut::<CameraFollow2D>(camera).ok_or("missing replay follow component")?;
            if let Some(vertices) = &self.vertices { follow.bounds_vertices = vertices.clone(); }
            if let Some(shape) = self.shape { follow.bounds_shape = shape; }
            follow.target
        };
        if let Some([x, y]) = self.target {
            let RuntimeEntityBinding::Entity { entity, .. } = binding else { return Err("missing replay follow target".into()); };
            let mut pose = world.get_mut::<LocalTransform>(entity).ok_or("missing replay target pose")?;
            pose.translation[0] = x;
            pose.translation[1] = y;
        }
        if self.snap { crate::camera_follow_2d::apply_script_command(world, camera, me_script::ScriptCameraFollowCommand::Snap); }
        Ok(())
    }
}

pub fn sample(world: &World, camera: Entity, size: [u32; 2], member: Option<&CameraStackMember2D>, fallback: Option<FrameCamera>) -> Result<Value, String> {
    let follow = world.get::<CameraFollow2D>(camera).ok_or("missing replay follow component")?;
    let runtime = world.get::<CameraFollowRuntimeState2D>(camera).ok_or("missing replay follow state")?;
    let authored_camera = world.get::<Camera3D>(camera).ok_or("missing replay camera")?;
    let frame = member.map_or(fallback, |member| member.frame);
    let corners = frame.and_then(view_corners);
    let (status, error, max_overflow) = match member.and_then(|member| member.polygon_status) {
        Some(CameraPolygonStatus2D::Resolved) => (Some("Resolved"), None, Some(0.0)),
        Some(CameraPolygonStatus2D::ViewportTooLarge { max_overflow }) => (Some("ViewportTooLarge"), None, Some(max_overflow)),
        Some(CameraPolygonStatus2D::InvalidPolygon(error)) => (Some("InvalidPolygon"), Some(error.to_string()), None),
        Some(CameraPolygonStatus2D::UnsupportedPolygonView) => (Some("UnsupportedPolygonView"), None, None),
        None => (None, None, None),
    };
    let time = world.resource::<Time>();
    let target = match follow.target {
        RuntimeEntityBinding::Entity { stable_id, .. } => Some(stable_id),
        _ => None,
    };
    let initial_center = world.get::<WorldTransform>(camera).map(|pose| pose.translation().truncate().to_array().map(f64::from));
    Ok(json!({
        "frame": time.frame_count, "size": size,
        "fixed_steps": time.fixed_steps_this_frame, "continuous_center": runtime.last_written_center_xy.or(initial_center),
        "snap_pending": runtime.snap_requested, "target": target, "effective_target": runtime.last_active_target_xy,
        "center": frame.map(|frame| [frame.position.x, frame.position.y]),
        "projection": frame.map(|frame| frame.view_proj.to_cols_array()),
        "projection_rect": frame.map(|frame| frame.projection_rect), "visible_rect": frame.map(|frame| frame.visible_rect),
        "corners": corners, "status": status, "error": error, "max_overflow": max_overflow,
        "pixel_perfect_authored": authored_camera.pixel_perfect_2d.is_some(),
        "pixel_perfect_suspended": member.is_some_and(|member| member.pixel_perfect_suspended_by_polygon),
        "virtual_view": member.is_some_and(|member| member.virtual_view_active),
        "stack_role": member.map(|member| format!("{:?}", member.role)),
        "shape": follow.bounds_shape, "vertices": follow.bounds_vertices,
        "legacy_min": follow.bounds_min, "legacy_max": follow.bounds_max,
    }))
}

fn view_corners(frame: FrameCamera) -> Option<[[f32; 2]; 4]> {
    let mut corners = [[0.0; 2]; 4];
    for (corner, [x, y]) in corners.iter_mut().zip([[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]) {
        let near = frame.inv_view_proj.project_point3(Vec3::new(x, y, 0.0));
        let far = frame.inv_view_proj.project_point3(Vec3::new(x, y, 1.0));
        let ray = far - near;
        if !ray.z.is_finite() || ray.z.abs() <= f32::EPSILON { return None; }
        let point = near + ray * (-near.z / ray.z);
        if !point.is_finite() { return None; }
        *corner = [point.x, point.y];
    }
    Some(corners)
}
