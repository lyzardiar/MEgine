use super::{CELL_MAX, CELL_MIN, CellCoord};
use crate::{LocalTransform, ParentEntity, WorldTransform};
use bevy_ecs::prelude::{Component, Entity, World};
use glam::{DVec2, DVec3};
use me_base::{Mat4, Vec3};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GridLayout2D {
    #[default]
    Rectangular,
}

#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub struct Grid2D {
    pub layout: GridLayout2D,
    pub cell_size: [f32; 2],
}

impl Default for Grid2D {
    fn default() -> Self {
        Self { layout: GridLayout2D::Rectangular, cell_size: [1.0; 2] }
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
            Self::InvalidCellSize => "grid cell size must be finite and positive on both axes",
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
    pub fn validate(&self) -> Result<(), GridError2D> {
        if self.cell_size.into_iter().all(|size| size.is_finite() && size > 0.0) {
            Ok(())
        } else {
            Err(GridError2D::InvalidCellSize)
        }
    }

    /// Local lower and upper boundaries of an inclusive cell rectangle.
    pub fn local_cell_bounds(&self, min: CellCoord, max: CellCoord) -> Option<[[f64; 2]; 2]> {
        self.validate().ok()?;
        cell_bounds(DVec2::from_array(self.cell_size.map(f64::from)), min, max)
            .map(|bounds| bounds.map(|point| point.to_array()))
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
    cell_size: DVec2,
    origin: DVec3,
    x_axis: DVec2,
    y_axis: DVec2,
    determinant: f64,
}

impl GridGeometry2D {
    pub fn world_z(&self) -> f32 {
        self.origin.z as f32
    }

    /// Project a finite world point onto the XY grid. Upper boundaries are exclusive.
    pub fn world_to_cell(&self, point: Vec3) -> Option<CellCoord> {
        point.is_finite().then_some(())?;
        self.cell_at_world_xy(point.as_dvec3().truncate())
    }

    /// Intersect a forward ray with the grid plane, then apply the same half-open cell rule.
    pub fn ray_to_cell(&self, origin: Vec3, direction: Vec3) -> Option<CellCoord> {
        if !origin.is_finite() || !direction.is_finite() || direction.z == 0.0 {
            return None;
        }
        let origin = origin.as_dvec3();
        let direction = direction.as_dvec3();
        let distance = (self.origin.z - origin.z) / direction.z;
        if distance < 0.0 {
            return None;
        }
        self.cell_at_world_xy((origin + direction * distance).truncate())
    }

    pub fn cell_world_center(&self, cell: CellCoord) -> Option<Vec3> {
        let [min, max] = cell_bounds(self.cell_size, cell, cell)?;
        self.transform_point((min + max) * 0.5)
    }

    pub fn cell_world_corners(&self, cell: CellCoord) -> Option<[Vec3; 4]> {
        self.world_rect_corners(cell, cell)
    }

    /// Lower-left, lower-right, upper-right, upper-left in local order, even when mirrored.
    /// Returns None if the rectangle is unrepresentable or collapses at f32 draw precision.
    pub fn world_rect_corners(&self, min: CellCoord, max: CellCoord) -> Option<[Vec3; 4]> {
        let [min, max] = cell_bounds(self.cell_size, min, max)?;
        let corners = [
            self.transform_point(min)?,
            self.transform_point(DVec2::new(max.x, min.y))?,
            self.transform_point(max)?,
            self.transform_point(DVec2::new(min.x, max.y))?,
        ];
        let [a, b, c, d] = corners.map(|point| point.as_dvec3().truncate());
        // Check both triangles after conversion so consumers can skip the affected chunk.
        let first = (b - a).perp_dot(c - a);
        let second = (c - a).perp_dot(d - a);
        (first * self.determinant > 0.0 && second * self.determinant > 0.0).then_some(corners)
    }

    fn transform_point(&self, local: DVec2) -> Option<Vec3> {
        let xy = self.origin.truncate() + self.x_axis * local.x + self.y_axis * local.y;
        let point = xy.extend(self.origin.z).as_vec3();
        point.is_finite().then_some(point)
    }

    fn cell_at_world_xy(&self, world: DVec2) -> Option<CellCoord> {
        let delta = world - self.origin.truncate();
        let local = DVec2::new(delta.perp_dot(self.y_axis), self.x_axis.perp_dot(delta)) / self.determinant;
        let index = (local / self.cell_size).floor();
        let range = f64::from(CELL_MIN)..=f64::from(CELL_MAX);
        if !range.contains(&index.x) || !range.contains(&index.y) {
            return None;
        }
        Some(CellCoord::new(index.x as i32, index.y as i32))
    }
}

fn cell_bounds(size: DVec2, min: CellCoord, max: CellCoord) -> Option<[DVec2; 2]> {
    if !min.is_valid() || !max.is_valid() || min.x > max.x || min.y > max.y {
        return None;
    }
    let lower = DVec2::new(min.x.into(), min.y.into()) * size;
    let upper = DVec2::new((max.x + 1).into(), (max.y + 1).into()) * size;
    Some([lower, upper])
}
