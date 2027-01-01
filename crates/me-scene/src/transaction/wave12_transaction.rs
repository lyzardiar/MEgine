//! Transaction helpers for Wave 12 components:
//! `BehaviorTreeAgent3D`, `AiPerception3D`, `AiStimulusSource3D`, `Vehicle3D`, `Cloth3D`, `SoftBody3D`.

use super::{InverseOp, TxError, entity_from_bits};
use crate::cloth_runtime::ClothSoftBodyPreviewSync3D;
use crate::{AiPerception3D, AiPerceptionRuntime3D, AiStimulusSource3D, BehaviorTreeAgent3D, BehaviorTreeRuntime3D};
use me_ecs::{Entity, World};
use me_physics::{Cloth3D, ClothRuntime3D, SoftBody3D, SoftBodyRuntime3D, SoftBodyShape, Vehicle3D, VehicleRuntime3D, WheelConfig3D};
use me_render::DynamicMesh3D;
use std::collections::HashMap;

fn check_authored(world: &World, bits: u64) -> Result<Entity, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    Ok(entity)
}

fn is_valid_bt(agent: &BehaviorTreeAgent3D) -> bool {
    agent.tick_interval_secs.is_finite()
        && agent.tick_interval_secs >= 0.0
        && agent.inline_tree.as_ref().is_none_or(|tree| tree.validate().is_ok())
        && agent.blackboard_overrides.iter().all(|e| e.value.is_finite())
}

fn is_valid_perception(p: &AiPerception3D) -> bool {
    let c = &p.config;
    c.vision_range.is_finite()
        && c.vision_range >= 0.0
        && c.vision_half_angle_deg.is_finite()
        && (0.0..=180.0).contains(&c.vision_half_angle_deg)
        && c.peripheral_range.is_finite()
        && c.peripheral_range >= 0.0
        && c.vision_gain_rate.is_finite()
        && c.vision_gain_rate >= 0.0
        && c.eye_offset.iter().all(|v| v.is_finite())
        && c.hearing_range.is_finite()
        && c.hearing_range >= 0.0
        && c.hearing_threshold.is_finite()
        && (0.0..=1.0).contains(&c.hearing_threshold)
        && c.memory_duration_secs.is_finite()
        && c.memory_duration_secs >= 0.0
        && c.awareness_decay_rate.is_finite()
        && c.awareness_decay_rate >= 0.0
}

fn is_valid_stimulus(s: &AiStimulusSource3D) -> bool {
    s.visibility_multiplier.is_finite()
        && s.visibility_multiplier >= 0.0
        && s.noise_radius.is_finite()
        && s.noise_radius >= 0.0
        && s.noise_loudness.is_finite()
        && s.noise_loudness >= 0.0
        && s.target_offset.iter().all(|v| v.is_finite())
}

fn is_valid_wheel(w: &WheelConfig3D) -> bool {
    w.connection_point.iter().all(|v| v.is_finite())
        && w.suspension_dir.iter().all(|v| v.is_finite())
        && w.axle_axis.iter().all(|v| v.is_finite())
        && w.suspension_dir.iter().map(|v| v * v).sum::<f32>() > 1e-12
        && w.axle_axis.iter().map(|v| v * v).sum::<f32>() > 1e-12
        && w.radius.is_finite()
        && w.radius > 0.0
        && w.suspension_rest_length.is_finite()
        && w.suspension_rest_length > 0.0
        && w.suspension_stiffness.is_finite()
        && w.suspension_stiffness > 0.0
        && w.suspension_damping_compression.is_finite()
        && w.suspension_damping_compression >= 0.0
        && w.suspension_damping_rebound.is_finite()
        && w.suspension_damping_rebound >= 0.0
        && w.max_suspension_force.is_finite()
        && w.max_suspension_force > 0.0
        && w.tire_grip.is_finite()
        && w.tire_grip >= 0.0
        && w.pacejka_b.is_finite()
        && w.pacejka_b >= 0.0
        && w.pacejka_c.is_finite()
        && w.pacejka_c >= 0.0
        && w.pacejka_e.is_finite()
        && w.rolling_resistance.is_finite()
        && w.rolling_resistance >= 0.0
}

