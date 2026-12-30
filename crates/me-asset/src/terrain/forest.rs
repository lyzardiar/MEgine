use super::{Part, Settings};
use me_base::Vec3;

const MAX_GRADE: f32 = 0.625; // tan(32 degrees)
const SPACING: f32 = 1.24;
const TRIALS_PER_TREE: usize = 24;
const SIDES: usize = 6;
const HEXAGON: [[f32; 2]; SIDES] = [[1.0, 0.0], [0.5, 0.866_025_4], [-0.5, 0.866_025_4], [-1.0, 0.0], [-0.5, -0.866_025_4], [0.5, -0.866_025_4]];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut n = self.0;
        n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        n ^ (n >> 31)
    }

    fn unit(&mut self) -> f32 { (self.next() >> 40) as f32 / 16_777_216.0 }
    fn signed(&mut self) -> f32 { self.unit() * 2.0 - 1.0 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Tree { base: Vec3, height: f32, radius: f32, seed: u64 }

fn footing(ground: &[[f32; 3]], cells: usize, [grid_x, grid_z]: [f32; 2]) -> Option<f32> {
    let (x, z) = ((grid_x as usize).min(cells - 1), (grid_z as usize).min(cells - 1));
    let [u, v] = [grid_x - x as f32, grid_z - z as f32];
    let stride = cells + 1;
    let a = z * stride + x;
    let [nw, sw, ne, se] = [a, a + stride, a + 1, a + stride + 1].map(|i| Vec3::from_array(ground[i]));
    let (origin, east, south, u, v) = if u + v <= 1.0 { (nw, ne - nw, sw - nw, u, v) }
        else { (se, sw - se, ne - se, 1.0 - u, 1.0 - v) };
    let grade_x = east.y / east.x;
    let grade_z = south.y / south.z;
    let y = origin.y + east.y * u + south.y * v;
    (grade_x * grade_x + grade_z * grade_z <= MAX_GRADE * MAX_GRADE && y.is_finite()).then_some(y)
}

fn scatter(ground: &Part, settings: Settings) -> Vec<Tree> {
    let cells = settings.cells as usize;
    let [width, depth] = settings.size;
    if !(4..=128).contains(&cells) || !(4.0..=512.0).contains(&width) || !(4.0..=512.0).contains(&depth)
        || ground.positions.len() != (cells + 1) * (cells + 1) { return Vec::new(); }
    let target = settings.trees.min(512) as usize;
    let mut trees: Vec<Tree> = Vec::with_capacity(target);
    let mut random = Random(u64::from(settings.seed));
    let scale = (width.min(depth) / 32.0).sqrt().clamp(0.36, 1.7);
    for _ in 0..target * TRIALS_PER_TREE {
        if trees.len() == target { break; }
        let height = scale * (2.5 + 1.8 * random.unit());
        let radius = height * (0.18 + 0.06 * random.unit());
        let margin = 1.25 * radius;
        let u = margin / width + (1.0 - 2.0 * margin / width) * random.unit();
        let v = margin / depth + (1.0 - 2.0 * margin / depth) * random.unit();
        let Some(y) = footing(&ground.positions, cells, [u * cells as f32, v * cells as f32]) else { continue; };
        let base = Vec3::new((u - 0.5) * width, y, (v - 0.5) * depth);
        if trees.iter().any(|other| {
            let offset = base - other.base;
            let distance = SPACING * (radius + other.radius);
            offset.x * offset.x + offset.z * offset.z < distance * distance
        }) { continue; }
        trees.push(Tree { base, height, radius, seed: random.next() });
    }
    trees
}

fn triangle(part: &mut Part, a: Vec3, b: Vec3, c: Vec3) {
    let Some(normal) = (b - a).cross(c - a).try_normalize() else { return; };
    let first = part.positions.len() as u32;
    part.positions.extend([a.to_array(), b.to_array(), c.to_array()]);
    part.normals.extend([normal.to_array(); 3]);
    part.triangles.push([first, first + 1, first + 2]);
}

fn directions(angle: f32) -> [Vec3; SIDES] {
    let (sin, cos) = angle.sin_cos();
    HEXAGON.map(|[x, z]| Vec3::new(x * cos - z * sin, 0.0, x * sin + z * cos))
}

fn trunk(part: &mut Part, tree: Tree, lean: Vec3, angle: f32) {
    let radius = tree.radius * 0.15;
    let foot = tree.base - Vec3::Y * (radius * MAX_GRADE + 0.015);
    let top = tree.base + Vec3::Y * (tree.height * 0.81) + lean * 0.81;
    let radial = directions(angle);
    let lower = radial.map(|out| foot + out * radius);
    let upper = radial.map(|out| top + out * (radius * 0.38));
    for i in 0..SIDES {
        let next = (i + 1) % SIDES;
        triangle(part, lower[i], upper[i], lower[next]);
        triangle(part, lower[next], upper[i], upper[next]);
        triangle(part, lower[i], lower[next], foot);
        triangle(part, upper[i], top, upper[next]);
    }
}

fn crown(part: &mut Part, tree: Tree, lean: Vec3, angle: f32, random: &mut Random) {
    let height = tree.height;
    let inset = random.signed() * 0.035;
    for (index, [base, tip, scale]) in [[0.31, 0.69, 1.0], [0.48, 0.84, 0.79], [0.65, 1.0, 0.57]].into_iter().enumerate() {
        let base = base + inset;
        let center = tree.base + Vec3::Y * (base * height) + lean * base;
        let tier_height = (tip - base) * height;
        let radius = tree.radius * scale * (0.96 + 0.08 * random.unit());
        let taper = lean * (tip - base);
        let apex = center + Vec3::Y * tier_height + taper;
        let underside = center + Vec3::Y * (tier_height * 0.08);
        let ring = directions(angle + index as f32 * 0.52 + random.signed() * 0.12).map(|out| {
            let rim = radius * (1.0 + random.signed() * 0.1);
            let droop = tier_height * random.signed() * 0.07;
            [center + out * rim + Vec3::Y * droop, center + out * (rim * 0.62) + taper * 0.38 + Vec3::Y * (tier_height * 0.38 + droop * 0.35)]
        });
        for i in 0..SIDES {
            let [lower, upper] = ring[i];
            let [next_lower, next_upper] = ring[(i + 1) % SIDES];
            triangle(part, lower, upper, next_lower);
            triangle(part, next_lower, upper, next_upper);
            triangle(part, upper, apex, next_upper);
            triangle(part, lower, next_lower, underside);
        }
    }
}

pub(super) fn plant(parts: &mut [Part; 3], settings: Settings) -> u32 {
    let [ground, trunks, needles] = parts;
    let trees = scatter(ground, settings);
    for &tree in &trees {
        let mut random = Random(tree.seed);
        let angle = random.unit() * std::f32::consts::TAU;
        let lean = Vec3::new(random.signed(), 0.0, random.signed()) * (tree.radius * 0.11);
        trunk(trunks, tree, lean, angle);
        crown(needles, tree, lean, angle, &mut random);
    }
    trees.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(settings: Settings, height: impl Fn(f32, f32) -> f32) -> Part {
        let mut part = Part::default();
        for z in 0..=settings.cells {
            for x in 0..=settings.cells {
                let x = (x as f32 / settings.cells as f32 - 0.5) * settings.size[0];
                let z = (z as f32 / settings.cells as f32 - 0.5) * settings.size[1];
                part.positions.push([x, height(x, z), z]);
            }
        }
        part
    }

    #[test]
    fn footing_matches_the_rendered_diagonal_and_rejects_steep_faces() {
        let mut cell = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.4, 1.0]];
        assert_eq!(footing(&cell, 1, [0.25, 0.25]), Some(0.0));
        assert_eq!(footing(&cell, 1, [0.75, 0.25]), Some(0.0));
        assert!((footing(&cell, 1, [0.75, 0.75]).unwrap() - 0.2).abs() < 1.0e-6);
        cell[3][1] = 0.85;
        assert_eq!(footing(&cell, 1, [0.75, 0.75]), None);
        assert_eq!(footing(&cell, 1, [0.25, 0.25]), Some(0.0));
    }

    #[test]
    fn zero_seed_replays_well_spaced_trees_grounded_on_a_slope() {
        let settings = Settings { cells: 8, seed: 0, ..Settings::default() };
        let height = |x, z| 8.0 + 0.13 * x - 0.19 * z;
        let ground = grid(settings, height);
        let trees = scatter(&ground, settings);
        assert!(trees.len() >= settings.trees as usize / 2);
        assert_eq!(trees, scatter(&ground, settings));
        assert_ne!(trees, scatter(&ground, Settings { seed: 1, ..settings }));
        for (i, tree) in trees.iter().enumerate() {
            assert!((tree.base.y - height(tree.base.x, tree.base.z)).abs() < 1.0e-5);
            assert!(tree.base.x.abs() + tree.radius < settings.size[0] * 0.5);
            assert!(tree.base.z.abs() + tree.radius < settings.size[1] * 0.5);
            for other in &trees[..i] {
                let offset = tree.base - other.base;
                assert!(offset.x.hypot(offset.z) + 1.0e-5 >= SPACING * (tree.radius + other.radius));
            }
        }
        assert!(scatter(&grid(settings, |x, _| x * 0.65), settings).is_empty());
    }

    #[test]
    fn emits_outward_non_degenerate_faces_without_mutating_ground() {
        let settings = Settings { size: [4.0, 512.0], cells: 128, trees: 1, seed: u32::MAX, ..Settings::default() };
        let ground = grid(settings, |_, _| 128.0);
        let base = scatter(&ground, settings)[0].base;
        let original = ground.positions.clone();
        let mut parts = [ground, Part::default(), Part::default()];
        assert_eq!(plant(&mut parts, settings), 1);
        assert_eq!(parts[0].positions, original);
        assert_eq!(parts[1].triangles.len(), SIDES * 4);
        assert_eq!(parts[2].triangles.len(), SIDES * 4 * 3);
        for part in &parts[1..] {
            assert!(part.uv.is_empty());
            assert_eq!(part.positions.len(), part.normals.len());
            for (i, tri) in part.triangles.iter().enumerate() {
                let [a, b, c] = tri.map(|index| Vec3::from_array(part.positions[index as usize]));
                let normal = Vec3::from_array(part.normals[tri[0] as usize]);
                assert!(a.is_finite() && b.is_finite() && c.is_finite() && normal.is_finite());
                assert!((normal.length() - 1.0).abs() < 1.0e-5);
                assert!((b - a).cross(c - a).dot(normal) > 0.0);
                if i % 4 < 2 {
                    let center = (a + b + c) / 3.0 - base;
                    assert!(center.x * normal.x + center.z * normal.z > 0.0);
                }
            }
        }
        let steep = grid(settings, |x, _| x * 0.7);
        let mut empty = [steep, Part::default(), Part::default()];
        assert_eq!(plant(&mut empty, settings), 0);
        assert!(empty[1..].iter().all(|part| part.triangles.is_empty()));
    }
}
