use crate::NavBakeSettings3D;

/// One admitted static source in the collector's stable hierarchy preorder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavGeometryContribution3D {
    /// Column-major world transform, as returned by `Mat4::to_cols_array`.
    pub world_transform: [f32; 16],
    pub topology: NavGeometryTopology3D,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NavGeometryTopology3D {
    BuiltinMesh { mesh_id: u32 },
    CookedMesh { geometry_blake3: [u8; 32] },
    Cuboid { half_extents: [f32; 3], offset: [f32; 3] },
    Ball { radius: f32, offset: [f32; 3] },
    CapsuleY { half_height: f32, radius: f32, offset: [f32; 3] },
}

// Tags 3 and 4 and the original curved mesh tag 0 refer to inward-facing sides.
// Only bakes that include those shapes need to be refreshed after the winding fix.
fn topology_tag(topology: NavGeometryTopology3D) -> u8 {
    match topology {
        NavGeometryTopology3D::BuiltinMesh { mesh_id: 1 | 3 | 4 } => 5,
        NavGeometryTopology3D::BuiltinMesh { .. } => 0,
        NavGeometryTopology3D::CookedMesh { .. } => 1,
        NavGeometryTopology3D::Cuboid { .. } => 2,
        NavGeometryTopology3D::Ball { .. } => 6,
        NavGeometryTopology3D::CapsuleY { .. } => 7,
    }
}

/// Canonical IEEE-754 bytes for the source digest.
pub fn canon_f32_le(value: f32) -> [u8; 4] {
    let bits = if value == 0.0 { 0 } else if value.is_nan() { 0x7fc0_0000 } else { value.to_bits() };
    bits.to_le_bytes()
}

/// Hash sanitized settings and contributions in the order provided by the
/// static geometry collector. The caller excludes inactive and unsupported
/// sources and orders eligible contributions by stable hierarchy preorder.
pub fn compute_source_geometry_blake3(settings: NavBakeSettings3D, contributions: &[NavGeometryContribution3D]) -> [u8; 32] {
    let (settings, _) = settings.sanitize();
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"ME_NAVMESH3D_SOURCE_V1\0");
    hash_values(&mut hasher, [
        settings.agent_radius, settings.agent_height, settings.max_slope_deg, settings.max_step_height,
        settings.cell_size, settings.cell_height, settings.min_region_area,
    ]);
    if let Some((min, max)) = settings.world_bounds_override {
        hasher.update(&[1]);
        hash_values(&mut hasher, min);
        hash_values(&mut hasher, max);
    } else {
        hasher.update(&[0]);
    }
    hasher.update(&[u8::from(settings.include_static_colliders)]);
    hasher.update(&(contributions.len() as u64).to_le_bytes());
    for contribution in contributions {
        hash_values(&mut hasher, contribution.world_transform);
        hasher.update(&[topology_tag(contribution.topology)]);
        match contribution.topology {
            NavGeometryTopology3D::BuiltinMesh { mesh_id } => {
                hasher.update(&mesh_id.to_le_bytes());
            }
            NavGeometryTopology3D::CookedMesh { geometry_blake3 } => {
                hasher.update(&geometry_blake3);
            }
            NavGeometryTopology3D::Cuboid { half_extents, offset } => {
                hash_values(&mut hasher, half_extents);
                hash_values(&mut hasher, offset);
            }
            NavGeometryTopology3D::Ball { radius, offset } => {
                hash_values(&mut hasher, [radius]);
                hash_values(&mut hasher, offset);
            }
            NavGeometryTopology3D::CapsuleY { half_height, radius, offset } => {
                hash_values(&mut hasher, [half_height, radius]);
                hash_values(&mut hasher, offset);
            }
        }
    }
    *hasher.finalize().as_bytes()
}

fn hash_values<const N: usize>(hasher: &mut blake3::Hasher, values: [f32; N]) {
    for value in values {
        hasher.update(&canon_f32_le(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Mat4;

    fn source(topology: NavGeometryTopology3D) -> NavGeometryContribution3D {
        NavGeometryContribution3D { world_transform: Mat4::IDENTITY.to_cols_array(), topology }
    }

    #[test]
    fn canonical_float_bits_and_sanitized_settings_are_stable() {
        assert_eq!(canon_f32_le(-0.0), [0; 4]);
        assert_eq!(canon_f32_le(f32::from_bits(0xff80_0001)), [0, 0, 0xc0, 0x7f]);
        assert_eq!(canon_f32_le(1.0), [0, 0, 0x80, 0x3f]);
        let builtin = source(NavGeometryTopology3D::BuiltinMesh { mesh_id: 2 });
        let mut reopened = builtin;
        reopened.world_transform[1] = -0.0;
        let settings = NavBakeSettings3D { world_bounds_override: Some(([2.0; 3], [0.0; 3])), ..Default::default() };
        let equivalent = NavBakeSettings3D { agent_radius: f32::NAN, world_bounds_override: Some(([-0.0; 3], [2.0; 3])), ..Default::default() };
        assert_eq!(compute_source_geometry_blake3(settings, &[builtin]), compute_source_geometry_blake3(equivalent, &[reopened]));
    }

    #[test]
    fn outward_winding_only_invalidates_affected_bakes() {
        use NavGeometryTopology3D::*;
        assert_eq!([0, 1, 2, 3, 4, 5].map(|mesh_id| topology_tag(BuiltinMesh { mesh_id })), [0, 5, 0, 5, 5, 0]);
        assert_eq!(topology_tag(CookedMesh { geometry_blake3: [0; 32] }), 1);
        assert_eq!(topology_tag(Cuboid { half_extents: [1.0; 3], offset: [0.0; 3] }), 2);
        assert_eq!(topology_tag(Ball { radius: 1.0, offset: [0.0; 3] }), 6);
        assert_eq!(topology_tag(CapsuleY { half_height: 1.0, radius: 1.0, offset: [0.0; 3] }), 7);
    }

    #[test]
    fn settings_transform_topology_and_preorder_are_hashed() {
        let settings = NavBakeSettings3D::default();
        let mesh = source(NavGeometryTopology3D::CookedMesh { geometry_blake3: [9; 32] });
        let ball = source(NavGeometryTopology3D::Ball { radius: 0.5, offset: [0.0; 3] });
        let original = compute_source_geometry_blake3(settings, &[mesh, ball]);
        let mut moved = mesh;
        moved.world_transform[12] = 1.0;
        let changed_mesh = source(NavGeometryTopology3D::CookedMesh { geometry_blake3: [8; 32] });
        let changed_ball = source(NavGeometryTopology3D::Ball { radius: 0.5, offset: [0.1, 0.0, 0.0] });
        let new_settings = NavBakeSettings3D { cell_size: 0.25, ..settings };
        for changed in [[moved, ball], [changed_mesh, ball], [mesh, changed_ball], [ball, mesh]] {
            assert_ne!(original, compute_source_geometry_blake3(settings, &changed));
        }
        assert_ne!(original, compute_source_geometry_blake3(new_settings, &[mesh, ball]));
        assert_ne!(original, compute_source_geometry_blake3(settings, &[mesh]));
    }
}
