//! Authored CanvasRenderer settings shared by Canvas graphics.

use bevy_ecs::prelude::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// An absent component uses these defaults. An explicit component remains
/// authored even if both properties are set to their default values.
#[derive(
    Component,
    Copy,
    Clone,
    Eq,
    PartialEq,
    Debug,
    Serialize,
    Deserialize,
    Archive,
    RkyvSerialize,
    RkyvDeserialize,
)]
#[serde(default)]
pub struct CanvasRendererSettings {
    pub cull_transparent_mesh: bool,
    pub maskable: bool,
}

impl Default for CanvasRendererSettings {
    fn default() -> Self {
        Self {
            cull_transparent_mesh: true,
            maskable: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CanvasRendererSettings;
    use crate::format::{
        UiImage, apply_record_patch, capture_document_record, capture_scene_snapshot,
        decode_scene_bin, decode_scene_ron, encode_scene_bin, restore_scene_snapshot,
    };
    use me_ecs::{LocalTransform, World};
    use std::collections::HashMap;

    #[test]
    fn canvas_renderer_mscene91_and_ron_preserve_presence_and_independent_flags() {
        let defaults = CanvasRendererSettings::default();
        assert!(defaults.cull_transparent_mesh && defaults.maskable);
        for settings in [
            None,
            Some(defaults),
            Some(CanvasRendererSettings {
                cull_transparent_mesh: false,
                ..defaults
            }),
            Some(CanvasRendererSettings {
                maskable: false,
                ..defaults
            }),
            Some(CanvasRendererSettings {
                cull_transparent_mesh: false,
                maskable: false,
            }),
        ] {
            let mut world = World::new();
            let owner = world
                .spawn((LocalTransform::IDENTITY, UiImage::default()))
                .id();
            if let Some(renderer) = settings {
                world.entity_mut(owner).insert(renderer);
            }
            let scene = capture_scene_snapshot(&mut world, "CanvasRenderer");
            assert_eq!(scene.entities[0].canvas_renderer, settings);
            let text = ron::to_string(&scene).unwrap();
            assert_eq!(text.contains("canvas_renderer:"), settings.is_some());
            let bytes = encode_scene_bin(&scene).unwrap();
            assert!(bytes.starts_with(crate::format::SCENE_BIN_MAGIC));
            for loaded in [
                decode_scene_bin(&bytes).unwrap(),
                decode_scene_ron(&text).unwrap(),
            ] {
                assert_eq!(loaded, scene);
                let mut restored = World::new();
                let live = restore_scene_snapshot(&mut restored, &loaded)[&owner.to_bits()];
                assert_eq!(
                    restored.get::<CanvasRendererSettings>(live).copied(),
                    settings
                );
                let recaptured = capture_scene_snapshot(&mut restored, "CanvasRenderer");
                assert_eq!(recaptured.entities[0].canvas_renderer, settings);
            }
        }
    }

    #[test]
    fn canvas_renderer_partial_ron_defaults_and_record_patch_round_trip() {
        let settings: CanvasRendererSettings = ron::from_str("(maskable:false)").unwrap();
        assert!(settings.cull_transparent_mesh && !settings.maskable);
        let mut world = World::new();
        let owner = world.spawn(LocalTransform::IDENTITY).id();
        let mut before = capture_document_record(&mut world, owner).unwrap();
        let ids = HashMap::from([(before.stable_id, owner)]);
        for value in [
            Some(CanvasRendererSettings::default()),
            Some(settings),
            None,
        ] {
            let mut after = before.clone();
            after.canvas_renderer = value;
            apply_record_patch(&mut world, owner, &before, &after, &ids, None);
            assert_eq!(capture_document_record(&mut world, owner).unwrap(), after);
            before = after;
        }
    }
}
