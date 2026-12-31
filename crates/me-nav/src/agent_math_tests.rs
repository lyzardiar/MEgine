use super::*;

#[test]
fn reciprocal_avoidance_separates_head_on_agents_until_both_arrive() {
    let endpoints = [Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)];
    let mut agents = endpoints.map(moving);
    let settings = NavAgentMotionSettings3D { speed: 2.0, ..Default::default() };
    let mut min_separation = f32::INFINITY;
    let mut side_step = 0.0_f32;
    for _ in 0..480 {
        let crowd: [_; 2] = std::array::from_fn(|i| NavAvoidanceAgent3D { id: i as u64, position: agents[i].position, velocity: agents[i].velocity,
            radius: 0.5, height: 2.0, reciprocal: agents[i].state == AgentState::Moving });
        let configured = crowd.map(NavAvoidanceParticipant3D::from);
        agents = std::array::from_fn(|i| {
            let path = [endpoints[i], endpoints[1 - i]];
            let sample = |point, poly, _| flat_ground(point, poly);
            let original = step_nav_ground_with_avoidance_3d(settings, agents[i], &path, 1.0 / 60.0, None, Some((crowd[i], &crowd)), sample);
            let next = step_nav_ground_with_configured_avoidance_3d(settings, agents[i], &path, 1.0 / 60.0, None, Some((configured[i], &configured)), sample);
            assert_eq!(next, original);
            next
        });
        min_separation = min_separation.min(agents[0].position.distance(agents[1].position));
        side_step = side_step.max(agents[0].position.z.abs());
    }
    assert!(min_separation >= 0.98, "minimum separation {min_separation}");
    assert!(side_step > 0.25, "lateral detour {side_step}");
    assert!(agents.iter().all(|agent| agent.state == AgentState::Arrived), "{agents:?}");
}

#[test]
fn configured_avoidance_respects_priority_prediction_and_neighbor_order() {
    let body = NavAvoidanceAgent3D { id: 10, position: Vec3::ZERO, velocity: Vec3::X, radius: 0.5, height: 2.0, reciprocal: true };
    let mut agent = NavAvoidanceParticipant3D::from(body);
    let mut opponent = NavAvoidanceParticipant3D::from(NavAvoidanceAgent3D { id: 1, position: Vec3::X * 2.0, velocity: Vec3::NEG_X, ..body });
    opponent.settings.priority = 100;
    let steer = |agent, neighbors: &[NavAvoidanceParticipant3D]| avoidance::velocity(agent, neighbors.iter().copied(), Vec2::X, 1.0, 1.0 / 60.0);
    agent.settings.priority = 0;
    assert_eq!(steer(agent, &[opponent]), Vec2::X);
    agent.settings.priority = 100;
    assert!(steer(agent, &[opponent]).distance_squared(Vec2::X) > 0.01);

    opponent.agent.reciprocal = false;
    agent.settings.prediction_time = 0.1;
    assert_eq!(steer(agent, &[opponent]), Vec2::X);
    agent.settings.prediction_time = 2.0;
    let steer_front = steer(agent, &[opponent]);
    assert!(steer_front.distance_squared(Vec2::X) > 0.01);
    let mut rear = opponent;
    rear.agent.id = 2;
    rear.agent.position = Vec3::NEG_X * 2.0;
    agent.settings.neighbor_limit = Some(1);
    assert_eq!(steer(agent, &[rear, opponent]), steer_front);
    assert_eq!(steer(agent, &[opponent, rear]), steer_front);
    rear.agent.position = Vec3::NEG_X * 1.5;
    assert_eq!(steer(agent, &[opponent, rear]), steer(agent, &[rear]));
}

fn moving(position: Vec3) -> NavAgentStep3D {
    NavAgentStep3D { position, rotation: Quat::IDENTITY, state: AgentState::Moving, ..Default::default() }
}

fn flat_ground(_: Vec3, _: Option<u32>) -> Option<(u32, f32)> {
    Some((0, 0.0))
}

