use super::*;
use crate::extract::CameraProjection;

fn particle(center: Vec3, size: f32, hierarchy_order: u32, ordinal: u64) -> ParticleQuad3D {
    ParticleQuad3D { center, size, velocity: Vec3::ZERO, stretch: 0.0, hierarchy_order, ordinal, color: [1.0; 4], sprite: SpriteTexture::default(), blend: ParticleBlendMode::Alpha, mesh: None }
}

#[test]
fn billboard_axes_follow_perspective_ortho_and_roll() {
    let position = Vec3::new(2.0, 3.0, 4.0);
    let forward = Vec3::new(1.0, -1.0, -1.0).normalize();
    let up = Vec3::Y;
    let right = forward.cross(up).normalize();
    let center = position + forward * 3.0;
    let frame = ParticleDrawFrame3D { quads: Arc::from([particle(center, 1.0, 0, 0)]), ..Default::default() };
    for camera in [
        ExtractedCamera::from_pose_perspective(position, forward, up, 60.0, 1.0, 0.1, 20.0),
        ExtractedCamera::from_pose_perspective(position, forward, right, 60.0, 1.0, 0.1, 20.0),
        ExtractedCamera::from_pose_ortho(position, forward, up, 2.0, 1.0),
    ] {
        let vp = camera.proj * camera.view;
        let visible = frame.sorted(camera.view, vp);
        assert_eq!(frame.submitted_quads(&camera), 1);
        let quad = &visible[0];
        assert!((quad.depth - 3.0).abs() < 1e-5);
        let ndc = |p: Vec4| p.truncate() / p.w;
        let top_left = ndc(quad.origin);
        let bottom_right = ndc(quad.origin + quad.right + quad.down);
        assert!(top_left.x < 0.0 && top_left.y > 0.0 && bottom_right.x > 0.0 && bottom_right.y < 0.0);
        assert!((top_left.x.abs() - top_left.y.abs()).abs() < 1e-5);
        let world_right = (vp.inverse() * quad.right).truncate().normalize();
        let expected = if camera.projection == CameraProjection::Perspective && camera.view.row(1).truncate().dot(up).abs() < 1e-5 {
            forward.cross(right).normalize()
        } else { right };
        assert!(world_right.abs_diff_eq(expected, 1e-5));
    }
}

#[test]
fn untextured_emitters_skip_the_sprite_index_but_authored_sprites_must_resolve() {
    use me_vfx::{EmitterInput3D, ParticleSystem3D};
    let mut config = ParticleSystem3D { play_on_awake: false, ..Default::default() };
    let mut simulation = ParticleSimulation3D::new(1.0 / 60.0).unwrap();
    let mut calls = 0;
    for path in ["", "missing.png"] {
        config.sprite_path = path.into();
        simulation.sync_inputs([EmitterInput3D { key: 1, hierarchy_order: 0, hierarchy_active: true, config: &config, world_transform: Mat4::IDENTITY }]);
        let result = ParticleDrawFrame3D::prepare_resolving(&simulation, ParticleSpritePolicy::Player, |_| {
            calls += 1;
            Err("missing sprite".into())
        });
        assert_eq!(result.is_ok(), path.is_empty());
        assert_eq!(calls, usize::from(!path.is_empty()));
    }
}

#[test]
fn stretch_and_flipbook_slices_reach_projected_quads() {
    use me_vfx::{EmitterInput3D, ParticleBurst, ParticleFlipbook2D, ParticleFlipbookFrame2D, ParticleFlipbookMode2D, ParticleModules3D, ParticleSystem3D};
    let config = ParticleSystem3D {
        direction: [1.0, 0.0, 0.0], spread_degrees: 0.0, start_speed: [3.0; 2], start_size: [0.5; 2], gravity: [0.0; 3], lifetime: [2.0; 2],
        looping: false, rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], ..Default::default()
    };
    let modules = ParticleModules3D { stretch: 0.25, flipbook: ParticleFlipbook2D {
        enabled: true, mode: ParticleFlipbookMode2D::FixedFps { fps: 4.0 }, frames: [7, 13].map(|sprite_slice_id| ParticleFlipbookFrame2D {
            sprite_path: "sheet.png".into(), sprite_slice_id, ..Default::default()
        }).into(), ..Default::default()
    }, ..Default::default() };
    let mut simulation = ParticleSimulation3D::new(0.25).unwrap();
    simulation.sync_inputs_with_modules([(EmitterInput3D { key: 1, hierarchy_order: 0, hierarchy_active: true, config: &config,
        world_transform: Mat4::from_translation(Vec3::NEG_Z * 2.0) }, Some(&modules))]);
    let camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.0);
    let vp = camera.proj * camera.view;
    for slice in [7, 13] {
        simulation.step();
        let mut resolutions = 0;
        let frame = ParticleDrawFrame3D::prepare_resolving(&simulation, ParticleSpritePolicy::Player, |reference| {
            resolutions += 1;
            assert_eq!((reference.path.as_str(), reference.slice_id), ("sheet.png", slice));
            Ok(SpriteTexture { texture: 5, texture_size: [32, 8], rect_px: [slice, 0, 4, 8], ..Default::default() })
        }).unwrap();
        let projected = frame.sorted(camera.view, vp);
        let [quad] = projected.as_slice() else { panic!("expected one projected particle"); };
        assert_eq!(resolutions, 1);
        assert_eq!(quad.quad.sprite.texture, 5);
        assert_eq!(quad.quad.sprite.rect_px, [slice, 0, 4, 8]);
        assert!((vp.inverse() * quad.right).truncate().abs_diff_eq(Vec3::Y * 0.5, 1e-6));
        assert!((vp.inverse() * quad.down).truncate().abs_diff_eq(Vec3::X * 1.25, 1e-6));
        let center = (vp.inverse() * (quad.origin + (quad.right + quad.down) * 0.5)).truncate();
        assert!(center.abs_diff_eq(quad.quad.center, 1e-6));
    }
}

