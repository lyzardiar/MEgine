use crate::ColliderShape3D;
use me_ecs::{Component, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Optional local geometry for the entity's Collider3D. Collider3D supplies offset,
/// material, sensor state, and collision filtering.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
pub enum ColliderGeometry3D {
    /// Surface geometry for standalone, fixed, and kinematic colliders.
    TriMesh {
        vertices: Vec<[f32; 3]>,
        indices: Vec<[u32; 3]>,
    },
    ConvexHull {
        points: Vec<[f32; 3]>,
    },
    Compound {
        parts: Vec<CompoundColliderPart3D>,
    },
}

/// One primitive in a compound collider, in collider-local units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct CompoundColliderPart3D {
    pub shape: ColliderShape3D,
    pub translation: [f32; 3],
    /// Quaternion in XYZW order.
    pub rotation: [f32; 4],
}

#[cfg(feature = "physics-3d")]
mod runtime {
    use super::*;
    use crate::transforms3d::normalized_rotation;
    use me_base::{Mat3, Quat, Vec3};
    use rapier3d::{
        parry::shape::TriMeshFlags,
        prelude::{Pose, SharedShape},
    };

    impl ColliderGeometry3D {
        pub(crate) fn cook(&self, scale: Vec3) -> Option<SharedShape> {
            let scaled = |point| Vec3::from_array(point) * scale;
            let shape = match self {
                Self::TriMesh { vertices, indices } => {
                    let vertices: Vec<_> = vertices.iter().copied().map(scaled).collect();
                    if vertices.iter().any(|p| !p.is_finite())
                        || indices.is_empty()
                        || indices.iter().any(|&[a, b, c]| {
                            let [Some(a), Some(b), Some(c)] = [a, b, c].map(|i| vertices.get(i as usize).copied()) else {
                                return true;
                            };
                            let area = (b - a).cross(c - a);
                            !area.is_finite() || area == Vec3::ZERO
                        })
                    {
                        return None;
                    }
                    let mut indices = indices.clone();
                    if (scale.x.is_sign_negative() ^ scale.y.is_sign_negative()) ^ scale.z.is_sign_negative() {
                        for triangle in &mut indices {
                            triangle.swap(1, 2);
                        }
                    }
                    SharedShape::trimesh_with_flags(vertices, indices, TriMeshFlags::FIX_INTERNAL_EDGES_TWO_SIDED).ok()?
                }
                Self::ConvexHull { points } => {
                    let points: Vec<_> = points.iter().copied().map(scaled).collect();
                    if points.len() < 4 || points.iter().any(|p| !p.is_finite()) {
                        return None;
                    }
                    SharedShape::convex_hull(&points)?
                }
                Self::Compound { parts } => {
                    if parts.is_empty() {
                        return None;
                    }
                    SharedShape::compound(parts.iter().map(|part| part.cook(scale)).collect::<Option<Vec<_>>>()?)
                }
            };
            let bounds = shape.compute_local_aabb();
            (bounds.mins.is_finite() && bounds.maxs.is_finite()).then_some(shape)
        }
    }

    impl CompoundColliderPart3D {
        fn cook(self, scale: Vec3) -> Option<(Pose, SharedShape)> {
            let translation = Vec3::from_array(self.translation) * scale;
            if !translation.is_finite() {
                return None;
            }
            let rotation = normalized_rotation(Quat::from_array(self.rotation))?;
            let [x, y, z] = Vec3::AXES.map(|axis| rotation * axis);
            // Apply inherited scale along each rotated primitive axis, with the same size
            // rules as a standalone primitive. This keeps the part primitive under shear.
            let dimensions = Vec3::new((scale * x).length(), (scale * y).length(), (scale * z).length());
            let signs = scale.signum();
            let rotation = Quat::from_mat3(&Mat3::from_cols(signs * x * signs.x, signs * y * signs.y, signs * z * signs.z));
            Some((Pose::from_parts(translation, rotation.normalize()), self.shape.scaled(dimensions)?.rapier_shape()))
        }
    }
}
