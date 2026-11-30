use super::*;
use crate::rect_layout::RectTransformSpec;

fn rect(x: f32, y: f32, width: f32, height: f32) -> CanvasRect {
    CanvasRect { min: [x, -(y + height)], max: [x + width, -y] }
}

fn config(kind: LayoutKind) -> LayoutConfig {
    LayoutConfig { kind, padding: [0.0; 4], alignment: [0.0; 2] }
}

fn item(min: [f32; 2], preferred: [f32; 2], flexible: [Option<f32>; 2]) -> LayoutItem {
    LayoutItem { measure: LayoutMeasure { min, preferred }, authored_size: preferred, flexible }
}

#[test]
fn main_axis_allocates_minimum_interpolated_and_weighted_sizes() {
    let linear = LinearLayout { spacing: 10.0, ..Default::default() };
    let layout = LayoutConfig { padding: [5.0, 7.0, 11.0, 13.0], ..config(LayoutKind::Horizontal(linear)) };
    let items = [
        item([20.0, 4.0], [40.0, 18.0], [Some(2.0), None]),
        item([40.0, 6.0], [80.0, 14.0], [Some(1.0), None]),
    ];
    assert_eq!(measure(layout, &items), LayoutMeasure { min: [82.0, 30.0], preferred: [142.0, 42.0] });
    for (width, [first, second]) in [(52.0, [20.0, 40.0]), (82.0, [20.0, 40.0]), (112.0, [30.0, 60.0]), (142.0, [40.0, 80.0]), (172.0, [60.0, 90.0])] {
        let arranged = arrange(layout, rect(0.0, 0.0, width, 60.0), &items);
        assert_eq!(arranged.inner, rect(5.0, 11.0, width - 12.0, 36.0));
        assert_eq!(arranged.slots, [rect(5.0, 11.0, first, 18.0), rect(15.0 + first, 11.0, second, 14.0)]);
        assert_eq!(arranged.content, rect(5.0, 11.0, first + 10.0 + second, 18.0));
    }
}

#[test]
fn explicit_zero_weight_overrides_force_expand_on_both_axes() {
    let linear = LinearLayout { child_force_expand_width: true, child_force_expand_height: true, ..Default::default() };
    let layout = LayoutConfig { alignment: [0.0, 0.5], ..config(LayoutKind::Horizontal(linear)) };
    let items = [item([5.0, 8.0], [20.0, 12.0], [Some(0.0); 2]), item([5.0, 8.0], [20.0, 12.0], [None; 2])];
    let parent = rect(0.0, 0.0, 100.0, 40.0);
    assert_eq!(arrange(layout, parent, &items).slots, [rect(0.0, 14.0, 20.0, 12.0), rect(20.0, 0.0, 80.0, 40.0)]);
}

#[test]
fn cross_axis_preferred_is_capped_and_minimum_can_overflow() {
    let layout = config(LayoutKind::Horizontal(LinearLayout::default()));
    let items = [
        item([20.0, 5.0], [20.0, 30.0], [None; 2]),
        item([20.0, 25.0], [20.0, 1.0], [None, Some(0.0)]),
        item([20.0, 5.0], [20.0, 8.0], [None, Some(2.0)]),
    ];
    let arranged = arrange(layout, rect(0.0, 0.0, 80.0, 20.0), &items);
    assert_eq!(arranged.slots, [rect(0.0, 0.0, 20.0, 20.0), rect(20.0, 0.0, 20.0, 25.0), rect(40.0, 0.0, 20.0, 20.0)]);
    assert_eq!(arranged.content, rect(0.0, 0.0, 60.0, 25.0));
}

#[test]
fn uncontrolled_axes_use_the_full_parent_authored_solution() {
    let linear = LinearLayout {
        spacing: 5.0, child_control_width: false, child_control_height: false,
        child_force_expand_width: true, child_force_expand_height: true, ..Default::default()
    };
    let layout = LayoutConfig { padding: [10.0; 4], alignment: [0.0, 1.0], ..config(LayoutKind::Horizontal(linear)) };
    let parent = rect(10.0, 20.0, 120.0, 80.0);
    let stretch = RectTransformSpec { anchor_min: [0.0; 2], anchor_max: [1.0, 0.0], size_delta: [-75.0, 20.0], ..Default::default() };
    let mut first = item([100.0; 2], [200.0; 2], [Some(3.0); 2]);
    first.authored_size = stretch.solve(parent).size().to_array();
    let mut second = first;
    second.authored_size = [20.0, 16.0];
    let items = [first, second];
    assert_eq!(measure(layout, &items), LayoutMeasure { min: [90.0, 40.0], preferred: [90.0, 40.0] });
    assert_eq!(arrange(layout, parent, &items).slots, [rect(20.0, 70.0, 45.0, 20.0), rect(70.0, 74.0, 20.0, 16.0)]);
}

