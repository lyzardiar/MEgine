//! Bounded, synchronous 2D Tilemap pathfinding over published collision data.

use me_ecs::World;
use me_script::{ScriptNavPathQuery2D, ScriptNavPathResult2D};

/// Find a path through painted cells on one Tilemap with face-adjacent movement.
/// Read after transform propagation and a physics synchronization.
pub fn find_path_2d(world: &World, query: ScriptNavPathQuery2D) -> ScriptNavPathResult2D {
    #[cfg(feature = "physics-2d")]
    { search::find(world, query).unwrap_or_else(Into::into) }
    #[cfg(not(feature = "physics-2d"))]
    { let _ = (world, query); ScriptNavPathResult2D::default() }
}

#[cfg(feature = "physics-2d")]
mod search {
    use super::*;
    use crate::tilemap_physics::{NavigationSolidLayer, navigation_solid_layers};
    use me_base::Vec2;
    use me_ecs::{ParentEntity, tilemap::{CellCoord, CubeCoord, GridGeometry2D, GridLayout2D, Tilemap, layer_grid_geometry}};
    use me_physics::{PhysicsWorld2D, QueryFilter2D, live_physics_transform_2d};
    use me_script::ScriptNavPathStatus2D::{self, *};
    use std::{cmp::Reverse, collections::BinaryHeap};

    const MAX_SIDE: i32 = 128;
    const MAX_WAYPOINTS: usize = 1_024;
    const MAX_OBSTACLE_WORK: usize = 131_072;

    struct Bounds {
        min: CellCoord,
        max: CellCoord,
        width: usize,
        height: usize,
    }

    impl Bounds {
        fn new(min: [i32; 2], max: [i32; 2]) -> Option<Self> {
            let (min, max) = (CellCoord::new(min[0], min[1]), CellCoord::new(max[0], max[1]));
            if !min.is_valid() || !max.is_valid() { return None; }
            let (width, height) = (max.x - min.x + 1, max.y - min.y + 1);
            if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) { return None; }
            Some(Self { min, max, width: width as usize, height: height as usize })
        }

        fn index(&self, cell: CellCoord) -> Option<usize> {
            (self.min.x <= cell.x && cell.x <= self.max.x && self.min.y <= cell.y && cell.y <= self.max.y)
                .then(|| (cell.y - self.min.y) as usize * self.width + (cell.x - self.min.x) as usize)
        }

