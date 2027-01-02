use super::*;

fn make_crowd(count: usize) -> Vec<NavAvoidanceParticipant3D> {
    (0..count)
        .map(|i| {
            let row = (i / 8) as f32;
            let col = (i % 8) as f32;
            let angle = (i as f32) * 0.7;
            let speed = if i % 5 == 0 { 0.0 } else { 1.5 + (i % 4) as f32 * 0.7 };
            let radius = 0.35 + (i % 3) as f32 * 0.2;
            NavAvoidanceParticipant3D {
                agent: NavAvoidanceAgent3D {
                    id: (i as u64) + 1,
                    position: Vec3::new(col * 3.0 - 10.0, if i % 7 == 0 { 4.0 } else { 0.0 }, row * 3.0 - 8.0),
                    velocity: Vec3::new(angle.cos() * speed, 0.0, angle.sin() * speed),
                    radius,
                    height: 2.0,
                    reciprocal: i % 5 != 0,
                },
                settings: NavAvoidanceSettings3D {
                    priority: ((i * 17) % 101) as u8,
                    prediction_time: 0.8 + (i % 4) as f32 * 0.6,
                    neighbor_limit: if i % 2 == 0 { None } else { Some(6) },
                },
            }
        })
        .collect()
}

#[test]
fn spatial_hash_avoidance_matches_brute_force_for_crowd() {
    let crowd = make_crowd(48);
    assert!(crowd.len() > grid::GRID_THRESHOLD);
    let index = NavCrowdIndex3D::build(&crowd);
    for (idx, &agent) in crowd.iter().enumerate() {
        let angle = (idx as f32) * 0.37;
        let preferred = Vec2::new(angle.cos(), angle.sin()) * 2.5;
        let speed = preferred.length();
        let grid_vel = velocity_indexed(agent, &crowd, &index, preferred, speed, 1.0 / 60.0);
        let brute_vel = velocity(agent, crowd.iter().copied(), preferred, speed, 1.0 / 60.0);
        assert_eq!(
            grid_vel.to_array().map(f32::to_bits),
            brute_vel.to_array().map(f32::to_bits),
            "agent {idx} mismatch: grid={grid_vel:?}, brute={brute_vel:?}"
        );
    }
}

#[test]
fn spatial_hash_falls_back_cleanly_for_extreme_coords() {
    let mut crowd = make_crowd(24);
    crowd[0].agent.position = Vec3::new(1e12, 0.0, -1e12);
    let index = NavCrowdIndex3D::build(&crowd);
    let agent = crowd[0];
    let preferred = Vec2::new(1.0, 0.0);
    let grid_vel = velocity_indexed(agent, &crowd, &index, preferred, 1.0, 1.0 / 60.0);
    let brute_vel = velocity(agent, crowd.iter().copied(), preferred, 1.0, 1.0 / 60.0);
    assert_eq!(grid_vel.to_array().map(f32::to_bits), brute_vel.to_array().map(f32::to_bits));
}

#[test]
fn spatial_hash_matches_brute_force_when_neighbor_speed_overflows() {
    let mut crowd = make_crowd(24);
    assert!(crowd.len() > grid::GRID_THRESHOLD);
    crowd[1].agent.reciprocal = true;
    crowd[1].agent.velocity = Vec3::new(1e20, 0.0, 0.0);
    crowd[1].agent.position = Vec3::new(1.5, 0.0, 0.0);
    let index = NavCrowdIndex3D::build(&crowd);
    let mut agent = crowd[0];
    agent.agent.position = Vec3::ZERO;
    let preferred = Vec2::new(1.0, 0.0);
    let grid_vel = velocity_indexed(agent, &crowd, &index, preferred, 1.0, 1.0 / 60.0);
    let brute_vel = velocity(agent, crowd.iter().copied(), preferred, 1.0, 1.0 / 60.0);
    assert_eq!(grid_vel.to_array().map(f32::to_bits), brute_vel.to_array().map(f32::to_bits));
}

#[test]
#[ignore = "Release microbenchmark"]
fn bench_m3_nav_crowd_avoidance_512() {
    use std::time::Instant;
    let crowd: Vec<NavAvoidanceParticipant3D> = (0..512)
        .map(|i| {
            let row = (i / 24) as f32;
            let col = (i % 24) as f32;
            let angle = (i as f32) * 0.7;
            NavAvoidanceParticipant3D {
                agent: NavAvoidanceAgent3D {
                    id: (i as u64) + 1,
                    position: Vec3::new(col * 4.0, 0.0, row * 4.0),
                    velocity: Vec3::new(angle.cos() * 2.0, 0.0, angle.sin() * 2.0),
                    radius: 0.4,
                    height: 2.0,
                    reciprocal: true,
                },
                settings: NavAvoidanceSettings3D {
                    priority: 50,
                    prediction_time: 1.0,
                    neighbor_limit: Some(8),
                },
            }
        })
        .collect();
    let prefs: Vec<Vec2> = (0..crowd.len())
        .map(|i| {
            let a = (i as f32) * 0.37;
            Vec2::new(a.cos(), a.sin()) * 2.5
        })
        .collect();

    let iters = 30u32;
    let mut sum_brute = Vec2::ZERO;
    let t_brute = Instant::now();
    for _ in 0..iters {
        for (i, &agent) in crowd.iter().enumerate() {
            sum_brute += velocity(agent, crowd.iter().copied(), prefs[i], 2.5, 1.0 / 60.0);
        }
    }
    let brute_us = t_brute.elapsed().as_secs_f64() * 1e6 / iters as f64;

    let mut index = NavCrowdIndex3D::default();
    let mut sum_grid = Vec2::ZERO;
    let t_grid = Instant::now();
    for _ in 0..iters {
        index.rebuild(&crowd);
        for (i, &agent) in crowd.iter().enumerate() {
            sum_grid += velocity_indexed(agent, &crowd, &index, prefs[i], 2.5, 1.0 / 60.0);
        }
    }
    let grid_us = t_grid.elapsed().as_secs_f64() * 1e6 / iters as f64;
    assert_eq!(sum_brute.to_array().map(f32::to_bits), sum_grid.to_array().map(f32::to_bits));
    println!(
        "[BENCH me-nav avoidance 512 agents] brute={brute_us:.1}us | crowd-index={grid_us:.1}us ({:.1}x)",
        brute_us / grid_us.max(1e-6)
    );
}
