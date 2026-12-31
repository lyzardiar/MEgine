use crate::canvas_preview::PreviewTransform;
use crate::sprite_importer::SpriteImportDraft;
use me_ui::UiRect;
use std::ops::Range;
use std::path::Path;

pub(crate) const MAX_SLICES: usize = 4096;
pub(super) const GRID_ERROR: &str = "Grid requires 1–4096 complete cells. Adjust the cell size, start or gap.";
const MAX_SOURCE_PIXELS: u64 = 32 * 1024 * 1024;

pub(crate) const GRID_FIELDS: [(&str, &str); 6] = [
    ("SliceCellW", "Cell W"), ("SliceCellH", "Cell H"),
    ("SliceCellOffsetX", "Start X"), ("SliceCellOffsetY", "Start Y"),
    ("SliceCellGapX", "Gap X"), ("SliceCellGapY", "Gap Y"),
];
pub(crate) const ALPHA_FIELD: (&str, &str) = ("SliceCellMinAlpha", "Min Alpha");

pub(crate) enum Preview {
    Grid(Grid),
    Alpha(Alpha),
}

impl Preview {
    pub(crate) fn scope(&self) -> &'static str {
        match self { Self::Grid(_) => "SpriteGridOptions", Self::Alpha(_) => "SpriteAlphaOptions" }
    }

    pub(super) fn fields(&self) -> &[(&'static str, &'static str)] {
        match self { Self::Grid(_) => &GRID_FIELDS, Self::Alpha(_) => std::slice::from_ref(&ALPHA_FIELD) }
    }

    pub(super) fn actions(&self) -> ([&'static str; 2], &'static str) {
        match self {
            Self::Grid(_) => (["SpriteSliceUseGridBtn", "SpriteSliceCancelGridBtn"], "Grid"),
            Self::Alpha(_) => (["SpriteSliceUseAutoBtn", "SpriteSliceCancelAutoBtn"], "Auto"),
        }
    }

    pub(super) fn has_invalid_fields(&self, draft: &SpriteImportDraft) -> bool {
        self.fields().iter().any(|(id, _)| draft.field_raw(id).is_some())
    }

    pub(super) fn value(&self, field: &str) -> Option<u32> {
        match self {
            Self::Grid(grid) => GRID_FIELDS.iter().position(|(id, _)| *id == field).map(|i| grid.values[i]),
            Self::Alpha(alpha) => (field == ALPHA_FIELD.0).then_some(u32::from(alpha.threshold)),
        }
    }

    pub(super) fn set(&mut self, field: &str, raw: &str) -> Result<(), String> {
        let parsed = raw.trim().parse::<u32>().ok();
        match self {
            Self::Grid(grid) => {
                let i = GRID_FIELDS.iter().position(|(id, _)| *id == field).ok_or("Unknown grid field.")?;
                let min = u32::from(i < 2);
                let value = parsed.filter(|value| *value >= min).ok_or_else(|| format!("{} requires a whole number of at least {min} px.", GRID_FIELDS[i].1))?;
                grid.values[i] = value;
            }
            Self::Alpha(alpha) => {
                if field != ALPHA_FIELD.0 { return Err("Unknown alpha field.".into()); }
                let value = parsed.and_then(|value| u8::try_from(value).ok()).filter(|&value| value > 0).ok_or("Min Alpha requires an integer from 1 to 255.")?;
                alpha.set_threshold(value);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub(crate) values: [u32; 6],
}

impl Default for Grid {
    fn default() -> Self { Self { values: [16, 12, 0, 0, 0, 0] } }
}

impl Grid {
    fn axis(self, index: usize, size: u32) -> Axis {
        let [cell, offset, gap] = [self.values[index], self.values[index + 2], self.values[index + 4]];
        let step = u64::from(cell) + u64::from(gap);
        let count = if cell == 0 { 0 } else { size.checked_sub(offset).and_then(|left| left.checked_sub(cell)).map_or(0, |left| 1 + (u64::from(left) / step) as u32) };
        Axis { offset, cell, step, count }
    }

    pub(super) fn dimensions(self, source: [u32; 2]) -> ([u32; 2], [u32; 2]) {
        let axes = [self.axis(0, source[0]), self.axis(1, source[1])];
        let trailing = std::array::from_fn(|i| {
            let axis = axes[i];
            if axis.count == 0 { return source[i]; }
            source[i] - axis.origin(axis.count - 1) - axis.cell
        });
        (axes.map(|axis| axis.count), trailing)
    }

    pub(super) fn valid(self, source: [u32; 2]) -> bool {
        let ([columns, rows], _) = self.dimensions(source);
        (1..=MAX_SLICES as u64).contains(&(u64::from(columns) * u64::from(rows)))
    }

    pub(super) fn rects(self, source: [u32; 2], visible: Option<(UiRect, PreviewTransform)>) -> impl Iterator<Item = [u32; 4]> {
        let x = self.axis(0, source[0]);
        let y = self.axis(1, source[1]);
        let (xs, ys) = if let Some((canvas, transform)) = visible {
            let [left, top] = transform.to_source([0.0; 2]);
            let [right, bottom] = transform.to_source([canvas.width, canvas.height]);
            (x.visible(left, right), y.visible(top, bottom))
        } else { (0..x.count, 0..y.count) };
        ys.flat_map(move |row| xs.clone().map(move |column| [x.origin(column), y.origin(row), x.cell, y.cell]))
    }
}

#[derive(Clone, Copy)]
struct Axis { offset: u32, cell: u32, step: u64, count: u32 }

impl Axis {
    fn origin(self, index: u32) -> u32 { (u64::from(self.offset) + u64::from(index) * self.step) as u32 }

    fn visible(self, lo: f32, hi: f32) -> Range<u32> {
        if self.count == 0 { return 0..0; }
        let start = ((lo - self.offset as f32 - self.cell as f32) / self.step as f32).floor() + 1.0;
        let end = ((hi - self.offset as f32) / self.step as f32).ceil();
        (start as u32).min(self.count)..(end as u32).min(self.count)
    }
}

pub(crate) struct Alpha {
    size: [u32; 2],
    pixels: Vec<u8>,
    pub(super) threshold: u8,
    pub(super) rects: Result<Vec<[u32; 4]>, &'static str>,
}

impl Alpha {
    pub(super) fn load(path: &Path, source: [u32; 2], bytes: &[u8]) -> Result<Self, String> {
        if source.contains(&0) || u64::from(source[0]) * u64::from(source[1]) > MAX_SOURCE_PIXELS {
            return Err("Auto Slice supports source images up to 32 megapixels.".into());
        }
        let image = me_asset::decode_source_image(path, bytes).map_err(|error| format!("Read pixels for Auto Slice: {error}"))?.into_rgba8();
        if [image.width(), image.height()] != source { return Err("Sprite source dimensions changed. Reopen the Sprite Editor.".into()); }
        let pixels: Vec<_> = image.as_raw().chunks_exact(4).map(|pixel| pixel[3]).collect();
        let threshold = 1;
        let rects = alpha_rects(source, &pixels, threshold);
        Ok(Self { size: source, pixels, threshold, rects })
    }

    fn set_threshold(&mut self, threshold: u8) {
        if threshold == self.threshold { return; }
        self.threshold = threshold;
        self.rects = alpha_rects(self.size, &self.pixels, threshold);
    }
}

// Consume contiguous horizontal spans, then visit adjacent rows. Transparent
// pixels separate four-connected regions, including sprites that touch diagonally.
fn alpha_rects([width, height]: [u32; 2], pixels: &[u8], threshold: u8) -> Result<Vec<[u32; 4]>, &'static str> {
    let (w, h) = (width as usize, height as usize);
    let mut mask: Vec<_> = pixels.iter().map(|&alpha| alpha >= threshold).collect();
    let mut spans = Vec::new();
    let mut rects = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if !mask[y * w + x] { continue; }
            let (mut left, mut right, mut top, mut bottom) = (x, x, y, y);
            spans.push(take_span(&mut mask, w, x, y));
            while let Some((start, end, row)) = spans.pop() {
                left = left.min(start);
                right = right.max(end);
                top = top.min(row);
                bottom = bottom.max(row);
                for adjacent in [row.checked_sub(1), (row + 1 < h).then_some(row + 1)].into_iter().flatten() {
                    let mut column = start;
                    while column <= end {
                        if mask[adjacent * w + column] {
                            let span = take_span(&mut mask, w, column, adjacent);
                            column = span.1;
                            spans.push(span);
                        }
                        column += 1;
                    }
                }
            }
            rects.push([left as u32, top as u32, (right - left + 1) as u32, (bottom - top + 1) as u32]);
            if rects.len() > MAX_SLICES { return Err("More than 4096 alpha regions. Raise Min Alpha or use Grid Slice."); }
        }
    }
    if rects.is_empty() { return Err("No alpha regions. Lower Min Alpha or use Grid Slice."); }
    rects.sort_unstable_by_key(|&[x, y, w, h]| (y, x, h, w));
    rects.dedup();
    Ok(rects)
}

