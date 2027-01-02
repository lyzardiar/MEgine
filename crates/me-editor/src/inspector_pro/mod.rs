//! Commercial Unity-parity Inspector modules (Wave 1B + Wave 3A integration).
//!
//! Provides math/multi-select expression evaluation, component presets,
//! Unity Debug Mode read-only diagnostics, Inspector search/filter toolbar,
//! retained `InspectorSubtreeCache`, extended `CompMenu_*` routing, hover tooltips,
//! component help tooltips, static flags menu, and per-field context menus.

pub(crate) mod actions;
pub(crate) mod cache;
pub(crate) mod debug_view;
pub(crate) mod expr;
pub(crate) mod extended_menu;
pub(crate) mod field_menu;
pub(crate) mod ping;
pub(crate) mod presets;
pub(crate) mod state_ext;
pub(crate) mod toolbar;
pub(crate) mod tooltip;
