#[cfg(feature = "ron-format")]
use super::{index_state, invalid_state, io_state, resolved_state, version_state};
use super::{RegisteredPrefabSource, nested};
use crate::{PrefabAsset, PrefabSourceRef, PrefabSourceState, prefab_variant::{PrefabVariantDocument, PrefabVariantKeys}};
#[cfg(feature = "ron-format")]
use crate::prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantError};
use me_asset::{PrefabAssetIndex, PrefabAssetLocation};
#[cfg(feature = "ron-format")]
use ron::value::RawValue;
#[cfg(feature = "ron-format")]
use serde::{Deserialize, Deserializer, de::{IgnoredAny, MapAccess, Visitor}};
use std::{io, path::Path};

#[cfg(feature = "ron-format")]
#[derive(Deserialize)]
pub(crate) struct Header {
    pub schema_version: u32,
    #[serde(default, deserialize_with = "present_base")]
    pub base: Option<Box<RawValue>>,
}

#[cfg(feature = "ron-format")]
fn present_base<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Box<RawValue>>, D::Error> {
    Box::<RawValue>::deserialize(deserializer).map(Some)
}

/// Recover an already encountered discriminator for diagnostics when later RON is truncated.
#[cfg(feature = "ron-format")]
pub(super) fn corrupt_variant_base(text: &str) -> Option<PrefabSourceRef> {
    struct Probe<'a>(&'a mut Option<PrefabSourceRef>);
    impl<'de> Visitor<'de> for Probe<'_> {
        type Value = ();
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { formatter.write_str("a Prefab document") }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
            #[derive(Deserialize)]
            #[serde(field_identifier, rename_all = "snake_case")]
            enum Key { Base, #[serde(other)] Other }
            while let Some(key) = map.next_key()? {
                if matches!(key, Key::Base) {
                    *self.0 = Some(PrefabSourceRef::default());
                    *self.0 = Some(map.next_value()?);
                    return Ok(());
                }
                map.next_value::<IgnoredAny>()?;
            }
            Ok(())
        }
    }
    let mut base = None;
    let mut deserializer = ron::Deserializer::from_str(text).ok()?;
    let _ = deserializer.deserialize_struct("Header", &["base"], Probe(&mut base));
    base
}

#[derive(Clone, Debug)]
pub struct RegisteredPrefabVariant {
    pub source: PrefabAssetLocation,
    pub base: PrefabAssetLocation,
    pub document: PrefabVariantDocument,
    /// Effective template of the immediate parent, including its own ancestry and positions.
    pub base_template: PrefabAsset,
    /// Resolved direct parent first, ordinary source last. Positions have their own lineage.
    pub base_chain: std::sync::Arc<[PrefabSourceRef]>,
    pub(crate) dependencies: std::sync::Arc<nested::Dependencies>,
    pub(crate) depth: usize,
    pub effective_keys: PrefabVariantKeys,
    pub dormant_keys: PrefabVariantKeys,
    pub orphan_keys: PrefabVariantKeys,
    pub source_revision: (Vec<u8>, Vec<u8>),
    pub base_revision: (Vec<u8>, Vec<u8>),
}

impl RegisteredPrefabVariant {
    /// Recheck every inherited source and sidecar immediately before publication.
    pub fn replace_for_apply(&self, project: &Path, bytes: &[u8]) -> io::Result<()> {
        self.source.replace_for_apply_checked(&self.source_revision, bytes, || {
            let index = PrefabAssetIndex::scan(project).map_err(io::Error::other)?;
            let direct = index.resolve_strict(self.source.guid, &self.source.relative).map_err(io::Error::other)?;
            if *direct != self.source { return Err(io::Error::new(io::ErrorKind::AlreadyExists, "Prefab variant identity changed")); }
            nested::check_dependencies(&index, &self.dependencies)
        })
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, thiserror::Error)]
pub enum PrefabVariantSourceFailure {
    #[error("PrefabVariantCycle")]
    PrefabVariantCycle,
    #[error("PrefabVariantParentNotBase")]
    PrefabVariantParentNotBase,
    #[error("variant source: {0:?}")]
    Direct(PrefabSourceState),
    #[error("base source: {0:?}")]
    Base(PrefabSourceState),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, thiserror::Error)]
#[error("Prefab variant {variant:?}, requested base {base:?}: {failure}")]
pub struct PrefabVariantSourceIssue {
    pub variant: PrefabSourceRef,
    pub base: PrefabSourceRef,
    pub failure: PrefabVariantSourceFailure,
}

#[cfg(feature = "ron-format")]
pub(super) fn failed_variant(variant: PrefabSourceRef, base: PrefabSourceRef, failure: PrefabVariantSourceFailure) -> RegisteredPrefabSource {
    let issue = PrefabVariantSourceIssue { variant, base, failure };
    let state = match &issue.failure {
        PrefabVariantSourceFailure::Direct(state @ PrefabSourceState::UnsupportedVersion { .. }) => state.clone(),
        _ => invalid_state(&issue),
    };
    RegisteredPrefabSource { state, template: None, variant: None, variant_issue: Some(issue), nested: None, nested_issue: None }
}

