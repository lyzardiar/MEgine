//! Authored camera output identity and the renderer's published state contract.

use bevy_ecs::prelude::{Component, Entity, Resource};
use me_asset::{RenderTextureError, RenderTextureRef};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

mod pool;
#[cfg(all(feature = "assets", feature = "editor-gizmos"))]
pub(crate) use pool::AuxiliaryFrame;
pub(crate) use pool::RenderTexturePool;

#[derive(Component, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct CameraTargetTexture {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_guid: Option<AssetGuid>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub target_path: String,
}

impl CameraTargetTexture {
    pub fn target(&self) -> RenderTextureRef {
        RenderTextureRef { guid: self.target_guid, path: self.target_path.clone() }
    }

    pub fn set_target(&mut self, target: RenderTextureRef) {
        self.target_guid = target.guid.filter(|guid| !guid.is_zero());
        self.target_path = target.path.trim().into();
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RenderTextureStatus {
    #[default]
    Unbound,
    InvalidTarget(RenderTextureError),
    IdleCleared,
    LiveProduced,
    CycleTruncated,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderTextureState {
    pub status: RenderTextureStatus,
    pub guid: Option<AssetGuid>,
    pub requested_size: Option<[u32; 2]>,
    pub effective_size: Option<[u32; 2]>,
    pub slot: Option<u32>,
    pub producer: Option<Entity>,
    pub auxiliary_limit_exceeded: bool,
}

#[derive(Resource, Clone, Default)]
pub struct RenderTextureFrameState {
    pub production_serial: u64,
    pub warnings_emitted: Vec<String>,
    frame: Option<u64>,
    assets: HashMap<AssetGuid, RenderTextureState>,
    cameras: HashMap<Entity, RenderTextureState>,
    camera_frames: HashMap<Entity, crate::FrameCamera>,
    consumers: HashMap<Entity, RenderTextureState>,
    samples: HashMap<AssetGuid, crate::SpriteTexture>,
}

impl RenderTextureFrameState {
    pub fn new(frame: u64) -> Self { Self { frame: Some(frame), ..Self::default() } }
    pub fn frame(&self) -> Option<u64> { self.frame }
    pub fn asset(&self, guid: AssetGuid) -> Option<&RenderTextureState> { self.assets.get(&guid) }
    pub fn camera(&self, entity: Entity) -> Option<&RenderTextureState> { self.cameras.get(&entity) }
    pub fn camera_frame(&self, entity: Entity) -> Option<crate::FrameCamera> { self.camera_frames.get(&entity).copied() }
    pub fn set_camera_frame(&mut self, entity: Entity, frame: crate::FrameCamera) { self.camera_frames.insert(entity, frame); }
    pub fn consumer(&self, entity: Entity) -> Option<&RenderTextureState> { self.consumers.get(&entity) }
    pub fn sample(&self, guid: AssetGuid) -> Option<crate::SpriteTexture> { self.samples.get(&guid).copied() }
    pub fn set_sample(&mut self, guid: AssetGuid, sample: crate::SpriteTexture) { self.samples.insert(guid, sample); }

    pub fn set_asset(&mut self, guid: AssetGuid, state: RenderTextureState) { self.assets.insert(guid, state); }
    pub fn set_camera(&mut self, entity: Entity, state: RenderTextureState) { self.cameras.insert(entity, state); }
    pub fn set_consumer(&mut self, entity: Entity, state: RenderTextureState) { self.consumers.insert(entity, state); }
}
