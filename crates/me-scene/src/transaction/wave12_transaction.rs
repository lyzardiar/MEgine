//! Transaction helpers for Wave 12 components:
//! `BehaviorTreeAgent3D`, `AiPerception3D`, `AiStimulusSource3D`, `Vehicle3D`, `Cloth3D`, `SoftBody3D`.

use super::component_op::{apply_component, dry_component, restore_component_and, validate_if_some};
use super::{InverseOp, TxError};
use crate::cloth_runtime::ClothSoftBodyPreviewSync3D;
use crate::{AiPerception3D, AiPerceptionRuntime3D, AiStimulusSource3D, BehaviorTreeAgent3D, BehaviorTreeRuntime3D};
use me_ecs::{Entity, World};
use me_physics::{Cloth3D, ClothRuntime3D, SoftBody3D, SoftBodyRuntime3D, SoftBodyShape, Vehicle3D, VehicleRuntime3D, WheelConfig3D};
use me_render::DynamicMesh3D;
use std::collections::{HashMap, HashSet};

fn fin_ge(v: f32, lo: f32) -> bool { v.is_finite() && v >= lo }
fn fin_gt(v: f32, lo: f32) -> bool { v.is_finite() && v > lo }
fn fin_in(v: f32, lo: f32, hi: f32) -> bool { v.is_finite() && (lo..=hi).contains(&v) }

fn is_valid_bt(agent: &BehaviorTreeAgent3D) -> bool {
    fin_ge(agent.tick_interval_secs, 0.0)
        && agent.inline_tree.as_ref().is_none_or(|tree| tree.validate().is_ok())
        && agent.blackboard_overrides.iter().all(|e| e.value.is_finite())
}

fn is_valid_perception(p: &AiPerception3D) -> bool {
    let c = &p.config;
    fin_ge(c.vision_range, 0.0)
        && fin_in(c.vision_half_angle_deg, 0.0, 180.0)
        && fin_ge(c.peripheral_range, 0.0)
        && fin_ge(c.vision_gain_rate, 0.0)
        && c.eye_offset.iter().all(|v| v.is_finite())
        && fin_ge(c.hearing_range, 0.0)
        && fin_in(c.hearing_threshold, 0.0, 1.0)
        && fin_ge(c.memory_duration_secs, 0.0)
        && fin_ge(c.awareness_decay_rate, 0.0)
}

fn is_valid_stimulus(s: &AiStimulusSource3D) -> bool {
    fin_ge(s.visibility_multiplier, 0.0)
        && fin_ge(s.noise_radius, 0.0)
        && fin_ge(s.noise_loudness, 0.0)
        && s.target_offset.iter().all(|v| v.is_finite())
}

fn is_valid_wheel(w: &WheelConfig3D) -> bool {
    w.connection_point.iter().all(|v| v.is_finite())
        && w.suspension_dir.iter().all(|v| v.is_finite())
        && w.axle_axis.iter().all(|v| v.is_finite())
        && w.suspension_dir.iter().map(|v| v * v).sum::<f32>() > 1e-12
        && w.axle_axis.iter().map(|v| v * v).sum::<f32>() > 1e-12
        && fin_gt(w.radius, 0.0)
        && fin_gt(w.suspension_rest_length, 0.0)
        && fin_gt(w.suspension_stiffness, 0.0)
        && fin_ge(w.suspension_damping_compression, 0.0)
        && fin_ge(w.suspension_damping_rebound, 0.0)
        && fin_gt(w.max_suspension_force, 0.0)
        && fin_ge(w.tire_grip, 0.0)
        && fin_ge(w.pacejka_b, 0.0)
        && fin_ge(w.pacejka_c, 0.0)
        && w.pacejka_e.is_finite()
        && fin_ge(w.rolling_resistance, 0.0)
}

fn is_valid_vehicle(v: &Vehicle3D) -> bool {
    v.wheels.len() <= 16
        && v.wheels.iter().all(is_valid_wheel)
        && fin_ge(v.engine_force_max, 0.0)
        && fin_ge(v.brake_force_max, 0.0)
        && fin_ge(v.handbrake_force_max, 0.0)
        && fin_in(v.max_steer_angle_deg, 0.0, 75.0)
        && fin_in(v.ackermann_factor, 0.0, 1.0)
        && fin_ge(v.anti_roll_stiffness, 0.0)
        && fin_ge(v.max_speed_mps, 0.0)
        && fin_ge(v.downforce_coeff, 0.0)
        && fin_in(v.throttle, -1.0, 1.0)
        && fin_in(v.brake, 0.0, 1.0)
        && fin_in(v.steer, -1.0, 1.0)
}

