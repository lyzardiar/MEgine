use super::{CELL_MAX, CELL_MIN, CellCoord, NEIGHBOR_OFFSETS, TileChunk, hexagonal, isometric};
use crate::{LocalTransform, ParentEntity, WorldTransform};
use bevy_ecs::prelude::{Component, Entity, World};
use glam::{DVec2, DVec3};
use me_base::{Mat4, Vec3};
use std::fmt;

pub const MIN_GRID_CELL_SIZE: f32 = 1.0e-4;
const FACE_NEIGHBOR_OFFSETS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GridLayout2D {
    #[default]
    Rectangular,
    Isometric,
    HexagonalPointyTop,
    HexagonalFlatTop,
}

impl GridLayout2D {
    pub const fn preset_cell_size(self) -> [f32; 2] {
        match self {
            Self::Rectangular => [1.0, 1.0],
            Self::Isometric => [1.0, 0.5],
            Self::HexagonalPointyTop => [1.0, 1.1547005],
            Self::HexagonalFlatTop => [1.1547005, 1.0],
        }
    }

    pub const fn is_hexagonal(self) -> bool {
        matches!(self, Self::HexagonalPointyTop | Self::HexagonalFlatTop)
    }

    /// Eight neighbors for rectangular and isometric cells. Six face neighbors for hexagons.
    pub fn neighbors(self, cell: CellCoord) -> impl Iterator<Item = CellCoord> {
        let mut offsets = NEIGHBOR_OFFSETS;
        let count = if self.is_hexagonal() {
            offsets[..6].copy_from_slice(&hexagonal::neighbor_offsets(self, cell));
            6
        } else {
            8
        };
        offsets.into_iter().take(count).filter_map(move |offset| cell.offset(offset))
    }

    /// Face neighbors in S/E/N/W, E/NE/NW/W/SW/SE, or N/NE/SE/S/SW/NW order, respectively.
    /// Invalid cells and neighbors outside the supported coordinate domain are omitted.
    pub fn face_neighbors(self, cell: CellCoord) -> impl Iterator<Item = CellCoord> {
        let (offsets, count) = if self.is_hexagonal() {
            (hexagonal::neighbor_offsets(self, cell), 6)
        } else {
            let [s, e, n, w] = FACE_NEIGHBOR_OFFSETS;
            ([s, e, n, w, [0; 2], [0; 2]], 4)
        };
        offsets.into_iter().take(count).filter_map(move |offset| cell.offset(offset))
    }

    /// Rear-to-front key shared by rendering and brush previews for non-rectangular cells.
    pub fn painter_key(self, cell: CellCoord) -> Option<(i64, i32)> {
        cell.is_valid().then_some(())?;
        let (x, y) = (i64::from(cell.x), i64::from(cell.y));
        let depth = match self {
            Self::Rectangular => return None,
            Self::Isometric => -(x + y),
            Self::HexagonalPointyTop => -y,
            Self::HexagonalFlatTop => -(2 * y + x.rem_euclid(2)),
        };
        Some((depth, cell.x))
    }

    /// Integer CCW vertices in the topology's shared corner lattice.
    pub fn cell_lattice_polygon(self, cell: CellCoord) -> Option<CellPolygon2D<LatticeVertex>> {
        cell.is_valid().then_some(())?;
        if self.is_hexagonal() {
            return Some(hexagonal::lattice_polygon(self, cell));
        }
        let (x, y) = (i64::from(cell.x), i64::from(cell.y));
        Some(CellPolygon2D::quad([LatticeVertex(x, y), LatticeVertex(x + 1, y), LatticeVertex(x + 1, y + 1), LatticeVertex(x, y + 1)]))
    }