#[test]
fn crosses_segments_and_applies_height_without_changing_xz() {
    let waypoints = [Vec3::ZERO, Vec3::ZERO, Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.25, 0.0, -0.25), Vec3::new(0.25, 0.0, -2.0)];
    let settings = NavAgentMotionSettings3D { speed: 1.0, stopping_distance: 0.5, base_offset: 0.25, auto_braking: false, ..Default::default() };
    let mut initial = moving(Vec3::Y * 0.25);
    initial.current_poly = Some(3);
    let next = step_nav_agent_3d(settings, initial, &waypoints, 1.0, |foot, poly| {
        assert_eq!((foot, poly), (Vec3::new(0.25, 0.0, -0.75), Some(3)));
        Some((8, 0.125))
    });
    assert_eq!(next.position, Vec3::new(0.25, 0.375, -0.75));
    assert_eq!(next.velocity, Vec3::new(0.25, 0.125, -0.75));
    assert_eq!(next.current_segment, 3);
    assert_eq!(next.current_poly, Some(8));
    assert_eq!(next.remaining_distance, 1.25);
}

#[test]
fn failed_surface_sample_stops_without_writing_pose() {
    let waypoints = [Vec3::ZERO, Vec3::X];
    let old = moving(Vec3::ZERO);
    let next = step_nav_agent_3d(NavAgentMotionSettings3D::default(), old, &waypoints, 0.1, |_, _| None);
    assert_eq!(next, old.halt(AgentState::Stopped, Some(NavPathStatus3D::InvalidStart)));
}

#[test]
fn half_turn_uses_positive_yaw_and_zero_turn_speed_preserves_rotation() {
    let waypoints = [Vec3::ZERO, Vec3::Z];
    let old = moving(Vec3::ZERO);
    let settings = NavAgentMotionSettings3D { angular_speed_deg: 90.0, ..Default::default() };
    let next = step_nav_agent_3d(settings, old, &waypoints, 0.1, flat_ground);
    assert!(next.rotation.abs_diff_eq(Quat::from_rotation_y(9.0_f32.to_radians()), 1e-6));
    let settings = NavAgentMotionSettings3D { angular_speed_deg: 0.0, ..settings };
    let tilted = NavAgentStep3D { rotation: Quat::from_rotation_x(0.2), ..old };
    assert_eq!(step_nav_agent_3d(settings, tilted, &waypoints, 0.1, flat_ground).rotation, tilted.rotation);
}

#[test]
fn steering_breaks_only_half_turn_ties_toward_positive_yaw() {
    for (x, sign) in [(0.0, 1.0), (-0.0, 1.0), (f32::EPSILON, 1.0), (0.0001, -1.0), (-0.0001, 1.0)] {
        let rotation = steer(Quat::IDENTITY, Vec3::new(x, 0.0, 1.0), Vec3::ZERO, 0.1);
        assert!(rotation.abs_diff_eq(Quat::from_rotation_y(sign * 0.1), 1e-6), "x={x}, rotation={rotation:?}");
    }
}

#[test]
fn patrol_arrives_at_stop_threshold_and_latches_pose() {
    let route = [
        Vec3::new(-4.0, 0.0, 0.0),
        Vec3::new(-1.2, 0.0, -3.2),
        Vec3::new(-0.8, 0.0, -3.6),
        Vec3::new(0.8, 0.0, -3.6),
        Vec3::new(1.2, 0.0, -3.2),
        Vec3::new(4.0, 0.0, 0.0),
    ];
    let settings = NavAgentMotionSettings3D { speed: 4.0, ..Default::default() };
    let mut step = moving(route[0]);
    for _ in 0..182 {
        step = step_nav_agent_3d(settings, step, &route, 1.0 / 60.0, flat_ground);
    }
    assert_eq!(step.state, AgentState::Moving);
    step = step_nav_agent_3d(settings, step, &route, 1.0 / 60.0, flat_ground);
    assert_eq!(step.state, AgentState::Arrived);
    assert!(step.position.abs_diff_eq(Vec3::new(3.9341, 0.0, -0.0753), 1e-4));
    assert_eq!((step.current_speed, step.remaining_distance, step.velocity), (0.0, 0.0, Vec3::ZERO));
    for _ in 183..190 {
        assert_eq!(step_nav_agent_3d(settings, step, &[], 1.0 / 60.0, |_, _| panic!("arrived agent sampled terrain")), step);
    }
}
