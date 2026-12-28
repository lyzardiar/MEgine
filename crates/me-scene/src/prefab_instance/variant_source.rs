#[cfg(feature = "ron-format")]
use super::{index_state, invalid_state, io_state, read_base, resolved_state, version_state};
use super::RegisteredPrefabSource;
use crate::{PrefabAsset, PrefabSourceRef, PrefabSourceState, prefab_variant::{PrefabVariantDocument, PrefabVariantKeys}};
#[cfg(feature = "ron-format")]
use crate::prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantError};
use me_asset::{PrefabAssetIndex, PrefabAssetLocation};
#[cfg(feature = "ron-format")]
use ron::value::RawValue;
#[cfg(feature = "ron-format")]
use serde::{Deserialize, Deserializer, de::{IgnoredAny, MapAccess, Visitor}};
#[cfg(feature = "ron-format")]
use std::collections::HashSet;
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
    pub base_template: PrefabAsset,
    pub effective_keys: PrefabVariantKeys,
    pub dormant_keys: PrefabVariantKeys,
    pub orphan_keys: PrefabVariantKeys,
    pub source_revision: (Vec<u8>, Vec<u8>),
    pub base_revision: (Vec<u8>, Vec<u8>),
}

impl RegisteredPrefabVariant {
    /// Publish confirmed bytes only while the base still has the confirmed identity and fingerprint.
    pub fn replace_for_apply(&self, project: &Path, bytes: &[u8]) -> io::Result<()> {
        self.source.replace_for_apply_checked(&self.source_revision, bytes, || {
            let index = PrefabAssetIndex::scan(project).map_err(io::Error::other)?;
            let direct = index.resolve_strict(self.source.guid, &self.source.relative).map_err(io::Error::other)?;
            let base = index.resolve_strict(self.base.guid, &self.base.relative).map_err(io::Error::other)?;
            if *direct != self.source || *base != self.base || base.read_revision()? != self.base_revision {
                return Err(io::Error::new(io::ErrorKind::AlreadyExists, "Prefab variant or base identity or revision changed"));
            }
            Ok(())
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
pub(super) fn read_variant(index: &PrefabAssetIndex, requested: &PrefabSourceRef, source: &PrefabAssetLocation, version: u32, base: &RawValue) -> RegisteredPrefabSource {
    let base = base.into_rust::<PrefabSourceRef>();
    let identity = PrefabSourceRef::from(source);
    let initial_base = base.as_ref().cloned().unwrap_or_default();
    let result = resolve_variant(index, requested, source, version, base);
    match result {
        Ok((variant, template)) => RegisteredPrefabSource {
            state: resolved_state(&identity, variant.document.schema_version), template: Some(template), variant: Some(variant), variant_issue: None, nested: None, nested_issue: None,
        },
        Err(ResolveVariantFailure::Nested(issue)) => super::unavailable_nested(issue),
        Err(ResolveVariantFailure::Variant(failure)) => failed_variant(if requested.guid.is_some() && requested.guid != identity.guid { requested.clone() } else { identity }, initial_base, failure),
    }
}

#[cfg(feature = "ron-format")]
enum ResolveVariantFailure {
    Variant(PrefabVariantSourceFailure),
    Nested(super::nested::NestedPrefabIssue),
}

#[cfg(feature = "ron-format")]
impl From<PrefabVariantSourceFailure> for ResolveVariantFailure {
    fn from(failure: PrefabVariantSourceFailure) -> Self { Self::Variant(failure) }
}

#[cfg(feature = "ron-format")]
fn resolve_variant(index: &PrefabAssetIndex, requested: &PrefabSourceRef, source: &PrefabAssetLocation, version: u32, base: Result<PrefabSourceRef, ron::error::SpannedError>) -> Result<(RegisteredPrefabVariant, PrefabAsset), ResolveVariantFailure> {
    use PrefabVariantSourceFailure::{Base, Direct, PrefabVariantCycle, PrefabVariantParentNotBase};
    index.resolve_strict(requested.guid, &requested.path).map_err(|error| Direct(index_state(error)))?;
    if version > PREFAB_VARIANT_SCHEMA_VERSION { return Err(Direct(version_state(version)).into()); }
    let base_ref = base.map_err(|error| Direct(invalid_state(error)))?;
    let source_revision = source.read_revision().map_err(|error| Direct(io_state(error)))?;
    let source_text = revision_text(&source_revision).map_err(Direct)?;
    // A change between the header read and revision capture cannot resolve using a stale base.
    let header: Header = ron::from_str(source_text).map_err(|error| Direct(invalid_state(error)))?;
    if header.schema_version != version || header.base.and_then(|base| base.into_rust().ok()).as_ref() != Some(&base_ref) {
        return Err(Direct(invalid_state("Prefab variant header changed during scan")).into());
    }
    let base = index.resolve_strict(base_ref.guid, &base_ref.path).map_err(|error| Base(index_state(error)))?;
    if base == source { return Err(PrefabVariantCycle.into()); }
    let base_revision = base.read_revision().map_err(|error| Base(io_state(error)))?;
    let base_text = revision_text(&base_revision).map_err(Base)?;
    let base_header: Header = ron::from_str(base_text).map_err(|error| Base(invalid_state(error)))?;
    if let Some(next) = base_header.base {
        if has_cycle(index, source, base, &next) { return Err(PrefabVariantCycle.into()); }
        if let Some(issue) = super::nested::variant_nested_cycle(index, source, &base_ref) { return Err(ResolveVariantFailure::Nested(issue)); }
        return Err(PrefabVariantParentNotBase.into());
    }
    if base_header.schema_version > crate::format::SCENE_SCHEMA_VERSION { return Err(Base(version_state(base_header.schema_version)).into()); }
    let base_template = read_base(base_text).map_err(|error| Base(invalid_state(error)))?;
    if super::nested::has_links(&base_template) {
        let base_ref = PrefabSourceRef::from(base);
        let issue = super::nested::variant_nested_cycle(index, source, &base_ref).unwrap_or_else(|| {
            let (position, child) = super::nested::first_position(&base_template);
            super::nested::NestedPrefabIssue { parent: base_ref, position, child, failure: super::nested::NestedPrefabFailure::UnsupportedType }
        });
        return Err(ResolveVariantFailure::Nested(issue));
    }
    let document = PrefabVariantDocument::from_ron(source_text).map_err(|error| Direct(match error {
        PrefabVariantError::UnsupportedVersion(version) => version_state(version),
        error => invalid_state(error),
    }))?;
    let materialized = document.materialize(&base_template).map_err(|error| Direct(invalid_state(error)))?;
    Ok((RegisteredPrefabVariant {
        source: source.clone(), base: base.clone(), document, base_template, source_revision, base_revision,
        effective_keys: materialized.effective_keys, dormant_keys: materialized.dormant_keys, orphan_keys: materialized.orphan_keys,
    }, materialized.template))
}

#[cfg(feature = "ron-format")]
fn revision_text(revision: &(Vec<u8>, Vec<u8>)) -> Result<&str, PrefabSourceState> {
    std::str::from_utf8(&revision.0).map(|text| text.trim_start_matches('\u{feff}')).map_err(invalid_state)
}

#[cfg(feature = "ron-format")]
fn has_cycle(index: &PrefabAssetIndex, source: &PrefabAssetLocation, base: &PrefabAssetLocation, next: &RawValue) -> bool {
    let mut visited = HashSet::from([source.relative.as_str(), base.relative.as_str()]);
    let mut next = next.into_rust::<PrefabSourceRef>();
    while let Ok(reference) = next {
        let Ok(location) = index.resolve_strict(reference.guid, &reference.path) else { break; };
        if !visited.insert(&location.relative) { return true; }
        let Ok(revision) = location.read_revision() else { break; };
        let Ok(text) = revision_text(&revision) else { break; };
        let Ok(Header { base: Some(base), .. }) = ron::from_str(text) else { break; };
        next = base.into_rust();
    }
    false
}