    pub fn interpolate_stroke(self, from: CellCoord, to: CellCoord, visit: impl FnMut(CellCoord)) {
        super::interpolate_stroke(self, from, to, visit);
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct LatticeVertex(pub i64, pub i64);

/// A directed polygon half-edge. Its undirected key identifies a shared edge.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LatticeEdge2D {
    pub from: LatticeVertex,
    pub to: LatticeVertex,
}

impl LatticeEdge2D {
    pub fn key(self) -> [LatticeVertex; 2] {
        [self.from.min(self.to), self.from.max(self.to)]
    }
}

/// A stack-allocated cell polygon with four or six vertices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellPolygon2D<T> {
    vertices: [T; 6],
    len: usize,
}

impl<T> CellPolygon2D<T> {
    pub fn as_slice(&self) -> &[T] {
        &self.vertices[..self.len]
    }
}

impl<T: Copy> CellPolygon2D<T> {
    fn quad([a, b, c, d]: [T; 4]) -> Self {
        Self { vertices: [a, b, c, d, a, a], len: 4 }
    }

    pub(super) fn hexagon(vertices: [T; 6]) -> Self {
        Self { vertices, len: 6 }
    }

    fn try_map<U: Copy>(self, mut convert: impl FnMut(T) -> Option<U>) -> Option<CellPolygon2D<U>> {
        let mut vertices = [convert(self.vertices[0])?; 6];
        for (target, &source) in vertices[1..self.len].iter_mut().zip(&self.as_slice()[1..]) {
            *target = convert(source)?;
        }
        Some(CellPolygon2D { vertices, len: self.len })
    }
}

impl CellPolygon2D<LatticeVertex> {
    pub fn edges(&self) -> impl ExactSizeIterator<Item = LatticeEdge2D> + '_ {
        (0..self.len).map(|index| LatticeEdge2D { from: self.vertices[index], to: self.vertices[(index + 1) % self.len] })
    }
}

#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub struct Grid2D {
    pub layout: GridLayout2D,
    pub cell_size: [f32; 2],
}

impl Default for Grid2D {
    fn default() -> Self {
        Self::preset(GridLayout2D::Rectangular)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GridError2D {
    MissingParentGrid,
    NonIdentityLayerTransform,
    InvalidCellSize,
    NonFiniteMatrix,
    NonAffineMatrix,
    TiltedPlane,
    DegenerateMatrix,
    ShearedMatrix,
}

impl fmt::Display for GridError2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MissingParentGrid => "tilemap requires a direct Grid2D parent with a world transform",
            Self::NonIdentityLayerTransform => "tilemap local transform must be identity",
            Self::InvalidCellSize => "grid cell size must be finite and positive, above 1e-4 on both axes",
            Self::NonFiniteMatrix => "grid transform contains a non-finite component",
            Self::NonAffineMatrix => "grid transform must be affine",
            Self::TiltedPlane => "grid plane must be parallel to world XY",
            Self::DegenerateMatrix => "grid transform must be invertible",
            Self::ShearedMatrix => "grid transform contains shear",
        })
    }
}

impl std::error::Error for GridError2D {}

/// Resolve the direct Grid parent of a Tilemap layer for picking and geometry.
/// Call after transform propagation. An absent local transform is identity.
pub fn layer_grid_geometry(world: &World, layer: Entity) -> Result<GridGeometry2D, GridError2D> {
    let parent = world.get::<ParentEntity>(layer).ok_or(GridError2D::MissingParentGrid)?.0;
    let grid = world.get::<Grid2D>(parent).ok_or(GridError2D::MissingParentGrid)?;
    let grid_world = world.get::<WorldTransform>(parent).ok_or(GridError2D::MissingParentGrid)?;
    if let Some(local) = world.get::<LocalTransform>(layer)
        && (local.translation != [0.0; 3] || local.scale != [1.0; 3] || !matches!(local.rotation, [0.0, 0.0, 0.0, 1.0 | -1.0]))
    {
        return Err(GridError2D::NonIdentityLayerTransform);
    }
    grid.geometry(grid_world.to_mat4())
}

