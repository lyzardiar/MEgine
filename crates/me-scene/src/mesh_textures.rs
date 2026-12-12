//! Authored project texture sources for MeshRenderer's resident texture slots.
use bevy_ecs::prelude::Component;
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub mod runtime;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct MeshTextureRef {
    #[serde(default)]
    pub guid: Option<AssetGuid>,
    /// Project-relative path including the assets directory.
    pub path: String,
}

#[derive(Component, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct MeshTextureRefs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<MeshTextureRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<MeshTextureRef>,
}

impl MeshTextureRefs {
    pub fn get(&self, normal: bool) -> Option<&MeshTextureRef> {
        if normal { self.normal.as_ref() } else { self.base.as_ref() }
    }

    pub fn set(&mut self, normal: bool, source: Option<MeshTextureRef>) {
        if normal { self.normal = source; } else { self.base = source; }
    }

    pub fn is_empty(&self) -> bool { self.base.is_none() && self.normal.is_none() }

    pub(crate) fn clear_resident_layers(&self, base: &mut u32, normal: &mut u32) {
        if self.base.is_some() { *base = 0; }
        if self.normal.is_some() { *normal = 0; }
    }
}
