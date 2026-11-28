//! Single-source-of-truth reflection metadata with stable `TypeUuid` and schema migration hooks.
//!
//! Zero `serde_json` dependency: drives Inspector UI, `me-agent` schema introspection,
//! `me-scene` versioned serialization, and `me-codegen` TypeScript SDK generation.

use crate::id::TypeUuid;
use std::any::TypeId;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SchemaVersion(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldKind {
    Bool,
    I32,
    U32,
    F32,
    F64,
    Vec2,
    Vec3,
    Vec4,
    Quat,
    ColorRgba,
    String,
    AssetGuid(&'static str),
    Entity,
    Struct(TypeUuid),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldConstraints {
    pub range: Option<(f64, f64)>,
    pub step: Option<f64>,
    pub read_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldMeta {
    pub name: &'static str,
    pub kind: FieldKind,
    pub offset: usize,
    pub size: usize,
    pub constraints: FieldConstraints,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeMeta {
    pub uuid: TypeUuid,
    pub name: &'static str,
    pub version: SchemaVersion,
    pub size: usize,
    pub align: usize,
    pub is_pod: bool,
    pub fields: &'static [FieldMeta],
}

#[derive(Debug, thiserror::Error)]
pub enum ReflectError {
    #[error("type `{0}` is not registered")]
    UnknownType(String),
    #[error("no schema migration path for `{type_name}` from v{from} to v{to}")]
    MissingMigration {
        type_name: &'static str,
        from: u32,
        to: u32,
    },
    #[error("migration failed: {0}")]
    MigrationFailed(String),
}

/// Transform raw serialized payload bytes from `from_version` to `from_version + 1`.
pub type MigrationStepFn = fn(&[u8]) -> Result<Vec<u8>, ReflectError>;

pub trait ReflectedType: 'static {
    fn type_meta() -> TypeMeta;
}

#[derive(Default)]
pub struct TypeRegistry {
    by_uuid: HashMap<TypeUuid, TypeMeta>,
    by_name: HashMap<&'static str, TypeUuid>,
    by_rust_id: HashMap<TypeId, TypeUuid>,
    migrations: HashMap<(TypeUuid, u32), MigrationStepFn>,
}

impl TypeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<T: ReflectedType>(&mut self) -> TypeUuid {
        let meta = T::type_meta();
        self.register_meta(meta, Some(TypeId::of::<T>()))
    }

    pub fn register_meta(&mut self, meta: TypeMeta, rust_id: Option<TypeId>) -> TypeUuid {
        let uuid = meta.uuid;
        self.by_name.insert(meta.name, uuid);
        if let Some(id) = rust_id {
            self.by_rust_id.insert(id, uuid);
        }
        self.by_uuid.insert(uuid, meta);
        uuid
    }

    pub fn register_migration(
        &mut self,
        uuid: TypeUuid,
        from_version: u32,
        step: MigrationStepFn,
    ) {
        self.migrations.insert((uuid, from_version), step);
    }

    #[inline]
    pub fn get_by_uuid(&self, uuid: TypeUuid) -> Option<&TypeMeta> {
        self.by_uuid.get(&uuid)
    }

    #[inline]
    pub fn get_by_name(&self, name: &str) -> Option<&TypeMeta> {
        self.by_name.get(name).and_then(|u| self.by_uuid.get(u))
    }

    #[inline]
    pub fn get_by_rust_type<T: 'static>(&self) -> Option<&TypeMeta> {
        self.by_rust_id
            .get(&TypeId::of::<T>())
            .and_then(|u| self.by_uuid.get(u))
    }

    pub fn iter(&self) -> impl Iterator<Item = &TypeMeta> {
        self.by_uuid.values()
    }

    /// Run sequential `v -> v+1` migration hooks until payload matches current schema version.
    pub fn migrate_payload(
        &self,
        uuid: TypeUuid,
        mut from_version: u32,
        payload: &[u8],
    ) -> Result<Vec<u8>, ReflectError> {
        let meta = self
            .by_uuid
            .get(&uuid)
            .ok_or_else(|| ReflectError::UnknownType(format!("{uuid:?}")))?;
        let target = meta.version.0;
        let mut current = payload.to_vec();
        while from_version < target {
            let step = self
                .migrations
                .get(&(uuid, from_version))
                .ok_or(ReflectError::MissingMigration {
                    type_name: meta.name,
                    from: from_version,
                    to: target,
                })?;
            current = step(&current)?;
            from_version += 1;
        }
        Ok(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SampleComp;
    impl ReflectedType for SampleComp {
        fn type_meta() -> TypeMeta {
            static FIELDS: [FieldMeta; 1] = [FieldMeta {
                name: "speed",
                kind: FieldKind::F32,
                offset: 0,
                size: 4,
                constraints: FieldConstraints {
                    range: Some((0.0, 100.0)),
                    step: Some(0.1),
                    read_only: false,
                },
            }];
            TypeMeta {
                uuid: TypeUuid::from_name("me.test.SampleComp"),
                name: "me.test.SampleComp",
                version: SchemaVersion(2),
                size: 4,
                align: 4,
                is_pod: true,
                fields: &FIELDS,
            }
        }
    }

    #[test]
    fn migration_chain_upgrades_schema() {
        let mut reg = TypeRegistry::new();
        let uuid = reg.register::<SampleComp>();
        reg.register_migration(uuid, 1, |raw| {
            let mut out = raw.to_vec();
            out.push(0xFF);
            Ok(out)
        });
        let upgraded = reg.migrate_payload(uuid, 1, &[1, 2, 3]).expect("migrated");
        assert_eq!(upgraded, vec![1, 2, 3, 0xFF]);
    }
}