impl Grid2D {
    pub const fn preset(layout: GridLayout2D) -> Self {
        Self { layout, cell_size: layout.preset_cell_size() }
    }

    pub fn validate(&self) -> Result<(), GridError2D> {
        if self.cell_size.into_iter().all(|size| size.is_finite() && size > MIN_GRID_CELL_SIZE) {
            Ok(())
        } else {
            Err(GridError2D::InvalidCellSize)
        }
    }

    /// Local lower and upper boundaries of an inclusive cell rectangle.
    pub fn local_cell_bounds(&self, min: CellCoord, max: CellCoord) -> Option<[[f64; 2]; 2]> {
        self.validate().ok()?;
        let rect = cell_bounds(DVec2::from_array(self.cell_size.map(f64::from)), min, max)?;
        let bounds = match self.layout {
            GridLayout2D::Rectangular => rect,
            GridLayout2D::Isometric => aabb(isometric::corners(min, max, self.cell_size)),
            layout => {
                let mut low = self.center(min)?;
                let mut high = self.center(max)?;
                // Both parities occur if the staggered axis spans more than one cell.
                if layout == GridLayout2D::HexagonalPointyTop && min.y != max.y {
                    low.x = f64::from(min.x) * f64::from(self.cell_size[0]);
                    high.x = (f64::from(max.x) + 0.5) * f64::from(self.cell_size[0]);
                } else if layout == GridLayout2D::HexagonalFlatTop && min.x != max.x {
                    low.y = f64::from(min.y) * f64::from(self.cell_size[1]);
                    high.y = (f64::from(max.y) + 0.5) * f64::from(self.cell_size[1]);
                }
                [low - self.size_f64() * 0.5, high + self.size_f64() * 0.5]
            }
        };
        Some(bounds.map(|point| point.to_array()))
    }

    pub fn cell_local_center(&self, cell: CellCoord) -> Option<[f32; 2]> {
        let point = self.cell_local_center_f64(cell)?.as_vec2();
        point.is_finite().then_some(point.to_array())
    }

    pub fn cell_local_center_f64(&self, cell: CellCoord) -> Option<DVec2> {
        self.validate().ok()?;
        self.center(cell)
    }

    /// Counterclockwise ground polygon in local XY.
    pub fn cell_local_polygon(&self, cell: CellCoord) -> Option<CellPolygon2D<[f32; 2]>> {
        self.validate().ok()?;
        self.polygon_keys(cell)?.try_map(|key| {
            let point = self.corner(key).as_vec2();
            point.is_finite().then_some(point.to_array())
        })
    }

    pub fn lattice_vertex_local(&self, key: LatticeVertex) -> Option<[f32; 2]> {
        let point = self.lattice_vertex_local_f64(key)?.as_vec2();
        point.is_finite().then_some(point.to_array())
    }

    pub fn lattice_vertex_local_f64(&self, key: LatticeVertex) -> Option<DVec2> {
        self.validate().ok()?;
        Some(self.corner(key))
    }

    /// Local ground bounds from occupied slots only, including partial chunks.
    pub fn chunk_local_aabb(&self, coord: [i32; 2], chunk: &TileChunk) -> Option<[[f64; 2]; 2]> {
        self.validate().ok()?;
        let mut centers = chunk.cells().map(|(index, _)| self.center(CellCoord::from_chunk_index(coord, index)?));
        let first = centers.next()??;
        let (mut min, mut max) = (first, first);
        for center in centers {
            let center = center?;
            min = min.min(center);
            max = max.max(center);
        }
        let half_size = self.size_f64() * 0.5;
        Some([(min - half_size).to_array(), (max + half_size).to_array()])
    }

    fn size_f64(&self) -> DVec2 {
        DVec2::from_array(self.cell_size.map(f64::from))
    }

