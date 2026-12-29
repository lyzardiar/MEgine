use super::*;
use crate::{SpriteTexture, particle_3d_frame::ParticleQuad3D};
use me_base::Vec3;

#[test]
fn batches_preserve_global_depth_hierarchy_birth_and_sampling_order() {
    let particle = |z, hierarchy_order, ordinal, texture, filter, blend| ParticleQuad3D {
        center: Vec3::new(0.0, 0.0, z), size: 0.5, velocity: Vec3::ZERO, stretch: 0.0, color: [1.0; 4], hierarchy_order, ordinal,
        sprite: SpriteTexture { texture, filter, ..Default::default() }, blend, mesh: None,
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

#[test]
fn indexed_mesh_bounds_and_batches_preserve_interleaved_billboard_order() {
    use me_base::{CookedMesh, CookedVertex};
    let vertices = [[-3.0, -0.25, 0.0], [-1.0, 0.25, 0.0], [-2.0, 0.25, 0.0]].map(|position| CookedVertex {
        position, normal: [0.0, 0.0, 1.0], uv: [0.5; 2], tangent: [0.0; 4],
    });
    let mesh = ParticleRenderMesh3D::from_cooked(&CookedMesh { vertices: vertices.into(), indices: vec![0, 1, 2],
        aabb_min: [0.0; 3], aabb_max: [0.0; 3], sphere_center: [0.0; 3], sphere_radius: 0.0 }).unwrap();
    let particle = |x, z, mesh| ParticleQuad3D { center: Vec3::new(x, 0.0, z), size: 1.0, velocity: Vec3::ZERO, stretch: 0.0,
        color: [1.0; 4], hierarchy_order: 0, ordinal: 0, sprite: SpriteTexture::default(), blend: ParticleBlendMode::Alpha, mesh };
    let frame = ParticleDrawFrame3D {
        quads: Arc::from([particle(3.0, -4.0, Some(0)), particle(0.0, -3.0, None), particle(3.0, -2.0, Some(0)),
            particle(3.0, -1.0, None), particle(8.0, -1.0, Some(0))]),
        meshes: Arc::from([Arc::new(mesh)]), ..Default::default()
    };
    let camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.0);
    let view_proj = camera.proj * camera.view;
    let sorted = frame.sorted(camera.view, view_proj);
    let batches = batches(&sorted);
    assert_eq!(batches.iter().map(|batch| (batch.state.mesh, batch.instances.clone())).collect::<Vec<_>>(),
        [(Some(0), 0..1), (None, 1..2), (Some(0), 2..3)]);
    assert_eq!(sorted[0].origin, view_proj * Vec3::new(3.0, 0.0, -4.0).extend(1.0));
    assert_eq!(Instance::from(&sorted[0]).forward, view_proj.z_axis.to_array());
}