#[test]
fn nine_point_alignment_applies_to_main_group_and_individual_cross_axes() {
    let layout = config(LayoutKind::Horizontal(LinearLayout::default()));
    let items = [item([0.0; 2], [20.0, 10.0], [None; 2]), item([0.0; 2], [30.0, 20.0], [None; 2])];
    for x in [0.0, 0.5, 1.0] {
        for y in [0.0, 0.5, 1.0] {
            let arranged = arrange(LayoutConfig { alignment: [x, y], ..layout }, rect(0.0, 0.0, 100.0, 60.0), &items);
            assert_eq!(arranged.slots, [rect(50.0 * x, 50.0 * y, 20.0, 10.0), rect(50.0 * x + 20.0, 40.0 * y, 30.0, 20.0)]);
        }
    }
}

#[test]
fn reverse_changes_slot_coordinates_and_preserves_input_indices() {
    let linear = LinearLayout { spacing: 5.0, ..Default::default() };
    let parent = rect(12.0, 14.0, 100.0, 100.0);
    let items = [item([0.0; 2], [12.0, 20.0], [None; 2]), item([0.0; 2], [16.0, 30.0], [None; 2])];
    let normal = LayoutConfig { alignment: [1.0; 2], ..config(LayoutKind::Vertical(linear)) };
    let reverse = LayoutConfig { kind: LayoutKind::Vertical(LinearLayout { reverse_arrangement: true, ..linear }), ..normal };
    let before = arrange(normal, parent, &items);
    let after = arrange(reverse, parent, &items);
    assert_eq!(before.slots, [rect(100.0, 59.0, 12.0, 20.0), rect(96.0, 84.0, 16.0, 30.0)]);
    assert_eq!(after.slots, [rect(100.0, 94.0, 12.0, 20.0), rect(96.0, 59.0, 16.0, 30.0)]);
    assert_eq!(before.content, after.content);
}

#[test]
fn fixed_grid_constraints_use_occupied_span_and_either_fill_axis() {
    let grid = GridLayout { cell_size: [10.0, 8.0], spacing: [2.0, 3.0], constraint: GridConstraint::FixedColumnCount(2), ..Default::default() };
    let center = LayoutConfig { alignment: [0.5; 2], ..config(LayoutKind::Grid(grid)) };
    let parent = rect(0.0, 0.0, 100.0, 50.0);
    let items = [item([100.0; 2], [200.0; 2], [Some(5.0); 2]); 5];
    let horizontal = arrange(center, parent, &items);
    assert_eq!(horizontal.grid, Some([2, 3]));
    assert_eq!(horizontal.content, rect(39.0, 10.0, 22.0, 30.0));
    assert_eq!(horizontal.slots[4], rect(39.0, 32.0, 10.0, 8.0));
    assert_eq!(measure(center, &items), LayoutMeasure { min: [22.0, 30.0], preferred: [22.0, 30.0] });

    let fixed_rows = GridLayout { start_axis: GridStartAxis::Vertical, constraint: GridConstraint::FixedRowCount(2), ..grid };
    let vertical = arrange(config(LayoutKind::Grid(fixed_rows)), parent, &items);
    assert_eq!(vertical.grid, Some([3, 2]));
    assert_eq!(vertical.slots, [rect(0.0, 0.0, 10.0, 8.0), rect(0.0, 11.0, 10.0, 8.0), rect(12.0, 0.0, 10.0, 8.0), rect(12.0, 11.0, 10.0, 8.0), rect(24.0, 0.0, 10.0, 8.0)]);
    for (constraint, used) in [(GridConstraint::FixedColumnCount(u32::MAX), [5, 1]), (GridConstraint::FixedRowCount(u32::MAX), [1, 5])] {
        let arranged = arrange(config(LayoutKind::Grid(GridLayout { constraint, ..grid })), parent, &items);
        assert_eq!(arranged.grid, Some(used));
    }
}