    fn center(&self, cell: CellCoord) -> Option<DVec2> {
        cell.is_valid().then_some(())?;
        let size = self.size_f64();
        match self.layout {
            GridLayout2D::Rectangular => {
                let [min, max] = cell_bounds(size, cell, cell)?;
                Some((min + max) * 0.5)
            }
            GridLayout2D::Isometric => Some(isometric::center(cell, size)),
            layout => Some(hexagonal::corner_local(layout, hexagonal::center_key(layout, cell), size)),
        }
    }

    fn corner(&self, key: LatticeVertex) -> DVec2 {
        let size = self.size_f64();
        match self.layout {
            GridLayout2D::Rectangular => size * DVec2::new(key.0 as f64, key.1 as f64),
            GridLayout2D::Isometric => isometric::corner_local(key, size),
            layout => hexagonal::corner_local(layout, key, size),
        }
    }

    fn polygon_keys(&self, cell: CellCoord) -> Option<CellPolygon2D<LatticeVertex>> {
        let mut polygon = self.layout.cell_lattice_polygon(cell)?;
        // The ground polygon starts at V0 from the topology geometry convention.
        match self.layout {
            GridLayout2D::HexagonalPointyTop => polygon.vertices.rotate_left(3),
            GridLayout2D::HexagonalFlatTop => polygon.vertices.rotate_left(2),
            _ => {}
        }
        Some(polygon)
    }

    /// Validate the Grid entity's already propagated world matrix.
    pub fn geometry(&self, world: Mat4) -> Result<GridGeometry2D, GridError2D> {
        self.validate()?;
        if !world.is_finite() {
            return Err(GridError2D::NonFiniteMatrix);
        }
        let [x, y, z, origin] = world.to_cols_array_2d();
        if x[3] != 0.0 || y[3] != 0.0 || z[3] != 0.0 || origin[3] != 1.0 {
            return Err(GridError2D::NonAffineMatrix);
        }
        if x[2] != 0.0 || y[2] != 0.0 || z[0] != 0.0 || z[1] != 0.0 {
            return Err(GridError2D::TiltedPlane);
        }
        let x_axis = DVec2::new(x[0].into(), x[1].into());
        let y_axis = DVec2::new(y[0].into(), y[1].into());
        let determinant = x_axis.perp_dot(y_axis);
        if determinant == 0.0 || z[2] == 0.0 {
            return Err(GridError2D::DegenerateMatrix);
        }
        // Allow floating-point noise from composing otherwise orthogonal f32 transforms.
        if x_axis.dot(y_axis).abs() > 8.0 * f64::from(f32::EPSILON) * x_axis.length() * y_axis.length() {
            return Err(GridError2D::ShearedMatrix);
        }
        Ok(GridGeometry2D {
            layout: self.layout,
            cell_size: DVec2::from_array(self.cell_size.map(f64::from)),
            origin: DVec3::new(origin[0].into(), origin[1].into(), origin[2].into()),
            x_axis,
            y_axis,
            determinant,
        })
    }
}

/// Validated, transient geometry shared by picking, overlays, and rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridGeometry2D {
    layout: GridLayout2D,
    cell_size: DVec2,
    origin: DVec3,
    x_axis: DVec2,
    y_axis: DVec2,
    determinant: f64,
}

impl GridGeometry2D {
    pub fn layout(&self) -> GridLayout2D { self.layout }

    pub fn cell_size(&self) -> [f32; 2] { self.cell_size.as_vec2().to_array() }

    pub fn world_z(&self) -> f32 {
        self.origin.z as f32
    }

    /// Project a finite world point onto the XY grid. Upper boundaries are exclusive.
    pub fn world_to_cell(&self, point: Vec3) -> Option<CellCoord> {
        self.world_to_cell_f64(point.as_dvec3())
    }

    pub fn world_to_cell_f64(&self, point: DVec3) -> Option<CellCoord> {
        point.is_finite().then_some(())?;
        self.cell_at_world_xy(point.truncate())
    }

