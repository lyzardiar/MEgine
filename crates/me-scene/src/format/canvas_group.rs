//! Canonical author values shared by text and binary scene archives.

use super::EntityRecord;
use crate::CanvasGroup;
use me_base::canvas_group_math::normalize_group_alpha;

pub(super) fn needs_normalization(record: &EntityRecord) -> bool {
    record.ui_canvas_group.is_some_and(|group| normalize_group_alpha(group.alpha).to_bits() != group.alpha.to_bits())
}

pub(super) fn normalize_records(records: &mut [EntityRecord]) {
    for record in records {
        record.ui_canvas_group = record.ui_canvas_group.map(CanvasGroup::normalized);
    }
}
