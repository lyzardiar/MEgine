//! Authored reference to the UV surface function of a MeshRenderer.
use me_base::AssetGuid;
use me_ecs::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct MeshSurfaceShaderRef {
    #[serde(default)]
    pub guid: Option<AssetGuid>,
    pub path: String,
}

#[cfg(any(not(target_arch = "wasm32"), feature = "surface-shader"))]
mod runtime;
#[cfg(any(not(target_arch = "wasm32"), feature = "surface-shader"))]
pub use runtime::{Bindings, MountedBindings};