    /// Intersect a forward ray with the grid plane, then apply the same half-open cell rule.
    pub fn ray_to_cell(&self, origin: Vec3, direction: Vec3) -> Option<CellCoord> {
        self.ray_to_cell_f64(origin.as_dvec3(), direction.as_dvec3())
    }

    pub fn ray_to_cell_f64(&self, origin: DVec3, direction: DVec3) -> Option<CellCoord> {
        if !origin.is_finite() || !direction.is_finite() || direction.z == 0.0 {
            return None;
        }
        let distance = (self.origin.z - origin.z) / direction.z;
        if distance < 0.0 || !distance.is_finite() {
            return None;
        }
        self.cell_at_world_xy((origin + direction * distance).truncate())
    }

    pub fn cell_world_center(&self, cell: CellCoord) -> Option<Vec3> {
        self.transform_point(self.local_center(cell)?)
    }

    pub fn cell_local_center(&self, cell: CellCoord) -> Option<[f32; 2]> {
        let point = self.local_center(cell)?.as_vec2();
        point.is_finite().then_some(point.to_array())
    }

    /// Four counter-clockwise vertices in Grid space, starting at the bottom of an isometric cell.
    pub fn cell_local_polygon(&self, cell: CellCoord) -> Option<[[f32; 2]; 4]> {
        let corners = self.local_region_corners(cell, cell)?.map(|point| point.as_vec2());
        corners.iter().all(|point| point.is_finite()).then(|| corners.map(|point| point.to_array()))
    }

    /// Occupied ground-cell bounds in Grid space. An empty iterator has no bounds.
    pub fn chunk_local_aabb(&self, occupied: impl IntoIterator<Item = CellCoord>) -> Option<[[f64; 2]; 2]> {
        let mut bounds: Option<[DVec2; 2]> = None;
        for cell in occupied {
            let [min, max] = self.cell_visual_local_bounds(cell, None)?.map(DVec2::from_array);
            bounds = Some(bounds.map_or([min, max], |[lo, hi]| [lo.min(min), hi.max(max)]));
        }
        bounds.map(|bounds| bounds.map(|point| point.to_array()))
    }

    /// Axis-aligned visual bounds in Grid space, with height extending from the ground bottom.
    pub fn cell_visual_local_bounds(&self, cell: CellCoord, height: Option<f64>) -> Option<[[f64; 2]; 2]> {
        let [min, max] = match self.layout {
            GridLayout2D::Rectangular => cell_bounds(self.cell_size, cell, cell)?,
            _ => {
                let center = self.local_center(cell)?;
                let half = self.cell_size * 0.5;
                let min = center - half;
                let max = DVec2::new(center.x + half.x, min.y + height.unwrap_or(self.cell_size.y).max(self.cell_size.y));
                [min, max]
            }
        };
        Some([min.to_array(), max.to_array()])
    }

    pub fn cell_world_corners(&self, cell: CellCoord) -> Option<[Vec3; 4]> {
        self.world_rect_corners(cell, cell)
    }

    /// Corners of the inclusive region in lattice order, even when mirrored.
    pub fn world_rect_corners(&self, min: CellCoord, max: CellCoord) -> Option<[Vec3; 4]> {
        self.world_corners(self.local_region_corners(min, max)?)
    }

    pub fn world_local_aabb_corners(&self, bounds: [[f64; 2]; 2]) -> Option<[Vec3; 4]> {
        self.world_corners(rect_corners(bounds.map(DVec2::from_array)))
    }

    fn grid(&self) -> Grid2D {
        Grid2D { layout: self.layout, cell_size: self.cell_size() }
    }

    fn local_center(&self, cell: CellCoord) -> Option<DVec2> {
        self.grid().center(cell)
    }

    pub fn cell_local_center_f64(&self, cell: CellCoord) -> Option<DVec2> {
        self.local_center(cell)
    }

    pub fn lattice_vertex_world(&self, key: LatticeVertex) -> Option<Vec3> {
        self.transform_point(self.grid().corner(key))
    }

