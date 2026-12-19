use std::collections::HashMap;

use super::{MAX_SAMPLES, PreviewCamera, Projection, Screen, Sprite, project};

pub(in super::super) fn pick<'a>(
    camera: &PreviewCamera,
    layers: impl Iterator<Item = (usize, usize, &'a Sprite)>,
    [width, height]: [u32; 2],
    [x, y]: [f32; 2],
) -> Option<usize> {
    if !(0.0..width as f32).contains(&x) || !(0.0..height as f32).contains(&y) {
        return None;
    }
    let (column, row) = (x as u32, y as u32);
    let view = Screen::new(camera, width, height);
    let mut budget = MAX_SAMPLES;
    let mut hit = None;
    for (_, owner, sprite) in layers {
        let Ok(layer) = project(camera, &view, sprite, &mut budget) else {
            break;
        };
        let Some(layer) = layer else { continue };
        let [left, top, right, bottom] = layer.rect;
        if (left..right).contains(&column) && (top..bottom).contains(&row) && layer.visible(column, row) {
            hit = Some(owner);
        }
    }
    hit
}

/// Cache intrinsic coverage by immutable layer index. Hiding another node can
/// change which layers fit the budget, but never changes an included layer's
/// pixels. Keep just one resolution, including negative results.
#[derive(Debug, Default)]
pub(in super::super) struct Coverage {
    dimensions: [u32; 2],
    layers: HashMap<usize, Option<[u32; 4]>>,
}

impl Coverage {
    pub(in super::super) fn bounds<'a>(
        &mut self,
        camera: &PreviewCamera,
        layers: impl Iterator<Item = (usize, usize, &'a Sprite)>,
        dimensions: [u32; 2],
        target: usize,
    ) -> Option<[f32; 4]> {
        if self.dimensions != dimensions {
            self.dimensions = dimensions;
            self.layers.clear();
        }
        let [width, height] = dimensions;
        let view = Screen::new(camera, width, height);
        let mut budget = MAX_SAMPLES;
        let mut bounds = [width, height, 0, 0];
        for (index, owner, sprite) in layers {
            let Ok(layer) = project(camera, &view, sprite, &mut budget) else {
                break;
            };
            if owner != target {
                continue;
            }
            let Some(layer) = layer else { continue };
            let entry = self.layers.entry(index).or_insert_with(|| layer.bounds());
            if let Some([left, top, right, bottom]) = *entry {
                bounds[0] = bounds[0].min(left);
                bounds[1] = bounds[1].min(top);
                bounds[2] = bounds[2].max(right);
                bounds[3] = bounds[3].max(bottom);
            }
        }
        let [left, top, right, bottom] = bounds;
        (right > left && bottom > top).then(|| [left as f32, top as f32, (right - left) as f32, (bottom - top) as f32])
    }
}

impl Projection<'_> {
    fn visible(&self, x: u32, y: u32) -> bool {
        // Match the 8-bit alpha that this layer would write on transparent black.
        self.texel(x, y).is_some_and(|rgba| rgba[3] * self.tint[3] >= 0.5)
    }

    fn bounds(&self) -> Option<[u32; 4]> {
        let [left, top, right, bottom] = self.rect;
        let mut result = [right, bottom, left, top];
        // Only the first and last covered pixel of each row can expand the
        // rectangle. Stop at those pixels instead of scanning solid interiors.
        for y in top..bottom {
            let Some(first) = (left..right).find(|&x| self.visible(x, y)) else {
                continue;
            };
            let last = (first + 1..right).rfind(|&x| self.visible(x, y)).unwrap_or(first);
            result[0] = result[0].min(first);
            result[1] = result[1].min(y);
            result[2] = result[2].max(last + 1);
            result[3] = y + 1;
        }
        (result[2] > result[0]).then_some(result)
    }
}
