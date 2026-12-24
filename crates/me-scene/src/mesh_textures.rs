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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orm: Option<MeshTextureRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emission: Option<MeshTextureRef>,
}

/// Frozen two-slot layout stored by MSCENE89 through MSCENE93.
#[derive(Clone, Debug, Default, PartialEq, Eq, Archive, RkyvSerialize, RkyvDeserialize)]
pub(crate) struct MeshTextureRefsV93 {
    pub base: Option<MeshTextureRef>,
    pub normal: Option<MeshTextureRef>,
}

impl From<MeshTextureRefsV93> for MeshTextureRefs {
    fn from(value: MeshTextureRefsV93) -> Self {
        Self { base: value.base, normal: value.normal, orm: None, emission: None }
    }
}

impl MeshTextureRefs {
    pub fn get(&self, normal: bool) -> Option<&MeshTextureRef> {
        if normal { self.normal.as_ref() } else { self.base.as_ref() }
    }

    pub fn set(&mut self, normal: bool, source: Option<MeshTextureRef>) {
        if normal { self.normal = source; } else { self.base = source; }
    }

    pub fn get_map(&self, map: crate::MaterialMap) -> Option<&MeshTextureRef> {
        match map {
            crate::MaterialMap::Base => self.base.as_ref(),
            crate::MaterialMap::Normal => self.normal.as_ref(),
            crate::MaterialMap::Orm => self.orm.as_ref(),
            crate::MaterialMap::Emission => self.emission.as_ref(),
        }
    }

    pub fn set_map(&mut self, map: crate::MaterialMap, source: Option<MeshTextureRef>) {
        match map {
            crate::MaterialMap::Base => self.base = source,
            crate::MaterialMap::Normal => self.normal = source,
            crate::MaterialMap::Orm => self.orm = source,
            crate::MaterialMap::Emission => self.emission = source,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.base.is_none() && self.normal.is_none() && self.orm.is_none() && self.emission.is_none()
    }

    pub(crate) fn clear_all_resident_layers(&self, mesh: &mut me_render::MeshRenderer) {
        for map in crate::MaterialMap::ALL {
            if self.get_map(map).is_some() { map.set(mesh, 0); }
        }
    }

    pub(crate) fn clear_serialized_layers(&self, mesh: &mut crate::format::SerializedMeshRenderer) {
        if self.base.is_some() { mesh.albedo_tex = 0; }
        if self.normal.is_some() { mesh.normal_tex = 0; }
        if self.orm.is_some() { mesh.orm_tex = 0; }
        if self.emission.is_some() { mesh.emissive_tex = 0; }
    }

    pub(crate) fn has_serialized_transient_layers(&self, mesh: &crate::format::SerializedMeshRenderer) -> bool {
        (self.base.is_some() && mesh.albedo_tex != 0)
            || (self.normal.is_some() && mesh.normal_tex != 0)
            || (self.orm.is_some() && mesh.orm_tex != 0)
            || (self.emission.is_some() && mesh.emissive_tex != 0)
    }
}
