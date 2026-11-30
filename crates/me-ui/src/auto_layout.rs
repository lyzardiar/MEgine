//! Pure Canvas container measurement and slot placement.

use crate::rect_layout::CanvasRect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutConfig {
    /// Insets in left, right, top, bottom order.
    pub padding: [f32; 4],
    /// Alignment along X and Y, measured from the left and top.
    pub alignment: [f32; 2],
    pub kind: LayoutKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayoutKind {
    Horizontal(LinearLayout),
    Vertical(LinearLayout),
    Grid(GridLayout),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearLayout {
    pub spacing: f32,
    pub reverse_arrangement: bool,
    pub child_control_width: bool,
    pub child_control_height: bool,
    pub child_force_expand_width: bool,
    pub child_force_expand_height: bool,
}

impl Default for LinearLayout {
    fn default() -> Self {
        Self { spacing: 0.0, reverse_arrangement: false, child_control_width: true, child_control_height: true, child_force_expand_width: false, child_force_expand_height: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridStartCorner {
    #[default]
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridStartAxis {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridConstraint {
    #[default]
    Flexible,
    FixedColumnCount(u32),
    FixedRowCount(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLayout {
    pub cell_size: [f32; 2],
    pub spacing: [f32; 2],
    pub start_corner: GridStartCorner,
    pub start_axis: GridStartAxis,
    pub constraint: GridConstraint,
}

impl Default for GridLayout {
    fn default() -> Self {
        Self { cell_size: [100.0; 2], spacing: [0.0; 2], start_corner: GridStartCorner::default(), start_axis: GridStartAxis::default(), constraint: GridConstraint::default() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutMeasure {
    pub min: [f32; 2],
    pub preferred: [f32; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutItem {
    pub measure: LayoutMeasure,
    /// For uncontrolled axes, the caller supplies the authored extent. During
    /// arrangement this is the RectTransform size solved against the full parent.
    pub authored_size: [f32; 2],
    pub flexible: [Option<f32>; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutArrangement {
    /// Y-up rectangles in input order, even when visual arrangement is reversed.
    pub slots: Vec<CanvasRect>,
    pub inner: CanvasRect,
    /// Bounds of the placed slots, including any overflow.
    pub content: CanvasRect,
    /// Occupied columns and rows. An empty grid reports `Some([0, 0])`.
    pub grid: Option<[usize; 2]>,
}

/// Measure a group from its participating children without a parent-size feedback pass.
pub fn measure(config: LayoutConfig, items: &[LayoutItem]) -> LayoutMeasure {
    let [left, right, top, bottom] = config.padding.map(nonnegative);
    let padding = [left + right, top + bottom];
    let [min, preferred] = match config.kind {
        LayoutKind::Horizontal(linear) => linear_measure(linear, 0, items),
        LayoutKind::Vertical(linear) => linear_measure(linear, 1, items),
        LayoutKind::Grid(grid) => {
            let preferred = grid.span(grid.used_counts(items.len(), None));
            // Flexible grids can reflow starting at a single cell. Their preferred
            // size describes an unwrapped line on the selected fill axis.
            let min = if grid.constraint == GridConstraint::Flexible && !items.is_empty() { grid.cell() } else { preferred };
            [min, preferred]
        }
    };
    LayoutMeasure {
        min: std::array::from_fn(|axis| finite_f32(min[axis] + padding[axis])),
        preferred: std::array::from_fn(|axis| finite_f32(preferred[axis] + padding[axis])),
    }
}

/// Arrange an ordered slice of participating children inside a resolved parent rectangle.
pub fn arrange(config: LayoutConfig, parent: CanvasRect, items: &[LayoutItem]) -> LayoutArrangement {
    let [left, right, top, bottom] = config.padding.map(nonnegative);
    let [x_min, y_min] = parent.min.map(finite);
    let [x_max, y_max] = parent.max.map(finite);
    let origin = [x_min + left, -y_max + top];
    let size = [(x_max - x_min - left - right).max(0.0), (y_max - y_min - top - bottom).max(0.0)];
    let alignment = config.alignment.map(|factor| nonnegative(factor).min(1.0));
    let inner = canvas_rect(origin, size);
    let (slots, grid) = match config.kind {
        LayoutKind::Horizontal(linear) => (arrange_linear(linear, 0, origin, size, alignment, items), None),
        LayoutKind::Vertical(linear) => (arrange_linear(linear, 1, origin, size, alignment, items), None),
        LayoutKind::Grid(grid) => {
            let counts = grid.used_counts(items.len(), Some(size));
            (arrange_grid(grid, counts, origin, size, alignment, items.len()), Some(counts))
        }
    };
    let content = slot_bounds(&slots).unwrap_or_else(|| canvas_rect(origin, [0.0; 2]));
    LayoutArrangement { slots, inner, content, grid }
}

struct AxisItem {
    min: f64,
    preferred: f64,
    flexible: f64,
}

impl LinearLayout {
    fn item_axis(self, item: &LayoutItem, axis: usize) -> AxisItem {
        let control = [self.child_control_width, self.child_control_height];
        if !control[axis] {
            let size = nonnegative(item.authored_size[axis]);
            return AxisItem { min: size, preferred: size, flexible: 0.0 };
        }
        let force_expand = [self.child_force_expand_width, self.child_force_expand_height];
        let min = nonnegative(item.measure.min[axis]);
        let preferred = nonnegative(item.measure.preferred[axis]).max(min);
        let flexible = item.flexible[axis].map_or(f64::from(u8::from(force_expand[axis])), nonnegative);
        AxisItem { min, preferred, flexible }
    }

    fn total_spacing(self, count: usize) -> f64 {
        nonnegative(self.spacing) * count.saturating_sub(1) as f64
    }
}

fn linear_measure(linear: LinearLayout, main: usize, items: &[LayoutItem]) -> [[f64; 2]; 2] {
    let [min_x, pref_x] = linear_measure_axis(linear, main, 0, items);
    let [min_y, pref_y] = linear_measure_axis(linear, main, 1, items);
    [[min_x, min_y], [pref_x, pref_y]]
}

fn arrange_linear(linear: LinearLayout, main: usize, origin: [f64; 2], inner: [f64; 2], alignment: [f64; 2], items: &[LayoutItem]) -> Vec<CanvasRect> {
    let horizontal = linear_axis(linear, main, 0, origin[0], inner[0], alignment[0], items);
    let vertical = linear_axis(linear, main, 1, origin[1], inner[1], alignment[1], items);
    horizontal.into_iter().zip(vertical).map(|((x, w), (y, h))| canvas_rect([x, y], [w, h])).collect()
}

fn linear_axis(linear: LinearLayout, main: usize, axis: usize, origin: f64, inner: f64, alignment: f64, items: &[LayoutItem]) -> Vec<(f64, f64)> {
    if axis != main {
        return items.iter().map(|item| {
            let across = linear.item_axis(item, axis);
            let size = if across.flexible > 0.0 { inner } else { across.preferred.min(inner) }.max(across.min);
            (origin + (inner - size) * alignment, size)
        }).collect();
    }
    let spacing = nonnegative(linear.spacing);
    let available = inner - linear.total_spacing(items.len());
    let (min, preferred, weight) = items.iter().map(|item| linear.item_axis(item, axis)).fold(
        (0.0, 0.0, 0.0),
        |(min, preferred, weight), item| (min + item.min, preferred + item.preferred, weight + item.flexible),
    );
    let blend = ((available - min) / (preferred - min).max(1e-6)).clamp(0.0, 1.0);
    let extra = (available - preferred).max(0.0);
    let mut cursor = origin + if weight > 0.0 { 0.0 } else { extra * alignment };
    let mut slots = vec![(0.0, 0.0); items.len()];
    for step in 0..items.len() {
        let index = if linear.reverse_arrangement { items.len() - 1 - step } else { step };
        let along = linear.item_axis(&items[index], axis);
        let size = if available <= preferred {
            along.min + blend * (along.preferred - along.min)
        } else {
            along.preferred + if weight > 0.0 { extra * (along.flexible / weight) } else { 0.0 }
        };
        slots[index] = (cursor, size);
        cursor += size + spacing;
    }
    slots
}

/// Measure one axis, optionally using the solved cross extent to reflow a flexible grid.
pub fn measure_axis(config: LayoutConfig, items: &[LayoutItem], axis: usize, grid_cross_extent: Option<f32>) -> [f32; 2] {
    let [leading, trailing] = axis_padding(config, axis);
    let [min, preferred] = match config.kind {
        LayoutKind::Horizontal(linear) => linear_measure_axis(linear, 0, axis, items),
        LayoutKind::Vertical(linear) => linear_measure_axis(linear, 1, axis, items),
        LayoutKind::Grid(grid) => {
            let inner = grid_cross_extent.map(|extent| {
                let cross = 1 - axis;
                let [leading, trailing] = axis_padding(config, cross);
                let mut size = [0.0; 2];
                size[cross] = (nonnegative(extent) - leading - trailing).max(0.0);
                size
            });
            let preferred = grid.span(grid.used_counts(items.len(), inner))[axis];
            let min = if grid.constraint == GridConstraint::Flexible && !items.is_empty() { grid.cell()[axis] } else { preferred };
            [min, preferred]
        }
    };
    [min, preferred].map(|value| finite_f32(value + leading + trailing))
}

fn axis_padding(config: LayoutConfig, axis: usize) -> [f64; 2] {
    [config.padding[axis * 2], config.padding[axis * 2 + 1]].map(nonnegative)
}

fn linear_measure_axis(linear: LinearLayout, main: usize, axis: usize, items: &[LayoutItem]) -> [f64; 2] {
    let along = axis == main;
    let spacing = if along { linear.total_spacing(items.len()) } else { 0.0 };
    items.iter().map(|item| linear.item_axis(item, axis)).fold([spacing; 2], |[min, preferred], item| {
        if along { [min + item.min, preferred + item.preferred] } else { [min.max(item.min), preferred.max(item.preferred)] }
    })
}

pub fn inner_rect(config: LayoutConfig, parent: CanvasRect) -> CanvasRect {
    let [left, right, top, bottom] = config.padding.map(nonnegative);
    let [x_min, y_min] = parent.min.map(finite);
    let [x_max, y_max] = parent.max.map(finite);
    canvas_rect([x_min + left, -y_max + top], [(x_max - x_min - left - right).max(0.0), (y_max - y_min - top - bottom).max(0.0)])
}

/// Arrange one axis of a linear group in parent-local Y-up coordinates.
pub fn arrange_linear_axis(config: LayoutConfig, parent: [f32; 2], items: &[LayoutItem], axis: usize) -> Vec<[f32; 2]> {
    let (linear, main) = match config.kind {
        LayoutKind::Horizontal(linear) => (linear, 0),
        LayoutKind::Vertical(linear) => (linear, 1),
        LayoutKind::Grid(_) => return Vec::new(),
    };
    let [min, max] = parent.map(finite);
    let [leading, trailing] = axis_padding(config, axis);
    let origin = if axis == 0 { min + leading } else { -max + leading };
    let inner = (max - min - leading - trailing).max(0.0);
    let alignment = nonnegative(config.alignment[axis]).min(1.0);
    linear_axis(linear, main, axis, origin, inner, alignment, items).into_iter().map(|(pos, size)| {
        if axis == 0 { [pos, pos + size] } else { [-pos - size, -pos] }.map(finite_f32)
    }).collect()
}

/// Select a fitted extent while leaving unconstrained axes to the caller.
pub fn fitted_size(preferred: bool, min: f32, preferred_size: f32) -> f32 {
    if preferred { preferred_size } else { min }
}

/// Resolve X-from-left and Y-from-top offsets in logical units.
pub fn fit_scroll_offset(previous: Option<[f32; 2]>, authored: [f32; 2], overflow: [f32; 2], clamped: bool) -> [f32; 2] {
    let [x, y] = authored;
    let initial = [if x.is_finite() { x } else { 0.0 }, if y.is_finite() { 1.0 - y } else { 0.0 }];
    let offset = previous.unwrap_or_else(|| std::array::from_fn(|axis| initial[axis] * overflow[axis]));
    if clamped { std::array::from_fn(|axis| offset[axis].clamp(0.0, overflow[axis])) } else { offset }
}

pub fn fit_scroll_normalized(offset: [f32; 2], overflow: [f32; 2]) -> [f32; 2] {
    [if overflow[0] > 0.0 { offset[0] / overflow[0] } else { 0.0 },
     if overflow[1] > 0.0 { 1.0 - offset[1] / overflow[1] } else { 1.0 }]
}

impl GridLayout {
    fn cell(self) -> [f64; 2] {
        self.cell_size.map(|value| if value.is_finite() && value > 0.0 { f64::from(value) } else { 1.0 })
    }

    fn used_counts(self, count: usize, inner: Option<[f64; 2]>) -> [usize; 2] {
        if count == 0 { return [0; 2]; }
        let [columns, rows] = match self.constraint {
            GridConstraint::FixedColumnCount(columns) => {
                let columns = columns.max(1) as usize;
                [columns, count.div_ceil(columns)]
            }
            GridConstraint::FixedRowCount(rows) => {
                let rows = rows.max(1) as usize;
                [count.div_ceil(rows), rows]
            }
            GridConstraint::Flexible => {
                let main = usize::from(self.start_axis == GridStartAxis::Vertical);
                let capacity = inner.map_or(count, |available| {
                    let spacing = nonnegative(self.spacing[main]);
                    (((available[main] + spacing) / (self.cell()[main] + spacing)).floor() as usize).clamp(1, count)
                });
                let mut counts = [0; 2];
                counts[main] = capacity;
                counts[1 - main] = count.div_ceil(capacity);
                counts
            }
        };
        [columns.min(count), rows.min(count)]
    }

    fn span(self, counts: [usize; 2]) -> [f64; 2] {
        let cell = self.cell();
        let spacing = self.spacing.map(nonnegative);
        std::array::from_fn(|axis| counts[axis] as f64 * cell[axis] + counts[axis].saturating_sub(1) as f64 * spacing[axis])
    }
}

fn arrange_grid(grid: GridLayout, [columns, rows]: [usize; 2], origin: [f64; 2], inner: [f64; 2], alignment: [f64; 2], count: usize) -> Vec<CanvasRect> {
    let span = grid.span([columns, rows]);
    let cell = grid.cell();
    let spacing = grid.spacing.map(nonnegative);
    let start = [origin[0] + (inner[0] - span[0]) * alignment[0], origin[1] + (inner[1] - span[1]) * alignment[1]];
    let from_right = matches!(grid.start_corner, GridStartCorner::UpperRight | GridStartCorner::LowerRight);
    let from_bottom = matches!(grid.start_corner, GridStartCorner::LowerLeft | GridStartCorner::LowerRight);
    (0..count).map(|index| {
        let (column, row) = match grid.start_axis {
            GridStartAxis::Horizontal => (index % columns, index / columns),
            GridStartAxis::Vertical => (index / rows, index % rows),
        };
        let x = if from_right { columns - 1 - column } else { column };
        let y = if from_bottom { rows - 1 - row } else { row };
        canvas_rect([start[0] + x as f64 * (cell[0] + spacing[0]), start[1] + y as f64 * (cell[1] + spacing[1])], cell)
    }).collect()
}

fn finite(value: f32) -> f64 {
    if value.is_finite() { f64::from(value) } else { 0.0 }
}

fn nonnegative(value: f32) -> f64 {
    finite(value).max(0.0)
}

const MAX_COORD: f64 = f32::MAX as f64;

fn finite_f32(value: f64) -> f32 {
    value.clamp(-MAX_COORD, MAX_COORD) as f32
}

fn canvas_rect([x, down]: [f64; 2], [width, height]: [f64; 2]) -> CanvasRect {
    let [left, right] = finite_edges(x, x + width);
    let [bottom, top] = finite_edges(-(down + height), -down);
    CanvasRect { min: [left, bottom], max: [right, top] }
}

fn finite_edges(low: f64, high: f64) -> [f32; 2] {
    let low = finite_f32(low);
    let high = finite_f32(high);
    // Keep the extent finite even when both saturated endpoints are representable.
    [low, if (high - low).is_finite() { high } else { (low + f32::MAX).next_down() }]
}

fn slot_bounds(slots: &[CanvasRect]) -> Option<CanvasRect> {
    let (&first, rest) = slots.split_first()?;
    let mut bounds = first;
    for rect in rest {
        for axis in 0..2 {
            bounds.min[axis] = bounds.min[axis].min(rect.min[axis]);
            bounds.max[axis] = bounds.max[axis].max(rect.max[axis]);
        }
    }
    for axis in 0..2 {
        [bounds.min[axis], bounds.max[axis]] = finite_edges(f64::from(bounds.min[axis]), f64::from(bounds.max[axis]));
    }
    Some(bounds)
}

#[cfg(test)]
mod tests;
