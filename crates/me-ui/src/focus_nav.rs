//! Canvas focus geometry in Y-down physical pixels. Callers supply eligible, clipped candidates.

use crate::UiRect;
use me_platform::NavDirection;
use std::cmp::Ordering;

const ROW_TOLERANCE_PX: f64 = 0.5;
const DIRECTION_EPSILON_PX: f64 = 1e-3;
const SCORE_TOLERANCE: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusCandidate<T, C> {
    pub id: T,
    pub rect: UiRect,
    /// Greater canvas keys are visited first. Use the same full render-order key for all nodes in a canvas.
    pub canvas_priority: C,
    pub hierarchy_order: usize,
    /// The stable ordering key of the runtime ID, e.g. Entity::to_bits().
    pub stable_id: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DirectionalNavigation {
    #[default]
    Automatic,
    Horizontal { wrap_around: bool },
    Vertical { wrap_around: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalScore {
    pub score: f64,
    pub distance_squared: f64,
}

pub fn is_focus_rect(rect: UiRect) -> bool {
    rect.x.is_finite() && rect.y.is_finite() && rect.width.is_finite() && rect.height.is_finite() && rect.width > 0.0 && rect.height > 0.0
}

fn reading_order<T, C>(a: &FocusCandidate<T, C>, b: &FocusCandidate<T, C>) -> Ordering {
    a.rect.y.total_cmp(&b.rect.y)
        .then_with(|| a.rect.x.total_cmp(&b.rect.x))
        .then_with(|| a.hierarchy_order.cmp(&b.hierarchy_order))
        .then_with(|| a.stable_id.cmp(&b.stable_id))
}

/// Build the common Tab and Shift+Tab order. Each row is anchored at its first top edge.
pub fn tab_order<T: Copy, C: Ord>(candidates: &[FocusCandidate<T, C>]) -> Vec<T> {
    let mut sorted: Vec<_> = candidates.iter().filter(|candidate| is_focus_rect(candidate.rect)).collect();
    me_base::sort::sort_unstable_by(&mut sorted, |a, b| b.canvas_priority.cmp(&a.canvas_priority).then_with(|| reading_order(a, b)));
    let mut start = 0;
    while let Some(first) = sorted.get(start) {
        let priority = &first.canvas_priority;
        let anchor = f64::from(first.rect.y);
        let end = start + 1 + sorted[start + 1..].iter().take_while(|candidate| {
            &candidate.canvas_priority == priority && f64::from(candidate.rect.y) - anchor <= ROW_TOLERANCE_PX
        }).count();
        me_base::sort::sort_unstable_by(&mut sorted[start..end], |a, b| a.rect.x.total_cmp(&b.rect.x).then_with(|| reading_order(a, b)));
        start = end;
    }
    sorted.into_iter().map(|candidate| candidate.id).collect()
}

/// Step within a previously computed Tab order, including wrap and empty-focus wakeup.
pub fn tab_step<T: Copy + Eq>(order: &[T], current: Option<T>, backwards: bool) -> Option<T> {
    let Some(index) = current.and_then(|id| order.iter().position(|&item| item == id)) else {
        return if backwards { order.last().copied() } else { order.first().copied() };
    };
    let next = if backwards { index.checked_sub(1).unwrap_or(order.len() - 1) } else { (index + 1) % order.len() };
    Some(order[next])
}

#[derive(Clone, Copy)]
struct AxisRect {
    along: [f64; 2],
    across: [f64; 2],
}

impl AxisRect {
    fn new(rect: UiRect, direction: NavDirection) -> Self {
        let (x, y) = (f64::from(rect.x), f64::from(rect.y));
        let (right, bottom) = (x + f64::from(rect.width), y + f64::from(rect.height));
        match direction {
            NavDirection::Up => Self { along: [-bottom, -y], across: [x, right] },
            NavDirection::Down => Self { along: [y, bottom], across: [x, right] },
            NavDirection::Left => Self { along: [-right, -x], across: [y, bottom] },
            NavDirection::Right => Self { along: [x, right], across: [y, bottom] },
        }
    }

    fn center_along(self) -> f64 { (self.along[0] + self.along[1]) * 0.5 }

    fn side_center_offset(self, target: Self) -> f64 {
        ((target.across[0] + target.across[1]) - (self.across[0] + self.across[1])).abs() * 0.5
    }

    fn side_overlap(self, target: Self) -> f64 {
        self.across[1].min(target.across[1]) - self.across[0].max(target.across[0])
    }

    fn score_to(self, target: Self) -> Option<DirectionalScore> {
        let along_center = target.center_along() - self.center_along();
        let entry = target.along[0] - self.center_along();
        if along_center <= DIRECTION_EPSILON_PX || entry < -DIRECTION_EPSILON_PX { return None; }

        let primary_gap = target.along[0] - self.along[1];
        let overlap = self.side_overlap(target);
        let side_gap = (-overlap).max(0.0);
        if overlap <= DIRECTION_EPSILON_PX && (primary_gap <= DIRECTION_EPSILON_PX || side_gap > primary_gap) { return None; }

        let side_center = self.side_center_offset(target);
        Some(DirectionalScore {
            score: -(primary_gap.max(0.0) + 2.5 * side_gap + 0.5 * side_center),
            distance_squared: along_center * along_center + side_center * side_center,
        })
    }
}

/// Score an individual projected candidate, with half-space and closed 45-degree cone checks.
pub fn directional_score(source: UiRect, target: UiRect, direction: NavDirection) -> Option<DirectionalScore> {
    if !is_focus_rect(source) || !is_focus_rect(target) { return None; }
    AxisRect::new(source, direction).score_to(AxisRect::new(target, direction))
}

/// Search eligible geometry. None means the caller keeps focus on the source.
pub fn directional_neighbor<T: Copy + Eq, C>(
    source: &FocusCandidate<T, C>, candidates: &[FocusCandidate<T, C>], direction: NavDirection, mode: DirectionalNavigation,
) -> Option<T> {
    let wrap = match (mode, direction) {
        (DirectionalNavigation::Automatic, _) => false,
        (DirectionalNavigation::Horizontal { wrap_around }, NavDirection::Left | NavDirection::Right)
        | (DirectionalNavigation::Vertical { wrap_around }, NavDirection::Up | NavDirection::Down) => wrap_around,
        _ => return None,
    };
    if !is_focus_rect(source.rect) { return None; }
    let origin = AxisRect::new(source.rect, direction);
    let eligible = || candidates.iter().filter(|candidate| candidate.id != source.id && is_focus_rect(candidate.rect));
    let scored: Vec<_> = eligible().filter_map(|candidate| {
        origin.score_to(AxisRect::new(candidate.rect, direction)).map(|score| (candidate, score))
    }).collect();
    if let Some(max_score) = scored.iter().map(|(_, score)| score.score).max_by(f64::total_cmp) {
        return scored.into_iter().filter(|(_, score)| max_score - score.score <= SCORE_TOLERANCE)
            .min_by(|(a, a_score), (b, b_score)| a_score.distance_squared.total_cmp(&b_score.distance_squared).then_with(|| reading_order(a, b)))
            .map(|(candidate, _)| candidate.id);
    }
    if !wrap { return None; }

    // Wrap along the same lane, to the opposite extreme of the enabled axis.
    eligible().filter_map(|candidate| {
        let target = AxisRect::new(candidate.rect, direction);
        (target.center_along() < origin.center_along() - DIRECTION_EPSILON_PX && origin.side_overlap(target) > DIRECTION_EPSILON_PX)
            .then_some((candidate, target))
    }).min_by(|(a, a_rect), (b, b_rect)| a_rect.center_along().total_cmp(&b_rect.center_along())
        .then_with(|| origin.side_center_offset(*a_rect).total_cmp(&origin.side_center_offset(*b_rect)))
        .then_with(|| reading_order(a, b)))
        .map(|(candidate, _)| candidate.id)
}

#[cfg(test)]
mod tests;
