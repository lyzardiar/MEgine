use super::*;
use crate::{EmitterInput2D, ParticleBurst, ParticleColorKey, ParticleSimulation2D, ParticleSizeKey, ParticleSystem2D};
use me_base::Quat;

const DT: f64 = 1.0 / 60.0;

fn input(key: u64, hierarchy_order: u32, config: &ParticleSystem3D, world_transform: Mat4) -> EmitterInput3D<'_> {
    EmitterInput3D { key, hierarchy_order, hierarchy_active: true, config, world_transform }
}

fn burst(time_seconds: f64, count: u32) -> ParticleBurst { ParticleBurst { time_seconds, count } }

fn counts(stats: ParticleStats3D) -> (u64, u64, u64, u64, usize) {
    assert_eq!(stats.requested, stats.spawned + stats.dropped_capacity);
    assert_eq!(stats.alive as u64, stats.spawned - stats.expired - stats.invalid);
    (stats.requested, stats.spawned, stats.expired, stats.dropped_capacity, stats.alive)
}

fn close(actual: f32, expected: f32) { assert!((actual - expected).abs() <= 1e-5, "{actual} != {expected}"); }

fn close_center(actual: Vec3, expected: Vec3) {
    for (actual, expected) in actual.to_array().into_iter().zip(expected.to_array()) { close(actual, expected); }
}

#[test]
fn particle_3d_birth_volumes_and_cones_are_uniform_and_repeatable() {
    const N: u32 = 4096;
    let axis = Vec3::new(1.0, -2.0, 3.0).normalize();
    for shape in [ParticleShape3D::Point, ParticleShape3D::Sphere { radius: 2.0 }, ParticleShape3D::Box { half_extents: [1.0, 2.0, 0.0] }] {
        for spread in [0.0_f32, 0.01, 55.0, 180.0] {
            let config = ParticleSystem3D {
                shape, spread_degrees: spread, direction: axis.to_array(), seed: 743, start_speed: [4.0; 2],
                rate_per_second: 0.0, bursts: vec![burst(0.0, N)], max_particles: N, ..Default::default()
            };
            let mut simulation = ParticleSimulation3D::new(DT).unwrap();
            simulation.sync_inputs([input(1, 0, &config, Mat4::IDENTITY)]);
            simulation.step();
            let initial: Vec<_> = simulation.quads().map(|q| q.center).collect();
            assert_eq!(initial.len(), N as usize);
            let mut sum = Vec3::ZERO;
            let mut second = Vec3::ZERO;
            let mut cos_sum = 0.0;
            let cos_min = spread.to_radians().cos();
            simulation.step();
            for (origin, sample) in initial.iter().copied().zip(simulation.quads()) {
                let direction = (sample.center - origin) / (4.0 * DT as f32);
                close(direction.length(), 1.0);
                let cos = axis.dot(direction);
                assert!(cos >= cos_min - 1e-5);
                cos_sum += f64::from(cos);
                match shape {
                    ParticleShape3D::Point => assert_eq!(origin, Vec3::ZERO),
                    ParticleShape3D::Sphere { radius } => assert!(origin.length() <= radius + 1e-6),
                    ParticleShape3D::Box { half_extents } => assert!(origin.abs().cmple(Vec3::from_array(half_extents)).all()),
                }
                sum += origin;
                second += origin * origin;
            }
            assert!((cos_sum / f64::from(N) - f64::from(1.0 + cos_min) / 2.0).abs() < 0.03);
            assert!((sum / N as f32).abs().max_element() < 0.06);
            let expected = match shape {
                ParticleShape3D::Point => Vec3::ZERO,
                ParticleShape3D::Sphere { .. } => Vec3::splat(4.0 / 5.0),
                ParticleShape3D::Box { .. } => Vec3::new(1.0, 4.0, 0.0) / 3.0,
            };
            assert!((second / N as f32 - expected).abs().max_element() < 0.06);
            let first: Vec<_> = simulation.quads().map(|q| (q.ordinal, q.center, q.life_ticks, q.size)).collect();
            simulation.apply_playback(1, ParticlePlayback3D::Restart);
            simulation.step();
            assert!(simulation.quads().map(|q| q.center).eq(initial));
            simulation.step();
            assert!(simulation.quads().map(|q| (q.ordinal, q.center, q.life_ticks, q.size)).eq(first));
        }
    }
}

