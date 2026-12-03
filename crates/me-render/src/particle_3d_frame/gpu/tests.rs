use super::*;
use crate::{SpriteTexture, particle_3d_frame::ParticleQuad3D};
use me_base::Vec3;

#[test]
fn batches_preserve_global_depth_hierarchy_birth_and_sampling_order() {
    let particle = |z, hierarchy_order, ordinal, texture, filter, blend| ParticleQuad3D {
        center: Vec3::new(0.0, 0.0, z), size: 0.5, color: [1.0; 4], hierarchy_order, ordinal,
        sprite: SpriteTexture { texture, filter, ..Default::default() }, blend,
    };
    use ParticleBlendMode::{Additive, Alpha};
    use QuadFilter::{Linear, Nearest};
    let frame = ParticleDrawFrame3D {
        quads: Arc::from([
            particle(-2.0, 4, 0, 1, Linear, Alpha),
            particle(-3.0, 3, 1, 2, Linear, Additive),
            particle(-3.0, 2, 2, 1, Nearest, Alpha),
            particle(-3.0, 2, 1, 1, Linear, Alpha),
            particle(-3.0, 3, 0, 2, Linear, Additive),
            particle(-4.0, 5, 0, 2, Linear, Alpha),
        ]),
        ..Default::default()
    };
    let camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.0);
    let sorted = frame.sorted(camera.view, camera.proj * camera.view);
    assert_eq!(sorted.iter().map(|v| (v.quad.hierarchy_order, v.quad.ordinal)).collect::<Vec<_>>(),
        [(5, 0), (2, 1), (2, 2), (3, 0), (3, 1), (4, 0)]);
    let batches = batches(&sorted);
    assert_eq!(batches.iter().map(|batch| batch.instances.clone()).collect::<Vec<_>>(), [0..1, 1..2, 2..3, 3..5, 5..6]);
    let reverse = ExtractedCamera::from_pose_ortho(Vec3::NEG_Z * 8.0, Vec3::Z, Vec3::Y, 2.0, 1.0);
    let sorted = frame.sorted(reverse.view, reverse.proj * reverse.view);
    assert_eq!(sorted.iter().map(|v| (v.quad.hierarchy_order, v.quad.ordinal)).collect::<Vec<_>>(),
        [(4, 0), (2, 1), (2, 2), (3, 0), (3, 1), (5, 0)]);
}
