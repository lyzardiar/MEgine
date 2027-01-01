use bevy_ecs::component::Component;
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct RawImageTexture {
    pub guid: Option<AssetGuid>,
    pub path: String,
}

impl RawImageTexture {
    pub fn is_empty(&self) -> bool { self.guid.is_none() && self.path.is_empty() }
}

fn no_raycast_padding(padding: &[f32; 4]) -> bool { *padding == [0.0; 4] }

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct UiRawImage {
    pub texture: RawImageTexture,
    pub uv_rect: [f32; 4],
    pub tint: [f32; 4],
    pub raycast_target: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preserve_aspect: bool,
    #[serde(default, skip_serializing_if = "no_raycast_padding")]
    pub raycast_padding: [f32; 4],
}

impl UiRawImage {
    pub const FULL_UV: [f32; 4] = [0., 0., 1., 1.];

    pub fn valid_uv([x, y, w, h]: [f32; 4]) -> bool {
        [x, y, w, h].into_iter().all(f32::is_finite) && x >= 0. && y >= 0. && w > 0. && h > 0.
            && f64::from(x) + f64::from(w) <= 1. && f64::from(y) + f64::from(h) <= 1.
    }

    pub fn valid_tint(tint: [f32; 4]) -> bool { tint.into_iter().all(|v| (0. ..=1.).contains(&v)) }

    pub fn preview_uv(&self) -> [f32; 4] { if Self::valid_uv(self.uv_rect) { self.uv_rect } else { Self::FULL_UV } }
    pub fn preview_tint(&self) -> [f32; 4] { if Self::valid_tint(self.tint) { self.tint } else { [1.; 4] } }
}

impl Default for UiRawImage {
    fn default() -> Self {
        Self {
            texture: RawImageTexture::default(),
            uv_rect: Self::FULL_UV,
            tint: [1.; 4],
            raycast_target: true,
            preserve_aspect: false,
            raycast_padding: [0.0; 4],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasComponentEdit, SceneName, SceneOp, TransactionBatch, TransactionLog, capture_scene_snapshot, restore_scene_snapshot};
    use bevy_ecs::world::World;

    #[test]
    fn raw_image_archive_and_history() {
        let mut world = World::new();
        let entity = world.spawn((SceneName("Raw".into()), me_ecs::LocalTransform::IDENTITY, crate::RectTransform::default())).id();
        let raw = UiRawImage {
            texture: RawImageTexture { guid: Some(AssetGuid::from_hash(b"raw fixture")), path: "assets/raw.png".into() },
            uv_rect: [0.25, 0.5, 0.5, 0.5], tint: [0.25, 1., 0.5, 0.5], raycast_target: false,
            preserve_aspect: true, raycast_padding: [1.0, 2.0, 3.0, 4.0],
        };
        let batch = |value| TransactionBatch { label: "Raw".into(), ops: vec![
            SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::RawImage(Some(value))) },
        ] };
        let mut history = TransactionLog::default();
        history.apply(&mut world, batch(raw.clone())).unwrap();
        let mut invalid = raw.clone();
        invalid.uv_rect[2] = 1.;
        assert!(history.apply(&mut world, batch(invalid)).is_err());
        assert_eq!(history.undo_len(), 1);
        assert_eq!(world.get::<UiRawImage>(entity), Some(&raw));
        history.undo(&mut world).unwrap();
        assert!(world.get::<UiRawImage>(entity).is_none());
        history.redo(&mut world).unwrap();

        let scene = capture_scene_snapshot(&mut world, "Raw");
        let text = ron::to_string(&scene).unwrap();
        let archive = crate::format::encode_scene_bin(&scene).unwrap();
        assert!(archive.starts_with(crate::format::SCENE_BIN_MAGIC));
        for decoded in [ron::from_str(&text).unwrap(), crate::format::decode_scene_bin(&archive).unwrap()] {
            assert_eq!(decoded.entities[0].ui_raw_image.as_ref(), Some(&raw));
            let restored = restore_scene_snapshot(&mut world, &decoded);
            assert_eq!(world.get::<UiRawImage>(restored[&decoded.entities[0].stable_id]), Some(&raw));
        }
    }
}
