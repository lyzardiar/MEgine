//! Type-safe authoring metadata for 3D physics inspectors.

use crate::{TransientSceneEntity, transaction::SceneOp};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_physics::{CharacterController3D, Collider3D, ColliderGeometry3D, MIN_COLLIDER_SIZE_3D};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldKind {
    Bool,
    Float { min: f32, max: f32, step: f32 },
    Vec3,
    Geometry,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    Bool(bool),
    Float(f32),
    Vec3([f32; 3]),
    Geometry(Box<ColliderGeometry3D>),
}

type FieldEdit = fn(&World, Entity, FieldValue) -> Option<SceneOp>;
type ComponentCheck = fn(&World, Entity) -> Result<(), &'static str>;
type ComponentEdit = fn(Entity, bool) -> SceneOp;

pub struct FieldDescriptor {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    read: fn(&World, Entity) -> Option<FieldValue>,
    default_value: fn() -> FieldValue,
    editable: fn(&World, Entity) -> bool,
    edit: Option<FieldEdit>,
}

impl FieldDescriptor {
    pub fn read(&self, world: &World, entity: Entity) -> Option<FieldValue> { (self.read)(world, entity) }
    pub fn default_value(&self) -> FieldValue { (self.default_value)() }
    pub fn is_editable(&self, world: &World, entity: Entity) -> bool {
        self.edit.is_some() && is_scene_entity(world, entity) && (self.editable)(world, entity)
    }
    /// Build a typed operation. Transaction validation checks the value and its staged dependencies.
    pub fn edit(&self, world: &World, entity: Entity, value: FieldValue) -> Option<SceneOp> {
        if !self.is_editable(world, entity) { return None; }
        (self.edit?)(world, entity, value)
    }
}

pub struct ComponentDescriptor {
    pub key: &'static str,
    pub label: &'static str,
    pub fields: &'static [FieldDescriptor],
    contains: fn(&World, Entity) -> bool,
    requires: ComponentCheck,
    edit: ComponentEdit,
}

impl ComponentDescriptor {
    pub fn contains(&self, world: &World, entity: Entity) -> bool { (self.contains)(world, entity) }

    /// Check authoring dependencies for a new or existing component.
    pub fn available(&self, world: &World, entity: Entity) -> Result<(), &'static str> {
        if !is_scene_entity(world, entity) { return Err("Select a scene entity"); }
        (self.requires)(world, entity)
    }

    pub fn can_add(&self, world: &World, entity: Entity) -> Result<(), &'static str> {
        if self.contains(world, entity) { return Err("This component is already present"); }
        self.available(world, entity)
    }

    pub fn add(&self, world: &World, entity: Entity) -> Option<SceneOp> {
        self.can_add(world, entity).ok()?;
        Some((self.edit)(entity, true))
    }

    pub fn remove(&self, world: &World, entity: Entity) -> Option<SceneOp> {
        (is_scene_entity(world, entity) && self.contains(world, entity)).then(|| (self.edit)(entity, false))
    }
}

fn is_scene_entity(world: &World, entity: Entity) -> bool {
    world.get::<LocalTransform>(entity).is_some() && world.get::<TransientSceneEntity>(entity).is_none()
}

fn has_controller(world: &World, entity: Entity) -> bool { world.get::<CharacterController3D>(entity).is_some() }
fn has_geometry(world: &World, entity: Entity) -> bool { world.get::<ColliderGeometry3D>(entity).is_some() }
fn can_edit_geometry(world: &World, entity: Entity) -> bool { world.get::<Collider3D>(entity).is_some() }

fn default_geometry() -> ColliderGeometry3D {
    let points = [-0.5, 0.5].into_iter().flat_map(|x| [-0.5, 0.5].into_iter().flat_map(move |y| [-0.5, 0.5].map(|z| [x, y, z]))).collect();
    ColliderGeometry3D::ConvexHull { points }
}

macro_rules! character_field {
    ($field:ident, $label:literal, $value:ident, $kind:expr) => { FieldDescriptor {
        key: concat!("character_controller_3d.", stringify!($field)),
        label: $label,
        kind: $kind,
        read: |world, entity| Some(FieldValue::$value(world.get::<CharacterController3D>(entity)?.$field)),
        default_value: || FieldValue::$value(CharacterController3D::default().$field),
        editable: has_controller,
        edit: Some(|world, entity, value| {
            let FieldValue::$value(value) = value else { return None; };
            let controller = CharacterController3D { $field: value, ..*world.get::<CharacterController3D>(entity)? };
            Some(SceneOp::SetCharacterController3D { entity_bits: entity.to_bits(), controller: Some(controller) })
        }),
    } };
}

