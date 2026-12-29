use super::*;
use crate::{ParticleBurst, ParticleCollision3D, ParticleContact3D, ParticleEmissionMesh3D, ParticleFlipbook2D, ParticleFlipbookFrame2D, ParticleFlipbookMode2D};
use me_base::{CookedMesh, CookedVertex};
use std::sync::Arc;

fn emitter(config: &ParticleSystem3D, world_transform: Mat4) -> EmitterInput3D<'_> {
    EmitterInput3D { key: 7, hierarchy_order: 0, hierarchy_active: true, config, world_transform }
}

fn config(count: u32) -> ParticleSystem3D {
    ParticleSystem3D { looping: false, rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count }], lifetime: [2.0; 2], max_particles: count, ..Default::default() }
}

#[test]
fn cooked_mesh_emits_on_indexed_triangles_in_proportion_to_surface_area() {
    let vertices = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(2.0, 0.0, 1.0), Vec3::new(0.0, 2.0, 1.0)];
    let cooked = CookedMesh {
        vertices: vertices.map(|point| CookedVertex { position: point.to_array(), normal: [0.0; 3], uv: [0.0; 2], tangent: [0.0; 4] }).into(),
        indices: vec![0, 1, 2, 3, 4, 5, 0, 0, 1, 6, 3, 4],
        aabb_min: [0.0; 3], aabb_max: [2.0, 2.0, 1.0], sphere_center: [1.0, 1.0, 0.5], sphere_radius: 1.5,
    };
    let modules = ParticleModules3D { mesh: Some(Arc::new(ParticleEmissionMesh3D::from_cooked(&cooked).unwrap())), ..Default::default() };
    let config = config(2048);
    let origin = Vec3::new(-2.0, 3.0, 4.0);
    let mut sim = ParticleSimulation3D::new(0.25).unwrap();
    sim.sync_inputs_with_modules([(emitter(&config, Mat4::from_translation(origin)), Some(&modules))]);
    sim.step();
    let points: Vec<_> = sim.quads().map(|particle| particle.center - origin).collect();
    assert_eq!(points.len(), 2048);
    for point in &points {
        assert!(point.z == 0.0 || point.z == 1.0);
        assert!(point.x >= 0.0 && point.y >= 0.0 && point.x + point.y <= 1.0 + point.z + 1e-6);
    }
    let larger = points.iter().filter(|point| point.z == 1.0).count();
    assert!((1536..=1741).contains(&larger));
    sim.apply_playback(7, ParticlePlayback3D::Restart);
    sim.step();
    assert!(sim.quads().map(|particle| particle.center - origin).eq(points));
}

#[test]
fn fixed_step_flipbook_selects_slices_and_loops_with_base_fallback() {
    let config = ParticleSystem3D { sprite_path: "base.png".into(), sprite_slice_id: 9, ..config(1) };
    let modules = ParticleModules3D { flipbook: ParticleFlipbook2D {
        enabled: true, mode: ParticleFlipbookMode2D::FixedFps { fps: 2.0 },
        frames: vec![ParticleFlipbookFrame2D::default(), ParticleFlipbookFrame2D { sprite_path: "sheet.png".into(), sprite_slice_id: 27, ..Default::default() }],
        ..Default::default()
    }, ..Default::default() };
    let mut sim = ParticleSimulation3D::new(0.25).unwrap();
    sim.sync_inputs_with_modules([(emitter(&config, Mat4::IDENTITY), Some(&modules))]);
    for tick in 0..6 {
        sim.step();
        let particle = sim.quads().next().unwrap();
        let frame = (tick / 2 % 2) as u8;
        let expected = if frame == 0 { ("base.png", 9) } else { ("sheet.png", 27) };
        assert_eq!(particle.age_ticks, tick);
        assert_eq!(particle.flipbook_frame, Some(frame));
        assert_eq!((particle.sprite_path, particle.sprite_slice_id), expected);
    }
}

struct Wall;

impl ParticleCollisionQuery3D for Wall {
    fn sweep(&self, emitter: u64, from: Vec3, direction: Vec3, distance: f32, radius: f32, layers: u32) -> Option<ParticleContact3D> {
        assert_eq!((emitter, from, direction, radius, layers), (7, Vec3::X * 2.0, Vec3::X, 0.5, 1 << 4));
        assert!(distance == 1.0 || distance == 2.0);
        Some(ParticleContact3D { distance: 3.0 - radius - from.x, normal: Vec3::NEG_X })
    }
}

#[test]
fn collision_sweeps_world_space_and_reflects_velocity_in_each_simulation_space() {
    let pose = Mat4::from_scale_rotation_translation(Vec3::new(2.0, 1.0, 1.0), me_base::Quat::IDENTITY, Vec3::X * 2.0);
    let modules = ParticleModules3D { collision: ParticleCollision3D { enabled: true, layer_mask: 1 << 4, restitution: 0.5, radius_scale: 2.0 }, ..Default::default() };
    for (space, velocity) in [(ParticleSimulationSpace::Local, -4.0), (ParticleSimulationSpace::World, -2.0)] {
        let config = ParticleSystem3D { direction: [1.0, 0.0, 0.0], gravity: [0.0; 3], spread_degrees: 0.0, start_speed: [4.0; 2], start_size: [0.5; 2], simulation_space: space, ..config(1) };
        let mut sim = ParticleSimulation3D::new(0.25).unwrap();
        sim.sync_inputs_with_modules([(emitter(&config, pose), Some(&modules))]);
        sim.step_with_collision(Some(&Wall));
        sim.step_with_collision(Some(&Wall));
        let particle = sim.quads().next().unwrap();
        assert!(particle.center.abs_diff_eq(Vec3::X * 2.4999, 1e-6));
        assert_eq!(particle.velocity, Vec3::X * velocity);
    }
}
