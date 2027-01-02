//! Read-only source templates and diagnostics keyed by the original scene reference.

#[cfg(feature = "ron-format")]
use super::{resolved_state, upgrade_prefab};
use super::{PrefabInstanceNode, PrefabSourceRef, PrefabSourceState};
#[cfg(feature = "ron-format")]
use crate::format::{SCENE_SCHEMA_VERSION, SceneFormatError};
use crate::format::{PrefabAsset, SceneAsset};
use bevy_ecs::prelude::*;
use me_asset::{PrefabAssetIndex, PrefabIndexError};
#[cfg(feature = "ron-format")]
use std::io::ErrorKind;
use std::{collections::{HashMap, HashSet}, path::Path};

#[path = "variant_source.rs"]
mod variant_source;
pub use variant_source::{PrefabVariantSourceFailure, PrefabVariantSourceIssue, RegisteredPrefabVariant};
#[cfg(feature = "ron-format")]
pub(crate) use variant_source::Header;
use super::nested::{self, NestedPrefabIssue, RegisteredNestedPrefab};
#[cfg(feature = "ron-format")]
use variant_source::{corrupt_variant_base, failed_variant, read_variant};

#[derive(Clone, Debug)]
pub struct RegisteredPrefabSource {
    pub state: PrefabSourceState,
    pub template: Option<PrefabAsset>,
    pub variant: Option<RegisteredPrefabVariant>,
    pub variant_issue: Option<PrefabVariantSourceIssue>,
    pub nested: Option<RegisteredNestedPrefab>,
    pub nested_issue: Option<NestedPrefabIssue>,
}

impl RegisteredPrefabSource {
    /// Unique transitive sources, in canonical project path order, excluding this asset.
    pub fn dependencies(&self) -> impl Iterator<Item = &me_asset::PrefabAssetLocation> {
        self.revisions().into_iter().flat_map(|entries| entries.values().map(|(location, _)| location))
    }

    /// Validate the files and sidecars used to compute the effective template.
    pub fn check_dependencies(&self, index: &PrefabAssetIndex) -> std::io::Result<()> {
        if let Some(revisions) = self.revisions() { nested::check_dependencies(index, revisions)?; }
        Ok(())
    }

    pub fn dependency_depth(&self) -> usize {
        self.variant.as_ref().map(|variant| variant.depth).or_else(|| self.nested.as_ref().map(|nested| nested.depth)).unwrap_or(0)
    }

    pub(crate) fn revisions(&self) -> Option<&nested::Dependencies> {
        self.variant.as_ref().map(|variant| variant.dependencies.as_ref()).or_else(|| self.nested.as_ref().map(|nested| &nested.dependencies))
    }
}

#[derive(Clone, Resource, Default)]
pub struct PrefabSourceRegistry {
    index: PrefabAssetIndex,
    entries: HashMap<PrefabSourceRef, RegisteredPrefabSource>,
    diagnosed: HashSet<(PrefabSourceRef, PrefabSourceState)>,
    diagnosed_variants: HashSet<(PrefabSourceRef, PrefabVariantSourceFailure)>,
    nested_documents: HashMap<PrefabSourceRef, PrefabAsset>,
    diagnosed_nested: HashSet<(PrefabSourceRef, u64, PrefabSourceRef, std::mem::Discriminant<nested::NestedPrefabFailure>)>,
    diagnosed_orphans: HashSet<(PrefabSourceRef, u64)>,
    known_variants: HashMap<PrefabSourceRef, (PrefabSourceRef, PrefabSourceRef)>,
    recovered: HashSet<PrefabSourceRef>,
    warnings: Vec<String>,
}

impl PrefabSourceRegistry {
    pub fn scan(project: &Path) -> Result<Self, PrefabIndexError> {
        Ok(Self { index: PrefabAssetIndex::scan(project)?, ..Self::default() })
    }

    pub(crate) fn project_root(&self) -> Option<&Path> { self.index.project_root() }

    #[cfg(all(feature = "ron-format", not(target_arch = "wasm32")))]
    pub(crate) fn first_request_needs_rescan(&self, hint: &str) -> bool {
        self.entries.is_empty() && self.index.resolve(None, hint).is_err()
    }