fn take_span(mask: &mut [bool], width: usize, x: usize, y: usize) -> (usize, usize, usize) {
    let row = &mut mask[y * width..(y + 1) * width];
    let (mut left, mut right) = (x, x);
    while left > 0 && row[left - 1] { left -= 1; }
    while right + 1 < width && row[right + 1] { right += 1; }
    row[left..=right].fill(false);
    (left, right, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_offset_spacing_and_extreme_input_keep_only_complete_cells() {
        let grid = Grid { values: [4, 3, 2, 1, 3, 2] };
        assert_eq!(grid.dimensions([15, 11]), ([2, 2], [2, 2]));
        assert_eq!(grid.rects([15, 11], None).collect::<Vec<_>>(), [[2, 1, 4, 3], [9, 1, 4, 3], [2, 6, 4, 3], [9, 6, 4, 3]]);
        assert!(grid.valid([15, 11]));
        assert!(!grid.valid([5, 11]));
        assert!(!Grid { values: [1, 1, 0, 0, 0, 0] }.valid([u32::MAX; 2]));
        let extreme = Grid { values: [1, 1, 1, 0, u32::MAX, u32::MAX] };
        assert_eq!(extreme.rects([u32::MAX; 2], None).collect::<Vec<_>>(), [[1, 0, 1, 1]]);
    }

    #[test]
    fn alpha_regions_follow_four_connected_spans_holes_and_threshold() {
        let mask = [
            0, 9, 9, 9, 0, 0, 0,
            0, 9, 0, 9, 0, 0, 0,
            0, 9, 9, 9, 0, 7, 0,
            0, 0, 0, 0, 8, 0, 0,
            0, 0, 0, 0, 8, 8, 0,
        ];
        assert_eq!(alpha_rects([7, 5], &mask, 1).unwrap(), [[1, 0, 3, 3], [5, 2, 1, 1], [4, 3, 2, 2]]);
        assert_eq!(alpha_rects([7, 5], &mask, 8).unwrap(), [[1, 0, 3, 3], [4, 3, 2, 2]]);
        assert!(alpha_rects([7, 5], &mask, 10).unwrap_err().contains("No alpha"));
        let checker: Vec<_> = (0..10_000).map(|i| if (i / 100 + i % 100) % 2 == 0 { 255 } else { 0 }).collect();
        assert!(alpha_rects([100, 100], &checker, 1).unwrap_err().contains("4096"));
    }
}
