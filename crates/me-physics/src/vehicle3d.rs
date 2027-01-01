//! Serialized components and runtime telemetry for raycast 3D vehicles.

use crate::components2d::finite_or;
use me_base::Vec3;
use me_ecs::{Component, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Per-wheel suspension, steering, drive, and tire configuration for [`Vehicle3D`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct WheelConfig3D {
    pub name: String,
    pub connection_point: [f32; 3],
    pub suspension_dir: [f32; 3],
    pub axle_axis: [f32; 3],
    pub radius: f32,
    pub suspension_rest_length: f32,
    pub suspension_stiffness: f32,
    pub suspension_damping_compression: f32,
    pub suspension_damping_rebound: f32,
    pub max_suspension_force: f32,
    pub steerable: bool,
    pub driven: bool,
    pub handbrake_affected: bool,
    pub axle_group: u8,
    pub tire_grip: f32,
    pub pacejka_b: f32,
    pub pacejka_c: f32,
    pub pacejka_e: f32,
    pub rolling_resistance: f32,
    pub visual_child_name: String,
}

impl Default for WheelConfig3D {
    fn default() -> Self {
        Self {
            name: "Wheel".to_string(),
            connection_point: [0.0, 0.0, 0.0],
            suspension_dir: [0.0, -1.0, 0.0],
            axle_axis: [1.0, 0.0, 0.0],
            radius: 0.35,
            suspension_rest_length: 0.45,
            suspension_stiffness: 30_000.0,
            suspension_damping_compression: 3_200.0,
            suspension_damping_rebound: 4_200.0,
            max_suspension_force: 22_000.0,
            steerable: false,
            driven: false,
            handbrake_affected: false,
            axle_group: 0,
            tire_grip: 1.25,
            pacejka_b: 8.5,
            pacejka_c: 1.65,
            pacejka_e: 0.92,
            rolling_resistance: 0.02,
            visual_child_name: String::new(),
        }
    }
}

impl WheelConfig3D {
    /// Build a wheel with standard passenger-car suspension parameters.
    pub fn passenger_wheel(
        name: &str,
        connection_point: [f32; 3],
        steerable: bool,
        driven: bool,
        handbrake_affected: bool,
        axle_group: u8,
    ) -> Self {
        Self {
            name: name.to_string(),
            connection_point,
            steerable,
            driven,
            handbrake_affected,
            axle_group,
            visual_child_name: name.to_string(),
            ..Self::default()
        }
    }

    /// Clamp invalid or non-finite values into safe simulation ranges.
    pub fn sanitize(&mut self) {
        self.connection_point = self.connection_point.map(|v| finite_or(v, 0.0));
        let susp = Vec3::from_array(self.suspension_dir.map(|v| finite_or(v, 0.0))).normalize_or_zero();
        self.suspension_dir = if susp == Vec3::ZERO { [0.0, -1.0, 0.0] } else { susp.to_array() };
        let axle = Vec3::from_array(self.axle_axis.map(|v| finite_or(v, 0.0))).normalize_or_zero();
        self.axle_axis = if axle == Vec3::ZERO { [1.0, 0.0, 0.0] } else { axle.to_array() };
        self.radius = finite_or(self.radius, 0.35).max(0.05);
        self.suspension_rest_length = finite_or(self.suspension_rest_length, 0.45).max(0.05);
        self.suspension_stiffness = finite_or(self.suspension_stiffness, 30_000.0).max(0.0);
        self.suspension_damping_compression = finite_or(self.suspension_damping_compression, 3_200.0).max(0.0);
        self.suspension_damping_rebound = finite_or(self.suspension_damping_rebound, 4_200.0).max(0.0);
        self.max_suspension_force = finite_or(self.max_suspension_force, 22_000.0).max(0.0);
        self.tire_grip = finite_or(self.tire_grip, 1.25).max(0.0);
        self.pacejka_b = finite_or(self.pacejka_b, 8.5).max(0.0);
        self.pacejka_c = finite_or(self.pacejka_c, 1.65).max(0.0);
        self.pacejka_e = finite_or(self.pacejka_e, 0.92).clamp(-1.0, 1.0);
        self.rolling_resistance = finite_or(self.rolling_resistance, 0.02).max(0.0);
    }
}

/// Raycast 3D vehicle controller attached to a dynamic chassis [`crate::RigidBody3D`].
///
/// Right-handed Y-up convention: local forward is `-Z`, right is `+X`, up is `+Y`.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct Vehicle3D {
    pub enabled: bool,
    pub wheels: Vec<WheelConfig3D>,
    pub engine_force_max: f32,
    pub brake_force_max: f32,
    pub handbrake_force_max: f32,
    pub max_steer_angle_deg: f32,
    pub ackermann_factor: f32,
    pub anti_roll_stiffness: f32,
    pub max_speed_mps: f32,
    pub downforce_coeff: f32,
    pub query_layer_mask: u32,
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub handbrake: bool,
}

impl Default for Vehicle3D {
    fn default() -> Self {
        Self {
            enabled: true,
            wheels: vec![
                WheelConfig3D::passenger_wheel("Wheel_FL", [-0.8, 0.0, -1.3], true, false, false, 0),
                WheelConfig3D::passenger_wheel("Wheel_FR", [0.8, 0.0, -1.3], true, false, false, 0),
                WheelConfig3D::passenger_wheel("Wheel_RL", [-0.8, 0.0, 1.3], false, true, true, 1),
                WheelConfig3D::passenger_wheel("Wheel_RR", [0.8, 0.0, 1.3], false, true, true, 1),
            ],
            engine_force_max: 8_000.0,
            brake_force_max: 12_000.0,
            handbrake_force_max: 16_000.0,
            max_steer_angle_deg: 32.0,
            ackermann_factor: 1.0,
            anti_roll_stiffness: 4_500.0,
            max_speed_mps: 45.0,
            downforce_coeff: 0.4,
            query_layer_mask: u32::MAX,
            throttle: 0.0,
            brake: 0.0,
            steer: 0.0,
            handbrake: false,
        }
    }
}

impl Vehicle3D {
    /// Clamp all scalar inputs and wheel configs to safe finite ranges.
    pub fn sanitize(&mut self) {
        self.engine_force_max = finite_or(self.engine_force_max, 8_000.0).max(0.0);
        self.brake_force_max = finite_or(self.brake_force_max, 12_000.0).max(0.0);
        self.handbrake_force_max = finite_or(self.handbrake_force_max, 16_000.0).max(0.0);
        self.max_steer_angle_deg = finite_or(self.max_steer_angle_deg, 32.0).clamp(0.0, 75.0);
        self.ackermann_factor = finite_or(self.ackermann_factor, 1.0).clamp(0.0, 1.0);
        self.anti_roll_stiffness = finite_or(self.anti_roll_stiffness, 4_500.0).max(0.0);
        self.max_speed_mps = finite_or(self.max_speed_mps, 45.0).max(0.0);
        self.downforce_coeff = finite_or(self.downforce_coeff, 0.4).max(0.0);
        self.throttle = finite_or(self.throttle, 0.0).clamp(-1.0, 1.0);
        self.brake = finite_or(self.brake, 0.0).clamp(0.0, 1.0);
        self.steer = finite_or(self.steer, 0.0).clamp(-1.0, 1.0);
        for wheel in &mut self.wheels {
            wheel.sanitize();
        }
    }
}

/// Live telemetry for a single wheel updated every fixed physics step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WheelState3D {
    pub grounded: bool,
    pub suspension_length: f32,
    pub suspension_force: f32,
    pub anti_roll_force: f32,
    pub longitudinal_force: f32,
    pub lateral_force: f32,
    pub steer_angle_rad: f32,
    pub spin_angle_rad: f32,
    pub angular_velocity_rad_s: f32,
    pub slip_angle_rad: f32,
    pub contact_point: Vec3,
    pub contact_normal: Vec3,
}

/// Runtime telemetry component updated by the physics step for a [`Vehicle3D`].
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct VehicleRuntime3D {
    pub speed_mps: f32,
    pub grounded_wheels: u32,
    pub wheels: Vec<WheelState3D>,
}
