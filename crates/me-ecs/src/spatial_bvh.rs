//! 3D Broad-phase BVH for open-world 3D culling, raycasts, and `me-agent` spatial ground snapping.

use bevy_ecs::entity::Entity;
use me_base::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb3 {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb3 {
    pub const EMPTY: Self = Self {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    #[inline]
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    #[inline]
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    #[inline]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    #[inline]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    #[inline]
    pub fn intersect_ray(&self, ray: &Ray3, max_t: f32) -> Option<f32> {
        let inv = Vec3::new(
            1.0 / ray.direction.x,
            1.0 / ray.direction.y,
            1.0 / ray.direction.z,
        );
        let t1 = (self.min - ray.origin) * inv;
        let t2 = (self.max - ray.origin) * inv;
        let tmin = t1.min(t2).max_element().max(0.0);
        let tmax = t1.max(t2).min_element().min(max_t);
        (tmax >= tmin).then_some(tmin)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ray3 {
    pub origin: Vec3,
    pub direction: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct RayHit3 {
    pub entity: Entity,
    pub distance: f32,
    pub point: Vec3,
}

#[derive(Clone, Copy)]
struct BvhNode {
    bounds: Aabb3,
    left_or_first: u32,
    count: u32, // >0 => leaf slice in `items`, 0 => internal node with children left & left+1
}

#[derive(Clone, Copy)]
pub struct BvhItem {
    pub entity: Entity,
    pub bounds: Aabb3,
}

/// Flat-array top-down BVH with zero pointer chasing and fast rebuild/query.
#[derive(Default)]
pub struct Bvh3D {
    nodes: Vec<BvhNode>,
    items: Vec<BvhItem>,
}

impl Bvh3D {
    pub fn rebuild(&mut self, items: Vec<BvhItem>) {
        self.nodes.clear();
        self.items = items;
        if self.items.is_empty() {
            return;
        }
        self.nodes.reserve(self.items.len() * 2);
        let root_bounds = self.compute_bounds(0, self.items.len());
        self.nodes.push(BvhNode {
            bounds: root_bounds,
            left_or_first: 0,
            count: self.items.len() as u32,
        });
        self.subdivide(0);
    }

    fn compute_bounds(&self, start: usize, count: usize) -> Aabb3 {
        let mut b = Aabb3::EMPTY;
        for item in &self.items[start..start + count] {
            b = b.union(&item.bounds);
        }
        b
    }

    fn subdivide(&mut self, node_idx: usize) {
        let node = self.nodes[node_idx];
        if node.count <= 4 {
            return;
        }
        let extent = node.bounds.max - node.bounds.min;
        let axis = if extent.y > extent.x && extent.y >= extent.z {
            1
        } else if extent.z > extent.x {
            2
        } else {
            0
        };
        let split_pos = node.bounds.center()[axis];
        let start = node.left_or_first as usize;
        let end = start + node.count as usize;

        let mut i = start;
        let mut j = end;
        while i < j {
            if self.items[i].bounds.center()[axis] < split_pos {
                i += 1;
            } else {
                j -= 1;
                self.items.swap(i, j);
            }
        }
        let left_count = i - start;
        if left_count == 0 || left_count == node.count as usize {
            return;
        }

        let left_idx = self.nodes.len() as u32;
        let right_count = node.count as usize - left_count;
        let left_bounds = self.compute_bounds(start, left_count);
        let right_bounds = self.compute_bounds(i, right_count);

        self.nodes.push(BvhNode {
            bounds: left_bounds,
            left_or_first: start as u32,
            count: left_count as u32,
        });
        self.nodes.push(BvhNode {
            bounds: right_bounds,
            left_or_first: i as u32,
            count: right_count as u32,
        });
        self.nodes[node_idx].left_or_first = left_idx;
        self.nodes[node_idx].count = 0;

        self.subdivide(left_idx as usize);
        self.subdivide((left_idx + 1) as usize);
    }

    pub fn raycast_first(&self, ray: Ray3, max_distance: f32) -> Option<RayHit3> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best_t = max_distance;
        let mut best_entity = None;
        let mut stack = [0usize; 64];
        let mut sp = 1usize;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp]];
            if node.bounds.intersect_ray(&ray, best_t).is_none() {
                continue;
            }
            if node.count > 0 {
                let start = node.left_or_first as usize;
                for item in &self.items[start..start + node.count as usize] {
                    if let Some(t) = item.bounds.intersect_ray(&ray, best_t) {
                        best_t = t;
                        best_entity = Some(item.entity);
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.left_or_first as usize;
                stack[sp + 1] = node.left_or_first as usize + 1;
                sp += 2;
            }
        }

        best_entity.map(|entity| RayHit3 {
            entity,
            distance: best_t,
            point: ray.origin + ray.direction * best_t,
        })
    }

    pub fn query_aabb(&self, query: Aabb3, out: &mut Vec<Entity>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [0usize; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp]];
            if !node.bounds.overlaps(&query) {
                continue;
            }
            if node.count > 0 {
                let start = node.left_or_first as usize;
                for item in &self.items[start..start + node.count as usize] {
                    if item.bounds.overlaps(&query) {
                        out.push(item.entity);
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.left_or_first as usize;
                stack[sp + 1] = node.left_or_first as usize + 1;
                sp += 2;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bvh_raycast_finds_nearest_box() {
        let mut bvh = Bvh3D::default();
        let e1 = Entity::from_bits(1);
        let e2 = Entity::from_bits(2);
        bvh.rebuild(vec![
            BvhItem {
                entity: e2,
                bounds: Aabb3::new(Vec3::new(-1.0, -1.0, 9.0), Vec3::new(1.0, 1.0, 11.0)),
            },
            BvhItem {
                entity: e1,
                bounds: Aabb3::new(Vec3::new(-1.0, -1.0, 4.0), Vec3::new(1.0, 1.0, 6.0)),
            },
        ]);
        let hit = bvh
            .raycast_first(
                Ray3 {
                    origin: Vec3::ZERO,
                    direction: Vec3::Z,
                },
                50.0,
            )
            .unwrap();
        assert_eq!(hit.entity, e1);
        assert!((hit.distance - 4.0).abs() < 1e-4);
    }
}
