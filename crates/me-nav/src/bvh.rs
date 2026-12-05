use crate::NavPoly3D;
use me_base::Vec3;

const LEAF_CAPACITY: usize = 8;

#[derive(Clone, Copy, Debug)]
pub(super) struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn overlaps(self, other: Self) -> bool {
        self.min.cmple(other.max).all() && other.min.cmple(self.max).all()
    }

    fn distance_squared(self, point: Vec3) -> f64 {
        (0..3)
            .map(|i| {
                let value = f64::from(point[i]);
                let delta = (f64::from(self.min[i]) - value).max(value - f64::from(self.max[i])).max(0.0);
                delta * delta
            })
            .sum()
    }
}

#[derive(Debug)]
enum Children {
    Leaves(std::ops::Range<usize>),
    Branch(usize, usize),
}

#[derive(Debug)]
struct Node {
    bounds: Bounds,
    children: Children,
}

#[derive(Debug)]
pub(super) struct Bvh {
    nodes: Vec<Node>,
    poly_ids: Vec<u32>,
}

impl Bvh {
    pub fn new(polys: &[NavPoly3D]) -> Self {
        let mut bvh = Self { nodes: Vec::new(), poly_ids: (0..polys.len() as u32).collect() };
        if !polys.is_empty() {
            Self::build(&mut bvh.nodes, &mut bvh.poly_ids, 0, polys);
        }
        bvh
    }

    fn build(nodes: &mut Vec<Node>, ids: &mut [u32], offset: usize, polys: &[NavPoly3D]) -> usize {
        let bounds = ids.iter().fold(Bounds { min: Vec3::splat(f32::INFINITY), max: Vec3::splat(f32::NEG_INFINITY) }, |acc, id| {
            let poly = &polys[*id as usize];
            Bounds { min: acc.min.min(Vec3::from_array(poly.aabb_min)), max: acc.max.max(Vec3::from_array(poly.aabb_max)) }
        });
        let index = nodes.len();
        nodes.push(Node { bounds, children: Children::Leaves(offset..offset + ids.len()) });
        if ids.len() > LEAF_CAPACITY {
            let axis = (0..3).max_by(|&a, &b| (bounds.max[a] - bounds.min[a]).total_cmp(&(bounds.max[b] - bounds.min[b]))).unwrap();
            let mid = ids.len() / 2;
            let centroid = |id: u32| f64::from(polys[id as usize].aabb_min[axis]) + f64::from(polys[id as usize].aabb_max[axis]);
            ids.select_nth_unstable_by(mid, |a, b| centroid(*a).total_cmp(&centroid(*b)).then(a.cmp(b)));
            let (left, right) = ids.split_at_mut(mid);
            let left = Self::build(nodes, left, offset, polys);
            let right = Self::build(nodes, right, offset + mid, polys);
            nodes[index].children = Children::Branch(left, right);
        }
        index
    }

    pub fn visit_overlapping(&self, bounds: Bounds, mut visit: impl FnMut(u32)) {
        if !self.nodes.is_empty() {
            self.overlapping_node(0, bounds, &mut visit);
        }
    }

    fn overlapping_node(&self, index: usize, bounds: Bounds, visit: &mut impl FnMut(u32)) {
        let node = &self.nodes[index];
        if !node.bounds.overlaps(bounds) {
            return;
        }
        match &node.children {
            Children::Leaves(range) => self.poly_ids[range.clone()].iter().copied().for_each(visit),
            Children::Branch(left, right) => {
                self.overlapping_node(*left, bounds, visit);
                self.overlapping_node(*right, bounds, visit);
            }
        }
    }

    pub fn visit_nearest(&self, point: Vec3, mut limit: f64, mut visit: impl FnMut(u32, &mut f64)) -> f64 {
        if !self.nodes.is_empty() {
            self.nearest_node(0, point, &mut limit, &mut visit);
        }
        limit
    }

    fn nearest_node(&self, index: usize, point: Vec3, limit: &mut f64, visit: &mut impl FnMut(u32, &mut f64)) {
        let node = &self.nodes[index];
        if node.bounds.distance_squared(point) > *limit {
            return;
        }
        match &node.children {
            Children::Leaves(range) => {
                for &poly in &self.poly_ids[range.clone()] {
                    visit(poly, limit);
                }
            }
            Children::Branch(left, right) => {
                let (mut first, mut second) = (*left, *right);
                if self.nodes[first].bounds.distance_squared(point) > self.nodes[second].bounds.distance_squared(point) {
                    std::mem::swap(&mut first, &mut second);
                }
                self.nearest_node(first, point, limit, visit);
                self.nearest_node(second, point, limit, visit);
            }
        }
    }
}
