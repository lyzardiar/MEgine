/// Navigation polygons use area 0 until explicitly marked. The 32 area IDs map to mask bits.
pub const NAV_AREA_COUNT_3D: usize = u32::BITS as usize;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavAreaFilter3D {
    area_mask: u32,
    costs: [f32; NAV_AREA_COUNT_3D],
}

impl Default for NavAreaFilter3D {
    fn default() -> Self { Self::DEFAULT }
}

impl NavAreaFilter3D {
    pub const DEFAULT: Self = Self::new(u32::MAX);

    pub const fn new(area_mask: u32) -> Self { Self { area_mask, costs: [1.0; NAV_AREA_COUNT_3D] } }
    pub const fn area_mask(&self) -> u32 { self.area_mask }
    pub fn set_area_mask(&mut self, area_mask: u32) { self.area_mask = area_mask; }
    pub fn area_cost(&self, area: u8) -> Option<f32> { self.costs.get(usize::from(area)).copied() }
    pub fn allows_area(&self, area: u8) -> bool { 1u32.checked_shl(u32::from(area)).is_some_and(|bit| self.area_mask & bit != 0) }

    /// Sets the distance multiplier for this area. Invalid inputs leave the filter intact.
    pub fn set_area_cost(&mut self, area: u8, cost: f32) -> bool {
        if !cost.is_finite() || cost <= 0.0 { return false; }
        let Some(value) = self.costs.get_mut(usize::from(area)) else { return false; };
        *value = cost;
        true
    }

    pub(crate) fn minimum_cost(&self) -> f64 {
        self.costs.iter().enumerate().filter(|&(area, _)| self.allows_area(area as u8))
            .map(|(_, &cost)| f64::from(cost)).fold(f64::INFINITY, f64::min)
    }
}