        fn cell(&self, index: usize) -> CellCoord {
            CellCoord::new(self.min.x + (index % self.width) as i32, self.min.y + (index / self.width) as i32)
        }
    }

    struct Surface<'a> {
        world: &'a World,
        map: &'a Tilemap,
        geometry: GridGeometry2D,
        physics: Option<&'a PhysicsWorld2D>,
        solids: Vec<NavigationSolidLayer<'a>>,
        filter: QueryFilter2D,
        radius: f32,
        budget: usize,
    }

    impl Surface<'_> {
        fn cell_at(&self, point: Vec2) -> Option<CellCoord> { self.geometry.world_to_cell(point.extend(self.geometry.world_z())) }

        fn center(&self, cell: CellCoord) -> Option<Vec2> {
            self.map.tile_at(cell)?;
            let center = self.geometry.cell_world_center(cell)?.truncate();
            (self.cell_at(center) == Some(cell)).then_some(center)
        }

        fn blocked(&mut self, a: Vec2, b: Vec2) -> Result<bool, ScriptNavPathStatus2D> {
            self.budget = self.budget.checked_sub(1 + self.solids.len()).ok_or(BudgetExceeded)?;
            if self.solids.iter().any(|layer| layer.contains(a) || layer.contains(b)) { return Ok(true); }
            let Some(physics) = self.physics else { return Ok(false); };
            physics.static_segment_blocked(a, b, self.radius, self.filter, &mut self.budget, |entity| self.world.get_entity(entity).is_ok()).ok_or(BudgetExceeded)
        }

        fn endpoint(&self, point: Vec2, bounds: &Bounds, invalid: ScriptNavPathStatus2D) -> Result<(CellCoord, Vec2), ScriptNavPathStatus2D> {
            let cell = self.cell_at(point).filter(|cell| bounds.index(*cell).is_some()).ok_or(invalid)?;
            Ok((cell, self.center(cell).ok_or(invalid)?))
        }
    }

    pub(super) fn find(world: &World, query: ScriptNavPathQuery2D) -> Result<ScriptNavPathResult2D, ScriptNavPathStatus2D> {
        let bounds = Bounds::new(query.min_cell, query.max_cell).ok_or(InvalidOptions)?;
        if !query.radius.is_finite() || query.radius < 0.0 || !(1..=ScriptNavPathQuery2D::MAX_EXPANSIONS).contains(&query.max_expansions) { return Err(InvalidOptions); }
        let map = world.get::<Tilemap>(query.tilemap).filter(|map| map.enabled).ok_or(InvalidTilemap)?;
        if !live_physics_transform_2d(world, query.tilemap).1 { return Err(InvalidTilemap); }
        let parent = world.get::<ParentEntity>(query.tilemap).ok_or(InvalidTilemap)?.0;
        let geometry = layer_grid_geometry(world, query.tilemap).map_err(|_| InvalidTilemap)?;
        let filter = QueryFilter2D { layer_mask: query.obstacle_layer_mask, exclude_entity: query.exclude_entity, ..Default::default() };
        let mut budget = MAX_OBSTACLE_WORK;
        let (physics, solids) = if filter.layer_mask == 0 { (None, Vec::new()) } else {
            let physics = world.get_resource::<PhysicsWorld2D>().ok_or(Unavailable)?;
            let solids = navigation_solid_layers(world, parent, |entity, chunk| physics.has_static_tilemap_chunk(entity, chunk, filter), &mut budget).ok_or(BudgetExceeded)?;
            (Some(physics), solids)
        };
        let mut surface = Surface { world, map, geometry, physics, solids, filter, radius: query.radius, budget };
        let (start, goal) = (Vec2::from_array(query.start), Vec2::from_array(query.goal));
        let (start_cell, start_center) = surface.endpoint(start, &bounds, InvalidStart)?;
        let (goal_cell, goal_center) = surface.endpoint(goal, &bounds, InvalidGoal)?;
        if start_cell == goal_cell && !surface.blocked(start, goal)? {
            let mut waypoints = vec![query.start];
            push_unique(&mut waypoints, query.goal);
            return Ok(ScriptNavPathResult2D { status: Found, cells: vec![[start_cell.x, start_cell.y]], waypoints });
        }
        if surface.blocked(start, start_center)? { return Err(InvalidStart); }
        if surface.blocked(goal_center, goal)? { return Err(InvalidGoal); }
        let cells = path_cells(&mut surface, &bounds, start_cell, start_center, goal_cell, query.max_expansions)?;
        let mut waypoints = vec![start.to_array()];
        for &cell in &cells { push_unique(&mut waypoints, surface.center(cell).ok_or(Unreachable)?.to_array()); }
        push_unique(&mut waypoints, goal.to_array());
        if waypoints.len() > MAX_WAYPOINTS { return Err(BudgetExceeded); }
        Ok(ScriptNavPathResult2D { status: Found, cells: cells.into_iter().map(|cell| [cell.x, cell.y]).collect(), waypoints })
    }

    fn path_cells(surface: &mut Surface<'_>, bounds: &Bounds, start: CellCoord, start_center: Vec2, goal: CellCoord, max_expansions: u32) -> Result<Vec<CellCoord>, ScriptNavPathStatus2D> {
        let start_index = bounds.index(start).ok_or(InvalidStart)?;
        let goal_index = bounds.index(goal).ok_or(InvalidGoal)?;
        let mut costs = vec![u32::MAX; bounds.width * bounds.height];
        let mut parents = vec![usize::MAX; costs.len()];
        let mut open = BinaryHeap::new();
        let layout = surface.geometry.layout();
        let h = distance(layout, start, goal);
        open.push(Reverse((h, h, start_index, start_center.to_array().map(f32::to_bits))));
        costs[start_index] = 0;
        let mut expanded = 0;
        while let Some(Reverse((f, h, index, center))) = open.pop() {
            let g = f - h;
            if costs[index] != g { continue; }
            if index == goal_index { return path_from_parents(bounds, &parents, start_index, goal_index); }
            if expanded == max_expansions { return Err(BudgetExceeded); }
            expanded += 1;
            let center = Vec2::from_array(center.map(f32::from_bits));
            for cell in layout.face_neighbors(bounds.cell(index)) {
                let Some(next) = bounds.index(cell).filter(|&next| g + 1 < costs[next]) else { continue; };
                let Some(next_center) = surface.center(cell) else { continue; };
                if surface.blocked(center, next_center)? { continue; }
                let h = distance(layout, cell, goal);
                costs[next] = g + 1;
                parents[next] = index;
                open.push(Reverse((g + 1 + h, h, next, next_center.to_array().map(f32::to_bits))));
            }
        }
        Err(Unreachable)
    }

    fn distance(layout: GridLayout2D, a: CellCoord, b: CellCoord) -> u32 {
        CubeCoord::from_cell(layout, a).zip(CubeCoord::from_cell(layout, b))
            .map_or_else(|| a.x.abs_diff(b.x) + a.y.abs_diff(b.y), |(a, b)| a.distance(b))
    }

    fn path_from_parents(bounds: &Bounds, parents: &[usize], start: usize, goal: usize) -> Result<Vec<CellCoord>, ScriptNavPathStatus2D> {
        let mut path = vec![bounds.cell(goal)];
        let mut cursor = goal;
        while cursor != start {
            if path.len() == MAX_WAYPOINTS { return Err(BudgetExceeded); }
            cursor = parents[cursor];
            path.push(bounds.cell(cursor));
        }
        path.reverse();
        Ok(path)
    }

    fn push_unique(points: &mut Vec<[f32; 2]>, point: [f32; 2]) {
        if points.last() != Some(&point) { points.push(point); }
    }
}

#[cfg(all(test, feature = "physics-2d"))]
mod tests;
