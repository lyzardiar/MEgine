//! Project texture identities survive scene reloads. GPU layers stay local to the renderer.
use me_base::AssetGuid;
use me_ecs::Component;
use me_render::MeshRenderer;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct TextureReference {
    pub path: String,
    #[serde(default)]
    pub guid: Option<AssetGuid>,
}

#[derive(Component, Clone, Default, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct MaterialMaps {
    pub base: Option<Box<TextureReference>>,
    pub normal: Option<Box<TextureReference>>,
    pub orm: Option<Box<TextureReference>>,
    pub emission: Option<Box<TextureReference>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MaterialMap { Base, Normal, Orm, Emission }

impl MaterialMaps {
    pub fn is_empty(&self) -> bool { self.base.is_none() && self.normal.is_none() && self.orm.is_none() && self.emission.is_none() }

    pub fn get(&self, map: MaterialMap) -> Option<&TextureReference> {
        match map {
            MaterialMap::Base => &self.base, MaterialMap::Normal => &self.normal,
            MaterialMap::Orm => &self.orm, MaterialMap::Emission => &self.emission,
        }.as_deref()
    }

    pub fn set(&mut self, map: MaterialMap, value: Option<TextureReference>) {
        let slot = match map {
            MaterialMap::Base => &mut self.base, MaterialMap::Normal => &mut self.normal,
            MaterialMap::Orm => &mut self.orm, MaterialMap::Emission => &mut self.emission,
        };
        *slot = value.map(Box::new);
    }
}

impl MaterialMap {
    pub const ALL: [Self; 4] = [Self::Base, Self::Normal, Self::Orm, Self::Emission];

    pub fn layer(self, mesh: &MeshRenderer) -> u32 {
        match self { Self::Base => mesh.albedo_tex, Self::Normal => mesh.normal_tex, Self::Orm => mesh.orm_tex, Self::Emission => mesh.emissive_tex }
    }

    pub fn set(self, mesh: &mut MeshRenderer, layer: u32) {
        match self { Self::Base => mesh.albedo_tex = layer, Self::Normal => mesh.normal_tex = layer, Self::Orm => mesh.orm_tex = layer, Self::Emission => mesh.emissive_tex = layer }
    }
}

impl crate::format::SerializedMeshRenderer {
    pub(super) fn has_transient_layers(&self) -> bool {
        self.maps.base.is_some() && self.albedo_tex != 0 || self.maps.normal.is_some() && self.normal_tex != 0
            || self.maps.orm.is_some() && self.orm_tex != 0 || self.maps.emission.is_some() && self.emissive_tex != 0
    }

    pub(super) fn clear_transient_layers(&mut self) {
        if self.maps.base.is_some() { self.albedo_tex = 0; }
        if self.maps.normal.is_some() { self.normal_tex = 0; }
        if self.maps.orm.is_some() { self.orm_tex = 0; }
        if self.maps.emission.is_some() { self.emissive_tex = 0; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SceneName, capture_scene_document, capture_scene_subtree, restore_scene_snapshot};
    use me_ecs::{LocalTransform, World};

    #[test]
    fn mesh_project_layers_are_transient_across_scene_and_subtree_restore() {
        let mut world = World::new();
        let mut maps = MaterialMaps::default();
        for map in MaterialMap::ALL {
            maps.set(map, Some(TextureReference { path: format!("Assets/{map:?}.png"), guid: Some(AssetGuid([1 + map as u8; 16])) }));
        }
        let mesh = MeshRenderer { mesh_id: 3, albedo_tex: 8, normal_tex: 4, orm_tex: 17, emissive_tex: 23, ..Default::default() };
        world.spawn((SceneName("Mesh".into()), LocalTransform::IDENTITY, mesh, maps.clone()));
        let scene = capture_scene_document(&mut world, "Textures");
        let m = scene.entities[0].mesh.as_ref().unwrap();
        assert_eq!([m.albedo_tex, m.normal_tex, m.orm_tex, m.emissive_tex], [0; 4]);
        assert_eq!(m.maps, maps);
        assert_eq!(ron::from_str::<crate::SceneAsset>(&ron::to_string(&scene).unwrap()).unwrap(), scene);
        let mut mixed = scene.clone();
        mixed.entities[0].mesh.as_mut().unwrap().normal_tex = 35;
        let bytes = crate::format::encode_scene_bin(&mixed).unwrap();
        assert!(bytes.starts_with(b"MSCENE82"));
        assert_eq!(crate::format::decode_scene_bin(&bytes).unwrap(), scene);
        let restored = restore_scene_snapshot(&mut world, &mixed)[&scene.entities[0].stable_id];
        assert_eq!(world.get::<MaterialMaps>(restored), Some(&maps));
        let mesh = world.get::<MeshRenderer>(restored).unwrap();
        assert_eq!(MaterialMap::ALL.map(|map| map.layer(mesh)), [0; 4]);
        let subtree = capture_scene_subtree(&mut world, restored).unwrap();
        let paste = crate::SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [1.0, 0.0, 0.0] };
        let mut log = crate::TransactionLog::default();
        let copy = log.apply(&mut world, crate::TransactionBatch { label: "Duplicate".into(), ops: vec![paste] }).unwrap().1[0];
        assert_eq!(world.get::<MaterialMaps>(copy), Some(&maps));
        assert_eq!(world.get::<MeshRenderer>(copy).unwrap().mesh_id, 3);
        log.undo(&mut world).unwrap();
        assert!(world.get::<MaterialMaps>(copy).is_none());
    }
}