#[cfg(feature = "ron-format")]
pub(super) fn read_variant(index: &PrefabAssetIndex, requested: &PrefabSourceRef, source: &PrefabAssetLocation, version: u32, base: &RawValue, replacement: nested::Replacement<'_>) -> RegisteredPrefabSource {
    let base = base.into_rust::<PrefabSourceRef>();
    let identity = PrefabSourceRef::from(source);
    let initial_base = base.as_ref().cloned().unwrap_or_default();
    let result = resolve_variant(index, requested, source, version, base, replacement);
    match result {
        Ok(entry) => entry,
        Err(ResolveVariantFailure::Nested(issue)) => {
            let mut entry = failed_variant(identity, initial_base, PrefabVariantSourceFailure::Base(invalid_state(&issue)));
            entry.nested_issue = Some(issue);
            entry
        }
        Err(ResolveVariantFailure::Variant(failure)) => failed_variant(if requested.guid.is_some() && requested.guid != identity.guid { requested.clone() } else { identity }, initial_base, failure),
    }
}

#[cfg(feature = "ron-format")]
enum ResolveVariantFailure {
    Variant(PrefabVariantSourceFailure),
    Nested(nested::NestedPrefabIssue),
}

#[cfg(feature = "ron-format")]
impl From<PrefabVariantSourceFailure> for ResolveVariantFailure {
    fn from(failure: PrefabVariantSourceFailure) -> Self { Self::Variant(failure) }
}

#[cfg(feature = "ron-format")]
fn resolve_variant(index: &PrefabAssetIndex, requested: &PrefabSourceRef, source: &PrefabAssetLocation, version: u32, base: Result<PrefabSourceRef, ron::error::SpannedError>, replacement: nested::Replacement<'_>) -> Result<RegisteredPrefabSource, ResolveVariantFailure> {
    use PrefabVariantSourceFailure::{Base, Direct, PrefabVariantCycle};
    use nested::{GraphError, NestedPrefabFailure as Failure};
    index.resolve_strict(requested.guid, &requested.path).map_err(|error| Direct(index_state(error)))?;
    if version != PREFAB_VARIANT_SCHEMA_VERSION { return Err(Direct(version_state(version)).into()); }
    let base_ref = base.map_err(|error| Direct(invalid_state(error)))?;
    let source_revision = source.read_revision().map_err(|error| Direct(io_state(error)))?;
    let source_text = revision_text(&source_revision).map_err(Direct)?;
    // A change between the header read and revision capture cannot resolve using a stale base.
    let header: Header = ron::from_str(source_text).map_err(|error| Direct(invalid_state(error)))?;
    if header.schema_version != version || header.base.and_then(|base| base.into_rust().ok()).as_ref() != Some(&base_ref) {
        return Err(Direct(invalid_state("Prefab variant header changed during scan")).into());
    }
    let base = index.resolve_strict(base_ref.guid, &base_ref.path).map_err(|error| Base(index_state(error)))?;
    let identity = PrefabSourceRef::from(source);
    let (inherited, dependencies) = match nested::resolve_base(index, &identity, &base_ref, replacement) {
        Ok(result) => result,
        Err(GraphError::Nested(issue)) => return Err(ResolveVariantFailure::Nested(issue)),
        Err(GraphError::Base(Failure::Cycle(_))) => return Err(PrefabVariantCycle.into()),
        Err(GraphError::Base(failure)) => return Err(Base(match failure {
            Failure::Missing => PrefabSourceState::MissingAsset,
            Failure::UnsupportedVersion(version) => version_state(version),
            Failure::InvalidPath(reason) | Failure::GuidConflict(reason) | Failure::Corrupt(reason) => invalid_state(reason),
            other => invalid_state(format!("{}: {other:?}", base.relative)),
        }).into()),
    };
    let base_revision = dependencies[&base.relative].1.clone();
    let base_template = inherited.template;
    let document = PrefabVariantDocument::from_ron(source_text).map_err(|error| Direct(match error {
        PrefabVariantError::UnsupportedVersion(version) => version_state(version),
        error => invalid_state(error),
    }))?;
    let materialized = document.materialize(&base_template).map_err(|error| Direct(invalid_state(error)))?;
    let base_chain = std::iter::once(PrefabSourceRef::from(base)).chain(inherited.bases.iter().cloned()).collect();
    let variant = RegisteredPrefabVariant {
        source: source.clone(), base: base.clone(), document, base_template, source_revision, base_revision, base_chain,
        dependencies: dependencies.into(), depth: inherited.height + 1,
        effective_keys: materialized.effective_keys, dormant_keys: materialized.dormant_keys, orphan_keys: materialized.orphan_keys,
    };
    let mut nested = inherited.nested.map(std::sync::Arc::unwrap_or_clone);
    if let Some(info) = &mut nested { info.for_variant(&identity, &materialized.template); }
    Ok(RegisteredPrefabSource {
        state: resolved_state(&identity, variant.document.schema_version), template: Some(materialized.template),
        variant: Some(variant), variant_issue: None, nested, nested_issue: None,
    })
}

#[cfg(feature = "ron-format")]
fn revision_text(revision: &(Vec<u8>, Vec<u8>)) -> Result<&str, PrefabSourceState> {
    std::str::from_utf8(&revision.0).map(|text| text.trim_start_matches('\u{feff}')).map_err(invalid_state)
}