#[test]
fn particle_3d_gravity_and_motion_use_the_selected_simulation_space() {
    let local = ParticleSystem3D {
        simulation_space: ParticleSimulationSpace::Local, shape: ParticleShape3D::Box { half_extents: [1.0, 0.5, 2.0] },
        direction: [1.0, 0.0, 0.0], start_speed: [3.0; 2], gravity: [0.0, -9.0, 2.0], lifetime: [3.0; 2],
        rate_per_second: 0.0, bursts: vec![burst(0.0, 1)], looping: false, ..Default::default()
    };
    let world = ParticleSystem3D { simulation_space: ParticleSimulationSpace::World, ..local.clone() };
    let at = |matrix| [input(1, 0, &local, matrix), input(2, 1, &world, matrix)];
    let initial = Mat4::from_scale_rotation_translation(Vec3::new(2.0, 3.0, 1.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(3.0, 5.0, 7.0));
    let moved = Mat4::from_scale_rotation_translation(Vec3::new(3.0, 1.0, 0.5), Quat::from_rotation_x(0.5), Vec3::new(-5.0, 6.0, 1.0));
    let mut sim = ParticleSimulation3D::new(0.125).unwrap();
    sim.sync_inputs(at(initial));
    sim.step();
    let origin = sim.quads().next().unwrap().center;
    let offset = sample_position(local.shape, local.seed, 0);
    close_center(origin, initial.transform_point3(offset));
    assert!(sim.quads().all(|q| q.center == origin));
    sim.sync_inputs(at(moved));
    for tick in 0..=8 {
        let t = tick as f32 * 0.125;
        let delta = Vec3::from_array(local.gravity) * (0.5 * t * t);
        for q in sim.quads() {
            assert_eq!((q.age_ticks, q.size, q.ordinal), (tick, 0.25, 0));
            let expected = if q.emitter_key == 1 { moved.transform_point3(offset + Vec3::X * (3.0 * t) + delta) }
                else { origin + Vec3::Y * (3.0 * t) + delta };
            close_center(q.center, expected);
        }
        assert_eq!(sim.quads().count(), 2);
        sim.step();
    }
}

#[test]
fn particle_3d_fixed_step_only_projects_surviving_integrated_positions() {
    let config = ParticleSystem3D {
        simulation_space: ParticleSimulationSpace::Local, direction: [1.0, 0.0, 0.0], start_speed: [4.0; 2],
        gravity: [-16.0, 0.0, 0.0], rate_per_second: 0.0, bursts: vec![burst(0.0, 1)], looping: false, ..Default::default()
    };
    let short = ParticleSystem3D { lifetime: [0.5; 2], ..config.clone() };
    let inputs = |matrix| [input(1, 0, &config, matrix), input(2, 1, &short, matrix)];
    let mut sim = ParticleSimulation3D::new(0.25).unwrap();
    sim.sync_inputs(inputs(Mat4::IDENTITY));
    sim.step();
    sim.step();
    assert!(sim.quads().all(|q| q.center.x == 0.5));
    // The previous center would overflow at the new transform. One particle returns to zero, the other expires.
    let moved = Mat4::from_scale_rotation_translation(Vec3::new(2e38, 1.0, 1.0), Quat::IDENTITY, Vec3::X * 3e38);
    sim.sync(inputs(moved).into_iter().map(|input| (input, None)), SyncMode::BeforeStep);
    sim.step();
    assert_eq!(counts(sim.emitter(1).unwrap().stats), (1, 1, 0, 0, 1));
    assert_eq!(counts(sim.emitter(2).unwrap().stats), (1, 1, 1, 0, 0));
    assert_eq!(sim.quads().next().unwrap().center.x, 3e38);
    assert!(sim.emitters().all(|emitter| emitter.diagnostic.is_none()));
}

#[test]
fn particle_3d_nonfinite_centers_release_capacity_at_birth_and_on_a_paused_move() {
    let huge = Mat4::from_scale(Vec3::splat(f32::MAX));
    let config = ParticleSystem3D {
        shape: ParticleShape3D::Box { half_extents: [1024.0; 3] }, rate_per_second: 0.0,
        bursts: vec![burst(0.0, 1)], looping: false, ..Default::default()
    };
    let local = ParticleSystem3D { simulation_space: ParticleSimulationSpace::Local, ..config.clone() };
    let mut sim = ParticleSimulation3D::with_capacity(DT, 1).unwrap();
    let inputs = |matrix| [input(1, 0, &config, huge), input(2, 1, &local, matrix)];
    sim.sync_inputs(inputs(Mat4::IDENTITY));
    sim.step();
    let first = sim.emitter(1).unwrap();
    assert_eq!(counts(first.stats), (1, 1, 0, 0, 0));
    assert_eq!(first.stats.invalid, 1);
    assert_eq!(sim.quads().next().unwrap().emitter_key, 2);
    sim.sync_inputs(inputs(huge));
    assert_eq!(sim.quads().count(), 0);
    assert_eq!(sim.fixed_step(), 1);
    for _ in 0..2 {
        let second = sim.emitter(2).unwrap();
        assert_eq!(counts(second.stats), (1, 1, 0, 0, 0));
        assert_eq!(second.diagnostic, Some(&ParticleDiagnostic3D::NonFiniteState));
        sim.step();
    }
    assert!(sim.emitter(2).unwrap().diagnostic.is_none());
}

#[test]
fn particle_3d_shape_and_dynamics_validation_reports_the_exact_field() {
    let config = ParticleSystem3D {
        shape: ParticleShape3D::Box { half_extents: [0.0, 32.0, 1024.0] },
        simulation_space: ParticleSimulationSpace::Local, spread_degrees: 180.0, gravity: [-1000.0, 0.0, 1000.0], ..Default::default()
    };
    config.validate().unwrap();
    assert_eq!(ron::from_str::<ParticleSystem3D>(&ron::to_string(&config).unwrap()).unwrap(), config);
    for (bad, field) in [
        (ParticleSystem3D { shape: ParticleShape3D::Sphere { radius: f32::NAN }, ..config.clone() }, "shape.radius"),
        (ParticleSystem3D { shape: ParticleShape3D::Box { half_extents: [0.0, -0.5, 2.0] }, ..config.clone() }, "shape.half_extents[1]"),
        (ParticleSystem3D { gravity: [0.0, 0.0, f32::INFINITY], ..config.clone() }, "gravity[2]"),
        (ParticleSystem3D { gravity: [-1000.5, 0.0, 0.0], ..config.clone() }, "gravity[0]"),
        (ParticleSystem3D { spread_degrees: 180.01, ..config }, "spread_degrees"),
    ] {
        assert_eq!(bad.validate().unwrap_err().field, field);
    }
}

#[test]
fn particle_3d_fixed_steps_f0_through_f7_and_request_ordinals() {
    let config = ParticleSystem3D {
        seed: 7, duration: 4.0 * DT, looping: false, lifetime: [3.0 * DT; 2], rate_per_second: 30.0,
        bursts: vec![burst(0.0, 2), burst(2.0 * DT, 1)], max_particles: 2, ..Default::default()
    };
    let mut simulation = ParticleSimulation3D::new(DT).unwrap();
    let fixture: [(_, &[u64]); 8] = [
        ((0, 0, 0, 0, 0), &[]), ((2, 2, 0, 0, 2), &[0, 1]), ((3, 2, 0, 1, 2), &[0, 1]),
        ((4, 2, 0, 2, 2), &[0, 1]), ((5, 3, 2, 2, 1), &[4]), ((5, 3, 2, 2, 1), &[4]),
        ((5, 3, 2, 2, 1), &[4]), ((5, 3, 3, 2, 0), &[]),
    ];
    simulation.sync_inputs([input(1, 0, &config, Mat4::IDENTITY)]);
    for (frame, (expected, ordinals)) in fixture.into_iter().enumerate() {
        if frame > 0 { simulation.step(); }
        let emitter = simulation.emitter(1).unwrap();
        assert_eq!(emitter.fixed_step, frame as u64);
        assert_eq!(emitter.actual_seed, Some(7));
        assert_eq!(counts(emitter.stats), expected, "F{frame}");
        assert_eq!(emitter.particles().map(|particle| particle.ordinal).collect::<Vec<_>>(), ordinals, "F{frame}");
    }
}

#[test]
fn particle_3d_rate_remainder_survives_one_step_loops() {
    let config = ParticleSystem3D { duration: DT, rate_per_second: 15.0, ..Default::default() };
    let mut simulation = ParticleSimulation3D::new(DT).unwrap();
    simulation.sync_inputs([input(1, 0, &config, Mat4::IDENTITY)]);
    for frame in 1..=4 {
        simulation.step();
        assert_eq!(simulation.emitter(1).unwrap().stats.requested, u64::from(frame == 4));
    }
    assert_eq!(simulation.quads().next().unwrap().ordinal, 0);
}

#[test]
fn particle_3d_rounds_half_steps_up_and_clamps_burst_to_final_window() {
    let config = ParticleSystem3D {
        duration: 0.1875, looping: false, lifetime: [0.1875; 2], rate_per_second: 0.0,
        bursts: vec![burst(0.0625, 1), burst(0.18, 2)], ..Default::default()
    };
    let mut simulation = ParticleSimulation3D::new(0.125).unwrap();
    simulation.sync_inputs([input(1, 0, &config, Mat4::IDENTITY)]);
    simulation.step();
    assert_eq!(simulation.quads().count(), 0);
    simulation.step();
    assert_eq!(simulation.quads().map(|particle| (particle.ordinal, particle.life_ticks)).collect::<Vec<_>>(), [(0, 2), (1, 2), (2, 2)]);
    simulation.step();
    assert_eq!(counts(simulation.emitter(1).unwrap().stats), (3, 3, 0, 0, 3));
    simulation.step();
    assert_eq!(counts(simulation.emitter(1).unwrap().stats), (3, 3, 3, 0, 0));
}

#[test]
fn particle_3d_samples_slots_and_curves_in_world_space_across_parent_motion() {
    let config = ParticleSystem3D {
        seed: 7, direction: [1.0, 1.0, 0.0], duration: DT * 2.0, looping: false, rate_per_second: 60.0,
        start_speed: [2.0, 6.0], lifetime: [4.0 * DT, 8.0 * DT], start_size: [0.5, 2.5],
        color_gradient: vec![ParticleColorKey { t: 0.0, value: [1.0, 0.0, 0.0, 1.0] }, ParticleColorKey { t: 0.5, value: [0.0, 1.0, 0.0, 0.5] }, ParticleColorKey { t: 1.0, value: [0.0, 0.0, 1.0, 0.0] }],
        size_curve: vec![ParticleSizeKey { t: 0.0, value: 1.0 }, ParticleSizeKey { t: 0.5, value: 2.0 }, ParticleSizeKey { t: 1.0, value: 0.0 }],
        sprite_guid: Some(AssetGuid([7; 16])), sprite_path: "assets/sprite.png".into(), sprite_slice_id: 4, blend_mode: ParticleBlendMode::Additive, ..Default::default()
    };
    // Top 24 bits of PCG32 for seed 7, ordinals 0 and 1, slots 3/4/5.
    let unit = 1.0 / 16_777_216.0_f64;
    let expected = [[10_284_871, 976_731, 433_818], [11_973_964, 16_293_238, 3_171_297]].map(|bits| {
        let [speed, life, size] = bits.map(|u| f64::from(u) * unit);
        ((2.0 + 4.0 * speed) as f32, (4.0 + 4.0 * life).round() as u64, (0.5 + 2.0 * size) as f32)
    });
    let local = Mat4::from_translation(Vec3::X);
    let parent = Mat4::from_scale_rotation_translation(Vec3::new(2.0, 4.0, 3.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(5.0, 4.0, 3.0));
    let mut simulation = ParticleSimulation3D::new(DT).unwrap();
    let old_direction = Vec3::new(1.0, 1.0, 0.0).normalize();
    let new_direction = Vec3::new(-4.0, 2.0, 0.0).normalize();
    let old_colors = [[1.0, 0.0, 0.0, 1.0], [0.5, 0.5, 0.0, 0.75], [0.0, 1.0, 0.0, 0.5], [0.0, 0.5, 0.5, 0.25]];
    for (age, size_multiplier) in [1.0, 1.5, 2.0, 1.0].into_iter().enumerate() {
        let world = if age == 0 { local } else { parent * local };
        simulation.sync_inputs([input(8, 3, &config, world)]);
        simulation.step();
        let mut particles = simulation.quads();
        let old = particles.next().unwrap();
        assert_eq!((old.emitter_key, old.hierarchy_order, old.ordinal, old.age_ticks, old.life_ticks), (8, 3, 0, age as u64, expected[0].1));
        close_center(old.center, Vec3::X + old_direction * (expected[0].0 * age as f32 * DT as f32));
        close(old.size, expected[0].2 * size_multiplier);
        for (actual, expected) in old.color.into_iter().zip(old_colors[age]) { close(actual, expected); }
        assert_eq!((old.blend_mode, old.sprite_guid, old.sprite_path, old.sprite_slice_id), (config.blend_mode, config.sprite_guid, config.sprite_path.as_str(), 4));
        if age > 0 {
            let new = particles.next().unwrap();
            assert_eq!((new.ordinal, new.life_ticks), (1, expected[1].1));
            close_center(new.center, Vec3::new(5.0, 6.0, 3.0) + new_direction * (expected[1].0 * (age - 1) as f32 * DT as f32));
            if age == 1 { close(new.size, expected[1].2); }
        }
        assert!(particles.next().is_none());
    }
}

#[test]
fn particle_3d_zero_size_or_alpha_keeps_particles_alive() {
    let config = ParticleSystem3D { bursts: vec![burst(0.0, 1)], rate_per_second: 0.0, start_size: [0.0; 2], ..Default::default() };
    let mut transparent = ParticleSystem3D { start_size: [1.0; 2], ..config.clone() };
    for key in &mut transparent.color_gradient { key.value[3] = 0.0; }
    let mut simulation = ParticleSimulation3D::new(DT).unwrap();
    simulation.sync_inputs([input(1, 0, &config, Mat4::IDENTITY), input(2, 1, &transparent, Mat4::IDENTITY)]);
    simulation.step();
    assert_eq!(simulation.emitters().map(|emitter| emitter.particles().count()).sum::<usize>(), 2);
    assert_eq!(simulation.quads().count(), 0);
}

#[test]
fn particle_3d_invalid_pose_recovers_and_session_resets_at_input_boundary() {
    let mut config = ParticleSystem3D { bursts: vec![burst(0.0, 1)], rate_per_second: 0.0, ..Default::default() };
    let valid_pose = Mat4::from_scale(Vec3::new(0.0, f32::MIN_POSITIVE, 0.0));
    let mut simulation = ParticleSimulation3D::new(DT).unwrap();
    simulation.sync_inputs([input(1, 0, &config, valid_pose)]);
    simulation.step();
    assert_eq!(simulation.quads().count(), 1);
    for invalid in [Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0)), Mat4::from_translation(Vec3::splat(f32::NAN))] {
        simulation.sync_inputs([input(1, 0, &config, invalid)]);
        simulation.step();
        let emitter = simulation.emitter(1).unwrap();
        assert_eq!(emitter.diagnostic, Some(&ParticleDiagnostic3D::InvalidTransform));
        assert_eq!((emitter.actual_seed, emitter.fixed_step, emitter.stats.alive), (None, 0, 0));
        simulation.sync_inputs([input(1, 0, &config, valid_pose)]);
        simulation.step();
        let emitter = simulation.emitter(1).unwrap();
        assert_eq!((emitter.diagnostic, emitter.fixed_step), (None, 1));
        assert_eq!(emitter.quads().next().unwrap().ordinal, 0);
    }
    config.seed = 0;
    simulation.sync_inputs([input(1, 0, &config, valid_pose)]);
    simulation.step();
    assert_eq!(simulation.emitter(1).unwrap().actual_seed, Some(0));
    assert_eq!(simulation.emitter(1).unwrap().fixed_step, 1);
    simulation.sync_inputs([EmitterInput3D { hierarchy_active: false, ..input(1, 0, &config, valid_pose) }]);
    simulation.step();
    assert_eq!(simulation.emitter(1).unwrap().stats, ParticleStats3D::default());

    config.play_on_awake = false;
    simulation.sync_inputs([input(1, 0, &config, valid_pose)]);
    simulation.step();
    assert_eq!(simulation.emitter(1).unwrap().actual_seed, None);
    assert!(simulation.play(1));
    simulation.step();
    assert_eq!(simulation.quads().next().unwrap().ordinal, 0);
    config.enabled = false;
    simulation.sync_inputs([input(1, 0, &config, valid_pose)]);
    assert_eq!(simulation.quads().count(), 0);
    assert!(!simulation.play(1));

    simulation.sync_inputs([]);
    assert!(simulation.emitter(1).is_none());
}