fn is_valid_vehicle(v: &Vehicle3D) -> bool {
    v.wheels.len() <= 16
        && v.wheels.iter().all(is_valid_wheel)
        && v.engine_force_max.is_finite()
        && v.engine_force_max >= 0.0
        && v.brake_force_max.is_finite()
        && v.brake_force_max >= 0.0
        && v.handbrake_force_max.is_finite()
        && v.handbrake_force_max >= 0.0
        && v.max_steer_angle_deg.is_finite()
        && (0.0..=75.0).contains(&v.max_steer_angle_deg)
        && v.ackermann_factor.is_finite()
        && (0.0..=1.0).contains(&v.ackermann_factor)
        && v.anti_roll_stiffness.is_finite()
        && v.anti_roll_stiffness >= 0.0
        && v.max_speed_mps.is_finite()
        && v.max_speed_mps >= 0.0
        && v.downforce_coeff.is_finite()
        && v.downforce_coeff >= 0.0
        && v.throttle.is_finite()
        && (-1.0..=1.0).contains(&v.throttle)
        && v.brake.is_finite()
        && (0.0..=1.0).contains(&v.brake)
        && v.steer.is_finite()
        && (-1.0..=1.0).contains(&v.steer)
}

fn is_valid_cloth(c: &Cloth3D) -> bool {
    c.width.is_finite()
        && c.width > 0.0
        && c.height.is_finite()
        && c.height > 0.0
        && (2..=48).contains(&c.columns)
        && (2..=48).contains(&c.rows)
        && c.mass_per_vertex.is_finite()
        && c.mass_per_vertex > 0.0
        && c.stretch_compliance.is_finite()
        && c.stretch_compliance >= 0.0
        && c.bend_compliance.is_finite()
        && c.bend_compliance >= 0.0
        && c.damping.is_finite()
        && (0.0..=1.0).contains(&c.damping)
        && (1..=32).contains(&c.substeps)
        && c.gravity_scale.is_finite()
        && c.collision_margin.is_finite()
        && c.collision_margin >= 0.0
        && c.wind_velocity.iter().all(|v| v.is_finite())
        && c.wind_turbulence.is_finite()
        && c.wind_turbulence >= 0.0
        && c.base_color.iter().all(|v| v.is_finite())
        && c.metallic.is_finite()
        && (0.0..=1.0).contains(&c.metallic)
        && c.roughness.is_finite()
        && (0.0..=1.0).contains(&c.roughness)
        && c.ground_plane_y.is_none_or(f32::is_finite)
}

fn is_valid_soft_body(s: &SoftBody3D) -> bool {
    let shape_ok = match s.shape {
        SoftBodyShape::Box { half_extents, subdivisions } => {
            half_extents.iter().all(|v| v.is_finite() && *v > 0.0)
                && subdivisions.iter().all(|n| (1..=12).contains(n))
        }
        SoftBodyShape::Sphere { radius, rings, sectors } => {
            radius.is_finite() && radius > 0.0 && (3..=24).contains(&rings) && (4..=32).contains(&sectors)
        }
    };
    shape_ok
        && s.total_mass.is_finite()
        && s.total_mass > 0.0
        && s.stretch_compliance.is_finite()
        && s.stretch_compliance >= 0.0
        && s.volume_compliance.is_finite()
        && s.volume_compliance >= 0.0
        && s.damping.is_finite()
        && (0.0..=1.0).contains(&s.damping)
        && (1..=32).contains(&s.substeps)
        && s.gravity_scale.is_finite()
        && s.friction.is_finite()
        && (0.0..=1.0).contains(&s.friction)
        && s.restitution.is_finite()
        && (0.0..=1.0).contains(&s.restitution)
        && s.collision_margin.is_finite()
        && s.collision_margin >= 0.0
        && s.base_color.iter().all(|v| v.is_finite())
        && s.metallic.is_finite()
        && (0.0..=1.0).contains(&s.metallic)
        && s.roughness.is_finite()
        && (0.0..=1.0).contains(&s.roughness)
        && s.ground_plane_y.is_none_or(f32::is_finite)
}

