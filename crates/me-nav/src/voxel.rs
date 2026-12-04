use crate::{MAX_VOXEL_AXIS_DIM, NavBakeError, NavBakeSettings3D, NavTriangle3D};
use crate::solid_volume::{self, Crossing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SolidSpan {
    pub min: u32,
    pub max: u32,
    pub walkable: bool,
}

pub(crate) struct SolidHeightfield {
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub dims: [u32; 3],
    pub columns: Vec<Vec<SolidSpan>>,
}

type Point = [f64; 3];

pub(crate) fn rasterize(triangles: &[NavTriangle3D], settings: NavBakeSettings3D) -> Result<Option<SolidHeightfield>, NavBakeError> {
    let sources = triangles.iter().enumerate().filter_map(|(id, triangle)| {
        let normal = unit_normal(triangle)?;
        let mut poly = ClipPoly::triangle(triangle.map(|p| p.map(f64::from)));
        if let Some((min, max)) = settings.world_bounds_override {
            for axis in 0..3 {
                poly = poly.clip(axis, f64::from(min[axis]), true).clip(axis, f64::from(max[axis]), false);
            }
        }
        (poly.len > 0).then_some((id, poly, normal))
    });
    let mut bounds = None::<([f32; 3], [f32; 3])>;
    for (_, poly, _) in sources.clone() {
        if let Some(override_bounds) = settings.world_bounds_override {
            bounds = Some(override_bounds);
            break;
        }
        for point in poly.points() {
            let point = point.map(|v| if v == 0.0 { 0.0 } else { v as f32 });
            let (min, max) = bounds.get_or_insert((point, point));
            for axis in 0..3 {
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
    }
    let Some((bounds_min, bounds_max)) = bounds else { return Ok(None) };
    let step = [settings.cell_size, settings.cell_height, settings.cell_size];
    let spans: Point = std::array::from_fn(|a| f64::from(bounds_max[a]) - f64::from(bounds_min[a]));
    let dims: [u32; 3] = std::array::from_fn(|a| (spans[a] / f64::from(step[a]) - 1e-6).ceil().max(1.0) as u32);
    if dims.iter().any(|&d| d > MAX_VOXEL_AXIS_DIM) {
        return Err(NavBakeError::VoxelGridAxisExceeded {
            requested: dims,
            max_axis: MAX_VOXEL_AXIS_DIM,
            min_cell_size_m: (spans[0].max(spans[2]) / f64::from(MAX_VOXEL_AXIS_DIM)) as f32,
            min_cell_height_m: (spans[1] / f64::from(MAX_VOXEL_AXIS_DIM)) as f32,
        });
    }

    let mut field = SolidHeightfield { bounds_min, bounds_max, dims, columns: vec![Vec::new(); (dims[0] * dims[2]) as usize] };
    let min_ny = settings.max_slope_deg.to_radians().cos();
    let shells = solid_volume::shell_ids(triangles, |triangle| unit_normal(triangle).is_some());
    let mut crossings = Vec::new();
    for (id, mut poly, normal) in sources {
        let wall = normal[1].abs() <= 1e-6;
        for p in &mut poly.vertices[..poly.len] {
            for axis in 0..3 {
                let grid = (p[axis] - f64::from(bounds_min[axis])) / f64::from(step[axis]);
                // Widened f32 geometry can straddle a grid line by a few
                // millionths of a cell. Snap before testing open-area overlap.
                let nearest = grid.round();
                p[axis] = if axis != 1 && (grid - nearest).abs() <= 1e-5 { nearest } else { grid };
                if wall && axis != 1 {
                    p[axis] -= 1e-5 * normal[axis];
                }
            }
        }
        let ny = normal[1] as f32;
        field.write_polygon(poly, wall, ny > 0.0 && ny >= min_ny, |column, min, max| {
            if let Some(shell) = shells[id].filter(|_| !wall) {
                crossings.push(Crossing { column, shell, min, max, upward: ny > 0.0 });
            }
        });
    }
    solid_volume::solid_intervals(crossings, |column, min, max| {
        merge_span(&mut field.columns[column], SolidSpan { min, max, walkable: false });
    });
    Ok(Some(field))
}

fn unit_normal(triangle: &NavTriangle3D) -> Option<Point> {
    if !triangle.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let [a, b, c] = triangle.map(|p| p.map(f64::from));
    let u: Point = std::array::from_fn(|i| b[i] - a[i]);
    let v: Point = std::array::from_fn(|i| c[i] - a[i]);
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let length_sq = n.iter().map(|x| x * x).sum::<f64>();
    (length_sq > 1e-24).then(|| n.map(|x| x / length_sq.sqrt()))
}

// Each clipping plane adds at most one vertex to the convex polygon. The triangle
// is clipped against at most six world-bound planes and four column planes.
#[derive(Clone, Copy)]
struct ClipPoly {
    vertices: [Point; 13],
    len: usize,
}

impl ClipPoly {
    fn triangle(triangle: [Point; 3]) -> Self {
        let mut poly = Self { vertices: [[0.0; 3]; 13], len: 3 };
        poly.vertices[..3].copy_from_slice(&triangle);
        poly
    }

    fn points(&self) -> &[Point] {
        &self.vertices[..self.len]
    }

    fn push(&mut self, point: Point) {
        self.vertices[self.len] = point;
        self.len += 1;
    }

    fn clip(&self, axis: usize, plane: f64, keep_above: bool) -> Self {
        let mut clipped = Self { vertices: [[0.0; 3]; 13], len: 0 };
        let Some(mut prev) = self.points().last().copied() else { return clipped };
        for &next in self.points() {
            if (prev[axis] < plane && next[axis] > plane) || (prev[axis] > plane && next[axis] < plane) {
                let t = (plane - prev[axis]) / (next[axis] - prev[axis]);
                let mut p = std::array::from_fn(|i| prev[i] + t * (next[i] - prev[i]));
                p[axis] = plane;
                clipped.push(p);
            }
            if (keep_above && next[axis] >= plane) || (!keep_above && next[axis] <= plane) {
                clipped.push(next);
            }
            prev = next;
        }
        clipped
    }

    fn range(&self, axis: usize) -> (f64, f64) {
        self.points().iter().map(|p| p[axis]).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
    }

    fn projected_area(&self) -> f64 {
        let origin = self.vertices[0];
        self.points()[1..].windows(2).map(|edge| {
            (edge[0][0] - origin[0]) * (edge[1][2] - origin[2]) - (edge[0][2] - origin[2]) * (edge[1][0] - origin[0])
        }).sum::<f64>().abs() * 0.5
    }
}

fn touched_columns(poly: &ClipPoly, axis: usize, dim: u32) -> std::ops::RangeInclusive<u32> {
    let (lo, hi) = poly.range(axis);
    let min = (lo.floor() as u32).min(dim);
    let max = (if lo == hi { hi.floor() } else { hi.ceil() - 1.0 }) as u32;
    min..=max.min(dim - 1)
}

impl SolidHeightfield {
    fn write_polygon(&mut self, poly: ClipPoly, wall: bool, walkable: bool, mut fragment: impl FnMut(usize, u32, u32)) {
        let [nx, ny, nz] = self.dims;
        let (wall_x_min, wall_x_max) = poly.range(0);
        let (wall_z_min, wall_z_max) = poly.range(2);
        let wall_axis = if wall_x_max - wall_x_min >= wall_z_max - wall_z_min { 0 } else { 2 };
        for z in touched_columns(&poly, 2, nz) {
            let row = poly.clip(2, f64::from(z), true).clip(2, f64::from(z + 1), false);
            if row.len == 0 {
                continue;
            }
            for x in touched_columns(&row, 0, nx) {
                let cell = row.clip(0, f64::from(x), true).clip(0, f64::from(x + 1), false);
                if cell.len == 0 {
                    continue;
                }
                if wall {
                    let (lo, hi) = cell.range(wall_axis);
                    if lo == hi { continue; }
                } else if cell.projected_area() <= 1e-10 {
                    continue;
                }
                let (lo, hi) = cell.range(1);
                let min = ((lo + 1e-5).floor() as u32).min(ny);
                let max = ((hi - 1e-5).ceil() as u32).clamp(min, ny);
                let column = (z * nx + x) as usize;
                merge_span(&mut self.columns[column], SolidSpan { min, max, walkable });
                fragment(column, min, max);
            }
        }
    }
}

fn merge_span(column: &mut Vec<SolidSpan>, mut span: SolidSpan) {
    let first = column.partition_point(|s| s.max < span.min);
    let mut end = first;
    while end < column.len() && column[end].min <= span.max {
        let existing = column[end];
        span.min = span.min.min(existing.min);
        span.walkable = match span.max.cmp(&existing.max) {
            std::cmp::Ordering::Less => existing.walkable,
            std::cmp::Ordering::Equal => span.walkable || existing.walkable,
            std::cmp::Ordering::Greater => span.walkable,
        };
        span.max = span.max.max(existing.max);
        end += 1;
    }
    if first == end {
        column.insert(first, span);
    } else {
        column[first] = span;
        column.drain(first + 1..end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_each_axis_above_2048_before_building_a_field() {
        let mut settings = NavBakeSettings3D { cell_size: 0.25, cell_height: 0.25, ..Default::default() };
        let floor = [[[0.0; 3], [0.0, 0.0, 0.5], [0.5, 0.0, 0.0]]];
        for axis in 0..3 {
            let mut max = [0.5; 3];
            max[axis] = 512.25;
            settings.world_bounds_override = Some(([0.0; 3], max));
            assert!(matches!(rasterize(&floor, settings), Err(NavBakeError::VoxelGridAxisExceeded { requested, max_axis: 2048, .. }) if requested[axis] == 2049));
            max[axis] = 512.0;
            settings.world_bounds_override = Some(([0.0; 3], max));
            assert_eq!(rasterize(&floor, settings).unwrap().unwrap().dims[axis], 2048);
        }
    }

    #[test]
    fn clips_source_triangles_against_override_before_axis_validation() {
        let tri = [[[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0]]];
        let settings = NavBakeSettings3D { world_bounds_override: Some(([-500.0; 3], [0.25; 3])), ..Default::default() };
        assert!(rasterize(&tri, settings).unwrap().is_none());
    }

    #[test]
    fn accepts_45_degrees_and_rejects_45_01_degrees() {
        for (rise, expected) in [(1.0, true), (45.01_f32.to_radians().tan(), false)] {
            let triangle = [[[0.0; 3], [0.0, 0.0, 1.0], [1.0, rise, 0.0]]];
            let field = rasterize(&triangle, NavBakeSettings3D::default()).unwrap().unwrap();
            assert!(field.columns.iter().flatten().any(|_| true));
            assert!(field.columns.iter().flatten().all(|span| span.walkable == expected));
        }
    }
}
