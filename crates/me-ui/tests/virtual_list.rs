use me_ui::rect_layout::CanvasRect;
use me_ui::scroll_math::ScrollMovement::{Clamped, Unrestricted};
use me_ui::virtual_list_identity::{ActiveVirtualRow, VirtualRowKeyError, reconcile_virtual_rows, validate_virtual_row_keys};
use me_ui::{VirtualListMetrics, VirtualListPadding, VirtualRowKey};

fn padded(count: usize) -> VirtualListMetrics {
    VirtualListMetrics::new(count, 40.0, 8.0, VirtualListPadding { left: 3.0, right: 5.0, top: 10.0, bottom: 10.0 }, 1, 4)
}

#[test]
fn empty_list_ignores_padding_and_has_no_visible_rows() {
    let list = padded(0);
    assert_eq!(list.content_height(), 0.0);
    assert_eq!(list.max_scroll(160.0), 0.0);
    assert_eq!(list.clamp_scroll_offset(160.0, Some(92.0), 0.0, Clamped), 0.0);
    assert_eq!(list.normalized_vertical(160.0, 0.0, Clamped), 1.0);
    assert_eq!(list.row_top_offset(0), None);
    assert_eq!(list.visible_range(160.0, 0.0), 0..0);
    assert_eq!(list.overscan_range(160.0, 0.0), 0..0);
    assert_eq!(list.max_active_rows_bound(160.0), 0);
    assert_eq!(list.max_total_instances_bound(160.0), 4);
}

#[test]
fn strict_intersection_at_row_edges_and_inside_spacing() {
    let list = padded(5);
    assert_eq!(list.content_height(), 252.0);
    assert_eq!(list.row_top_offset(4), Some(202.0));
    assert_eq!(list.row_rect(CanvasRect { min: [0.0, -252.0], max: [100.0, 0.0] }, 4), Some(CanvasRect { min: [3.0, -242.0], max: [95.0, -202.0] }));
    assert_eq!(list.visible_range(10.0, 0.0), 0..0);
    assert_eq!(list.visible_range(10.0, f32::from_bits(1)), 0..1);
    assert_eq!(list.visible_range(10.5, 0.0), 0..1);
    assert_eq!(list.visible_range(160.0, 49.5), 0..5);
    assert_eq!(list.visible_range(160.0, 50.0), 1..5);
    assert_eq!(list.visible_range(160.0, 42.0), 0..4);
    assert_eq!(list.visible_range(160.0, 42.5), 0..5);
    assert_eq!(list.visible_range(8.0, 50.0), 0..0);
    assert_eq!(list.overscan_range(8.0, 50.0), 0..2);
    assert_eq!(list.visible_range(8.5, 50.0), 1..2);
    assert_eq!(list.visible_range(40.0, 202.0), 4..5);
    assert_eq!(list.visible_range(1.0, 241.5), 4..5);
    assert_eq!(list.visible_range(10.0, 242.0), 0..0);
    assert_eq!(list.visible_range(f32::from_bits(1), 202.0), 4..5);
    assert_eq!(list.overscan_range(0.0, 202.0), 0..0);
}

#[test]
fn non_finite_and_extreme_inputs_produce_bounded_results() {
    let list = VirtualListMetrics::new(usize::MAX, f32::NAN, f32::INFINITY, VirtualListPadding {
        left: -0.0, right: f32::NEG_INFINITY, top: f32::NAN, bottom: f32::MAX,
    }, u32::MAX, u32::MAX);
    assert_eq!(list.content_height(), 4_816_384.0);
    assert_eq!(list.row_top_offset(0).unwrap().to_bits(), 0.0f32.to_bits());
    assert_eq!(list.row_top_offset(100_000), None);
    assert_eq!(list.visible_range(48.0, f32::INFINITY), 0..1);
    assert_eq!(list.visible_range(f32::NAN, 0.0), 0..0);
    assert_eq!(list.overscan_range(f32::INFINITY, 0.0), 0..0);
    assert_eq!(list.overscan_range(48.0, f32::MAX), 0..0);
    assert_eq!(list.overscan_range(48.0, f32::MIN), 0..0);
    assert_eq!(list.visible_range(f32::MAX, f32::MIN), 0..0);
    assert_eq!(list.max_active_rows_bound(f32::MAX), 100_000);
    assert_eq!(list.max_total_instances_bound(f32::INFINITY), 64);
    assert_eq!(list.clamp_scroll_offset(48.0, Some(f32::NAN), f32::NAN, Clamped), 0.0);
    assert_eq!(list.clamp_scroll_offset(48.0, None, f32::MIN, Unrestricted), f32::MAX);
    assert_eq!(list.normalized_vertical(48.0, f32::NAN, Unrestricted), 1.0);
    let rect = list.row_rect(CanvasRect { min: [f32::NAN, 0.0], max: [f32::INFINITY, f32::NEG_INFINITY] }, 0).unwrap();
    assert!(rect.min.into_iter().chain(rect.max).all(f32::is_finite));
}

