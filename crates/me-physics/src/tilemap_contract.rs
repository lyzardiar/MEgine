//! Author settings and the geometry contract for Tilemap collision providers.

#[cfg(feature = "physics-2d")]
use crate::transforms2d::TransformFrame;
#[cfg(feature = "physics-2d")]
use me_base::Vec2;
use me_ecs::{Component, LocalTransform, Resource, World, WorldTransform, bevy_ecs};
#[cfg(feature = "physics-2d")]
use rapier2d::prelude::{Pose, SharedShape};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum TileColliderGeometryMode {
    #[default]
    MergedRects,
    OutlinePolylines,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct TilemapCollider2D {
    pub enabled: bool,
    pub geometry_mode: TileColliderGeometryMode,
    pub offset: [f32; 2],
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
    pub collision_mask: u32,
    /// The scene archive stores this alongside the legacy collider layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[rkyv(with = rkyv::with::Skip)]
    pub material: Option<me_base::AssetGuid>,
}

impl Default for TilemapCollider2D {
    fn default() -> Self {
        Self {
            enabled: true,
            geometry_mode: TileColliderGeometryMode::MergedRects,
            offset: [0.0; 2],
            friction: 0.5,
            restitution: 0.0,
            is_sensor: false,
            collision_mask: u32::MAX,
            material: None,
        }
    }
}

pub type SerializedTilemapCollider2D = TilemapCollider2D;

#[derive(Clone, Debug, PartialEq)]
pub enum TileChunkCollisionShape2D {
    /// Tilemap-local centers and half extents. Coordinates already include the chunk origin.
    Rectangles(Vec<([f32; 2], [f32; 2])>),
    /// Tilemap-local closed rings. The final vertex may repeat the first.
    Polylines(Vec<Vec<[f32; 2]>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileColliderChunk2D {
    pub revision: u64,
    pub shape: TileChunkCollisionShape2D,
}

/// Derived runtime geometry. Keep revisions stable for unchanged chunks and remove empty chunks.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct ComputedTileColliderChunks2D {
    pub chunks: BTreeMap<[i32; 2], TileColliderChunk2D>,
}

/// Invoked before every fixed-step or zero-step synchronization to publish live Tilemap geometry.
#[derive(Resource)]
pub struct TileColliderProvider2D(pub fn(&mut World));

#[cfg(feature = "physics-2d")]
impl TileChunkCollisionShape2D {
    pub(crate) fn build(&self, mode: TileColliderGeometryMode, frame: TransformFrame) -> Option<SharedShape> {
        match (self, mode) {
            (Self::Rectangles(rectangles), TileColliderGeometryMode::MergedRects) => {
                let parts: Vec<_> = rectangles.iter().filter_map(|&(center, extents)| {
                    let center = Vec2::from_array(center) * frame.signed_scale;
                    let local_extents = Vec2::from_array(extents);
                    let half = local_extents * frame.scale;
                    (center.is_finite() && half.is_finite() && half.min_element() > 0.0)
                        .then(|| (Pose::translation(center.x, center.y), SharedShape::cuboid(half.x, half.y)))
                }).collect();
                (!parts.is_empty()).then(|| SharedShape::compound(parts))
            }
            (Self::Polylines(rings), _) => {
                let mut vertices = Vec::new();
                let mut edges = Vec::new();
                for ring in rings {
                    let points: Vec<_> = ring.iter().map(|&point| Vec2::from_array(point) * frame.signed_scale).collect();
                    if points.len() < 3 || points.iter().any(|point| !point.is_finite()) {
                        continue;
                    }
                    let start = vertices.len() as u32;
                    let end = start + points.len() as u32;
                    for index in start..end {
                        let next = if index + 1 == end { start } else { index + 1 };
                        if points[(index - start) as usize] != points[(next - start) as usize] {
                            edges.push([index, next]);
                        }
                    }
                    vertices.extend(points);
                }
                (!edges.is_empty()).then(|| SharedShape::polyline(vertices, Some(edges)))
            }
            _ => None,
        }
    }
}
