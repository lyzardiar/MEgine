use super::EntityRecord;
use me_physics::OneWayPlatform2D;
use serde::{Serialize, Serializer};

pub(super) fn authoring_value(record: &EntityRecord) -> Option<OneWayPlatform2D> {
    let value = record.one_way_platform_2d?;
    Some(record.one_way_platform_2d_source.filter(|source| source.sanitized() == value).unwrap_or(value))
}

pub(super) fn normalize_record(record: &mut EntityRecord) {
    let value = authoring_value(record);
    record.one_way_platform_2d_source = value.filter(|value| !value.has_valid_local_up()
        || !(1.0..=180.0).contains(&value.surface_arc_deg) || !(0.0..=4.0).contains(&value.max_penetration));
    record.one_way_platform_2d = value.map(OneWayPlatform2D::sanitized);
}

pub(super) fn needs_normalization(record: &EntityRecord) -> bool {
    record.one_way_platform_2d.is_some_and(|value| value != value.sanitized())
}

// Prefab export also serializes EntityRecord directly.
pub(super) fn serialize_platform<S: Serializer>(value: &Option<OneWayPlatform2D>, serializer: S) -> Result<S::Ok, S::Error> {
    value.map(OneWayPlatform2D::sanitized).serialize(serializer)
}
