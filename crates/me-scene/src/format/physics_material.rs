//! Scene-only path hints and the v90 collider archive adapter.

use super::EntityRecord;
use bevy_ecs::prelude::Component;
use me_base::{AssetGuid, normalize_material_guid};
use me_physics::{Collider2D, TilemapCollider2D};
use rkyv::{
    Archive, Deserialize, Place, Serialize, munge::munge, rancor::Fallible,
    tuple::ArchivedTuple2, with::{ArchiveWith, DeserializeWith, SerializeWith},
};

/// Authoring hints for material lookup. Either path may exist before the
/// corresponding collider has a GUID (a path-only first binding).
#[derive(Component, Clone, Default, Debug, PartialEq, Eq)]
pub struct PhysicsMaterial2DPaths {
    pub collider: String,
    pub tilemap: String,
}

impl PhysicsMaterial2DPaths {
    pub(crate) fn from_record(record: &EntityRecord) -> Option<Self> {
        let collider = if record.collider_2d.is_some() { record.collider_2d_material_path.as_str() } else { "" };
        let tilemap = if record.tilemap_collider_2d.is_some() { record.tilemap_collider_2d_material_path.as_str() } else { "" };
        if collider.is_empty() && tilemap.is_empty() {
            return None;
        }
        Some(Self { collider: collider.to_owned(), tilemap: tilemap.to_owned() })
    }
}

pub(super) fn needs_normalization(record: &EntityRecord) -> bool {
    record.collider_2d.as_ref().map_or(!record.collider_2d_material_path.is_empty(), |c| c.material == Some(AssetGuid::ZERO))
        || record.tilemap_collider_2d.as_ref().map_or(!record.tilemap_collider_2d_material_path.is_empty(), |c| c.material == Some(AssetGuid::ZERO))
}

pub(super) fn normalize(record: &mut EntityRecord) {
    if let Some(collider) = &mut record.collider_2d {
        collider.material = normalize_material_guid(collider.material);
    } else {
        record.collider_2d_material_path.clear();
    }
    if let Some(tilemap) = &mut record.tilemap_collider_2d {
        tilemap.material = normalize_material_guid(tilemap.material);
    } else {
        record.tilemap_collider_2d_material_path.clear();
    }
}

// The physics types skip their GUID in rkyv because they are embedded by
// historical readers. Starting with v90, archive a (legacy collider, GUID) pair.
// Project both fields directly to avoid copying Polygon/Edge vertices.
pub struct WithMaterial;

macro_rules! archive_material {
    ($component:ty) => {
        impl ArchiveWith<$component> for WithMaterial {
            type Archived = <($component, Option<AssetGuid>) as Archive>::Archived;
            type Resolver = <($component, Option<AssetGuid>) as Archive>::Resolver;

            fn resolve_with(field: &$component, resolver: Self::Resolver, out: Place<Self::Archived>) {
                munge!(let ArchivedTuple2(component, guid) = out);
                field.resolve(resolver.0, component);
                field.material.resolve(resolver.1, guid);
            }
        }

        impl<S: Fallible + ?Sized> SerializeWith<$component, S> for WithMaterial
        where
            $component: Serialize<S>,
            Option<AssetGuid>: Serialize<S>,
        {
            fn serialize_with(field: &$component, serializer: &mut S) -> Result<Self::Resolver, S::Error> {
                Ok((field.serialize(serializer)?, field.material.serialize(serializer)?))
            }
        }

        impl<D: Fallible + ?Sized> DeserializeWith<
            <Self as ArchiveWith<$component>>::Archived, $component, D,
        > for WithMaterial
        where
            <($component, Option<AssetGuid>) as Archive>::Archived: Deserialize<($component, Option<AssetGuid>), D>,
        {
            fn deserialize_with(
                field: &<Self as ArchiveWith<$component>>::Archived,
                deserializer: &mut D,
            ) -> Result<$component, D::Error> {
                let (mut collider, guid): ($component, Option<AssetGuid>) = field.deserialize(deserializer)?;
                collider.material = normalize_material_guid(guid);
                Ok(collider)
            }
        }
    };
}

archive_material!(Collider2D);
archive_material!(TilemapCollider2D);

#[cfg(test)]
mod tests;