#[test]
fn particle_3d_counts_nonfinite_motion_separately_and_reclaims_it() {
    let config = ParticleSystem3D { rate_per_second: 60.0, ..Default::default() };
    let mut simulation = ParticleSimulation3D::with_capacity(DT, 1).unwrap();
    simulation.sync_inputs([input(1, 0, &config, Mat4::IDENTITY)]);
    simulation.step();
    simulation.emitters.get_mut(&1).unwrap().session.as_mut().unwrap().particles[0].velocity = Vec3::splat(f32::INFINITY);
    simulation.step();
    let emitter = simulation.emitter(1).unwrap();
    assert_eq!(emitter.diagnostic, Some(&ParticleDiagnostic3D::NonFiniteState));
    assert_eq!(emitter.stats.invalid, 1);
    assert_eq!(counts(emitter.stats), (2, 2, 0, 0, 1));
    assert_eq!(emitter.quads().next().unwrap().ordinal, 1);
}

#[test]
fn particle_3d_budget_uses_preorder_reclaims_globally_and_leaves_2d_untouched() {
    let early = ParticleSystem3D { rate_per_second: 0.0, bursts: vec![burst(0.0, 1), burst(DT, 2)], lifetime: [DT; 2], ..Default::default() };
    let late = ParticleSystem3D { rate_per_second: 0.0, bursts: vec![burst(0.0, 2), burst(DT, 1), burst(2.0 * DT, 1)], lifetime: [DT; 2], ..Default::default() };
    let mut simulation = ParticleSimulation3D::with_capacity(DT, 2).unwrap();
    simulation.sync_inputs([input(1, 9, &late, Mat4::IDENTITY), input(2, 0, &early, Mat4::IDENTITY)]);
    let config_2d = ParticleSystem2D { rate_per_second: 0.0, bursts: vec![burst(0.0, 1)], ..Default::default() };
    let mut simulation_2d = ParticleSimulation2D::new(DT).unwrap();
    simulation_2d.set_max_particles_per_session(1);
    simulation_2d.sync_inputs([EmitterInput2D { key: 2, hierarchy_order: 0, hierarchy_active: true, config: &config_2d, world_transform: Mat4::IDENTITY }]);
    simulation_2d.step();
    simulation.step();
    assert_eq!(simulation.quads().map(|particle| particle.emitter_key).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(counts(simulation.emitter(1).unwrap().stats), (2, 1, 0, 1, 1));
    simulation.step();
    assert_eq!(counts(simulation.emitter(2).unwrap().stats), (3, 3, 1, 0, 2));
    assert_eq!(counts(simulation.emitter(1).unwrap().stats), (3, 1, 1, 2, 0));
    assert_eq!(simulation.quads().map(|particle| particle.ordinal).collect::<Vec<_>>(), [1, 2]);
    simulation.step();
    assert_eq!(counts(simulation.emitter(1).unwrap().stats), (4, 2, 1, 2, 1));
    assert_eq!(simulation.quads().next().unwrap().ordinal, 3);
    assert_eq!(simulation_2d.emitter(2).unwrap().stats.alive, 1);
    assert_eq!(simulation_2d.emitter(2).unwrap().stats.dropped_capacity, 0);
}

#[test]
fn particle_3d_production_and_preview_limits_bound_drawable_inputs_and_tail_requests() {
    let config = ParticleSystem3D { max_particles: 4096, bursts: vec![burst(0.0, 65_536); 32], rate_per_second: 0.0, ..Default::default() };
    let mut game = ParticleSimulation3D::new(DT).unwrap();
    let mut preview = ParticleSimulation3D::new_preview(DT).unwrap();
    game.sync_inputs((0..5).rev().map(|key| input(key, key as u32, &config, Mat4::IDENTITY)));
    preview.sync_inputs([input(4, 4, &config, Mat4::IDENTITY)]);
    game.step();
    preview.step();
    for simulation in [&game, &preview] {
        assert_eq!(simulation.quads().count(), simulation.capacity());
        assert_eq!(simulation.emitters().map(|emitter| emitter.stats.alive).sum::<usize>(), simulation.capacity());
        for emitter in simulation.emitters() {
            assert_eq!(counts(emitter.stats).0, 2_097_152);
            assert_eq!(emitter.stats.invalid, 0);
        }
    }
    assert_eq!(game.capacity(), MAX_PARTICLES_PER_SESSION_3D);
    assert_eq!(preview.capacity(), MAX_PARTICLES_PER_PREVIEW_3D);
    assert_eq!(game.emitter(4).unwrap().stats.dropped_capacity, 2_097_152);
    assert_eq!(preview.emitter(4).unwrap().stats.spawned, 4096);
}

#[test]
fn particle_3d_validation_and_author_data_roundtrip() {
    let config = ParticleSystem3D { seed: 0, sprite_guid: Some(AssetGuid([9; 16])), sprite_path: "assets/p.png".into(), sprite_slice_id: 2, ..Default::default() };
    config.validate().unwrap();
    assert_eq!(ron::from_str::<ParticleSystem3D>("()").unwrap(), ParticleSystem3D::default());
    assert_eq!(ron::from_str::<ParticleSystem3D>(&ron::to_string(&config).unwrap()).unwrap(), config);
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&config).unwrap();
    assert_eq!(rkyv::from_bytes::<ParticleSystem3D, rkyv::rancor::Error>(&bytes).unwrap(), config);
    let mut invalid = config;
    invalid.direction = [0.0; 3];
    assert_eq!(invalid.validate().unwrap_err().field, "direction");
    invalid.direction = [1.0, f32::NAN, 0.0];
    assert_eq!(invalid.validate().unwrap_err().field, "direction[1]");
    invalid.direction = [1.0, 0.0, 0.0];
    invalid.lifetime = [1.0, 0.5];
    assert_eq!(invalid.validate().unwrap_err().field, "lifetime[1]");
    invalid.lifetime = [1.0; 2];
    invalid.color_gradient[0].t = 0.1;
    assert_eq!(invalid.validate().unwrap_err().field, "color_gradient[0].t");
    invalid.color_gradient[0].t = 0.0;
    invalid.size_curve[1].value = 4.1;
    assert_eq!(invalid.validate().unwrap_err().field, "size_curve[1].value");
    assert!(ParticleSimulation3D::new(f64::NAN).is_err());
}