#[test]
fn grid_corners_reflect_indices_within_the_occupied_span() {
    let grid = GridLayout { cell_size: [10.0, 8.0], spacing: [2.0, 3.0], constraint: GridConstraint::FixedColumnCount(2), ..Default::default() };
    let items = [LayoutItem::default(); 3];
    for (start_corner, [x, y]) in [
        (GridStartCorner::UpperLeft, [0.0, 0.0]), (GridStartCorner::UpperRight, [12.0, 0.0]),
        (GridStartCorner::LowerLeft, [0.0, 11.0]), (GridStartCorner::LowerRight, [12.0, 11.0]),
    ] {
        let layout = config(LayoutKind::Grid(GridLayout { start_corner, ..grid }));
        let arranged = arrange(layout, rect(0.0, 0.0, 100.0, 50.0), &items);
        assert_eq!(arranged.slots, [rect(x, y, 10.0, 8.0), rect(12.0 - x, y, 10.0, 8.0), rect(x, 11.0 - y, 10.0, 8.0)]);
    }
}

#[test]
fn flexible_grid_reflows_on_both_axes_and_measures_without_a_viewport() {
    let grid = GridLayout { cell_size: [100.0, 60.0], spacing: [10.0; 2], ..Default::default() };
    let layout = LayoutConfig { padding: [10.0; 4], ..config(LayoutKind::Grid(grid)) };
    let items = [LayoutItem::default(); 5];
    assert_eq!(measure(layout, &items), LayoutMeasure { min: [120.0, 80.0], preferred: [560.0, 80.0] });
    for (width, height, counts, last) in [
        (580.0, 250.0, [5, 1], rect(480.0, 90.0, 100.0, 60.0)),
        (340.0, 190.0, [3, 2], rect(150.0, 160.0, 100.0, 60.0)),
        (340.0, 100.0, [3, 2], rect(150.0, 160.0, 100.0, 60.0)),
    ] {
        let arranged = arrange(layout, rect(30.0, 80.0, width, height), &items);
        assert_eq!(arranged.grid, Some(counts));
        assert_eq!(arranged.slots[4], last);
    }
    let vertical = LayoutConfig { kind: LayoutKind::Grid(GridLayout { start_axis: GridStartAxis::Vertical, ..grid }), ..layout };
    assert_eq!(measure(vertical, &items).preferred, [120.0, 360.0]);
    let wrapped = arrange(vertical, rect(30.0, 80.0, 340.0, 150.0), &items);
    assert_eq!(wrapped.grid, Some([3, 2]));
    assert_eq!(wrapped.slots[4], rect(260.0, 90.0, 100.0, 60.0));
    let below_cell = arrange(layout, rect(30.0, 80.0, 50.0, 50.0), &items);
    assert_eq!(below_cell.grid, Some([1, 5]));
    assert_eq!(below_cell.content, rect(40.0, 90.0, 100.0, 340.0));
}

#[test]
fn nested_fixture_matches_viewport_and_activation_geometry() {
    let root = LayoutConfig {
        padding: [10.0; 4],
        ..config(LayoutKind::Vertical(LinearLayout { spacing: 10.0, child_force_expand_width: true, ..Default::default() }))
    };
    let header = LayoutConfig {
        padding: [8.0, 8.0, 4.0, 4.0], alignment: [0.0, 0.5],
        ..config(LayoutKind::Horizontal(LinearLayout { spacing: 8.0, child_force_expand_height: true, ..Default::default() }))
    };
    let a = item([80.0, 0.0], [100.0, 0.0], [Some(0.0), None]);
    let spacer = item([40.0, 0.0], [40.0, 0.0], [Some(1.0), None]);
    let b = item([80.0, 0.0], [80.0, 0.0], [Some(0.0), None]);
    let all_header_items = [a, a, spacer, b];
    let initial_header_items = [a, spacer, b];
    let root_items = [item([0.0, 40.0], [0.0, 40.0], [None; 2]), item([0.0, 80.0], [0.0, 180.0], [None, Some(1.0)])];
    for (width, height, grid_height, spacer_width) in [(640.0, 360.0, 250.0, 368.0), (400.0, 300.0, 190.0, 128.0), (400.0, 210.0, 100.0, 128.0)] {
        let arranged = arrange(root, rect(20.0, 20.0, width - 40.0, height - 40.0), &root_items);
        assert_eq!(arranged.slots, [rect(30.0, 30.0, width - 60.0, 40.0), rect(30.0, 80.0, width - 60.0, grid_height)]);
        let initial = arrange(header, arranged.slots[0], &initial_header_items);
        let button_b = rect(width - 118.0, 34.0, 80.0, 32.0);
        assert_eq!(initial.slots, [rect(38.0, 34.0, 100.0, 32.0), rect(146.0, 34.0, spacer_width, 32.0), button_b]);
        if width == 640.0 {
            let active = arrange(header, arranged.slots[0], &all_header_items);
            assert_eq!(active.slots, [initial.slots[0], rect(146.0, 34.0, 100.0, 32.0), rect(254.0, 34.0, 260.0, 32.0), button_b]);
        }
    }
}

