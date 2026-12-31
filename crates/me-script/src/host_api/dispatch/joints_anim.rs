//! Dispatch helpers for extended 2D/3D joints and 3D animator state reads.

use crate::host_api::staging::EntitySnapshot;
use rquickjs::{Ctx, Object, Value};

pub(super) fn read<'js>(ctx: &Ctx<'js>, op: &str, state: Option<&EntitySnapshot>) -> Option<rquickjs::Result<Value<'js>>> {
    let result = match op {
        "getDistanceJoint2D" => state
            .and_then(|entry| entry.distance_joint_2d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getSpringJoint2D" => state
            .and_then(|entry| entry.spring_joint_2d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getPrismaticJoint2D" => state
            .and_then(|entry| entry.prismatic_joint_2d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getDistanceJoint3D" => state
            .and_then(|entry| entry.distance_joint_3d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getSpringJoint3D" => state
            .and_then(|entry| entry.spring_joint_3d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getPrismaticJoint3D" => state
            .and_then(|entry| entry.prismatic_joint_3d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getConfigurableJoint3D" => state
            .and_then(|entry| entry.configurable_joint_3d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |joint| joint.to_js(ctx).map(Object::into_value)),
        "getAnimatorState3D" => state
            .and_then(|entry| entry.animator_state_3d.as_deref())
            .map_or_else(|| Ok(Value::new_null(ctx.clone())), |anim| anim.to_js(ctx).map(Object::into_value)),
        _ => return None,
    };
    Some(result)
}
