use super::{EntityRecord, joints_2d::capture_binding};
use me_ecs::Entity;
use me_physics::{RuntimeBodyBinding, SerializedBodyBinding, WheelJoint2D};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(crate) const BINDING_FIELD: &str = "wheel_joint_2d.connected_body";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedWheelJoint2D {
    pub enabled: bool,
    pub connected_body: SerializedBodyBinding,
    pub local_anchor_a: [f32; 2],
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_b: [f32; 2],
    pub suspension_axis_deg: f32,
    pub frequency_hz: f32,
    pub damping_ratio: f32,
    pub motor_enabled: bool,
    pub target_speed_deg_per_sec: f32,
    pub max_motor_torque: f32,
    pub collide_connected: bool,
}

impl Default for SerializedWheelJoint2D {
    fn default() -> Self { Self::capture(WheelJoint2D::default(), |_| None) }
}

impl SerializedWheelJoint2D {
    fn from_joint(joint: WheelJoint2D, connected_body: SerializedBodyBinding) -> Self {
        Self { enabled: joint.enabled, connected_body, local_anchor_a: joint.local_anchor_a,
            auto_configure_connected_anchor: joint.auto_configure_connected_anchor, local_anchor_b: joint.local_anchor_b,
            suspension_axis_deg: joint.suspension_axis_deg, frequency_hz: joint.frequency_hz, damping_ratio: joint.damping_ratio,
            motor_enabled: joint.motor_enabled, target_speed_deg_per_sec: joint.target_speed_deg_per_sec,
            max_motor_torque: joint.max_motor_torque, collide_connected: joint.collide_connected }
    }

    pub(super) fn capture(joint: WheelJoint2D, target_id: impl Fn(Entity) -> Option<u64>) -> Self {
        Self::from_joint(joint.normalized(), capture_binding(joint.connected_body, target_id))
    }

    pub(super) fn resolve(self, resolve_binding: impl FnOnce(SerializedBodyBinding) -> RuntimeBodyBinding) -> WheelJoint2D {
        WheelJoint2D { enabled: self.enabled, connected_body: resolve_binding(self.connected_body), local_anchor_a: self.local_anchor_a,
            auto_configure_connected_anchor: self.auto_configure_connected_anchor, local_anchor_b: self.local_anchor_b,
            suspension_axis_deg: self.suspension_axis_deg, frequency_hz: self.frequency_hz, damping_ratio: self.damping_ratio,
            motor_enabled: self.motor_enabled, target_speed_deg_per_sec: self.target_speed_deg_per_sec,
            max_motor_torque: self.max_motor_torque, collide_connected: self.collide_connected }.normalized()
    }

    pub(crate) fn normalized(self) -> Self {
        Self::from_joint(self.resolve(|_| RuntimeBodyBinding::Unassigned), self.connected_body)
    }

    fn numeric_bits(self) -> [u32; 9] {
        [self.local_anchor_a[0], self.local_anchor_a[1], self.local_anchor_b[0], self.local_anchor_b[1], self.suspension_axis_deg,
            self.frequency_hz, self.damping_ratio, self.target_speed_deg_per_sec, self.max_motor_torque].map(f32::to_bits)
    }
}