#[test]
fn empty_containers_measure_padding_and_arrange_without_spacing() {
    let linear = LinearLayout { spacing: 20.0, ..Default::default() };
    let grid = GridLayout { constraint: GridConstraint::FixedRowCount(4), ..Default::default() };
    for kind in [LayoutKind::Horizontal(linear), LayoutKind::Vertical(linear), LayoutKind::Grid(grid)] {
        let layout = LayoutConfig { padding: [3.0, 4.0, 5.0, 6.0], alignment: [1.0; 2], kind };
        assert_eq!(measure(layout, &[]), LayoutMeasure { min: [7.0, 11.0], preferred: [7.0, 11.0] });
        let arranged = arrange(layout, rect(10.0, 20.0, 40.0, 50.0), &[]);
        assert!(arranged.slots.is_empty());
        assert_eq!(arranged.inner, rect(13.0, 25.0, 33.0, 39.0));
        assert_eq!(arranged.content, rect(13.0, 25.0, 0.0, 0.0));
        assert_eq!(arranged.grid, matches!(kind, LayoutKind::Grid(_)).then_some([0, 0]));
    }
}

#[test]
fn invalid_inputs_clamp_without_creating_nan_or_negative_extents() {
    let grid = GridLayout {
        cell_size: [f32::NAN, -3.0], spacing: [-1.0, f32::INFINITY], constraint: GridConstraint::FixedColumnCount(0),
        ..Default::default()
    };
    let layout = LayoutConfig { padding: [f32::NEG_INFINITY, -1.0, f32::NAN, -4.0], alignment: [f32::NAN, -1.0], kind: LayoutKind::Grid(grid) };
    let items = [LayoutItem::default(); 2];
    let parent = CanvasRect { min: [0.0, f32::NEG_INFINITY], max: [-1.0, f32::NAN] };
    let arranged = arrange(layout, parent, &items);
    assert_eq!(arranged.grid, Some([1, 2]));
    assert_eq!(arranged.inner, rect(0.0, 0.0, 0.0, 0.0));
    assert_eq!(arranged.slots, [rect(0.0, 0.0, 1.0, 1.0), rect(0.0, 1.0, 1.0, 1.0)]);

    let linear = LinearLayout { spacing: f32::INFINITY, child_force_expand_width: true, ..Default::default() };
    let layout = LayoutConfig { kind: LayoutKind::Horizontal(linear), ..layout };
    let items = [
        item([f32::NAN, -5.0], [8.0, f32::NEG_INFINITY], [Some(f32::INFINITY), None]),
        item([5.0, 3.0], [-3.0, f32::NAN], [Some(-1.0), None]),
    ];
    assert_eq!(measure(layout, &items), LayoutMeasure { min: [5.0, 3.0], preferred: [13.0, 3.0] });
    assert_eq!(arrange(layout, rect(0.0, 0.0, 100.0, 10.0), &items).slots, [rect(0.0, 0.0, 8.0, 0.0), rect(8.0, 0.0, 5.0, 3.0)]);
}

#[test]
fn extreme_finite_values_saturate_output_edges_and_sizes() {
    let layout = config(LayoutKind::Horizontal(LinearLayout { spacing: f32::MAX, ..Default::default() }));
    let items = [item([f32::MAX; 2], [f32::MAX; 2], [Some(f32::MAX); 2]); 3];
    let parent = CanvasRect { min: [-f32::MAX; 2], max: [f32::MAX; 2] };
    let arranged = arrange(layout, parent, &items);
    assert_eq!(measure(layout, &items), LayoutMeasure { min: [f32::MAX; 2], preferred: [f32::MAX; 2] });
    for bounds in arranged.slots.into_iter().chain([arranged.inner, arranged.content]) {
        assert!(bounds.min.into_iter().chain(bounds.max).all(f32::is_finite));
        assert!(bounds.size().to_array().into_iter().all(|size| size.is_finite() && size >= 0.0));
    }
}