    /// Counterclockwise in world XY, also for mirroring grids.
    pub fn cell_world_polygon(&self, cell: CellCoord) -> Option<CellPolygon2D<Vec3>> {
        let mut keys = self.grid().polygon_keys(cell)?;
        if self.determinant < 0.0 {
            keys.vertices[1..keys.len].reverse();
        }
        let polygon = keys.try_map(|key| self.lattice_vertex_world(key))?;
        let [first, rest @ ..] = polygon.as_slice() else { return None; };
        let first = first.as_dvec3().truncate();
        rest.windows(2).all(|pair| {
            let a = pair[0].as_dvec3().truncate() - first;
            let b = pair[1].as_dvec3().truncate() - first;
            a.perp_dot(b) > 0.0
        }).then_some(polygon)
    }

    fn local_region_corners(&self, min: CellCoord, max: CellCoord) -> Option<[DVec2; 4]> {
        let bounds = cell_bounds(self.cell_size, min, max)?;
        Some(match self.layout {
            GridLayout2D::Rectangular => rect_corners(bounds),
            GridLayout2D::Isometric => isometric::corners(min, max, self.cell_size()),
            _ => return None,
        })
    }

    fn world_corners(&self, local: [DVec2; 4]) -> Option<[Vec3; 4]> {
        let [a, b, c, d] = local;
        let corners = [
            self.transform_point(a)?, self.transform_point(b)?, self.transform_point(c)?, self.transform_point(d)?,
        ];
        let [a, b, c, d] = corners.map(|point| point.as_dvec3().truncate());
        // Check both triangles after conversion so consumers can skip the affected chunk.
        let first = (b - a).perp_dot(c - a);
        let second = (c - a).perp_dot(d - a);
        (first * self.determinant > 0.0 && second * self.determinant > 0.0).then_some(corners)
    }

    fn transform_point(&self, local: DVec2) -> Option<Vec3> {
        let point = self.local_to_world_f64(local)?.as_vec3();
        point.is_finite().then_some(point)
    }

    pub fn local_to_world_f64(&self, local: DVec2) -> Option<DVec3> {
        let xy = self.origin.truncate() + self.x_axis * local.x + self.y_axis * local.y;
        let point = xy.extend(self.origin.z);
        point.is_finite().then_some(point)
    }

    fn cell_at_world_xy(&self, world: DVec2) -> Option<CellCoord> {
        let delta = world - self.origin.truncate();
        let local = DVec2::new(delta.perp_dot(self.y_axis), self.x_axis.perp_dot(delta)) / self.determinant;
        if self.layout == GridLayout2D::Isometric { return isometric::cell_at(local, self.cell_size); }
        if self.layout.is_hexagonal() { return hexagonal::cell_at(self.layout, local / self.cell_size); }
        let index = (local / self.cell_size).floor();
        let range = f64::from(CELL_MIN)..=f64::from(CELL_MAX);
        if !range.contains(&index.x) || !range.contains(&index.y) {
            return None;
        }
        Some(CellCoord::new(index.x as i32, index.y as i32))
    }
}

fn rect_corners([min, max]: [DVec2; 2]) -> [DVec2; 4] {
    [min, DVec2::new(max.x, min.y), max, DVec2::new(min.x, max.y)]
}

fn aabb([a, b, c, d]: [DVec2; 4]) -> [DVec2; 2] {
    [a.min(b).min(c).min(d), a.max(b).max(c).max(d)]
}

fn cell_bounds(size: DVec2, min: CellCoord, max: CellCoord) -> Option<[DVec2; 2]> {
    if !min.is_valid() || !max.is_valid() || min.x > max.x || min.y > max.y {
        return None;
    }
    let lower = DVec2::new(min.x.into(), min.y.into()) * size;
    let upper = DVec2::new((max.x + 1).into(), (max.y + 1).into()) * size;
    Some([lower, upper])
}
