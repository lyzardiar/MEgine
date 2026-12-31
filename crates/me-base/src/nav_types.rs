//! Shared 3D navigation settings and link-direction POD types without `me-nav`.

pub const MAX_VOXEL_AXIS_DIM: u32 = 2048;
pub const MAX_VERTS_PER_POLY: usize = 6;
pub const DEFAULT_NAV_AGENT_TYPE_ID: u32 = 0;
pub const MAX_NAV_AGENT_TYPES: usize = 32;
pub const MAX_NAV_AGENT_TYPE_NAME_CHARS: usize = 64;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NavMeshAgentType {
    pub id: u32,
    pub name: String,
    pub settings: NavBakeSettings3D,
}

impl NavMeshAgentType {
    pub fn default_humanoid() -> Self {
        Self {
            id: DEFAULT_NAV_AGENT_TYPE_ID,
            name: "Humanoid".into(),
            settings: NavBakeSettings3D::default(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            return Err(format!("agent type {}: name must not be empty", self.id));
        }
        if trimmed.chars().count() > MAX_NAV_AGENT_TYPE_NAME_CHARS {
            return Err(format!(
                "agent type {}: name must be at most {MAX_NAV_AGENT_TYPE_NAME_CHARS} characters after trimming",
                self.id
            ));
        }
        let s = self.settings;
        if !s.agent_radius.is_finite() || s.agent_radius <= 0.0 {
            return Err(format!("agent type \"{trimmed}\": agent_radius must be finite and > 0"));
        }
        if !s.agent_height.is_finite() || s.agent_height <= 0.0 {
            return Err(format!("agent type \"{trimmed}\": agent_height must be finite and > 0"));
        }
        if !s.max_slope_deg.is_finite() || s.max_slope_deg <= 0.0 || s.max_slope_deg > 89.0 {
            return Err(format!("agent type \"{trimmed}\": max_slope_deg must be finite and in (0, 89]"));
        }
        if !s.max_step_height.is_finite() || s.max_step_height < 0.0 {
            return Err(format!("agent type \"{trimmed}\": max_step_height must be finite and >= 0"));
        }
        if !s.cell_size.is_finite() || s.cell_size <= 0.0 {
            return Err(format!("agent type \"{trimmed}\": cell_size must be finite and > 0"));
        }
        if !s.cell_height.is_finite() || s.cell_height <= 0.0 {
            return Err(format!("agent type \"{trimmed}\": cell_height must be finite and > 0"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum NavLinkDirection3D {
    StartToEnd,
    EndToStart,
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_mesh_agent_type_default_and_validation() {
        let humanoid = NavMeshAgentType::default_humanoid();
        assert_eq!(humanoid.id, DEFAULT_NAV_AGENT_TYPE_ID);
        assert_eq!(humanoid.name, "Humanoid");
        assert_eq!(humanoid.settings, NavBakeSettings3D::default());
        humanoid.validate().unwrap();

        let padded_64 = NavMeshAgentType {
            id: 1,
            name: format!("  {}  ", "A".repeat(MAX_NAV_AGENT_TYPE_NAME_CHARS)),
            settings: NavBakeSettings3D { max_slope_deg: 89.0, max_step_height: 0.0, ..Default::default() },
        };
        padded_64.validate().unwrap();

        let cases: Vec<NavMeshAgentType> = vec![
            NavMeshAgentType { name: "".into(), ..humanoid.clone() },
            NavMeshAgentType { name: "   \t  ".into(), ..humanoid.clone() },
            NavMeshAgentType { name: "B".repeat(MAX_NAV_AGENT_TYPE_NAME_CHARS + 1), ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { agent_radius: 0.0, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { agent_radius: -0.1, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { agent_radius: f32::NAN, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { agent_height: 0.0, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { agent_height: f32::INFINITY, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { max_slope_deg: 0.0, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { max_slope_deg: 89.1, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { max_slope_deg: f32::NAN, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { max_step_height: -0.01, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { max_step_height: f32::INFINITY, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { cell_size: 0.0, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { cell_size: f32::NEG_INFINITY, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { cell_height: 0.0, ..Default::default() }, ..humanoid.clone() },
            NavMeshAgentType { settings: NavBakeSettings3D { cell_height: f32::NAN, ..Default::default() }, ..humanoid.clone() },
        ];
        for (idx, invalid) in cases.into_iter().enumerate() {
            assert!(invalid.validate().is_err(), "case {idx} should fail validation");
        }
    }
}
