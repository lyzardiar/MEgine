//! Validation and archive errors shared by the scene loaders.

use super::EntityRecord;
use me_vfx::ParticleValidationError;

#[derive(Debug, thiserror::Error)]
pub enum SceneFormatError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[cfg(feature = "ron-format")]
    #[error("ron parse error: {0}")]
    RonDe(#[from] ron::error::SpannedError),
    #[cfg(feature = "ron-format")]
    #[error("ron serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("binary scene decode error: {0}")]
    Binary(String),
    #[error("unsupported scene schema version {0}")]
    UnsupportedVersion(u32),
    #[error("duplicate scene entity ID {0}")]
    DuplicateEntityId(u64),
    #[error("invalid Prefab: {0}")]
    InvalidPrefab(String),
    #[error("entity {entity} ({name}): invalid line_renderer_2d.{reason}")]
    InvalidLineRenderer2D { entity: u64, name: String, reason: String },
    #[error("entity {entity}: invalid 3D animator motion: {reason}")]
    InvalidAnimatorMotion { entity: u64, reason: String },
    #[error("entity {entity}: invalid Timeline key curves: {reason}")]
    InvalidTimelineCurves { entity: u64, reason: String },
    #[error("invalid world, owner or content for a transient virtual-list row")]
    InvalidVirtualListRowTarget,
    #[error("entity {entity}: {reason}")]
    InvalidTilemap { entity: u64, reason: String },
    #[error("entity {entity} ({name}): invalid ParticleSystem2D {source}")]
    InvalidParticleSettings { entity: u64, name: String, source: ParticleValidationError },
    #[error("entity {entity} ({name}): invalid ParticleSystem3D {source}")]
    InvalidParticle3DSettings { entity: u64, name: String, source: ParticleValidationError },
}

pub(crate) fn particle_record_errors(record: &EntityRecord) -> impl Iterator<Item = SceneFormatError> + '_ {
    let particle_2d = record.particle_system_2d.as_ref().and_then(|particle| particle.validate().err())
        .map(|source| SceneFormatError::InvalidParticleSettings { entity: record.stable_id, name: record.name.clone(), source });
    let particle_3d = record.particle_system_3d.as_ref().and_then(|particle| particle.validate().err());
    let modules_3d = record.particle_modules_3d.as_ref().and_then(|modules| modules.validate().err());
    particle_2d.into_iter().chain(particle_3d.into_iter().chain(modules_3d)
        .map(|source| SceneFormatError::InvalidParticle3DSettings { entity: record.stable_id, name: record.name.clone(), source }))
}