#[test]
fn counts_exact_homogeneous_clipping_including_oblique_near_intersection() {
    let mut camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 90.0, 1.0, 1.0, 20.0);
    // Tilt the near plane so the billboard crosses it while its center is outside.
    camera.proj.x_axis.z = 0.75;
    let frame = ParticleDrawFrame3D {
        quads: Arc::from([
            particle(Vec3::new(0.0, 0.0, -0.9), 0.6, 0, 0),
            particle(Vec3::new(0.0, 0.0, -0.5), 0.6, 1, 0),
            particle(Vec3::new(-1.2, 0.0, -1.1), 0.4, 2, 0),
            particle(Vec3::new(0.0, 0.0, 1.0), 3.0, 3, 0),
        ]),
        ..Default::default()
    };
    assert_eq!(frame.submitted_quads(&camera), 1);
    let visible = frame.sorted(camera.view, camera.proj * camera.view);
    assert_eq!(visible.iter().map(|v| v.quad.hierarchy_order).collect::<Vec<_>>(), [0]);
    // Survives with every original corner outside.
    let origin = Vec4::new(-2.0, 2.0, 0.5, 1.0);
    assert!(intersects_clip(origin, Vec4::X * 4.0, -Vec4::Y * 4.0));
    // Each plane overlaps individually, while no polygon area survives all planes.
    assert!(!intersects_clip(origin, Vec4::new(3.0, 0.0, 0.0, 0.0), Vec4::new(0.0, -3.0, -2.0, 0.0)));
}

#[test]
fn viewport_count_uses_the_effective_orthographic_aspect() {
    let camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 1.0);
    let scene = crate::ExtractedScene { camera, particle_draws_3d: ParticleDrawFrame3D {
        quads: Arc::from([particle(Vec3::new(1.75, 0.0, -2.0), 0.3, 0, 0)]), ..Default::default()
    }, ..Default::default() };
    assert_eq!(scene.particle_draws_3d.submitted_quads(&camera), 1);
    let narrow = scene.frame_camera([32, 64], 4096).unwrap();
    assert_eq!(scene.particle_draws_3d.submitted_quads_for_frame(&narrow), 0);
}

#[test]
fn particle_3d_production_and_preview_submission_limits() {
    use me_vfx::{EmitterInput3D, ParticleBurst, ParticleSystem3D};
    let config = ParticleSystem3D { max_particles: 4096, rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 65_536 }], ..Default::default() };
    let camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 90.0, 1.0, 0.1, 20.0);
    for (mut simulation, emitters, expected) in [(ParticleSimulation3D::new(1.0 / 60.0).unwrap(), 5, 16_384), (ParticleSimulation3D::new_preview(1.0 / 60.0).unwrap(), 1, 4_096)] {
        simulation.sync_inputs((0..emitters).map(|key| EmitterInput3D { key, hierarchy_order: key as u32, hierarchy_active: true, config: &config, world_transform: Mat4::from_translation(Vec3::new(0.0, 0.0, -2.0)) }));
        simulation.step();
        let alive: usize = simulation.emitters().map(|emitter| emitter.stats.alive).sum();
        let frame = ParticleDrawFrame3D::prepare_resolving(&simulation, ParticleSpritePolicy::Player, |_| unreachable!()).unwrap();
        assert_eq!(alive, expected);
        assert_eq!(frame.submitted_quads(&camera), expected);
    }
}
