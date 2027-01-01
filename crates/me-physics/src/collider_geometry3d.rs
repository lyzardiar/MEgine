use crate::ColliderShape3D;
use me_base::Vec3;
use me_ecs::{Component, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

const MIN_HEIGHTFIELD_SAMPLES: u32 = 2;
const MAX_HEIGHTFIELD_SAMPLES: u32 = 513;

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
    /// Local-space heightfield terrain for standalone, fixed, and kinematic colliders.
    ///
    /// Sample grid convention:
    /// - `nrows` is the sample count along local Z (`2..=513`).
    /// - `ncols` is the sample count along local X (`2..=513`).
    /// - `heights` is stored in row-major order as `heights[iz * ncols + ix]`,
    ///   where `iz in 0..nrows` maps linearly to `[-scale[2] / 2.0, +scale[2] / 2.0]`
    ///   and `ix in 0..ncols` maps linearly to `[-scale[0] / 2.0, +scale[0] / 2.0]`.
    /// - `scale` is `[size_x, height_scale, size_z]` (all strictly positive and finite).
    ///
    /// In Rapier 3D (`parry3d::shape::HeightField`), `Array2` is column-major
    /// (`flat_index(i, j) == i + j * nrows`) with row index `i` advancing along local Z
    /// and column index `j` advancing along local X. `cook()` converts row-major input
    /// into that layout via `Array2::from_fn(nrows, ncols, |iz, ix| heights[iz * ncols + ix])`.
    HeightField {
        /// Number of height samples along local Z (rows, >= 2, <= 513).
        nrows: u32,
        /// Number of height samples along local X (columns, >= 2, <= 513).
        ncols: u32,
        /// Row-major height values (`heights[iz * ncols + ix]`), length == `nrows * ncols`.
        heights: Vec<f32>,
        /// Total local-space `[size_x, height_scale, size_z]`; centered on X/Z in `[-size/2, +size/2]`.
        scale: [f32; 3],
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

impl ColliderGeometry3D {
    /// Check geometry in collider-local units before committing an authored edit.
    pub fn is_valid_authoring(&self) -> bool {
        let finite = |points: &[[f32; 3]]| points.iter().flatten().all(|v| v.is_finite());
        let valid = match self {
            Self::TriMesh { vertices, indices } => finite(vertices) && !indices.is_empty() && indices.iter().all(|&triangle| {
                let [Some(a), Some(b), Some(c)] = triangle.map(|i| vertices.get(i as usize).copied().map(Vec3::from_array)) else { return false; };
                let normal = (b - a).cross(c - a);
                normal.is_finite() && normal != Vec3::ZERO
            }),
            Self::ConvexHull { points } => points.len() >= 4 && finite(points) && hull_has_volume(points),
            Self::Compound { parts } => !parts.is_empty() && parts.iter().all(|part| part.shape.is_valid()
                && part.translation.into_iter().chain(part.rotation).all(f32::is_finite) && part.rotation.into_iter().any(|v| v != 0.0)),
            Self::HeightField { nrows, ncols, heights, scale } => valid_heightfield(*nrows, *ncols, heights, *scale),
        };
        #[cfg(feature = "physics-3d")]
        let valid = valid && self.cook(Vec3::ONE).is_some();
        valid
    }
}

fn valid_heightfield(nrows: u32, ncols: u32, heights: &[f32], scale: [f32; 3]) -> bool {
    if !(MIN_HEIGHTFIELD_SAMPLES..=MAX_HEIGHTFIELD_SAMPLES).contains(&nrows)
        || !(MIN_HEIGHTFIELD_SAMPLES..=MAX_HEIGHTFIELD_SAMPLES).contains(&ncols)
    {
        return false;
    }
    let Some(expected) = (nrows as usize).checked_mul(ncols as usize) else {
        return false;
    };
    heights.len() == expected
        && heights.iter().all(|v| v.is_finite())
        && scale.iter().all(|v| v.is_finite() && *v > 0.0)
}

fn hull_has_volume(points: &[[f32; 3]]) -> bool {
    let origin = Vec3::from_array(points[0]).as_dvec3();
    let offsets = || points[1..].iter().map(|&point| Vec3::from_array(point).as_dvec3() - origin);
    let Some(axis) = offsets().max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())) else { return false; };
    let Some(normal) = offsets().map(|point| axis.cross(point)).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())) else { return false; };
    offsets().any(|point| normal.dot(point) != 0.0)
}

#[cfg(feature = "physics-3d")]
mod runtime {
    use super::*;
    use crate::transforms3d::normalized_rotation;
    use me_base::{Mat3, Quat};
    use rapier3d::{
        parry::{shape::TriMeshFlags, utils::Array2},
        prelude::{Pose, SharedShape},
    };

    impl ColliderGeometry3D {
        pub(crate) fn supports_body_kind(&self, kind: Option<crate::BodyKind>) -> bool {
            kind != Some(crate::BodyKind::Dynamic)
                || !matches!(self, Self::TriMesh { .. } | Self::HeightField { .. })
        }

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
                Self::HeightField { nrows, ncols, heights, scale: hf_scale } => {
                    if !valid_heightfield(*nrows, *ncols, heights, *hf_scale) {
                        return None;
                    }
                    let rapier_scale = Vec3::from_array(*hf_scale) * scale.abs();
                    if !rapier_scale.is_finite() || rapier_scale.x <= 0.0 || rapier_scale.y <= 0.0 || rapier_scale.z <= 0.0 {
                        return None;
                    }
                    let (nrows, ncols) = (*nrows as usize, *ncols as usize);
                    // Convert row-major heights[iz * ncols + ix] to Rapier's column-major Array2,
                    // mirroring indices for negative X/Z scales and negating heights for negative Y.
                    let heights_arr = Array2::from_fn(nrows, ncols, |iz, ix| {
                        let src_iz = if scale.z < 0.0 { nrows - 1 - iz } else { iz };
                        let src_ix = if scale.x < 0.0 { ncols - 1 - ix } else { ix };
                        let h = heights[src_iz * ncols + src_ix];
                        if scale.y < 0.0 { -h } else { h }
                    });
                    SharedShape::heightfield(heights_arr, rapier_scale)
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
