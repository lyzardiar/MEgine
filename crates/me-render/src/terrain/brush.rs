//! Live sculpting, splat painting, and foliage scatter brushes for `Terrain3D`.

use super::{MAX_TERRAIN_FOLIAGE_INSTANCES, Terrain3D, TerrainFoliageInstance3D, normalize_splat_f32};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TerrainBrushMode {
    Raise,
    Lower,
    Smooth,
    Flatten { target_height: f32 },
    PaintSplat { layer: u8 },
    PaintFoliage { prototype_index: u16, density: f32 },
    EraseFoliage,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerrainBrush3D {
    pub mode: TerrainBrushMode,
    pub radius: f32,
    pub strength: f32,
    pub falloff: f32,
    pub seed: u32,
}

impl Default for TerrainBrush3D {
    fn default() -> Self {
        Self {
            mode: TerrainBrushMode::Raise,
            radius: 4.0,
            strength: 0.65,
            falloff: 0.6,
            seed: 1337,
        }
    }
}

fn brush_weight(dist: f32, radius: f32, falloff: f32) -> f32 {
    if dist >= radius || radius <= 1e-4 { return 0.0; }
    let t = (dist / radius).clamp(0.0, 1.0);
    let inner = (1.0 - falloff.clamp(0.0, 1.0)).clamp(0.0, 0.99);
    if t <= inner { return 1.0; }
    let u = (t - inner) / (1.0 - inner);
    0.5 * (1.0 + (u * std::f32::consts::PI).cos())
}

fn xorshift(state: &mut u32) -> f32 {
    let mut x = (*state).max(1);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x & 0xFFFFFF) as f32 / 16_777_216.0
}

