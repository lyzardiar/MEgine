//! Serialization helpers for `DecalProjector` scene records.

use me_render::DecalProjector;

pub(super) fn normalized(decal: &DecalProjector) -> DecalProjector {
    decal.normalized()
}

#[cfg(test)]
mod tests {
    use super::super::{capture_scene_snapshot, restore_scene_snapshot};
    use me_ecs::{LocalTransform, World, WorldTransform};
    use me_render::DecalProjector;

    #[test]
    fn decal_projector_roundtrips_through_scene_snapshot() {
        let mut world = World::new();
        let expected = DecalProjector {
            enabled: true,
            size: [3.0, 2.5, 1.5],
            albedo_tex: 2,
            albedo_path: "assets/decals/scorched.png".into(),
            base_color: [0.9, 0.4, 0.2, 0.8],
            opacity: 0.75,
            fade_angle: 0.25,
            sort_order: 7,
        };
        world.spawn((expected.clone(), LocalTransform::IDENTITY, WorldTransform::IDENTITY));
        let snap = capture_scene_snapshot(&mut world, "decal-test");
        assert_eq!(snap.entities[0].decal_projector.as_ref(), Some(&expected));

        let mut restored = World::new();
        restore_scene_snapshot(&mut restored, &snap);
        let found = restored.query::<&DecalProjector>().iter(&restored).next().cloned();
        assert_eq!(found, Some(expected));
    }
}