pub static CHARACTER_CONTROLLER_3D: ComponentDescriptor = ComponentDescriptor {
    key: "character_controller_3d",
    label: "Character Controller 3D",
    fields: &[
        character_field!(enabled, "Enabled", Bool, FieldKind::Bool),
        character_field!(up, "Up", Vec3, FieldKind::Vec3),
        character_field!(skin_width, "Skin Width", Float, FieldKind::Float { min: MIN_COLLIDER_SIZE_3D, max: f32::MAX, step: 0.01 }),
        character_field!(slide, "Slide", Bool, FieldKind::Bool),
        character_field!(slope_limit_degrees, "Slope Limit", Float, FieldKind::Float { min: 0.0, max: 90.0, step: 1.0 }),
        character_field!(step_height, "Step Height", Float, FieldKind::Float { min: 0.0, max: f32::MAX, step: 0.05 }),
        character_field!(step_min_width, "Step Minimum Width", Float, FieldKind::Float { min: MIN_COLLIDER_SIZE_3D, max: f32::MAX, step: 0.05 }),
        character_field!(snap_to_ground, "Ground Snap", Float, FieldKind::Float { min: 0.0, max: f32::MAX, step: 0.05 }),
    ],
    contains: has_controller,
    requires: crate::transaction::character_controller_3d_availability,
    edit: |entity, add| SceneOp::SetCharacterController3D { entity_bits: entity.to_bits(), controller: add.then(CharacterController3D::default) },
};

pub static COLLIDER_GEOMETRY_3D: ComponentDescriptor = ComponentDescriptor {
    key: "collider_geometry_3d",
    label: "Collider Geometry 3D",
    fields: &[FieldDescriptor {
        key: "collider_geometry_3d.shape",
        label: "Geometry",
        kind: FieldKind::Geometry,
        read: |world, entity| Some(FieldValue::Geometry(Box::new(world.get::<ColliderGeometry3D>(entity)?.clone()))),
        default_value: || FieldValue::Geometry(Box::new(default_geometry())),
        editable: can_edit_geometry,
        edit: Some(|_, entity, value| {
            let FieldValue::Geometry(geometry) = value else { return None; };
            Some(SceneOp::SetColliderGeometry3D { entity_bits: entity.to_bits(), geometry: Some(geometry) })
        }),
    }],
    contains: has_geometry,
    requires: |world, entity| world.get::<Collider3D>(entity).map(|_| ()).ok_or("Add a Collider 3D first"),
    edit: |entity, add| SceneOp::SetColliderGeometry3D { entity_bits: entity.to_bits(), geometry: add.then(|| Box::new(default_geometry())) },
};

pub static COMPONENTS: &[&ComponentDescriptor] = &[&CHARACTER_CONTROLLER_3D, &COLLIDER_GEOMETRY_3D];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transaction::{TransactionBatch, TransactionLog, TxError};
    use me_physics::{BodyKind, RigidBody3D};

    #[test]
    fn controller_fields_use_prefab_keys_and_transaction_validation() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let entity = world.spawn((RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() }, Collider3D::default())).id();
        let descriptor = &CHARACTER_CONTROLLER_3D;
        assert_eq!(descriptor.fields.iter().map(|field| field.key).collect::<Vec<_>>(), [
            "character_controller_3d.enabled", "character_controller_3d.up", "character_controller_3d.skin_width",
            "character_controller_3d.slide", "character_controller_3d.slope_limit_degrees", "character_controller_3d.step_height",
            "character_controller_3d.step_min_width", "character_controller_3d.snap_to_ground",
        ]);
        let batch = |op| TransactionBatch { label: "Physics inspector".into(), ops: vec![op] };
        let add = descriptor.add(&world, entity).unwrap();
        log.apply(&mut world, batch(add)).unwrap();
        assert!(descriptor.available(&world, entity).is_ok());
        assert!(descriptor.can_add(&world, entity).is_err());
        assert!(descriptor.fields.iter().all(|field| field.read(&world, entity) == Some(field.default_value())));
        let height = &descriptor.fields[5];
        assert!(height.edit(&world, entity, FieldValue::Bool(true)).is_none());
        let invalid = height.edit(&world, entity, FieldValue::Float(-1.0)).unwrap();
        assert!(matches!(log.apply(&mut world, batch(invalid)), Err(TxError::InvalidPhysics3DField(_))));
        let height_edit = height.edit(&world, entity, FieldValue::Float(0.5)).unwrap();
        log.apply(&mut world, batch(height_edit)).unwrap();
        assert_eq!(height.read(&world, entity), Some(FieldValue::Float(0.5)));
    }

    #[test]
    fn shape_field_can_replace_a_primitive_with_first_complex_geometry() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let entity = world.spawn(Collider3D::default()).id();
        let descriptor = &COLLIDER_GEOMETRY_3D;
        let field = &descriptor.fields[0];
        assert_eq!(field.key, "collider_geometry_3d.shape");
        assert!(field.is_editable(&world, entity));
        assert_eq!(field.read(&world, entity), None);
        let FieldValue::Geometry(default) = field.default_value() else { panic!("geometry field must default to complex geometry"); };
        assert!(default.is_valid_authoring());
        let mesh = FieldValue::Geometry(Box::new(ColliderGeometry3D::TriMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], indices: vec![[0, 1, 2]],
        }));
        let edit = field.edit(&world, entity, mesh.clone()).unwrap();
        log.apply(&mut world, TransactionBatch { label: "Collider shape".into(), ops: vec![edit] }).unwrap();
        assert!(descriptor.contains(&world, entity));
        assert_eq!(field.read(&world, entity), Some(mesh));
        assert!(descriptor.remove(&world, entity).is_some());
    }
}
