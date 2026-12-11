pub const MAX_VOXEL_AXIS_DIM: u32 = 2048;
pub const MAX_VERTS_PER_POLY: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct NavBakeSettings3D {
    pub agent_radius: f32,
    pub agent_height: f32,
    pub max_slope_deg: f32,
    pub max_step_height: f32,
    pub cell_size: f32,
    pub cell_height: f32,
    pub min_region_area: f32,
    pub world_bounds_override: Option<([f32; 3], [f32; 3])>,
    pub include_static_colliders: bool,
}

impl Default for NavBakeSettings3D {
    fn default() -> Self {
        Self {
            agent_radius: 0.5, agent_height: 2.0, max_slope_deg: 45.0, max_step_height: 0.4,
            cell_size: 0.20, cell_height: 0.10, min_region_area: 1.0,
            world_bounds_override: None, include_static_colliders: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavBakeWarning {
    ClampedOrFallbackSetting { field: &'static str },
    InvalidWorldBoundsOverride,
    SwappedWorldBoundsOverride,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum NavBakeError {
    #[error("voxel dimensions {requested:?} exceed {max_axis}, use cell size >= {min_cell_size_m} m and cell height >= {min_cell_height_m} m")]
    VoxelGridAxisExceeded { requested: [u32; 3], max_axis: u32, min_cell_size_m: f32, min_cell_height_m: f32 },
}

impl NavBakeSettings3D {
    pub fn sanitize(mut self) -> (Self, Vec<NavBakeWarning>) {
        let mut warnings = Vec::new();
        let mut clean = |field, value: &mut f32, fallback, low, high| {
            let fixed = if value.is_finite() { *value } else { fallback }.clamp(low, high);
            if fixed != *value {
                warnings.push(NavBakeWarning::ClampedOrFallbackSetting { field });
            }
            *value = if fixed == 0.0 { 0.0 } else { fixed };
        };
        clean("agent_radius", &mut self.agent_radius, 0.5, 0.05, 5.0);
        clean("agent_height", &mut self.agent_height, 2.0, 0.2, 10.0);
        clean("max_slope_deg", &mut self.max_slope_deg, 45.0, 0.0, 85.0);
        clean("cell_size", &mut self.cell_size, 0.20, 0.05, 2.0);
        clean("cell_height", &mut self.cell_height, 0.10, 0.02, 1.0);
        clean("min_region_area", &mut self.min_region_area, 1.0, 0.0, 10000.0);
        clean("max_step_height", &mut self.max_step_height, 0.4, 0.0, self.agent_height - 1e-4);
        if let Some((mut min, mut max)) = self.world_bounds_override {
            if min.into_iter().chain(max).any(|v| !v.is_finite()) {
                self.world_bounds_override = None;
                warnings.push(NavBakeWarning::InvalidWorldBoundsOverride);
            } else {
                let mut swapped = false;
                for axis in 0..3 {
                    if min[axis] > max[axis] {
                        std::mem::swap(&mut min[axis], &mut max[axis]);
                        swapped = true;
                    }
                    if min[axis] == 0.0 { min[axis] = 0.0; }
                    if max[axis] == 0.0 { max[axis] = 0.0; }
                }
                self.world_bounds_override = Some((min, max));
                if swapped { warnings.push(NavBakeWarning::SwappedWorldBoundsOverride); }
            }
        }
        (self, warnings)
    }
}

pub(crate) fn ceil_ratio(a: f32, b: f32) -> u32 {
    (f64::from(a) / f64::from(b) - 1e-6).ceil() as u32
}

pub(crate) fn floor_ratio(a: f32, b: f32) -> u32 {
    (f64::from(a) / f64::from(b) + 1e-6).floor() as u32
}