    /// Replace the index and reload the known source references after an asset rescan.
    pub fn reload(&mut self, project: &Path) -> Result<(), PrefabIndexError> {
        self.reload_preserving(project, |_, _| false)
    }

    /// Leave selected cached templates intact until their deferred refresh is requested.
    pub fn reload_preserving(&mut self, project: &Path, keep: impl Fn(&PrefabSourceRef, &PrefabSourceState) -> bool) -> Result<(), PrefabIndexError> {
        self.reload_from_index(PrefabAssetIndex::scan(project)?, keep);
        Ok(())
    }

    /// Reuse a completed project scan while preserving the live registry's deferred edits.
    pub fn reload_from_index(&mut self, index: PrefabAssetIndex, keep: impl Fn(&PrefabSourceRef, &PrefabSourceState) -> bool) {
        self.index = index;
        for (source, old) in std::mem::take(&mut self.entries) {
            if keep(&source, &old.state) { self.entries.insert(source, old); }
            else { self.register(&source); }
        }
    }

    pub fn take_warnings(&mut self) -> Vec<String> { std::mem::take(&mut self.warnings) }

    pub fn get(&self, source: &PrefabSourceRef) -> Option<&RegisteredPrefabSource> { self.entries.get(source) }

    /// Stored parent document for identity and UI queries, including an unresolved source.
    pub fn nested_document(&self, source: &PrefabSourceRef) -> Option<&PrefabAsset> {
        self.get(source).and_then(|entry| entry.nested.as_ref()).map(|nested| &nested.authored)
            .or_else(|| self.nested_documents.get(&identity_key(source)))
    }

    pub fn register(&mut self, source: &PrefabSourceRef) -> &RegisteredPrefabSource {
        if !self.entries.contains_key(source) {
            let entry = self.read(source, None);
            let key = identity_key(source);
            if let Some(variant) = &entry.variant {
                if let Some(nested) = &entry.nested { self.nested_documents.insert(key.clone(), nested.authored.clone()); }
                else { self.nested_documents.remove(&key); }
                self.known_variants.insert(key.clone(), (PrefabSourceRef::from(&variant.source), variant.document.base.clone()));
            } else if let Some(issue) = &entry.variant_issue {
                self.known_variants.insert(key.clone(), (issue.variant.clone(), issue.base.clone()));
            }
            if let Some(issue) = &entry.nested_issue {
                let key = (identity_key(&issue.parent), issue.position, identity_key(&issue.child), std::mem::discriminant(&issue.failure));
                if self.diagnosed_nested.insert(key) {
                    tracing::warn!(%issue, "Nested Prefab unavailable");
                    self.warnings.push(issue.to_string());
                }
            } else if let Some(issue) = &entry.variant_issue {
                if self.diagnosed_variants.insert((identity_key(&issue.variant), issue.failure.clone())) {
                    tracing::warn!(%issue, "Prefab variant unavailable");
                    self.warnings.push(issue.to_string());
                }
            } else if let Some(variant) = &entry.variant {
                let identity = identity_key(&PrefabSourceRef::from(&variant.source));
                for id in variant.orphan_keys.keys().copied() {
                    if self.diagnosed_orphans.insert((identity.clone(), id)) {
                        let warning = format!("Prefab variant {}: orphan member patch {id}", variant.source.relative);
                        tracing::warn!(%warning);
                        self.warnings.push(warning);
                    }
                }
            } else if entry.template.is_none() && self.diagnosed.insert((source.clone(), entry.state.clone())) {
                tracing::warn!(guid = ?source.guid, path = %source.path, state = ?entry.state, "Prefab source unavailable");
                self.warnings.push(format!("Prefab source unavailable: {} ({:?})", source.path, entry.state));
            }
            self.entries.insert(source.clone(), entry);
        }
        &self.entries[source]
    }

    pub fn register_document(&mut self, scene: &SceneAsset) {
        for link in scene.entities.iter().filter_map(|record| record.prefab_link.as_ref()) { self.register(&link.source); }
    }

