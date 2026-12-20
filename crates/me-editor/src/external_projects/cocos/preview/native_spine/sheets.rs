//! Bake a bone-only Spine loop into independently editable multiple-sprite
//! sheets per slot. No composited character frames or runtime atlas parser.
use super::super::spine::animated::Samples;
use super::{Attachment, RectTransform, Sprite, UiImage, raster, write_texture};
use glam::Vec2;
use image::{Rgba, RgbaImage};
use me_anim::SpriteFrameRef;
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode, SpriteMode};
use std::path::Path;

const MAX_DIM: u32 = 4096;
const PAD: u32 = 1;
struct Basis {
    origin: Vec2,
    x: Vec2,
    y: Vec2,
    det: f32,
}
impl Basis {
    fn new(sprite: &Sprite) -> Result<Self, String> {
        let extent = sprite.max - sprite.min;
        let x = sprite.world.x_axis.truncate().truncate() * extent.x;
        let y = sprite.world.y_axis.truncate().truncate() * extent.y;
        let origin = sprite
            .world
            .transform_point3(sprite.min.extend(0.))
            .truncate();
        let det = x.perp_dot(y);
        if !origin.is_finite()
            || !x.is_finite()
            || !y.is_finite()
            || !det.is_finite()
            || det.abs() < 1e-7
        {
            return Err("Invalid or collapsed Spine slot basis".into());
        }
        Ok(Self { origin, x, y, det })
    }
    fn bounds(&self) -> [Vec2; 2] {
        let xy = self.origin + self.x + self.y;
        let x = self.origin + self.x;
        let y = self.origin + self.y;
        [
            self.origin.min(xy).min(x).min(y),
            self.origin.max(xy).max(x).max(y),
        ]
    }
    fn uv(&self, p: Vec2) -> Option<[f32; 2]> {
        let d = p - self.origin;
        let u = d.perp_dot(self.y) / self.det;
        let v = self.x.perp_dot(d) / self.det;
        ((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v)).then_some([u, 1.0 - v])
    }
}
struct Grid {
    cols: u32,
    extent: [u32; 2],
    frame: [u32; 2],
}
impl Grid {
    fn capacity(frame: [u32; 2]) -> Result<usize, String> {
        if frame.iter().any(|&v| v == 0 || v > MAX_DIM - 2 * PAD) {
            return Err(format!("Oversized or empty animation cell {frame:?}"));
        }
        let [cols, rows] = frame.map(|v| MAX_DIM / (v + PAD * 2));
        Ok((cols * rows).min(360) as usize)
    }
    fn new(frame: [u32; 2], count: u32) -> Result<Self, String> {
        if count == 0 || count > 360 || frame.iter().any(|&v| v == 0 || v > MAX_DIM - 2 * PAD) {
            return Err("Invalid native Spine atlas dimensions".into());
        }
        let [w, h] = frame.map(|v| v + PAD * 2);
        // Prefer a compact sheet with small maximum dimension. Rectangular and
        // non-power-of-two sizes are supported by the native sprite importer.
        (1..=count)
            .map(|cols| Self {
                cols,
                extent: [cols * w, count.div_ceil(cols) * h],
                frame,
            })
            .filter(|grid| grid.extent.iter().all(|&n| n <= MAX_DIM))
            .min_by_key(|grid| {
                let [x, y] = grid.extent;
                (x.max(y), x * y)
            })
            .ok_or_else(|| "Native animation sheet exceeds 4096px".to_owned())
    }
    fn region(&self, index: u32) -> [u32; 4] {
        let [w, h] = self.frame;
        [
            index % self.cols * (w + PAD * 2) + PAD,
            index / self.cols * (h + PAD * 2) + PAD,
            w,
            h,
        ]
    }
}

// The first pose is also referenced by the editable UiImage. Keep that
// pose on a small page so the authoring view and bounded Project thumbnails
// never need to decode every frame of a long loop. Playback uses the same
// first slice, with no duplicated pixels or separate preview-only asset.
fn pages(count: usize, capacity: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
    let head = count.min(1);
    std::iter::once(0..head)
        .filter(|range| !range.is_empty())
        .chain(
            (head..count)
                .step_by(capacity)
                .map(move |i| i..(i + capacity).min(count)),
        )
}