fn is_valid_cloth(c: &Cloth3D) -> bool {
    fin_gt(c.width, 0.0)
        && fin_gt(c.height, 0.0)
        && (2..=48).contains(&c.columns)
        && (2..=48).contains(&c.rows)
        && fin_gt(c.mass_per_vertex, 0.0)
        && fin_ge(c.stretch_compliance, 0.0)
        && fin_ge(c.bend_compliance, 0.0)
        && fin_in(c.damping, 0.0, 1.0)
        && (1..=32).contains(&c.substeps)
        && c.gravity_scale.is_finite()
        && fin_ge(c.collision_margin, 0.0)
        && c.wind_velocity.iter().all(|v| v.is_finite())
        && fin_ge(c.wind_turbulence, 0.0)
        && c.base_color.iter().all(|v| v.is_finite())
        && fin_in(c.metallic, 0.0, 1.0)
        && fin_in(c.roughness, 0.0, 1.0)
        && c.ground_plane_y.is_none_or(f32::is_finite)
}

fn is_valid_soft_body(s: &SoftBody3D) -> bool {
    let shape_ok = match s.shape {
        SoftBodyShape::Box { half_extents, subdivisions } => {
            half_extents.iter().all(|v| fin_gt(*v, 0.0)) && subdivisions.iter().all(|n| (1..=12).contains(n))
        }
        SoftBodyShape::Sphere { radius, rings, sectors } => {
            fin_gt(radius, 0.0) && (3..=24).contains(&rings) && (4..=32).contains(&sectors)
        }
    };
    shape_ok
        && fin_gt(s.total_mass, 0.0)
        && fin_ge(s.stretch_compliance, 0.0)
        && fin_ge(s.volume_compliance, 0.0)
        && fin_in(s.damping, 0.0, 1.0)
        && (1..=32).contains(&s.substeps)
        && s.gravity_scale.is_finite()
        && fin_in(s.friction, 0.0, 1.0)
        && fin_in(s.restitution, 0.0, 1.0)
        && fin_ge(s.collision_margin, 0.0)
        && s.base_color.iter().all(|v| v.is_finite())
        && fin_in(s.metallic, 0.0, 1.0)
        && fin_in(s.roughness, 0.0, 1.0)
        && s.ground_plane_y.is_none_or(f32::is_finite)
}

macro_rules! wave12_ops {
    ($dry_fn:ident, $apply_fn:ident, $restore_fn:ident, $ty:ty, $inv:ident, $err:expr, $valid:expr, ($($runtime:ty),*)) => {
        pub(super) fn $dry_fn(
            world: &World, despawned: &HashSet<Entity>, staged: &mut HashMap<Entity, Option<$ty>>,
            bits: u64, next: Option<&$ty>,
        ) -> Result<bool, TxError> {
            dry_component(world, despawned, staged, bits, next, |p, n| validate_if_some(p, n, $valid, $err))
        }

        pub(super) fn $apply_fn(world: &mut World, bits: u64, next: Option<&$ty>) -> Result<InverseOp, TxError> {
            apply_component(world, bits, next, |p, n| validate_if_some(p, n, $valid, $err), $restore_fn, |e, p| InverseOp::$inv(e, p.map(Box::new)))
        }

        pub(super) fn $restore_fn(world: &mut World, entity: Entity, value: Option<$ty>) {
            restore_component_and::<$ty, ($($runtime,)*)>(world, entity, value);
        }
    };
}

wave12_ops!(dry_behavior_tree, apply_behavior_tree, restore_behavior_tree, BehaviorTreeAgent3D, RestoreBehaviorTreeAgent3D, TxError::InvalidBehaviorTreeAgent3D, is_valid_bt, (BehaviorTreeRuntime3D));
wave12_ops!(dry_ai_perception, apply_ai_perception, restore_ai_perception, AiPerception3D, RestoreAiPerception3D, TxError::InvalidAiPerception3D, is_valid_perception, (AiPerceptionRuntime3D));
wave12_ops!(dry_ai_stimulus, apply_ai_stimulus, restore_ai_stimulus, AiStimulusSource3D, RestoreAiStimulusSource3D, TxError::InvalidAiStimulusSource3D, is_valid_stimulus, ());
wave12_ops!(dry_vehicle, apply_vehicle, restore_vehicle, Vehicle3D, RestoreVehicle3D, TxError::InvalidVehicle3D, is_valid_vehicle, (VehicleRuntime3D));
wave12_ops!(dry_cloth, apply_cloth, restore_cloth, Cloth3D, RestoreCloth3D, TxError::InvalidCloth3D, is_valid_cloth, (ClothRuntime3D, ClothSoftBodyPreviewSync3D, DynamicMesh3D));
wave12_ops!(dry_soft_body, apply_soft_body, restore_soft_body, SoftBody3D, RestoreSoftBody3D, TxError::InvalidSoftBody3D, is_valid_soft_body, (SoftBodyRuntime3D, ClothSoftBodyPreviewSync3D, DynamicMesh3D));