    /// Refresh runtime state in place, leaving materialized values and authored links intact.
    pub fn refresh_live_nodes(&mut self, world: &mut World) {
        for mut node in world.query::<&mut PrefabInstanceNode>().iter_mut(world) {
            let state = &self.register(&node.source).state;
            if node.source_state != *state { node.source_state.clone_from(state); }
        }
    }

    /// Apply current GUID and path hints to the document being explicitly saved.
    pub fn refresh_document_links(&self, scene: &mut SceneAsset) {
        for link in scene.entities.iter_mut().filter_map(|record| record.prefab_link.as_mut()) {
            if let Some(mut resolved) = self.get(&link.source).and_then(|entry| entry.state.resolved_source()) {
                // When the sidecar is missing, keep any known GUID for a later rename or recovery.
                resolved.guid = resolved.guid.or(link.source.guid);
                link.source = resolved;
            }
        }
    }

    pub fn remember(&mut self, source: PrefabSourceRef, state: PrefabSourceState, template: PrefabAsset) {
        self.entries.insert(source, RegisteredPrefabSource { state, template: Some(template), variant: None, variant_issue: None, nested: None, nested_issue: None });
    }

    pub(crate) fn remember_entry(&mut self, source: PrefabSourceRef, entry: RegisteredPrefabSource) {
        if let Some(nested) = &entry.nested {
            self.nested_documents.insert(identity_key(&source), nested.authored.clone());
        }
        self.entries.insert(source, entry);
    }

    #[cfg(feature = "ron-format")]
    pub(crate) fn read(&mut self, requested: &PrefabSourceRef, replacement: nested::Replacement<'_>) -> RegisteredPrefabSource {
        let key = identity_key(requested);
        let known = self.known_variants.get(&key).cloned();
        let known_nested = self.nested_documents.get(&key);
        let unavailable_source = |state| match &known {
            Some((variant, base)) => failed_variant(variant.clone(), base.clone(), PrefabVariantSourceFailure::Direct(state)),
            None => if let Some(template) = known_nested {
                let (position, child) = nested::first_position(template);
                let failure = match state {
                    PrefabSourceState::MissingAsset => nested::NestedPrefabFailure::Missing,
                    PrefabSourceState::UnsupportedVersion { found_version, .. } => nested::NestedPrefabFailure::UnsupportedVersion(found_version),
                    PrefabSourceState::InvalidAsset { ref reason } => nested::index_failure(PrefabIndexError::Invalid(reason.clone())),
                    _ => unreachable!("unavailable Prefab state"),
                };
                unavailable_nested(NestedPrefabIssue { parent: requested.clone(), position, child, failure })
            } else { unavailable(state) },
        };
        let matched = match self.index.resolve(requested.guid, &requested.path) {
            Ok(matched) => matched,
            Err(error) => {
                let state = index_state(error);
                if known.is_none() && let Some(base) = self.index.indexed_payload_at_hint(&requested.path)
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .and_then(|text| corrupt_variant_base(text.trim_start_matches('\u{feff}'))) {
                    return failed_variant(requested.clone(), base, PrefabVariantSourceFailure::Direct(state));
                }
                return unavailable_source(state);
            }
        };
        if let Some((variant, _)) = &known && variant.guid.is_some() && matched.source.guid != variant.guid {
            let state = self.index.resolve_strict(variant.guid, &requested.path).err().map(index_state).unwrap_or(PrefabSourceState::MissingAsset);
            return unavailable_source(state);
        }
        if known_nested.is_some() && let Err(error) = self.index.resolve_strict(requested.guid, &requested.path) {
            return unavailable_source(index_state(error));
        }
        let text = match std::fs::read_to_string(&matched.source.path) {
            Ok(text) => text,
            Err(error) => return unavailable_source(io_state(error)),
        };
        let text = text.trim_start_matches('\u{feff}');
        // Read the header independently so a valid future payload is distinguishable from a bad source.
        let header = match ron::from_str::<Header>(text) {
            Ok(header) => header,
            Err(error) => {
                let state = invalid_state(error);
                if let Some(base) = corrupt_variant_base(text) {
                    let variant = if matched.recovered_by_path { requested.clone() } else { PrefabSourceRef::from(matched.source) };
                    return failed_variant(variant, base, PrefabVariantSourceFailure::Direct(state));
                }
                return unavailable_source(state);
            }
        };
        if let Some(base) = header.base { return read_variant(&self.index, requested, matched.source, header.schema_version, &base, replacement); }
        if header.schema_version != SCENE_SCHEMA_VERSION {
            return unavailable_source(version_state(header.schema_version));
        }
        let template = match read_base(text) {
            Ok(template) => template,
            Err(error) => return unavailable_source(invalid_state(error)),
        };
        self.known_variants.remove(&key);
        if matched.recovered_by_path && self.recovered.insert(requested.clone()) {
            tracing::warn!(guid = ?requested.guid, path = %matched.source.relative, "Prefab source recovered by path");
        }
        let state = resolved_state(&PrefabSourceRef::from(matched.source), header.schema_version);
        if nested::has_links(&template) {
            let parent = PrefabSourceRef::from(matched.source);
            self.nested_documents.insert(key.clone(), template.clone());
            if let Err(error) = self.index.resolve_strict(requested.guid, &requested.path) {
                let (position, child) = nested::first_position(&template);
                return unavailable_nested(NestedPrefabIssue { parent: requested.clone(), position, child, failure: nested::index_failure(error) });
            }
            if parent.guid.is_none() {
                let (position, child) = nested::first_position(&template);
                let failure = nested::NestedPrefabFailure::Mapping("nested parent requires a GUID".into());
                return unavailable_nested(NestedPrefabIssue { parent, position, child, failure });
            }
            return match nested::materialize(&self.index, &parent, template, replacement) {
                Ok((nested, template)) => RegisteredPrefabSource { state, template: Some(template), variant: None, variant_issue: None, nested: Some(nested), nested_issue: None },
                Err(issue) => unavailable_nested(issue),
            };
        }
        self.nested_documents.remove(&key);
        RegisteredPrefabSource { state, template: Some(template), variant: None, variant_issue: None, nested: None, nested_issue: None }
    }

