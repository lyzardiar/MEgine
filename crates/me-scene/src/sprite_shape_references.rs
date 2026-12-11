//! Authored SpriteShape2D references shared by reference extraction and explicit saves.

use crate::EntityRecord;
use me_asset::{AssetError, SpriteAssetIndex};
use me_base::AssetGuid;
use me_render::SpriteShape2D;
use std::path::Path;

pub const SPRITE_SHAPE_2D_COMPONENT_ORDER: u16 = 21;

// Edge precedes Fill in the graph's UTF-8 field order. Both are scalar slots.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SpriteShapeReferenceSlot {
    Edge,
    Fill,
}

impl SpriteShapeReferenceSlot {
    pub fn field_path(self, slice_id: u32) -> &'static str {
        match (self, slice_id) {
            (Self::Edge, 0) => "edge_sprite",
            (Self::Edge, _) => "edge_sprite_slice_id",
            (Self::Fill, 0) => "fill_sprite",
            (Self::Fill, _) => "fill_sprite_slice_id",
        }
    }
}

/// The entity-local portion of a Sprite asset edge. Both fields have no array index.
/// The caller supplies the container and hierarchy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpriteShapeReferenceEdge<'a> {
    pub stable_id: u64,
    pub slot: SpriteShapeReferenceSlot,
    pub authored_guid: Option<AssetGuid>,
    pub authored_path: &'a str,
    pub authored_slice_id: u32,
}

impl SpriteShapeReferenceEdge<'_> {
    pub fn component_order(&self) -> u16 { SPRITE_SHAPE_2D_COMPONENT_ORDER }
    pub fn field_path(&self) -> &'static str { self.slot.field_path(self.authored_slice_id) }
}

fn is_assigned(guid: Option<AssetGuid>, path: &str, slice_id: u32) -> bool {
    guid.is_some_and(|guid| !guid.is_zero()) || !path.is_empty() || slice_id != 0
}

/// Read authored slots without regard to entity, component, or channel activation.
pub fn sprite_shape_reference_edges(record: &EntityRecord) -> impl Iterator<Item = SpriteShapeReferenceEdge<'_>> {
    record.sprite_shape_2d.iter().flat_map(|shape| shape_edges(record.stable_id, shape))
}

fn shape_edges(stable_id: u64, shape: &SpriteShape2D) -> impl Iterator<Item = SpriteShapeReferenceEdge<'_>> {
    [
        (SpriteShapeReferenceSlot::Edge, shape.edge_sprite_guid, shape.edge_sprite_path.as_str(), shape.edge_sprite_slice_id),
        (SpriteShapeReferenceSlot::Fill, shape.fill_sprite_guid, shape.fill_sprite_path.as_str(), shape.fill_sprite_slice_id),
    ].into_iter().filter_map(move |(slot, guid, path, slice_id)| {
        is_assigned(guid, path, slice_id).then_some(SpriteShapeReferenceEdge {
            stable_id, slot, authored_guid: guid.filter(|guid| !guid.is_zero()), authored_path: path, authored_slice_id: slice_id,
        })
    })
}

/// Run on the entities of an explicit scene or Prefab save snapshot before serialization.
/// Returns the number of changed slots. An index scan failure leaves all slots intact.
pub fn normalize_sprite_shape_references_for_save(project: &Path, records: &mut [EntityRecord]) -> Result<usize, AssetError> {
    let mut shapes = records.iter_mut().filter_map(|record| record.sprite_shape_2d.as_mut())
        .filter(|shape| shape_edges(0, shape).next().is_some()).peekable();
    if shapes.peek().is_none() { return Ok(0); }
    let index = SpriteAssetIndex::scan_for_authoring(project)?;
    let mut changed = 0;
    for shape in shapes {
        for (guid, path, slice_id) in [
            (&mut shape.edge_sprite_guid, &mut shape.edge_sprite_path, shape.edge_sprite_slice_id),
            (&mut shape.fill_sprite_guid, &mut shape.fill_sprite_path, shape.fill_sprite_slice_id),
        ] {
            if !is_assigned(*guid, path, slice_id) { continue; }
            if let Ok(source) = index.resolve_for_authoring(*guid, path, slice_id)
                && (*guid != Some(source.meta.guid) || *path != source.relative)
            {
                *guid = Some(source.meta.guid);
                path.clone_from(&source.relative);
                changed += 1;
            }
        }
    }
    Ok(changed)
}