pub(super) fn needs_record_normalization(records: &[EntityRecord]) -> bool {
    let joints = || records.iter().filter_map(|record| record.wheel_joint_2d);
    if joints().any(|joint| joint.numeric_bits() != joint.normalized().numeric_bits()) { return true; }
    let mut targets = joints().filter_map(|joint| match joint.connected_body {
        SerializedBodyBinding::Entity(id) => Some(id),
        _ => None,
    }).peekable();
    if targets.peek().is_none() { return false; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    targets.any(|id| !ids.contains(&id))
}

pub(crate) fn normalize_records(records: &mut [EntityRecord]) {
    if !records.iter().any(|record| record.wheel_joint_2d.is_some()) { return; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    for record in records {
        let Some(joint) = &mut record.wheel_joint_2d else { continue; };
        let normalized = joint.normalized();
        if joint.numeric_bits() != normalized.numeric_bits() {
            tracing::warn!(entity_id = record.stable_id, "normalized invalid Wheel Joint 2D archive values");
        }
        *joint = normalized;
        if let SerializedBodyBinding::Entity(id) = joint.connected_body && !ids.contains(&id) {
            joint.connected_body = SerializedBodyBinding::Missing(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasComponentEdit, PrefabAsset, SceneOp, TransactionBatch, TransactionLog, format::{self, SceneAsset}};
    use me_base::Vec3;
    use me_ecs::{LocalTransform, ParentEntity, World};
    use me_physics::{RigidBody2D, wheel_joint_frame_2d, wheel_joint_geometry_2d};

    fn scene() -> SceneAsset {
        ron::from_str(r#"(schema_version:73,name:"WJ2-07",entities:[
            (stable_id:1,name:"Parent",tag:"",translation:(0.,0.,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.)),
            (stable_id:2,name:"Wheel",tag:"",parent_id:Some(1),translation:(4.,5.,0.),rotation:(0.,0.,1.,0.),scale:(-2.,3.,1.),
                wheel_joint_2d:Some((connected_body:Entity(42),local_anchor_a:(1.,1.),local_anchor_b:(2.,0.)))),
            (stable_id:42,name:"Chassis",tag:"",parent_id:Some(1),sibling_index:1,translation:(1.,2.,0.),rotation:(0.,0.,0.70710677,0.70710677),scale:(2.,4.,1.)),
            (stable_id:4,name:"Missing",tag:"",parent_id:Some(1),sibling_index:2,translation:(0.,0.,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.),
                wheel_joint_2d:Some((connected_body:Missing(99),local_anchor_b:(2.,0.)))),
        ])"#).unwrap()
    }

    fn approx(actual: [f32; 2], expected: [f32; 2]) {
        assert!(actual.into_iter().zip(expected).all(|(a, b)| (a - b).abs() < 2e-5), "{actual:?} != {expected:?}");
    }

    #[test]
    fn wheel_joint_roundtrip_and_prefab_instances_keep_forward_and_missing_bindings() {
        let scene = scene();
        let binary = format::encode_scene_bin(&scene).unwrap();
        let reloaded = format::decode_scene_bin(&binary).unwrap();
        let text = ron::to_string(&reloaded).unwrap();
        let reloaded: SceneAsset = ron::from_str(&text).unwrap();
        let mut world = World::new();
        let entities = format::restore_scene_snapshot(&mut world, &reloaded);
        let joint = *world.get::<WheelJoint2D>(entities[&2]).unwrap();
        assert_eq!(joint.connected_body, RuntimeBodyBinding::Entity { entity: entities[&42], stable_id: 42 });
        assert_eq!(joint.local_anchor_b, [2.0, 0.0]);
        assert!(world.get::<RigidBody2D>(entities[&2]).is_none());
        let guide = wheel_joint_geometry_2d(wheel_joint_frame_2d(&world, entities[&2]).unwrap(),
            wheel_joint_frame_2d(&world, entities[&42]).unwrap(), joint).unwrap();
        approx(guide.anchor_a.to_array(), [2.0, 8.0]);
        approx(guide.anchor_b.to_array(), [1.0, 6.0]);
        approx(guide.axis.to_array(), [-1.0, 0.0]);

        let prefab = PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: scene.entities };
        let source = crate::PrefabSourceRef { guid: None, path: "Wheel.prefab.ron".into() };
        let first = crate::prefab_instance::instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap();
        let second = crate::prefab_instance::instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap();
        let resolve = |entities: &[Entity]| {
            let joint = world.get::<WheelJoint2D>(entities[1]).unwrap();
            let stable_id = crate::scene_record_id(&world, entities[2]).unwrap();
            assert_eq!(joint.connected_body, RuntimeBodyBinding::Entity { entity: entities[2], stable_id });
            assert_eq!(joint.local_anchor_b, [2.0, 0.0]);
            assert_eq!(world.get::<WheelJoint2D>(entities[3]).unwrap().connected_body, RuntimeBodyBinding::Missing(99));
            stable_id
        };
        assert_ne!(resolve(&first), resolve(&second));

        let op = SceneOp::SetPrefabField { entity_bits: first[1].to_bits(), field_key: "wheel_joint_2d.frequency_hz".into(),
            value: Some(crate::prefab_diff::PrefabFieldValue::new(&4.0f32).unwrap()) };
        TransactionLog::default().apply(&mut world, TransactionBatch { label: "Set suspension".into(), ops: vec![op] }).unwrap();
        let overridden = world.get::<WheelJoint2D>(first[1]).unwrap();
        assert_eq!(overridden.frequency_hz, 4.0);
        assert_eq!(overridden.local_anchor_b, [2.0, 0.0]);
        assert_eq!(world.get::<WheelJoint2D>(second[1]).unwrap().frequency_hz, 2.0);
    }

    #[test]
    fn wheel_joint_author_capture_follows_parent_transform_and_restores_both_on_undo() {
        let mut world = World::new();
        let entities = format::restore_scene_snapshot(&mut world, &scene());
        let (parent, owner, target) = (entities[&1], entities[&2], entities[&42]);
        assert_eq!(world.get::<ParentEntity>(owner).unwrap().0, parent);
        world.entity_mut(owner).remove::<WheelJoint2D>();
        world.entity_mut(target).remove::<ParentEntity>().insert(RigidBody2D::default());
        let joint = WheelJoint2D { connected_body: RuntimeBodyBinding::Entity { entity: target, stable_id: 42 },
            local_anchor_a: [1.0, 1.0], ..Default::default() };
        let apply = |log: &mut TransactionLog, world: &mut World, op| {
            log.apply(world, TransactionBatch { label: "Wheel author edit".into(), ops: vec![op] }).unwrap();
        };
        let mut log = TransactionLog::default();
        apply(&mut log, &mut world, SceneOp::SetCanvasComponent { entity_bits: owner.to_bits(),
            component: Box::new(CanvasComponentEdit::WheelJoint2D(Some(joint))) });
        assert_eq!(log.undo_len(), 1);
        assert!(world.get::<RigidBody2D>(owner).is_some());
        approx(world.get::<WheelJoint2D>(owner).unwrap().local_anchor_b, [3.0, -0.25]);
        log.undo(&mut world).unwrap();
        assert!(world.get::<RigidBody2D>(owner).is_none() && world.get::<WheelJoint2D>(owner).is_none());
        log.redo(&mut world).unwrap();
        approx(world.get::<WheelJoint2D>(owner).unwrap().local_anchor_b, [3.0, -0.25]);

        apply(&mut log, &mut world, SceneOp::SetTransform { entity_bits: parent.to_bits(),
            translation: [0.0, 2.0, 0.0], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] });
        assert_eq!(log.undo_len(), 2);
        approx(world.get::<WheelJoint2D>(owner).unwrap().local_anchor_b, [4.0, -0.25]);
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<LocalTransform>(parent).unwrap().translation, [0.0; 3]);
        approx(world.get::<WheelJoint2D>(owner).unwrap().local_anchor_b, [3.0, -0.25]);
        log.redo(&mut world).unwrap();
        approx(world.get::<WheelJoint2D>(owner).unwrap().local_anchor_b, [4.0, -0.25]);
    }

    #[test]
    fn wheel_joint_archive_normalizes_nonfinite_fields_and_retains_unresolved_id() {
        let mut scene = scene();
        let row = &mut scene.entities[1];
        let joint = row.wheel_joint_2d.as_mut().unwrap();
        joint.connected_body = SerializedBodyBinding::Entity(777);
        joint.local_anchor_a = [f32::NAN, -0.0];
        joint.frequency_hz = -1.0;
        joint.damping_ratio = f32::NEG_INFINITY;
        joint.suspension_axis_deg = 180.0;
        joint.target_speed_deg_per_sec = f32::INFINITY;
        joint.max_motor_torque = -1.0;
        let normalized = format::decode_scene_bin(&format::encode_scene_bin(&scene).unwrap()).unwrap();
        let joint = normalized.entities[1].wheel_joint_2d.unwrap();
        assert_eq!(joint.connected_body, SerializedBodyBinding::Missing(777));
        assert_eq!(joint.local_anchor_a.map(f32::to_bits), [0; 2]);
        assert_eq!(joint.local_anchor_b, [2.0, 0.0]);
        assert_eq!(joint.frequency_hz, 0.0);
        assert_eq!(joint.damping_ratio, 0.7);
        assert_eq!(joint.suspension_axis_deg, -180.0);
        assert_eq!(joint.target_speed_deg_per_sec, 0.0);
        assert_eq!(joint.max_motor_torque, 0.0);
    }
}
