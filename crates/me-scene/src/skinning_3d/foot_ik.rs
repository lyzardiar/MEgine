//! Physics-backed 3D foot grounding raycast updater feeding `FootGroundingHits3D`.

use crate::rig_3d::SerializedRig3D;
use bevy_ecs::prelude::*;
use me_anim::{
    AnimatorStateMachine, AuthoredRigPlayback3D, FootGroundHit3D, FootGroundingHits3D, Skeleton,
    SkinBindPose3D, SkinMatrices,
};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity};
use me_physics::{PhysicsWorld3D, QueryFilter3D};
use std::collections::HashSet;

fn entity_world_matrix(world: &World, entity: Entity) -> Option<Mat4> {
    const MAX_DEPTH: usize = 257;
    let mut chain = [Entity::PLACEHOLDER; MAX_DEPTH];
    let mut len = 0usize;
    let mut cursor = Some(entity);
    while let Some(current) = cursor {
        if len >= MAX_DEPTH || chain[..len].contains(&current) {
            return None;
        }
        chain[len] = current;
        len += 1;
        cursor = world.get::<ParentEntity>(current).map(|p| p.0);
    }
    let mut mat = Mat4::IDENTITY;
    for &current in chain[..len].iter().rev() {
        let local = world.get::<LocalTransform>(current)?;
        let t = Vec3::from_array(local.translation);
        let r = Quat::from_array(local.rotation);
        let s = Vec3::from_array(local.scale);
        let r_len_sq = r.length_squared();
        if !t.is_finite() || !r.is_finite() || !s.is_finite() || !r_len_sq.is_finite() || r_len_sq <= 1e-12 {
            return None;
        }
        mat *= Mat4::from_scale_rotation_translation(s, r / r_len_sq.sqrt(), t);
    }
    let det = mat.determinant();
    (mat.is_finite() && det.is_finite() && det.abs() > 1e-12).then_some(mat)
}

fn skeleton_rest_model_pos(skeleton: &Skeleton, joint: usize) -> Vec3 {
    let mut chain = Vec::new();
    let mut cursor = Some(joint);
    let mut depth = 0usize;
    while let Some(idx) = cursor {
        if depth > skeleton.joints.len() {
            break;
        }
        let Some(j) = skeleton.joints.get(idx) else {
            break;
        };
        chain.push(j.rest_pose.to_mat4());
        cursor = j.parent;
        depth += 1;
    }
    let mut mat = Mat4::IDENTITY;
    for m in chain.into_iter().rev() {
        mat *= m;
    }
    mat.w_axis.truncate()
}

struct FootRayRequest {
    entity: Entity,
    ray_origin_offset_y: f32,
    ray_distance: f32,
    filter: QueryFilter3D,
    inv_world: Mat4,
    normal_mat: Mat4,
    ankle_worlds: Vec<Vec3>,
}

/// Guard returning true when any foot-grounding hits or authored rigs exist.
pub(crate) fn should_update_foot_grounding(
    hits: Query<(), With<FootGroundingHits3D>>,
    rigs: Query<(), (With<SerializedRig3D>, With<AuthoredRigPlayback3D>)>,
) -> bool {
    !hits.is_empty() || !rigs.is_empty()
}