    #[cfg(not(feature = "ron-format"))]
    fn read(&mut self, _requested: &PrefabSourceRef, _replacement: nested::Replacement<'_>) -> RegisteredPrefabSource {
        unavailable(invalid_state("RON format disabled in this build"))
    }
}

#[cfg(feature = "ron-format")]
fn read_base(text: &str) -> Result<PrefabAsset, SceneFormatError> { ron::from_str(text).map_err(SceneFormatError::from).and_then(upgrade_prefab) }

fn identity_key(source: &PrefabSourceRef) -> PrefabSourceRef {
    if source.guid.is_some() { PrefabSourceRef { guid: source.guid, path: String::new() } } else { source.clone() }
}

#[cfg(feature = "ron-format")]
pub(super) fn unavailable_nested(issue: NestedPrefabIssue) -> RegisteredPrefabSource {
    RegisteredPrefabSource { state: invalid_state(&issue), template: None, variant: None, variant_issue: None, nested: None, nested_issue: Some(issue) }
}

fn unavailable(state: PrefabSourceState) -> RegisteredPrefabSource {
    RegisteredPrefabSource { state, template: None, variant: None, variant_issue: None, nested: None, nested_issue: None }
}

fn invalid_state(error: impl std::fmt::Display) -> PrefabSourceState { PrefabSourceState::InvalidAsset { reason: error.to_string() } }

#[cfg(feature = "ron-format")]
fn index_state(error: PrefabIndexError) -> PrefabSourceState {
    match error { PrefabIndexError::Missing => PrefabSourceState::MissingAsset, PrefabIndexError::Invalid(reason) => invalid_state(reason) }
}

#[cfg(feature = "ron-format")]
fn io_state(error: std::io::Error) -> PrefabSourceState {
    if error.kind() == ErrorKind::NotFound { PrefabSourceState::MissingAsset } else { invalid_state(error) }
}

#[cfg(feature = "ron-format")]
fn version_state(found_version: u32) -> PrefabSourceState {
    PrefabSourceState::UnsupportedVersion { found_version, max_supported: SCENE_SCHEMA_VERSION }
}
