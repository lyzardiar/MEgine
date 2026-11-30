use super::*;
use NavDirection::*;

fn candidate(id: u32, canvas_priority: i32, hierarchy_order: usize, x: f32, y: f32, width: f32, height: f32) -> FocusCandidate<u32, i32> {
    FocusCandidate { id, rect: UiRect { x, y, width, height }, canvas_priority, hierarchy_order, stable_id: u64::from(id) }
}

#[test]
fn symmetric_fixture_selects_tie_left_before_hierarchy_order() {
    let hub = candidate(12, 0, 1, 220.0, 192.0, 160.0, 56.0);
    let right = candidate(13, 0, 2, 320.0, 312.0, 160.0, 56.0);
    let left = candidate(14, 0, 3, 120.0, 312.0, 160.0, 56.0);
    let expected = Some(DirectionalScore { score: -114.0, distance_squared: 24_400.0 });
    assert_eq!(directional_score(hub.rect, left.rect, Down), expected);
    assert_eq!(directional_score(hub.rect, right.rect, Down), expected);
    for candidates in [[right, hub, left], [left, hub, right]] {
        assert_eq!(directional_neighbor(&hub, &candidates, Down, DirectionalNavigation::Automatic), Some(left.id));
    }
}

#[test]
fn directional_score_obeys_the_closed_cone_and_forward_entry() {
    let source = candidate(1, 0, 0, 0.0, 0.0, 10.0, 10.0).rect;
    let boundary = candidate(2, 0, 0, 20.0, 20.0, 10.0, 10.0).rect;
    let outside = UiRect { x: 20.01, ..boundary };
    let overlapping = UiRect { x: 7.0, y: 6.0, ..boundary };
    let behind_entry = UiRect { y: 4.0, ..overlapping };
    assert_eq!(directional_score(source, boundary, Down), Some(DirectionalScore { score: -45.0, distance_squared: 800.0 }));
    assert_eq!(directional_score(source, outside, Down), None);
    assert_eq!(directional_score(source, boundary, Up), None);
    assert!(directional_score(source, overlapping, Down).is_some());
    assert_eq!(directional_score(source, behind_entry, Down), None);
    assert!(directional_score(boundary, source, Left).is_some());
}

#[test]
fn score_pool_uses_distance_then_hierarchy_and_stable_id() {
    let source = candidate(1, 0, 0, 0.0, 0.0, 10.0, 10.0);
    let center = candidate(2, 0, 1, 0.0, 30.0, 10.0, 10.0);
    let near = candidate(3, 0, 2, 4.0, 28.00005, 10.0, 10.0);
    let lower_score = candidate(4, 0, 0, 6.0, 27.0002, 10.0, 10.0);
    let compare = |candidates: &[FocusCandidate<u32, i32>]| directional_neighbor(&source, candidates, Down, DirectionalNavigation::Automatic);
    assert_eq!(compare(&[lower_score, near, center]), Some(near.id));
    assert_eq!(compare(&[lower_score, center]), Some(center.id));

    let earlier = FocusCandidate { id: 5, hierarchy_order: 1, stable_id: 9, ..near };
    let lower_stable = FocusCandidate { id: 6, stable_id: 8, ..earlier };
    assert_eq!(compare(&[near, earlier, lower_stable]), Some(lower_stable.id));
}

#[test]
fn tab_order_uses_fixed_row_anchors_and_both_steps_are_exact_inverses() {
    let a = candidate(1, 0, 0, 40.0, 10.0, 10.0, 10.0);
    let b = candidate(2, 0, 1, 20.0, 10.5, 10.0, 10.0);
    let c = candidate(3, 0, 2, 0.0, 10.75, 10.0, 10.0);
    let top_canvas = candidate(4, 1, 3, 0.0, 100.0, 10.0, 10.0);
    let clipped_out = candidate(5, 2, 4, 0.0, 0.0, 0.0, 10.0);
    let invalid = candidate(6, 2, 5, 0.0, f32::NAN, 10.0, 10.0);
    let order = tab_order(&[c, clipped_out, a, top_canvas, b, invalid]);
    assert_eq!(order, [4, 2, 1, 3]);
    for id in order.iter().copied() {
        assert_eq!(tab_step(&order, tab_step(&order, Some(id), false), true), Some(id));
        assert_eq!(tab_step(&order, tab_step(&order, Some(id), true), false), Some(id));
    }
    assert_eq!(tab_step(&order, None, false), Some(top_canvas.id));
    assert_eq!(tab_step(&order, None, true), Some(c.id));
    assert_eq!(tab_step::<u32>(&[], None, true), None);
}

#[test]
fn wrap_only_uses_the_opposite_extreme_of_the_enabled_axis() {
    let source = candidate(1, 0, 0, 100.0, 10.0, 10.0, 10.0);
    let nearby = candidate(2, 0, 1, 70.0, 10.0, 10.0, 10.0);
    let edge = candidate(3, 0, 2, 10.0, 10.0, 10.0, 10.0);
    let off_axis = candidate(4, 0, 3, 0.0, 50.0, 10.0, 10.0);
    let candidates = [nearby, edge, off_axis];
    let horizontal = DirectionalNavigation::Horizontal { wrap_around: true };
    assert_eq!(directional_neighbor(&source, &candidates, Right, horizontal), Some(edge.id));
    assert_eq!(directional_neighbor(&source, &candidates, Left, horizontal), Some(nearby.id));
    assert_eq!(directional_neighbor(&source, &candidates, Down, horizontal), None);
    assert_eq!(directional_neighbor(&source, &candidates, Right, DirectionalNavigation::Automatic), None);
    let vertical = DirectionalNavigation::Vertical { wrap_around: true };
    let vertical_a = candidate(5, 0, 1, 100.0, -20.0, 10.0, 10.0);
    let vertical_b = candidate(6, 0, 2, 100.0, -80.0, 10.0, 10.0);
    assert_eq!(directional_neighbor(&source, &[vertical_a, vertical_b], Down, vertical), Some(vertical_b.id));
}
