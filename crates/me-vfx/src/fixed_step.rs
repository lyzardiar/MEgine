use std::fmt;

pub(crate) const MIN_FIXED_DT: f64 = 0.0001;
pub(crate) const MAX_FIXED_DT: f64 = 0.25;

#[inline]
pub(crate) fn is_valid_fixed_step(fixed_dt: f64) -> bool {
    (MIN_FIXED_DT..=MAX_FIXED_DT).contains(&fixed_dt)
}

#[inline]
pub(crate) fn fmt_invalid_fixed_step(f: &mut fmt::Formatter<'_>, dt: f64) -> fmt::Result {
    write!(f, "particle fixed step must be in [{MIN_FIXED_DT}, {MAX_FIXED_DT}] seconds, got {dt}")
}