// Rasterize in skeleton space, including rotation, signed scale, and shear.
// A fixed envelope keeps every frame on the same authored RectTransform.
pub(super) fn bake(
    project: &Path,
    samples: &Samples,
    slot: usize,
    stem: &str,
    remaining: &mut u64,
    bake_tint: bool,
) -> Result<(Attachment, Vec<SpriteFrameRef>), String> {
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::splat(f32::NEG_INFINITY);
    // Source atlases may intentionally be at half resolution. Do not
    // duplicate every texel four times by assuming one pixel per world unit.
    let mut densities = Vec::with_capacity(samples.frames.len());
    let mut bases = Vec::with_capacity(samples.frames.len());
    let mut source_indices = Vec::new();
    let mut frame_indices = Vec::new();
    let mut blank = None;
    for (frame, pose) in samples.frames.iter().enumerate() {
        let sprite = &pose[slot];
        let hidden = bake_tint && sprite.color[3] == 0;
        if hidden && let Some(index) = blank {
            frame_indices.push(index);
            continue;
        }
        if hidden {
            blank = Some(bases.len());
        }
        frame_indices.push(bases.len());
        source_indices.push(frame);
        let basis = Basis::new(sprite)?;
        let [min, max] = basis.bounds();
        lo = lo.min(min);
        hi = hi.max(max);
        let [_, _, w, h] = sprite.frame.crop;
        if !hidden {
            densities.push(
                (w as f32 * h as f32 / basis.det.abs())
                    .sqrt()
                    .clamp(0.25, 4.0),
            );
        }
        bases.push(basis);
    }
    if !lo.is_finite() || !hi.is_finite() || hi.cmple(lo).any() {
        return Err("Invalid Spine animation bounds".into());
    }
    densities.sort_unstable_by(f32::total_cmp);
    let density = densities[densities.len() / 2];
    let origin = (lo * density).floor();
    let size = (hi * density).ceil() - origin;
    let cell = size.as_uvec2().to_array();
    let capacity = Grid::capacity(cell)?;
    let mut refs = Vec::with_capacity(bases.len());
    for (page, range) in pages(bases.len(), capacity).enumerate() {
        let chunk = &bases[range.clone()];
        let grid = Grid::new(cell, chunk.len() as u32)?;
        let relative = format!("{stem}_{page:02}.png");
        let [w, h] = grid.extent;
        *remaining = remaining
            .checked_sub(u64::from(w) * u64::from(h) * 4)
            .ok_or("Decoded animation sheets exceed the native import budget")?;
        let mut sheet = RgbaImage::new(w, h);
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        let nearest = samples.frames[0][slot].frame.nearest == [true; 2];
        meta.sprite.filter_mode = if nearest {
            SpriteFilterMode::Nearest
        } else {
            SpriteFilterMode::Linear
        };
        for (local, basis) in chunk.iter().enumerate() {
            let index = source_indices[range.start + local];
            let frame = &samples.frames[index];
            let region = grid.region(local as u32);
            let id = meta
                .sprite
                .add_slice(format!("Pose {index:03}"), region)
                .map_err(|e| e.to_string())?;
            refs.push(SpriteFrameRef {
                sprite_guid: meta.guid,
                sprite_path: relative.clone(),
                sprite_slice_id: id,
            });
            let sprite = &frame[slot];
            if bake_tint && sprite.color[3] == 0 {
                continue;
            }
            let [left, top, width, height] = region;
            for row in 0..height {
                let y = (origin.y + (height - row) as f32 - 0.5) / density;
                for column in 0..width {
                    let x = (origin.x + column as f32 + 0.5) / density;
                    if let Some([u, v]) = basis.uv(Vec2::new(x, y)) {
                        let sampled = raster::sample(&sprite.frame, u, v, nearest);
                        let pixel = std::array::from_fn(|c| {
                            let factor = if bake_tint {
                                f32::from(sprite.color[c]) / 255.
                            } else {
                                1.
                            };
                            (sampled[c] * factor).round() as u8
                        });
                        sheet.put_pixel(left + column, top + row, Rgba(pixel));
                    }
                }
            }
        }
        meta.sprite
            .validate(grid.extent)
            .map_err(|e| e.to_string())?;
        write_texture(project, &relative, &sheet, &meta)?;
    }
    let refs: Vec<_> = frame_indices.into_iter().map(|i| refs[i].clone()).collect();
    let first = refs.first().ok_or("Empty animation sheet")?;
    Ok((
        Attachment {
            name: samples.names[slot].clone(),
            rect: RectTransform {
                anchored_position: ((origin + size * 0.5) / density).to_array(),
                size_delta: (size / density).to_array(),
                ..Default::default()
            },
            scale: [1.0; 3],
            image: UiImage {
                sprite_guid: Some(first.sprite_guid),
                sprite_path: first.sprite_path.clone(),
                sprite_slice_id: first.sprite_slice_id,
                raycast_target: false,
                ..Default::default()
            },
        },
        refs,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_spine_first_frame_is_shared_with_the_document_and_ticks_are_contiguous() {
        for (count, capacity) in [(1, 1), (20, 360), (170, 144), (360, 1), (289, 144)] {
            let ranges = pages(count, capacity).collect::<Vec<_>>();
            assert_eq!(ranges[0], 0..1);
            assert!(ranges.iter().all(|r| !r.is_empty() && r.len() <= capacity));
            assert!(ranges.into_iter().flatten().eq(0..count));
        }
        assert_eq!(pages(0, 1).count(), 0);
    }
    #[test]
    fn native_spine_grid_is_bounded_and_keeps_gutters() {
        for count in [20, 170, 360] {
            let grid = Grid::new([90, 116], count).unwrap();
            let mut positions = std::collections::HashSet::new();
            for i in 0..count {
                let [x, y, w, h] = grid.region(i);
                assert!(x >= 1 && y >= 1 && x + w < grid.extent[0] && y + h < grid.extent[1]);
                assert!(positions.insert((x / (w + 2), y / (h + 2))));
            }
        }
        assert!(Grid::new([4095, 4095], 2).is_err());
        let dims = [299, 319];
        let n = Grid::capacity(dims).unwrap();
        assert!(n < 170);
        let mut pages = 0;
        for chunk in (0..170).collect::<Vec<_>>().chunks(n) {
            Grid::new(dims, chunk.len() as u32).unwrap();
            pages += 1;
        }
        assert_eq!(pages, 2);
        assert!(Grid::new([64, 64], 0).is_err());
    }
    #[test]
    fn native_spine_inverse_keeps_negative_scale_shear_and_flips_uv_once() {
        let basis = Basis {
            origin: Vec2::new(12., 3.),
            x: Vec2::new(-10., 0.),
            y: Vec2::new(2., 16.),
            det: -160.,
        };
        let sample = basis.origin + basis.x * 0.75 + basis.y * 0.25;
        assert_eq!(basis.uv(sample), Some([0.75, 0.75]));
        assert!(basis.uv(basis.origin - basis.x).is_none());
        assert_eq!(basis.bounds(), [Vec2::new(2., 3.), Vec2::new(14., 19.)]);
    }
}
