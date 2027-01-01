//! Serialization helpers for `DecalProjector` scene records.

use me_render::DecalProjector;

pub(super) fn normalized(decal: &DecalProjector) -> DecalProjector {
    DecalProjector { albedo_tex: 0, normal_tex: 0, orm_tex: 0, ..decal.normalized() }
}

#[cfg(test)]
mod tests {
    use super::super::{capture_scene_snapshot, restore_scene_snapshot};
    use me_ecs::{LocalTransform, World, WorldTransform};
    use me_render::{DECAL_CHANNEL_ALBEDO, DECAL_CHANNEL_NORMAL, DECAL_CHANNEL_ROUGHNESS, DecalBlendMode, DecalProjector};

    #[test]
    fn decal_projector_retains_path_and_discards_runtime_layer_on_scene_io() {
        let mut world = World::new();
        let expected = DecalProjector {
            enabled: true,
            size: [3.0, 2.5, 1.5],
            albedo_tex: 0,
            albedo_path: "assets/decals/scorched.png".into(),
            normal_tex: 0,
            normal_path: "assets/decals/scorched_n.png".into(),
            orm_tex: 0,
            orm_path: "assets/decals/scorched_orm.png".into(),
            base_color: [0.9, 0.4, 0.2, 0.8],
            opacity: 0.75,
            fade_angle: 0.25,
            normal_strength: 1.4,
            roughness: 0.42,
            metallic: 0.15,
            channel_mask: DECAL_CHANNEL_ALBEDO | DECAL_CHANNEL_NORMAL | DECAL_CHANNEL_ROUGHNESS,
            blend_mode: DecalBlendMode::Multiply,
            sort_order: 7,
        };
        world.spawn((DecalProjector { albedo_tex: 23, normal_tex: 11, orm_tex: 5, ..expected.clone() }, LocalTransform::IDENTITY, WorldTransform::IDENTITY));
        let mut snap = capture_scene_snapshot(&mut world, "decal-test");
        assert_eq!(snap.entities[0].decal_projector.as_ref(), Some(&expected));

        let decal = snap.entities[0].decal_projector.as_mut().unwrap();
        decal.albedo_tex = 23;
        decal.normal_tex = 11;
        decal.orm_tex = 5;
        let saved = super::super::scene_for_save(&snap).unwrap();
        assert_eq!(saved.entities[0].decal_projector.as_ref(), Some(&expected));

        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&snap).unwrap();
        let bytes = [super::super::SCENE_BIN_MAGIC.as_slice(), payload.as_slice()].concat();
        let legacy = super::super::decode_scene_bin(&bytes).unwrap();
        assert_eq!(legacy.entities[0].decal_projector.as_ref(), Some(&expected));

        let mut restored = World::new();
        restore_scene_snapshot(&mut restored, &snap);
        let found = restored.query::<&DecalProjector>().iter(&restored).next().cloned();
        assert_eq!(found, Some(expected));
    }
}
