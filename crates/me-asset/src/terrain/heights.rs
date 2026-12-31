//! Normalized ground samples. A stroke returns a new grid so the old one can be undone exactly.
use super::{Baked, Settings, bake, decode, sample, validate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush { Raise, Lower, Smooth }

#[derive(Clone, Debug)]
pub struct HeightField {
    cells: u32,
    samples: Vec<f32>,
}

impl HeightField {
    pub fn from_png(bytes: &[u8], cells: u32) -> Result<Self, String> {
        if !(4..=128).contains(&cells) { return Err("Use 4–128 cells per side.".into()); }
        let map = decode(bytes)?;
        let mut samples = Vec::with_capacity(((cells + 1) * (cells + 1)) as usize);
        for z in 0..=cells {
            for x in 0..=cells {
                samples.push(sample(&map, x as f32 / cells as f32, z as f32 / cells as f32));
            }
        }
        Ok(Self { cells, samples })
    }

    pub fn cells(&self) -> u32 { self.cells }

    /// One row per Z, starting at the PNG's top left. Each row has cells + 1 vertices.
    pub fn samples(&self) -> &[f32] { &self.samples }

    pub fn bake(&self, settings: Settings) -> Result<Baked, String> {
        validate(settings)?;
        if settings.cells != self.cells { return Err("The edited height grid and terrain resolution differ.".into()); }
        bake(self, settings)
    }

    /// Radius is in grid intervals. Strength is a fraction of peak height or of the smoothing delta.
    /// Invalid strokes and strokes that change no sample leave the caller's history untouched.
    pub fn sculpt(&self, brush: Brush, [cx, cz]: [u32; 2], radius: u32, strength: f32) -> Option<Self> {
        if cx > self.cells || cz > self.cells || !(1..=128).contains(&radius) || !(0.0 < strength && strength <= 1.0) { return None; }
        let stride = self.cells + 1;
        let range = |c: u32, r| c.saturating_sub(r)..=(c + r).min(self.cells);
        let mut next = self.clone();
        let mut changed = false;
        for z in range(cz, radius - 1) {
            for x in range(cx, radius - 1) {
                let d2 = cx.abs_diff(x).pow(2) + cz.abs_diff(z).pow(2);
                if d2 >= radius * radius { continue; }
                let t = 1.0 - (d2 as f32).sqrt() / radius as f32;
                let weight = strength * t * t * (3.0 - 2.0 * t);
                let i = (z * stride + x) as usize;
                let h = self.samples[i];
                let delta = match brush {
                    Brush::Raise => 1.0,
                    Brush::Lower => -1.0,
                    Brush::Smooth => {
                        // Read only the pre-stroke samples. Clip the kernel at all four edges.
                        let (mut sum, mut count) = (0.0, 0);
                        for j in range(z, 1) {
                            for k in range(x, 1) {
                                sum += self.samples[(j * stride + k) as usize] - h;
                                count += 1;
                            }
                        }
                        sum / count as f32
                    }
                };
                next.samples[i] = (h + weight * delta).clamp(0.0, 1.0);
                changed |= next.samples[i] != h;
            }
        }
        changed.then_some(next)
    }
}
