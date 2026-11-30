use me_ecs::{Component, LocalTransform, WorldTransform};

/// Sorts a world-space 2D subtree as a unit while preserving transform inheritance.
#[derive(Component, Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SortingGroup {
    pub enabled: bool,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub sort_at_root: bool,
}

impl Default for SortingGroup {
    fn default() -> Self { Self { enabled: true, sorting_layer: "Default".into(), order_in_layer: 0, sort_at_root: false } }
}
