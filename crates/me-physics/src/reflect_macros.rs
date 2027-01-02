//! Shared declarative macros and ECS/math helpers used across `me-physics`.

#[allow(unused_macros)]
macro_rules! reflected_field {
    ($owner:ty, $field:ident, $ty:ty, $kind:expr, $range:expr) => {
        me_base::FieldMeta {
            name: stringify!($field),
            kind: $kind,
            offset: std::mem::offset_of!($owner, $field),
            size: std::mem::size_of::<$ty>(),
            constraints: me_base::FieldConstraints {
                range: $range,
                step: None,
                read_only: false,
            },
        }
    };
}

#[allow(unused_macros)]
macro_rules! reflect_type {
    ($owner:ident, $pod:expr, [$($field:ident: $ty:ty => $kind:expr, $range:expr);* $(;)?]) => {
        impl me_base::ReflectedType for $owner {
            fn type_meta() -> me_base::TypeMeta {
                const NAME: &str = concat!("me.physics.", stringify!($owner));
                const FIELDS: &[me_base::FieldMeta] = &[
                    $(crate::reflect_macros::reflected_field!($owner, $field, $ty, $kind, $range),)*
                ];
                me_base::TypeMeta {
                    name: NAME,
                    uuid: me_base::TypeUuid::from_name(NAME),
                    version: me_base::SchemaVersion(1),
                    size: std::mem::size_of::<Self>(),
                    align: std::mem::align_of::<Self>(),
                    is_pod: $pod,
                    fields: FIELDS,
                }
            }
        }
    };
}

#[allow(unused_macros)]
macro_rules! joint_types_3d {
    (
        $live:ident, $archive:ident, auto: $auto_default:expr,
        $( $field:ident: $ty:ty = $default:expr ),* $(,)?
    ) => {
        #[derive(Component, Clone, Copy, Debug, PartialEq)]
        #[require(crate::RigidBody3D, LocalTransform, WorldTransform)]
        pub struct $live {
            pub enabled: bool,
            pub connected_body: crate::RuntimeBodyBinding,
            pub collide_connected: bool,
            pub auto_configure_connected_anchor: bool,
            pub local_anchor_a: [f32; 3],
            pub local_anchor_b: [f32; 3],
            $(pub $field: $ty,)*
        }

        impl Default for $live {
            fn default() -> Self {
                Self {
                    enabled: true,
                    connected_body: crate::RuntimeBodyBinding::Unassigned,
                    collide_connected: false,
                    auto_configure_connected_anchor: $auto_default,
                    local_anchor_a: [0.0; 3],
                    local_anchor_b: [0.0; 3],
                    $($field: $default,)*
                }
            }
        }

        #[derive(
            Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize,
            rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
        )]
        #[serde(default)]
        pub struct $archive {
            pub enabled: bool,
            pub connected_body: crate::SerializedBodyBinding,
            pub collide_connected: bool,
            pub auto_configure_connected_anchor: bool,
            pub local_anchor_a: [f32; 3],
            pub local_anchor_b: [f32; 3],
            $(pub $field: $ty,)*
        }

        impl Default for $archive {
            fn default() -> Self {
                $live::default().into()
            }
        }

        impl From<$live> for $archive {
            fn from(joint: $live) -> Self {
                Self {
                    enabled: joint.enabled,
                    connected_body: joint.connected_body.into(),
                    collide_connected: joint.collide_connected,
                    auto_configure_connected_anchor: joint.auto_configure_connected_anchor,
                    local_anchor_a: joint.local_anchor_a,
                    local_anchor_b: joint.local_anchor_b,
                    $($field: joint.$field,)*
                }
            }
        }

        impl $archive {
            pub fn with_resolved_body(self, connected_body: crate::RuntimeBodyBinding) -> $live {
                $live {
                    enabled: self.enabled,
                    connected_body,
                    collide_connected: self.collide_connected,
                    auto_configure_connected_anchor: self.auto_configure_connected_anchor,
                    local_anchor_a: self.local_anchor_a,
                    local_anchor_b: self.local_anchor_b,
                    $($field: self.$field,)*
                }
            }
        }
    };
}

#[allow(unused_macros)]
macro_rules! joint_handle_getters {
    ($kind_ty:ident; $($method:ident => $kind:ident),* $(,)?) => {
        $(pub fn $method(&self, entity: me_ecs::Entity) -> Option<ImpulseJointHandle> {
            self.joint_handle((entity, $kind_ty::$kind))
        })*
    };
}

#[allow(unused_macros)]
macro_rules! set_missing_connected_body {
    ($world:expr, $owner:expr, $kind_ty:ident, $kind:expr, $missing:expr, $($variant:ident => $ty:ty),* $(,)?) => {
        match $kind {
            $($kind_ty::$variant => if let Some(mut j) = $world.get_mut::<$ty>($owner) { j.connected_body = $missing; })*
        }
    };
}

#[allow(unused_macros)]
macro_rules! refresh_pair_filters {
    ($collider:expr, $groups_ty:ty) => {{
        // Mark GROUPS dirty so Rapier rediscovers filtered pairs without changing configured groups.
        let original = $collider.solver_groups();
        let temporary = if original == <$groups_ty>::none() {
            <$groups_ty>::all()
        } else {
            <$groups_ty>::none()
        };
        $collider.set_solver_groups(temporary);
        $collider.set_solver_groups(original);
    }};
}

#[allow(unused_imports)]
pub(crate) use {
    joint_handle_getters, joint_types_3d, reflect_type, reflected_field, refresh_pair_filters,
    set_missing_connected_body,
};

/// O(archetypes-with-T) check for whether any live entity currently owns component `T`.
#[allow(dead_code)]
#[inline]
pub(crate) fn has_live_component<T: me_ecs::bevy_ecs::component::Component>(
    world: &me_ecs::World,
) -> bool {
    let archetypes = world.archetypes();
    world
        .component_id::<T>()
        .and_then(|id| archetypes.component_index().get(&id))
        .is_some_and(|matching| matching.keys().any(|&id| !archetypes[id].is_empty()))
}

/// Wrap an angle in radians into `(-PI, PI]`.
#[allow(dead_code)]
#[inline]
pub(crate) fn wrap_signed_pi(angle_rad: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let angle = angle_rad % TAU;
    if angle <= -PI {
        angle + TAU
    } else if angle > PI {
        angle - TAU
    } else {
        angle
    }
}

/// Sanitize a `[min, max]` limit pair with optional clamping.
#[allow(dead_code)]
#[inline]
pub(crate) fn sanitize_limit_pair(
    min: f32,
    max: f32,
    default_min: f32,
    default_max: f32,
    clamp_bounds: Option<(f32, f32)>,
) -> (f32, f32) {
    let mut lo = if min.is_finite() { min } else { default_min };
    let mut hi = if max.is_finite() { max } else { default_max };
    if let Some((bound_lo, bound_hi)) = clamp_bounds {
        lo = lo.clamp(bound_lo, bound_hi);
        hi = hi.clamp(bound_lo, bound_hi);
    }
    (lo, hi.max(lo))
}

/// Sanitize a `(target_speed, max_effort)` motor pair.
#[allow(dead_code)]
#[inline]
pub(crate) fn sanitize_motor_pair(speed: f32, max_effort: f32, default_effort: f32) -> (f32, f32) {
    (
        if speed.is_finite() { speed } else { 0.0 },
        if max_effort.is_finite() { max_effort } else { default_effort }.max(0.0),
    )
}