/// Applies a sculpting, splat-painting, or foliage brush centered at `local_xz`.
/// Returns `true` if the terrain data changed and `terrain.revision` was incremented.
pub fn apply_terrain_brush(terrain: &mut Terrain3D, brush: &TerrainBrush3D, local_xz: [f32; 2], dt: f32) -> bool {
    let radius = brush.radius.max(0.1);
    let strength = brush.strength.clamp(0.0, 10.0);
    let dt = dt.clamp(0.0, 0.25).max(1.0 / 60.0);
    let hx = terrain.size_x * 0.5;
    let hz = terrain.size_z * 0.5;

    match brush.mode {
        TerrainBrushMode::PaintFoliage { prototype_index, density } => {
            let Some(proto) = terrain.foliage_prototypes.get(prototype_index as usize).cloned() else { return false; };
            let target_count = (density.max(0.1) * std::f32::consts::PI * radius * radius * 0.08 * dt * strength).ceil() as usize;
            let mut rng = brush.seed.wrapping_add(terrain.foliage_instances.len() as u32 * 7919);
            let min_spacing = ((proto.min_scale + proto.max_scale) * 0.35).max(0.35);
            let min_spacing2 = min_spacing * min_spacing;
            let max_slope_cos = proto.max_slope_deg.clamp(0.0, 89.0).to_radians().cos();
            let mut changed = false;
            for _ in 0..target_count.min(64) {
                if terrain.foliage_instances.len() >= MAX_TERRAIN_FOLIAGE_INSTANCES { break; }
                let ang = xorshift(&mut rng) * std::f32::consts::TAU;
                let r = xorshift(&mut rng).sqrt() * radius;
                let lx = local_xz[0] + ang.cos() * r;
                let lz = local_xz[1] + ang.sin() * r;
                if lx < -hx || lx > hx || lz < -hz || lz > hz { continue; }
                if terrain.sample_normal_local(lx, lz).y < max_slope_cos { continue; }
                let too_close = terrain.foliage_instances.iter().any(|inst| {
                    let dx = inst.local_xz[0] - lx;
                    let dz = inst.local_xz[1] - lz;
                    dx * dx + dz * dz < min_spacing2
                });
                if too_close { continue; }
                let lo = proto.min_scale.min(proto.max_scale).max(0.05);
                let hi = proto.max_scale.max(lo);
                terrain.foliage_instances.push(TerrainFoliageInstance3D {
                    prototype_index,
                    local_xz: [lx, lz],
                    yaw_rad: xorshift(&mut rng) * std::f32::consts::TAU,
                    scale: lo + (hi - lo) * xorshift(&mut rng),
                    wind_phase: xorshift(&mut rng) * std::f32::consts::TAU,
                });
                changed = true;
            }
            if changed { terrain.bump_revision(); }
            return changed;
        }
        TerrainBrushMode::EraseFoliage => {
            let r2 = radius * radius;
            let before = terrain.foliage_instances.len();
            terrain.foliage_instances.retain(|inst| {
                let dx = inst.local_xz[0] - local_xz[0];
                let dz = inst.local_xz[1] - local_xz[1];
                dx * dx + dz * dz > r2
            });
            let changed = terrain.foliage_instances.len() != before;
            if changed { terrain.bump_revision(); }
            return changed;
        }
        _ => {}
    }

    terrain.ensure_buffers();
    let res = terrain.resolution as i32;
    let denom = (res - 1).max(1) as f32;
    let dx_cell = terrain.size_x / denom;
    let dz_cell = terrain.size_z / denom;
    let ix_min = (((local_xz[0] - radius + hx) / dx_cell).floor() as i32).clamp(0, res - 1);
    let ix_max = (((local_xz[0] + radius + hx) / dx_cell).ceil() as i32).clamp(0, res - 1);
    let iz_min = (((local_xz[1] - radius + hz) / dz_cell).floor() as i32).clamp(0, res - 1);
    let iz_max = (((local_xz[1] + radius + hz) / dz_cell).ceil() as i32).clamp(0, res - 1);
    let max_h = terrain.max_height.max(0.1);
    let snapshot = matches!(brush.mode, TerrainBrushMode::Smooth).then(|| terrain.heights.clone());
    let mut changed = false;

    for iz in iz_min..=iz_max {
        let lz = iz as f32 * dz_cell - hz;
        for ix in ix_min..=ix_max {
            let lx = ix as f32 * dx_cell - hx;
            let dist = ((lx - local_xz[0]).powi(2) + (lz - local_xz[1]).powi(2)).sqrt();
            let w = brush_weight(dist, radius, brush.falloff);
            if w <= 1e-4 { continue; }
            let idx = (iz * res + ix) as usize;
            match brush.mode {
                TerrainBrushMode::Raise => {
                    let prev = terrain.heights[idx];
                    let next = (prev + w * strength * max_h * 0.25 * dt).clamp(0.0, max_h);
                    if (next - prev).abs() > 1e-6 { terrain.heights[idx] = next; changed = true; }
                }
                TerrainBrushMode::Lower => {
                    let prev = terrain.heights[idx];
                    let next = (prev - w * strength * max_h * 0.25 * dt).clamp(0.0, max_h);
                    if (next - prev).abs() > 1e-6 { terrain.heights[idx] = next; changed = true; }
                }
                TerrainBrushMode::Smooth => {
                    let src = snapshot.as_deref().unwrap();
                    let mut sum = 0.0;
                    let mut count = 0.0;
                    for oz in -1..=1 {
                        for ox in -1..=1 {
                            let sx = (ix + ox).clamp(0, res - 1);
                            let sz = (iz + oz).clamp(0, res - 1);
                            sum += src[(sz * res + sx) as usize];
                            count += 1.0;
                        }
                    }
                    let avg = sum / count;
                    let prev = terrain.heights[idx];
                    let next = (prev + (avg - prev) * (w * strength * dt * 6.0).clamp(0.0, 1.0)).clamp(0.0, max_h);
                    if (next - prev).abs() > 1e-6 { terrain.heights[idx] = next; changed = true; }
                }
                TerrainBrushMode::Flatten { target_height } => {
                    let target = target_height.clamp(0.0, max_h);
                    let prev = terrain.heights[idx];
                    let next = prev + (target - prev) * (w * strength * dt * 8.0).clamp(0.0, 1.0);
                    if (next - prev).abs() > 1e-6 { terrain.heights[idx] = next; changed = true; }
                }
                TerrainBrushMode::PaintSplat { layer } => {
                    let target_layer = (layer as usize).min(3);
                    let prev = terrain.splat_weights[idx];
                    let mut cur = prev.map(|c| c as f32 / 255.0);
                    let amt = (w * strength * dt * 4.0).clamp(0.0, 1.0);
                    for (i, c) in cur.iter_mut().enumerate() {
                        *c = if i == target_layer { *c + (1.0 - *c) * amt } else { *c * (1.0 - amt) };
                    }
                    let next = normalize_splat_f32(cur);
                    if next != prev { terrain.splat_weights[idx] = next; changed = true; }
                }
                TerrainBrushMode::PaintFoliage { .. } | TerrainBrushMode::EraseFoliage => unreachable!(),
            }
        }
    }
    if changed { terrain.bump_revision(); }
    changed
}