macro_rules! wave12_ops {
    (
        $dry_fn:ident, $apply_fn:ident, $restore_fn:ident,
        $ty:ty, $inv:ident, $err:expr, $valid:expr,
        [$($runtime:ty),*]
    ) => {
        pub(super) fn $dry_fn(
            world: &World,
            despawned: &std::collections::HashSet<Entity>,
            staged: &mut HashMap<Entity, Option<$ty>>,
            bits: u64,
            next: Option<&$ty>,
        ) -> Result<bool, TxError> {
            let entity = check_authored(world, bits)?;
            if despawned.contains(&entity) {
                return Err(TxError::UnknownEntity(bits));
            }
            if next.is_some_and(|v| !$valid(v)) {
                return Err($err);
            }
            let prev = staged.entry(entity).or_insert_with(|| world.get::<$ty>(entity).cloned());
            let changed = prev.as_ref() != next;
            *prev = next.cloned();
            Ok(changed)
        }

        pub(super) fn $apply_fn(
            world: &mut World,
            bits: u64,
            next: Option<&$ty>,
        ) -> Result<InverseOp, TxError> {
            let entity = check_authored(world, bits)?;
            if next.is_some_and(|v| !$valid(v)) {
                return Err($err);
            }
            let prev = world.get::<$ty>(entity).cloned();
            if prev.as_ref() == next {
                return Ok(InverseOp::Noop);
            }
            $restore_fn(world, entity, next.cloned());
            Ok(InverseOp::$inv(entity, prev.map(Box::new)))
        }

        pub(super) fn $restore_fn(world: &mut World, entity: Entity, value: Option<$ty>) {
            if let Ok(mut owner) = world.get_entity_mut(entity) {
                $(owner.remove::<$runtime>();)*
                if let Some(v) = value {
                    owner.insert(v);
                } else {
                    owner.remove::<$ty>();
                }
            }
        }
    };
}

wave12_ops!(
    dry_behavior_tree, apply_behavior_tree, restore_behavior_tree,
    BehaviorTreeAgent3D, RestoreBehaviorTreeAgent3D,
    TxError::InvalidBehaviorTreeAgent3D, is_valid_bt,
    [BehaviorTreeRuntime3D]
);

wave12_ops!(
    dry_ai_perception, apply_ai_perception, restore_ai_perception,
    AiPerception3D, RestoreAiPerception3D,
    TxError::InvalidAiPerception3D, is_valid_perception,
    [AiPerceptionRuntime3D]
);

wave12_ops!(
    dry_ai_stimulus, apply_ai_stimulus, restore_ai_stimulus,
    AiStimulusSource3D, RestoreAiStimulusSource3D,
    TxError::InvalidAiStimulusSource3D, is_valid_stimulus,
    []
);

wave12_ops!(
    dry_vehicle, apply_vehicle, restore_vehicle,
    Vehicle3D, RestoreVehicle3D,
    TxError::InvalidVehicle3D, is_valid_vehicle,
    [VehicleRuntime3D]
);

wave12_ops!(
    dry_cloth, apply_cloth, restore_cloth,
    Cloth3D, RestoreCloth3D,
    TxError::InvalidCloth3D, is_valid_cloth,
    [ClothRuntime3D, ClothSoftBodyPreviewSync3D, DynamicMesh3D]
);

wave12_ops!(
    dry_soft_body, apply_soft_body, restore_soft_body,
    SoftBody3D, RestoreSoftBody3D,
    TxError::InvalidSoftBody3D, is_valid_soft_body,
    [SoftBodyRuntime3D, ClothSoftBodyPreviewSync3D, DynamicMesh3D]
);
