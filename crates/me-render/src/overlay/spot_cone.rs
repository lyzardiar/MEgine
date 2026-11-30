use super::{LineVertex, Vec3, emit_circle, push_line};
use crate::ExtractedSpotLight;

pub(super) fn emit_spot_light_cone(verts: &mut Vec<LineVertex>, spot: &ExtractedSpotLight) {
    let dir = spot.direction;
    let up = if dir.y.abs() < 0.99 { Vec3::Y } else { Vec3::Z };
    let right = dir.cross(up).normalize();
    let up = right.cross(dir);
    let range = spot.light.range.clamp(0.2, 60.0);
    let ring = |angle: f32| {
        let (sin, cos) = (angle.to_radians() * 0.5).sin_cos();
        (spot.position + dir * (range * cos), range * sin)
    };
    let (center, radius) = ring(spot.light.outer_angle_deg);
    let warm_yellow = [1.0, 0.85, 0.35, 0.95];
    emit_circle(verts, center, right, up, radius, 48, warm_yellow);
    for axis in [right, up, -right, -up] {
        push_line(verts, spot.position, center + axis * radius, warm_yellow);
    }
    if spot.light.inner_angle_deg > 0.5 && spot.light.inner_angle_deg < spot.light.outer_angle_deg {
        let (center, radius) = ring(spot.light.inner_angle_deg);
        emit_circle(verts, center, right, up, radius, 48, [1.0, 0.85, 0.35, 0.38]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SpotLight;
    use me_ecs::Entity;

    #[test]
    fn spot_light_gizmo_ring_and_rays_follow_the_clamped_sphere() {
        let mut spot = ExtractedSpotLight {
            entity: Entity::PLACEHOLDER,
            hierarchy_order: u32::MAX,
            position: Vec3::new(2.0, 3.0, 4.0),
            direction: -Vec3::Y,
            light: SpotLight { range: 500.0, inner_angle_deg: 30.0, outer_angle_deg: 179.0, ..Default::default() },
        };
        let mut verts = Vec::new();
        emit_spot_light_cone(&mut verts, &spot);
        assert_eq!(verts.len(), 48 * 2 + 4 * 2 + 48 * 2);
        let outer_plane = 60.0 * 89.5f32.to_radians().cos();
        for (index, vertex) in verts.iter().enumerate() {
            let relative = Vec3::from_array(vertex.pos) - spot.position;
            if (96..104).contains(&index) && index % 2 == 0 {
                assert_eq!(relative, Vec3::ZERO);
            } else {
                assert!((relative.length() - 60.0).abs() < 2e-5);
                if index < 104 { assert!((relative.dot(spot.direction) - outer_plane).abs() < 2e-5); }
            }
            assert_eq!(vertex.color, [1.0, 0.85, 0.35, if index < 104 { 0.95 } else { 0.38 }]);
        }
        verts.clear();
        spot.light.inner_angle_deg = spot.light.outer_angle_deg;
        spot.light.range = 0.05;
        emit_spot_light_cone(&mut verts, &spot);
        assert_eq!(verts.len(), 104);
        assert!(((Vec3::from_array(verts[0].pos) - spot.position).length() - 0.2).abs() < 1e-6);
    }
}
