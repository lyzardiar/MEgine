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
    let cross = 1 - main;
    let mut min = [0.0_f64; 2];
    let mut preferred = [0.0_f64; 2];
    min[main] = linear.total_spacing(items.len());
    preferred[main] = min[main];
    for item in items {
        let main_item = linear.item_axis(item, main);
        let cross_item = linear.item_axis(item, cross);
        min[main] += main_item.min;
        preferred[main] += main_item.preferred;
        min[cross] = min[cross].max(cross_item.min);
        preferred[cross] = preferred[cross].max(cross_item.preferred);
    }
    [min, preferred]
}

fn arrange_linear(linear: LinearLayout, main: usize, origin: [f64; 2], inner: [f64; 2], alignment: [f64; 2], items: &[LayoutItem]) -> Vec<CanvasRect> {
    let cross = 1 - main;
    let spacing = nonnegative(linear.spacing);
    let available = inner[main] - linear.total_spacing(items.len());
    let (min, preferred, weight) = items.iter().map(|item| linear.item_axis(item, main)).fold(
        (0.0, 0.0, 0.0),
        |(min, preferred, weight), item| (min + item.min, preferred + item.preferred, weight + item.flexible),
    );
    let blend = ((available - min) / (preferred - min).max(1e-6)).clamp(0.0, 1.0);
    let extra = (available - preferred).max(0.0);
    let mut cursor = origin[main] + if weight > 0.0 { 0.0 } else { extra * alignment[main] };
    let mut slots = vec![canvas_rect(origin, [0.0; 2]); items.len()];
    for step in 0..items.len() {
        let index = if linear.reverse_arrangement { items.len() - 1 - step } else { step };
        let along = linear.item_axis(&items[index], main);
        let across = linear.item_axis(&items[index], cross);
        let mut size = [0.0; 2];
        size[main] = if available <= preferred {
            along.min + blend * (along.preferred - along.min)
        } else {
            along.preferred + if weight > 0.0 { extra * (along.flexible / weight) } else { 0.0 }
        };
        size[cross] = if across.flexible > 0.0 { inner[cross] } else { across.preferred.min(inner[cross]) }.max(across.min);
        let mut position = origin;
        position[main] = cursor;
        position[cross] += (inner[cross] - size[cross]) * alignment[cross];
        slots[index] = canvas_rect(position, size);
        cursor += size[main] + spacing;
    }
    slots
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
