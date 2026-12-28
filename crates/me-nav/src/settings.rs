pub use me_base::nav_types::{MAX_VERTS_PER_POLY, MAX_VOXEL_AXIS_DIM, NavBakeError, NavBakeSettings3D, NavBakeWarning};

pub(crate) fn ceil_ratio(a: f32, b: f32) -> u32 {
    (f64::from(a) / f64::from(b) - 1e-6).ceil() as u32
}

pub(crate) fn floor_ratio(a: f32, b: f32) -> u32 {
    (f64::from(a) / f64::from(b) + 1e-6).floor() as u32
}
