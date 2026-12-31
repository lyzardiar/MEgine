//! Preserve exact obstacle geometry during prefab override edits.
use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Component, Field, required}};
use crate::{NavMeshObstacle3D, NavObstacleShape3D};

type ObstacleBits = (bool, bool, u8, [u32; 3], [u32; 3]);

fn shape_bits(shape: NavObstacleShape3D) -> u8 {
    match shape { NavObstacleShape3D::Box => 0, NavObstacleShape3D::Cylinder => 1 }
}

fn shape_from_bits(bits: u8) -> NavObstacleShape3D {
    if bits == 1 { NavObstacleShape3D::Cylinder } else { NavObstacleShape3D::Box }
}

pub(crate) fn bits(obstacle: NavMeshObstacle3D) -> ObstacleBits {
    (obstacle.enabled, obstacle.carve, shape_bits(obstacle.shape), obstacle.center.map(f32::to_bits), obstacle.size.map(f32::to_bits))
}

fn from_bits((enabled, carve, shape, center, size): ObstacleBits) -> NavMeshObstacle3D {
    NavMeshObstacle3D {
        enabled,
        carve,
        shape: shape_from_bits(shape),
        center: center.map(f32::from_bits),
        size: size.map(f32::from_bits),
    }
}

macro_rules! author_field {
    ($member:ident, $bits:expr, $from_bits:expr) => {
        Field {
            key: concat!("navmesh_obstacle_3d.", stringify!($member)),
            read: |row| row.navmesh_obstacle_3d.map(|obstacle| Value::archived(&obstacle.$member, ($bits)(obstacle.$member))).transpose(),
            write: |row, value| {
                let value = required(value)?.decode_archived($from_bits)?;
                row.navmesh_obstacle_3d.as_mut().ok_or(Error::ComponentMissing)?.$member = value;
                Ok(())
            },
        }
    };
}

pub(super) const COMPONENT: Component = Component {
    whole: Field {
        key: "navmesh_obstacle_3d",
        read: |row| row.navmesh_obstacle_3d.map(|obstacle| Value::archived(&obstacle, bits(obstacle))).transpose(),
        write: |row, value| {
            row.navmesh_obstacle_3d = value.map(|value| value.decode_archived(from_bits)).transpose()?;
            Ok(())
        },
    },
    fields: &[
        author_field!(enabled, std::convert::identity, std::convert::identity),
        author_field!(carve, std::convert::identity, std::convert::identity),
        author_field!(shape, shape_bits, shape_from_bits),
        author_field!(center, |point: [f32; 3]| point.map(f32::to_bits), |point: [u32; 3]| point.map(f32::from_bits)),
        author_field!(size, |point: [f32; 3]| point.map(f32::to_bits), |point: [u32; 3]| point.map(f32::from_bits)),
    ],
    present: |row| row.navmesh_obstacle_3d.is_some(),
    optional: true,
};
