use crate::{BakedNavMesh3D, NavPoly3D};

pub const MAX_SPATIAL_GRID_AXIS: u32 = 256;

/// Horizontal AABB buckets in row-major XZ order.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavSpatialGrid3D {
    pub origin_xz: [f32; 2],
    pub grid_cell_size: f32,
    pub inv_cell_size: f32,
    pub dims_xz: [u32; 2],
    pub cell_offsets: Vec<u32>,
    pub poly_indices: Vec<u32>,
}

impl NavSpatialGrid3D {
    pub fn build(baked: &BakedNavMesh3D) -> Self {
        Self::from_polygons(baked.settings.cell_size, baked.bounds_min, baked.bounds_max, &baked.polygons)
    }

    pub(crate) fn from_polygons(cell_size: f32, min: [f32; 3], max: [f32; 3], polygons: &[NavPoly3D]) -> Self {
        if polygons.is_empty() {
            return Self::default();
        }
        let mut grid = Self::layout(cell_size, min, max);
        let cell_count = grid.cell_count();
        let mut counts = vec![0u32; cell_count];
        for poly in polygons {
            for cell in grid.cell_ids(poly.aabb_min, poly.aabb_max) {
                counts[cell] = counts[cell].saturating_add(1);
            }
        }
        grid.cell_offsets.reserve_exact(cell_count + 1);
        grid.cell_offsets.push(0);
        let mut total = 0u32;
        for count in &mut counts {
            let next = total.saturating_add(*count);
            *count = total;
            total = next;
            grid.cell_offsets.push(total);
        }
        let mut indices = vec![0; total as usize];
        for (id, poly) in polygons.iter().enumerate() {
            for cell in grid.cell_ids(poly.aabb_min, poly.aabb_max) {
                let idx = counts[cell] as usize;
                if idx < indices.len() {
                    indices[idx] = id as u32;
                    counts[cell] = counts[cell].saturating_add(1);
                }
            }
        }
        grid.poly_indices = indices;
        grid
    }

    fn layout(cell_size: f32, min: [f32; 3], max: [f32; 3]) -> Self {
        let span_xz = [0, 2].map(|axis| f64::from(max[axis]) - f64::from(min[axis]));
        let axis_limit = f64::from(MAX_SPATIAL_GRID_AXIS);
        let grid_cell_size = (4.0 * cell_size).max(2.0).max((span_xz[0] / axis_limit) as f32).max((span_xz[1] / axis_limit) as f32);
        let dims_xz = span_xz.map(|span| (span / f64::from(grid_cell_size)).ceil().clamp(1.0, axis_limit) as u32);
        Self { origin_xz: [min[0], min[2]], grid_cell_size, inv_cell_size: grid_cell_size.recip(), dims_xz, ..Self::default() }
    }

    fn cell_count(&self) -> usize {
        self.dims_xz[0] as usize * self.dims_xz[1] as usize
    }

    fn cell_rect(&self, min: [f32; 3], max: [f32; 3]) -> ([u32; 2], [u32; 2]) {
        let coord = |value: f32, axis: usize| {
            let p = (f64::from(value) - f64::from(self.origin_xz[axis])) / f64::from(self.grid_cell_size);
            (p.floor() as u32).min(self.dims_xz[axis].saturating_sub(1))
        };
        ([coord(min[0], 0), coord(min[2], 1)], [coord(max[0], 0), coord(max[2], 1)])
    }

    fn cell_ids(&self, min: [f32; 3], max: [f32; 3]) -> impl Iterator<Item = usize> + use<> {
        let ([xmin, zmin], [xmax, zmax]) = self.cell_rect(min, max);
        let width = self.dims_xz[0] as usize;
        let rows = if width == 0 || self.dims_xz[1] == 0 { 0..0 } else { zmin..zmax + 1 };
        rows.flat_map(move |z| (xmin..=xmax).map(move |x| z as usize * width + x as usize))
    }

    /// Returns buckets touched by the XZ projection of the envelope. A polygon can occupy multiple buckets.
    pub fn overlapping_cells(&self, min: [f32; 3], max: [f32; 3]) -> impl Iterator<Item = &[u32]> + '_ {
        self.cell_ids(min, max).filter_map(|cell| {
            let start = *self.cell_offsets.get(cell)? as usize;
            let end = *self.cell_offsets.get(cell + 1)? as usize;
            self.poly_indices.get(start..end)
        })
    }

    pub(crate) fn validate(&self, cell_size: f32, min: [f32; 3], max: [f32; 3], polygons: &[NavPoly3D]) -> bool {
        if polygons.is_empty() {
            return *self == Self::default();
        }
        let layout = Self::layout(cell_size, min, max);
        if self.origin_xz != layout.origin_xz || self.dims_xz != layout.dims_xz || self.grid_cell_size != layout.grid_cell_size
            || self.inv_cell_size != layout.inv_cell_size || self.cell_offsets.len() != self.cell_count() + 1
            || self.cell_offsets.first() != Some(&0) || self.cell_offsets.last().map(|&n| n as usize) != Some(self.poly_indices.len())
        {
            return false;
        }

        let mut counts = vec![0u32; polygons.len()];
        for (cell, offsets) in self.cell_offsets.windows(2).enumerate() {
            let Some(bucket) = self.poly_indices.get(offsets[0] as usize..offsets[1] as usize) else { return false };
            if !bucket.windows(2).all(|pair| pair[0] < pair[1]) {
                return false;
            }
            let width = self.dims_xz[0];
            let (x, z) = (cell as u32 % width, cell as u32 / width);
            for &id in bucket {
                let Some(poly) = polygons.get(id as usize) else { return false };
                let ([xmin, zmin], [xmax, zmax]) = self.cell_rect(poly.aabb_min, poly.aabb_max);
                if !(xmin..=xmax).contains(&x) || !(zmin..=zmax).contains(&z) {
                    return false;
                }
                counts[id as usize] += 1;
            }
        }
        polygons.iter().zip(counts).all(|(poly, count)| {
            let ([xmin, zmin], [xmax, zmax]) = self.cell_rect(poly.aabb_min, poly.aabb_max);
            count == (xmax - xmin + 1) * (zmax - zmin + 1)
        })
    }
}
