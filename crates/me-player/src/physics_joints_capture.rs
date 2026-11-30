//! Optional physics fixture state from the same Player run that writes the PNG.

use me_app::{App, Time};
use me_ecs::{Entity, WorldTransform};
use me_physics::PhysicsWorld2D;
use serde_json::{Map, Value, json};
use std::path::Path;

pub(super) fn write(app: &mut App, path: &Path, fixed_steps: u64, dimensions: [u32; 2]) -> Result<(), String> {
    let world = &mut app.world;
    let mut query = world.query::<(Entity, &WorldTransform)>();
    let physics = world.resource::<PhysicsWorld2D>();
    let mut bodies = Map::new();
    for (entity, transform) in query.iter(world) {
        let Some(id) = me_scene::scene_record_id(world, entity) else { continue };
        if physics.body_handle(entity).is_some() {
            let (_, rotation, position) = transform.to_mat4().to_scale_rotation_translation();
            let angle = rotation * me_base::Vec3::X;
            bodies.insert(id.to_string(), json!({
                "position": position.to_array(), "angle_deg": angle.y.atan2(angle.x).to_degrees(),
                "hinge_deg": physics.hinge_angle_deg(entity),
            }));
        }
    }
    let report = json!({
        "fixed_steps": fixed_steps, "fixed_dt": world.resource::<Time>().fixed_dt,
        "dimensions": dimensions, "joint_count": physics.joint_count(), "bodies": Value::Object(bodies),
    });
    crate::platformer_capture::write_json(path, &report)
}
