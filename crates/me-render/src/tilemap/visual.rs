//! Shared visual envelopes for the draw cache and the Scene brush.

use glam::DVec2;
use me_base::Vec3;
use me_ecs::tilemap::{CellCoord, GridGeometry2D, GridLayout2D};

/// Local XY min and max. Use the original, unrotated slice dimensions, or
/// `None` for a ground-sized placeholder. Grid sizes and corners are in world units locally.
pub fn tile_visual_local_bounds(grid: GridGeometry2D, cell: CellCoord, source_size: Option<[u32; 2]>) -> Option<[[f64; 2]; 2]> {
    let [width, ground_height] = grid.cell_size().map(f64::from);
    if grid.layout() == GridLayout2D::Rectangular {
        cell.split()?;
        let [x, y] = [f64::from(cell.x), f64::from(cell.y)];
        return Some([[x * width, y * ground_height], [(x + 1.0) * width, (y + 1.0) * ground_height]]);
    }
    let [x, y] = grid.cell_local_center_f64(cell)?.to_array();
    let bottom = y - ground_height * 0.5;
    Some([[x - width * 0.5, bottom], [x + width * 0.5, bottom + quad_height(grid, source_size)]])
}

/// BL, BR, TR, TL in world coordinates, with a flag for an above-ground extension.
pub fn tile_visual_world_corners(grid: GridGeometry2D, cell: CellCoord, source_size: Option<[u32; 2]>) -> Option<([Vec3; 4], bool)> {
    if grid.layout() == GridLayout2D::Rectangular { return Some((grid.cell_world_corners(cell)?, false)); }
    let local = tile_visual_local_bounds(grid, cell, source_size)?;
    let world = visual_bounds_world_corners(grid, local)?;
    let [a, b, c, d] = world.map(|point| point.as_dvec3().truncate());
    let first = (b - a).perp_dot(c - a);
    let second = (c - a).perp_dot(d - a);
    (first != 0.0 && second != 0.0 && first.signum() == second.signum())
        .then_some((world, quad_height(grid, source_size) > f64::from(grid.cell_size()[1])))
}

pub(super) fn visual_bounds_world_corners(grid: GridGeometry2D, [[left, bottom], [right, top]]: [[f64; 2]; 2]) -> Option<[Vec3; 4]> {
    let point = |xy: [f64; 2]| {
        let point = grid.local_to_world_f64(DVec2::from_array(xy))?.as_vec3();
        point.is_finite().then_some(point)
    };
    Some([point([left, bottom])?, point([right, bottom])?, point([right, top])?, point([left, top])?])
}

fn quad_height(grid: GridGeometry2D, source_size: Option<[u32; 2]>) -> f64 {
    let [width, height] = grid.cell_size().map(f64::from);
    source_size.filter(|&[w, h]| w != 0 && h != 0).map_or(height, |[w, h]| height.max(width * f64::from(h) / f64::from(w)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Mat4;
    use me_ecs::tilemap::Grid2D;

    #[test]
    fn tilemap_hex_visual_bounds_keep_negative_odd_offsets_and_ground_picking() {
        for (layout, cell, ground) in [
            (GridLayout2D::HexagonalPointyTop, CellCoord::new(0, -1), [[0.0, -2.5], [2.0, -0.5]]),
            (GridLayout2D::HexagonalFlatTop, CellCoord::new(-1, 0), [[-2.5, 0.0], [-0.5, 2.0]]),
        ] {
            let grid = Grid2D { layout, cell_size: [2.0, 2.0] }.geometry(Mat4::IDENTITY).unwrap();
            assert_eq!(tile_visual_local_bounds(grid, cell, None), Some(ground));
            let (corners, tall) = tile_visual_world_corners(grid, cell, Some([2, 6])).unwrap();
            assert!(tall);
            assert_eq!(corners[0].truncate().as_dvec2().to_array(), ground[0]);
            assert_eq!(corners[3] - corners[0], Vec3::Y * 6.0);
            let facade = (corners[2] + corners[3]) * 0.5 - Vec3::Y * 0.5;
            assert_ne!(grid.ray_to_cell(facade + Vec3::Z, -Vec3::Z), Some(cell));
        }
    }
}
