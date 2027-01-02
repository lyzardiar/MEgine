use super::{
    AgentState, LinkTraversal, NavAgent3D, NavAgentRuntime3D, NavPathStatus3D, WorldPose,
    is_navigation_play, nav_agent_avoidance_3d, published_navigation, world_pose,
};
use crate::navigation::agent_link::step_link;
use me_app::Time;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, World};
use me_nav::{
    NavAgentStep3D, NavAvoidanceAgent3D, NavAvoidanceParticipant3D, NavCrowdIndex3D,
    step_nav_ground_with_crowd_index_3d,
};
use std::collections::BTreeMap;

pub fn step_nav_agents_3d_system(world: &mut World) {
    if !is_navigation_play(world) || !crate::hierarchy::has_live_component::<NavAgent3D>(world) {
        return;
    }
    let dt = world.get_resource::<Time>().map_or(1.0 / 60.0, |time| time.fixed_dt);
    let snapshot = published_navigation(world);
    let mut query = world.query::<(Entity, &NavAgent3D, Option<&HierarchyOrder>)>();
    let mut agents: Vec<_> = query
        .iter(world)
        .map(|(id, agent, order)| (id, *agent, order.copied(), crate::hierarchy::is_hierarchy_active(world, id)))
        .collect();
    me_base::sort::sort_by_key(&mut agents, |(id, _, order, _)| {
        (order.map_or(u32::MAX, |order| order.0), id.to_bits())
    });
    let mut crowds: BTreeMap<u32, Vec<NavAvoidanceParticipant3D>> = BTreeMap::new();
    let agents: Vec<_> = agents
        .into_iter()
        .map(|(entity, agent, _, active)| {
            let slot = snapshot.for_agent_type(agent.agent_type_id);
            let mesh = slot.and_then(|s| s.mesh.as_deref()).filter(|mesh| !mesh.is_empty());
            let pose = world_pose(world, entity);
            let visitor = mesh.zip(pose.as_ref()).filter(|_| agent.enabled && active).and_then(|(mesh, pose)| {
                let runtime = world.get::<NavAgentRuntime3D>(entity);
                if runtime.is_some_and(|runtime| runtime.traversal.is_some()) {
                    return None;
                }
                let settings = agent.motion_settings();
                let bake = mesh.baked().settings;
                let body = NavAvoidanceAgent3D {
                    id: entity.to_bits(),
                    position: pose.position - Vec3::Y * settings.base_offset,
                    velocity: runtime.map_or(Vec3::ZERO, |runtime| runtime.velocity),
                    radius: bake.agent_radius,
                    height: bake.agent_height,
                    reciprocal: settings.speed > 0.0
                        && runtime.is_some_and(|runtime| runtime.state == AgentState::Moving),
                };
                let visitor = NavAvoidanceParticipant3D {
                    agent: body,
                    settings: nav_agent_avoidance_3d(world, entity).unwrap_or_default(),
                };
                crowds.entry(agent.agent_type_id).or_default().push(visitor);
                Some(visitor)
            });
            (entity, agent, active, pose, visitor)
        })
        .collect();
    let crowd_indices: BTreeMap<u32, NavCrowdIndex3D> = crowds
        .iter()
        .map(|(&agent_type_id, crowd)| (agent_type_id, NavCrowdIndex3D::build(crowd)))
        .collect();
    for (entity, agent, active, pose, visitor) in agents {
        let slot = snapshot.for_agent_type(agent.agent_type_id);
        let mesh = slot.and_then(|s| s.mesh.as_deref()).filter(|mesh| !mesh.is_empty());
        if world.get::<NavAgentRuntime3D>(entity).is_none() {
            world.entity_mut(entity).insert(NavAgentRuntime3D::default());
        }
        let mut runtime = world.get_mut::<NavAgentRuntime3D>(entity).expect("initialized agent runtime");
        if !agent.enabled || !active {
            runtime.stop();
            continue;
        }
        let Some(pose) = pose else {
            runtime.halt(AgentState::Stopped);
            runtime.traversal = runtime.traversal.take().map(LinkTraversal::stopped);
            runtime.last_path_status = Some(if mesh.is_some() {
                NavPathStatus3D::InvalidStart
            } else {
                NavPathStatus3D::NavMeshUnavailable
            });
            runtime.last_path_polys = [None; 2];
            continue;
        };
        let settings = agent.motion_settings();
        let foot = pose.position - Vec3::Y * settings.base_offset;
        let slot_revision = slot.map_or(0, |s| s.revision);
        let slot_obstacle_revision = slot.map_or(0, |s| s.obstacles.revision);
        let filter_changed = std::mem::take(&mut runtime.area_filter_changed);
        let revision_changed = runtime.observed_revision != slot_revision || filter_changed;
        let obstacles_changed = runtime.observed_obstacle_revision != slot_obstacle_revision;
        runtime.observed_revision = slot_revision;
        runtime.observed_obstacle_revision = slot_obstacle_revision;
        if let Some(traversal) = runtime.traversal.take() {
            if runtime.destination.is_none() {
                runtime.traversal = Some(traversal);
                continue;
            }
            let (checkpoint, next_pose) = step_link(
                &mut runtime,
                traversal,
                slot,
                &pose,
                settings,
                dt,
                revision_changed || obstacles_changed,
            );
            runtime.traversal = checkpoint;
            if let Some((position, rotation)) = next_pose {
                write_pose(world, entity, &pose, position, rotation, true);
            }
            continue;
        }
        let (Some(slot), Some(mesh)) = (slot, mesh) else {
            runtime.halt(AgentState::Stopped);
            runtime.last_path_status = Some(NavPathStatus3D::NavMeshUnavailable);
            runtime.last_path_polys = [None; 2];
            continue;
        };
        if revision_changed && runtime.destination.is_some() {
            runtime.halt(AgentState::Stopped);
            runtime.query(Some(slot), foot, None);
            continue;
        }
        if obstacles_changed && runtime.destination.is_some() {
            runtime.query(Some(slot), foot, None);
        }
        if runtime.state != AgentState::Moving {
            continue;
        }
        let step = NavAgentStep3D {
            state: runtime.state,
            position: pose.position,
            rotation: pose.rotation,
            current_segment: runtime.current_segment,
            current_poly: runtime.current_poly,
            current_speed: runtime.current_speed,
            velocity: runtime.velocity,
            remaining_distance: runtime.remaining_distance,
            failure: None,
        };
        let upcoming = runtime.link_spans.iter().find(|span| span.entry_index >= runtime.current_segment).copied();
        let boundary = upcoming.and_then(|span| {
            let key = (span.link_id, span.direction);
            let index = slot.edges.binary_search_by_key(&key, |edge| (edge.link_id, edge.direction)).ok()?;
            let edge = slot.edges[index];
            (runtime.waypoints.get(span.entry_index) == Some(&edge.entry.position)
                && runtime.waypoints.get(span.exit_index) == Some(&edge.exit.position))
                .then_some((span, edge))
        });
        if upcoming.is_some() && boundary.is_none() {
            runtime.halt(AgentState::Stopped);
            runtime.query(Some(slot), foot, None);
            continue;
        }
        let crowd = crowds.get(&agent.agent_type_id).map(Vec::as_slice).unwrap_or(&[]);
        let crowd_index = crowd_indices.get(&agent.agent_type_id);
        let avoidance = visitor
            .filter(|_| crowd.len() > 1)
            .and_then(|visitor| crowd_index.map(|index| (visitor, crowd, index)));
        let next = step_nav_ground_with_crowd_index_3d(
            settings,
            step,
            &runtime.waypoints,
            dt,
            boundary.map(|(span, _)| span.entry_index),
            avoidance,
            |point, poly, adjusted| {
                let hit = if let Some((_, edge)) = boundary.filter(|(_, edge)| point == edge.entry.position) {
                    Some((edge.entry.poly_id, edge.entry.position.y))
                } else if adjusted || runtime.area_filter.area_mask() != u32::MAX {
                    mesh.sample_surface_step_filtered(foot, point, poly, &runtime.area_filter)
                } else {
                    mesh.sample_surface_height(point, poly)
                };
                hit.filter(|&(_, height)| slot.obstacles.clear(mesh, foot, point.with_y(height)))
            },
        );
        if let Some(failure) = next.failure {
            runtime.last_path_status = Some(failure);
            runtime.last_path_polys = [None; 2];
        }
        if next.state == AgentState::Moving {
            runtime.current_segment = next.current_segment;
            runtime.current_poly = next.current_poly;
            runtime.current_speed = next.current_speed;
            runtime.velocity = next.velocity;
            runtime.remaining_distance = next.remaining_distance;
            if let Some((span, edge)) = boundary.filter(|(span, edge)| {
                next.current_segment == span.entry_index
                    && next.position == edge.entry.position + Vec3::Y * settings.base_offset
            }) {
                runtime.traversal = Some(LinkTraversal::enter(edge, slot.surface, span.exit_index));
            }
        } else {
            runtime.halt(next.state);
        }
        let at_entry = runtime.traversal.is_some();
        write_pose(world, entity, &pose, next.position, next.rotation, at_entry);
    }
}

fn write_pose(world: &mut World, entity: Entity, pose: &WorldPose, position: Vec3, rotation: Quat, exact_position: bool) {
    let local = *world.get::<LocalTransform>(entity).expect("agent requires transform");
    let translation = if position != pose.position {
        pose.parent_inverse.transform_point3(position)
    } else {
        Vec3::from_array(local.translation)
    };
    let old_rotation = Quat::from_array(local.rotation);
    let rotation = if rotation != pose.rotation {
        (pose.parent_rotation.conjugate() * rotation).normalize()
    } else {
        old_rotation
    };
    let previous = Vec3::from_array(local.translation);
    let changed_position = if exact_position {
        translation != previous
    } else {
        translation.distance_squared(previous) > 1e-14
    };
    let changed_rotation = (rotation - old_rotation).length_squared().min((rotation + old_rotation).length_squared()) > 2.5e-15;
    if translation.is_finite() && rotation.is_finite() && (changed_position || changed_rotation) {
        let mut local = world.get_mut::<LocalTransform>(entity).expect("agent requires transform");
        if changed_position {
            local.translation = translation.to_array();
        }
        if changed_rotation {
            local.rotation = rotation.to_array();
        }
    }
}