#[test]
fn scroll_reclamps_in_the_same_frame_and_follows_rows_by_minimum_distance() {
    let large = padded(100);
    let list = padded(5);
    let bottom = large.clamp_scroll_offset(160.0, None, 0.0, Clamped);
    assert_eq!(bottom, 4652.0);
    let shrunk = list.clamp_scroll_offset(160.0, Some(bottom), 1.0, Clamped);
    assert_eq!(shrunk, 92.0);
    assert_eq!(list.normalized_vertical(160.0, shrunk, Clamped), 0.0);
    assert_eq!(list.visible_range(160.0, shrunk), 1..5);
    assert_eq!(padded(2).clamp_scroll_offset(160.0, Some(shrunk), 0.0, Clamped), 0.0);
    assert_eq!(list.clamp_scroll_offset(200.0, Some(shrunk), 1.0, Clamped), 52.0);
    assert_eq!(large.clamp_scroll_offset(160.0, Some(72.0), 1.0, Clamped), 72.0);
    assert_eq!(list.clamp_scroll_offset(160.0, None, 0.5, Clamped), 46.0);
    assert_eq!(list.clamp_scroll_offset(160.0, Some(-92.0), 0.0, Unrestricted), -92.0);
    assert_eq!(list.normalized_vertical(160.0, -92.0, Unrestricted), 2.0);
    assert_eq!(list.ensure_row_visible(160.0, 0.0, 4), 82.0);
    assert_eq!(list.ensure_row_visible(160.0, 92.0, 0), 10.0);
    assert_eq!(list.ensure_row_visible(160.0, 36.0, 1), 36.0);
    assert_eq!(list.ensure_row_visible(20.0, 30.0, 0), 30.0);
}

#[test]
fn row_keys_validate_utf8_byte_length_and_exact_uniqueness() {
    let key = |text: &str| VirtualRowKey(text.to_owned());
    assert_eq!(VirtualRowKey::for_index(7).0, "row_0007");
    assert_eq!(VirtualRowKey::for_index(10_000).0, "row_10000");
    assert!(key(&"é".repeat(128)).is_valid());
    for invalid in [key(""), key("\0"), key(&"é".repeat(129))] {
        assert_eq!(validate_virtual_row_keys([&key("a"), &invalid]), Err(VirtualRowKeyError::InvalidKey { index: 1 }));
    }
    let distinct = [key("a"), key(" a "), key("é"), key("e\u{301}")];
    assert_eq!(validate_virtual_row_keys(&distinct), Ok(()));
    assert_eq!(validate_virtual_row_keys(distinct.iter().chain([&distinct[1]])), Err(VirtualRowKeyError::DuplicateKey { index: 4 }));
    let capped: Vec<_> = (0..=100_000).map(VirtualRowKey::for_index).collect();
    assert_eq!(validate_virtual_row_keys(&capped), Err(VirtualRowKeyError::TooManyItems));
}

#[test]
fn same_window_reorder_keeps_every_slot_and_leaves_the_pool_untouched() {
    let keys = [0, 1, 2].map(VirtualRowKey::for_index);
    let active = [0, 1, 2].map(|index| ActiveVirtualRow { index, key: &keys[index], slot: 10 + index });
    let plan = reconcile_virtual_rows(&active, &[3, 4], [2, 0, 1].map(|i| &keys[i]).into_iter().enumerate(), 4);
    assert_eq!(plan.retained, [(0, 12), (1, 10), (2, 11)]);
    assert!(plan.released.is_empty() && plan.bindings.is_empty() && plan.trimmed.is_empty());
    assert_eq!(plan.free_pool, [3, 4]);
}

#[test]
fn releases_all_old_slots_before_binding_and_trims_oldest_first() {
    let keys = [0, 1, 2, 3].map(VirtualRowKey::for_index);
    let active = [0, 2, 1].map(|index| ActiveVirtualRow { index, key: &keys[index], slot: 10 + index });
    let plan = reconcile_virtual_rows(&active, &[3, 4], [(0, &keys[3]), (1, &keys[1])], 2);
    assert_eq!(plan.released, [12, 10]);
    assert_eq!(plan.retained, [(1, 11)]);
    assert_eq!(plan.bindings, [(0, Some(10))]);
    assert_eq!(plan.trimmed, [3]);
    assert_eq!(plan.free_pool, [4, 12]);
}

#[test]
fn ten_thousand_rows_stay_within_pool_bounds_at_seven_pixel_steps() {
    let keys: Vec<_> = (0..10_000).map(VirtualRowKey::for_index).collect();
    let list = VirtualListMetrics::new(keys.len(), 50.0, 10.0, VirtualListPadding::default(), 1, 4);
    assert_eq!(list.content_height(), 599_990.0);
    assert_eq!(list.max_scroll(300.0), 599_690.0);
    assert_eq!(list.max_active_rows_bound(300.0), 8);
    assert_eq!(list.max_total_instances_bound(300.0), 12);

    let mut active = Vec::new();
    let mut free = Vec::new();
    let mut next_slot = 0;
    let mut peak = (0usize, 0usize);
    for offset in (0..=599_690).step_by(7) {
        let window = list.overscan_range(300.0, offset as f32);
        let plan = reconcile_virtual_rows(&active, &free, window.clone().map(|i| (i, &keys[i])), 4);
        active = plan.retained.into_iter().chain(plan.bindings.into_iter().map(|(index, slot)| {
            (index, slot.unwrap_or_else(|| { next_slot += 1; next_slot }))
        })).map(|(index, slot)| ActiveVirtualRow { index, key: &keys[index], slot }).collect();
        free = plan.free_pool;
        assert_eq!(active.len(), window.len(), "offset {offset}");
        let total = active.len() + free.len();
        assert!(active.len() <= 8 && free.len() <= 4 && total <= 12, "offset {offset}");
        peak = (peak.0.max(active.len()), peak.1.max(total));
    }
    assert_eq!(peak, (8, 8));
    assert_eq!(next_slot, 8);
    assert!(active.iter().any(|row| row.index == 9999));
}