/// Cast downward physics rays for every active foot-grounding IK rig and update `FootGroundingHits3D`.
pub(crate) fn update_foot_grounding_3d_system(world: &mut World) {
    if !world.contains_resource::<PhysicsWorld3D>() {
        return;
    }

    let mut active_entities = HashSet::new();
    let mut requests = Vec::new();
    let mut pending_updates: Vec<(Entity, Vec<FootGroundHit3D>)> = Vec::new();

    // Phase 1: gather active rig ray requests without holding a borrow on `PhysicsWorld3D`.
    let candidates: Vec<Entity> = world
        .query_filtered::<Entity, (
            With<SerializedRig3D>,
            With<AuthoredRigPlayback3D>,
            With<Skeleton>,
            With<AnimatorStateMachine>,
            Without<SkinBindPose3D>,
        )>()
        .iter(world)
        .collect();

    for entity in candidates {
        let Some(rig) = world.get::<SerializedRig3D>(entity) else { continue; };
        let Some(foot_cfg) = rig.foot_ik.as_ref().filter(|f| f.enabled) else { continue; };
        let Some(authored) = world.get::<AuthoredRigPlayback3D>(entity) else { continue; };
        let Some(runtime_fg) = authored.foot_grounding.as_ref().filter(|f| f.enabled && f.weight > 0.0) else { continue; };
        let Some(skeleton) = world.get::<Skeleton>(entity) else { continue; };
        let skin = world.get::<SkinMatrices>(entity);
        let foot_hits = world.get::<FootGroundingHits3D>(entity);

        active_entities.insert(entity);

        let Some(world_mat) = entity_world_matrix(world, entity) else {
            pending_updates.push((entity, vec![FootGroundHit3D::default(); runtime_fg.feet.len()]));
            continue;
        };
        let inv_world = world_mat.inverse();
        let normal_mat = world_mat.transpose();
        let ankle_worlds = runtime_fg
            .feet
            .iter()
            .enumerate()
            .map(|(foot_idx, foot)| {
                let ankle_model = foot_hits
                    .and_then(|comp| comp.state.pre_ik_ankle(foot_idx))
                    .map(Vec3::from_array)
                    .filter(|p| p.is_finite())
                    .or_else(|| {
                        skin.and_then(|s| s.model_space.get(foot.ankle))
                            .map(|m| m.w_axis.truncate())
                            .filter(|p| p.is_finite())
                    })
                    .unwrap_or_else(|| skeleton_rest_model_pos(skeleton, foot.ankle));
                world_mat.transform_point3(ankle_model)
            })
            .collect();

        requests.push(FootRayRequest {
            entity,
            ray_origin_offset_y: foot_cfg.ray_origin_offset_y,
            ray_distance: foot_cfg.ray_distance,
            filter: QueryFilter3D {
                layer_mask: foot_cfg.layer_mask,
                include_sensors: false,
                include_solids: true,
                exclude_entity: Some(entity),
            },
            inv_world,
            normal_mat,
            ankle_worlds,
        });
    }

    // Phase 2: cast downward rays against Rapier 3D world.
    if !requests.is_empty() {
        let physics = world.resource::<PhysicsWorld3D>();
        for req in requests {
            let mut hits = Vec::with_capacity(req.ankle_worlds.len());
            for ankle_world in req.ankle_worlds {
                let ray_origin = ankle_world + Vec3::Y * req.ray_origin_offset_y;
                if let Some(hit) = physics.raycast_filtered(ray_origin, Vec3::NEG_Y, req.ray_distance, true, req.filter) {
                    let point_model = req.inv_world.transform_point3(hit.point);
                    let mut normal_model = req
                        .normal_mat
                        .transform_vector3(hit.normal)
                        .try_normalize()
                        .filter(|n| n.is_finite())
                        .unwrap_or(Vec3::Y);
                    if normal_model.y < 0.0 {
                        normal_model = -normal_model;
                    }
                    if point_model.is_finite() {
                        hits.push(FootGroundHit3D { grounded: true, point_model, normal_model });
                    } else {
                        hits.push(FootGroundHit3D::default());
                    }
                } else {
                    hits.push(FootGroundHit3D::default());
                }
            }
            pending_updates.push((req.entity, hits));
        }
    }

    // Phase 3: write updated hits and clear hits on disabled/removed rigs.
    for (entity, hits) in pending_updates {
        if let Some(mut comp) = world.get_mut::<FootGroundingHits3D>(entity) {
            comp.hits = hits;
        } else {
            world.entity_mut(entity).insert(FootGroundingHits3D { hits, state: Default::default() });
        }
    }

    let disabled: Vec<Entity> = world
        .query_filtered::<Entity, With<FootGroundingHits3D>>()
        .iter(world)
        .filter(|e| !active_entities.contains(e))
        .collect();
    for entity in disabled {
        if let Some(mut comp) = world.get_mut::<FootGroundingHits3D>(entity) {
            comp.hits.clear();
            comp.state = Default::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig_3d::{RigFootChain3D, RigFootGroundingIk3D, RigJointRef3D};
    use me_anim::{FootChain3D, FootGroundingIk3D, Joint, JointPose, SkinPlayback3D};
    use me_app::{App, Stage};
    use me_ecs::WorldTransform;
    use me_physics::{BodyKind, Collider3D, ColliderShape3D, PhysicsPlugin, RigidBody3D};
    use std::f32::consts::FRAC_PI_2;

    fn jref(path: &[&str]) -> RigJointRef3D {
        RigJointRef3D { path: path.iter().map(|s| (*s).into()).collect() }
    }

    #[test]
    fn foot_grounding_transforms_slope_normal_by_inverse_character_rotation() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        app.add_plugin(me_anim::AnimPlugin);
        app.add_systems(
            Stage::FixedUpdate,
            update_foot_grounding_3d_system
                .after(me_app::PhysicsFixedUpdate)
                .before(me_anim::SkinPlaybackSet3D),
        );

        let floor_rot = Quat::from_rotation_x(0.45);
        let expected_world_normal = (floor_rot * Vec3::Y).normalize();
        app.world.spawn((
            LocalTransform::from_trs(Vec3::new(0.0, -0.70, 0.0), floor_rot, Vec3::ONE),
            WorldTransform::IDENTITY,
            RigidBody3D { kind: BodyKind::Fixed, ..Default::default() },
            Collider3D {
                shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(10.0, 0.50, 10.0) },
                ..Default::default()
            },
        ));

        let make_joint = |name: &str, parent: Option<usize>, t: Vec3| Joint {
            name: name.into(),
            parent,
            inverse_bind_matrix: Mat4::IDENTITY,
            rest_pose: JointPose { translation: t, ..Default::default() },
        };
        let skeleton = Skeleton {
            joints: vec![
                make_joint("Root", None, Vec3::ZERO),
                make_joint("Pelvis", Some(0), Vec3::new(0.0, 1.0, 0.0)),
                make_joint("L_Hip", Some(1), Vec3::new(0.0, 0.0, 0.0)),
                make_joint("L_Knee", Some(2), Vec3::new(0.0, -0.5, 0.0)),
                make_joint("L_Ankle", Some(3), Vec3::new(0.0, -0.5, 0.0)),
            ],
        };
        let mut matrices = SkinMatrices::default();
        let rest: Vec<JointPose> = skeleton.joints.iter().map(|j| j.rest_pose).collect();
        matrices.evaluate(&skeleton, &rest);

        let char_rot = Quat::from_rotation_y(FRAC_PI_2);
        let character = app.world.spawn((
            LocalTransform::from_trs(Vec3::ZERO, char_rot, Vec3::ONE),
            WorldTransform::IDENTITY,
            skeleton,
            matrices,
            AnimatorStateMachine::new(""),
            SkinPlayback3D,
            SerializedRig3D {
                foot_ik: Some(RigFootGroundingIk3D {
                    enabled: true,
                    pelvis: jref(&["Root", "Pelvis"]),
                    ray_origin_offset_y: 1.0,
                    ray_distance: 3.0,
                    max_pelvis_drop: 0.5,
                    weight: 1.0,
                    feet: vec![RigFootChain3D {
                        name: "Left".into(),
                        hip: jref(&["Root", "Pelvis", "L_Hip"]),
                        knee: jref(&["Root", "Pelvis", "L_Hip", "L_Knee"]),
                        ankle: jref(&["Root", "Pelvis", "L_Hip", "L_Knee", "L_Ankle"]),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            },
            AuthoredRigPlayback3D {
                foot_grounding: Some(FootGroundingIk3D {
                    enabled: true,
                    pelvis: 1,
                    max_pelvis_drop: 0.5,
                    pelvis_smooth_speed: 0.0,
                    foot_smooth_speed: 0.0,
                    align_foot_rotation: true,
                    max_foot_tilt_deg: 45.0,
                    weight: 1.0,
                    feet: vec![FootChain3D {
                        hip: 2,
                        knee: 3,
                        ankle: 4,
                        toe: None,
                        pole_offset: Vec3::Z,
                        foot_height: 0.0,
                        foot_up_axis: Vec3::Y,
                        weight: 1.0,
                    }],
                }),
                ..Default::default()
            },
        )).id();

        app.tick_fixed_once();

        let hits = app.world.get::<FootGroundingHits3D>(character).expect("FootGroundingHits3D inserted");
        assert!(hits.hits[0].grounded);
        let expected_model_normal = (char_rot.conjugate() * expected_world_normal).normalize();
        let wrong_forward_normal = (char_rot * expected_world_normal).normalize();
        assert!(
            hits.hits[0].normal_model.abs_diff_eq(expected_model_normal, 1e-3),
            "expected inverse-rotated normal {expected_model_normal:?}, got {:?} (forward would be {wrong_forward_normal:?})",
            hits.hits[0].normal_model
        );
        assert!(
            !hits.hits[0].normal_model.abs_diff_eq(wrong_forward_normal, 1e-2),
            "normal_model matched forward rotation instead of inverse rotation"
        );
    }
}
