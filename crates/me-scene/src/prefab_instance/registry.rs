//! Read-only source templates and diagnostics keyed by the original scene reference.

use super::{PrefabInstanceNode, PrefabSourceRef, PrefabSourceState, resolved_state, upgrade_prefab};
use crate::format::{PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError};
use bevy_ecs::prelude::*;
use me_asset::{PrefabAssetIndex, PrefabIndexError};
use std::{collections::{HashMap, HashSet}, io::ErrorKind, path::Path};

#[path = "variant_source.rs"]
mod variant_source;
pub use variant_source::{PrefabVariantSourceFailure, PrefabVariantSourceIssue, RegisteredPrefabVariant};
use variant_source::{Header, corrupt_variant_base, failed_variant, read_variant};

#[derive(Clone, Debug)]
pub struct RegisteredPrefabSource {
    pub state: PrefabSourceState,
    pub template: Option<PrefabAsset>,
    pub variant: Option<RegisteredPrefabVariant>,
    pub variant_issue: Option<PrefabVariantSourceIssue>,
}

#[derive(Clone, Resource, Default)]
pub struct PrefabSourceRegistry {
    index: PrefabAssetIndex,
    entries: HashMap<PrefabSourceRef, RegisteredPrefabSource>,
    diagnosed: HashSet<(PrefabSourceRef, PrefabSourceState)>,
    diagnosed_variants: HashSet<(PrefabSourceRef, PrefabVariantSourceFailure)>,
    diagnosed_orphans: HashSet<(PrefabSourceRef, u64)>,
    known_variants: HashMap<PrefabSourceRef, (PrefabSourceRef, PrefabSourceRef)>,
    recovered: HashSet<PrefabSourceRef>,
    warnings: Vec<String>,
}

impl PrefabSourceRegistry {
    pub fn scan(project: &Path) -> Result<Self, PrefabIndexError> {
        Ok(Self { index: PrefabAssetIndex::scan(project)?, ..Self::default() })
    }

    /// Replace the index and reload the known source references after an asset rescan.
    pub fn reload(&mut self, project: &Path) -> Result<(), PrefabIndexError> {
        self.reload_preserving(project, |_, _| false)
    }

    /// Leave selected cached templates intact until their deferred refresh is requested.
    pub fn reload_preserving(&mut self, project: &Path, keep: impl Fn(&PrefabSourceRef, &PrefabSourceState) -> bool) -> Result<(), PrefabIndexError> {
        self.index = PrefabAssetIndex::scan(project)?;
        for (source, old) in std::mem::take(&mut self.entries) {
            if keep(&source, &old.state) { self.entries.insert(source, old); }
            else { self.register(&source); }
        }
        Ok(())
    }

    pub fn take_warnings(&mut self) -> Vec<String> { std::mem::take(&mut self.warnings) }

    pub fn get(&self, source: &PrefabSourceRef) -> Option<&RegisteredPrefabSource> { self.entries.get(source) }

    pub fn register(&mut self, source: &PrefabSourceRef) -> &RegisteredPrefabSource {
        if !self.entries.contains_key(source) {
            let entry = self.read(source);
            let key = identity_key(source);
            if let Some(issue) = &entry.variant_issue {
                self.known_variants.insert(key, (issue.variant.clone(), issue.base.clone()));
                if self.diagnosed_variants.insert((identity_key(&issue.variant), issue.failure.clone())) {
                    tracing::warn!(%issue, "Prefab variant unavailable");
                    self.warnings.push(issue.to_string());
                }
            } else if let Some(variant) = &entry.variant {
                let source = PrefabSourceRef::from(&variant.source);
                let identity = identity_key(&source);
                self.known_variants.insert(key, (source, variant.document.base.clone()));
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

    pub(crate) fn remember(&mut self, source: PrefabSourceRef, state: PrefabSourceState, template: PrefabAsset) {
        self.entries.insert(source, RegisteredPrefabSource { state, template: Some(template), variant: None, variant_issue: None });
    }

    fn read(&mut self, requested: &PrefabSourceRef) -> RegisteredPrefabSource {
        let key = identity_key(requested);
        let known = self.known_variants.get(&key).cloned();
        let unavailable_source = |state| match &known {
            Some((variant, base)) => failed_variant(variant.clone(), base.clone(), PrefabVariantSourceFailure::Direct(state)),
            None => unavailable(state),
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
        if let Some(base) = header.base { return read_variant(&self.index, requested, matched.source, header.schema_version, &base); }
        if header.schema_version > SCENE_SCHEMA_VERSION {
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
        RegisteredPrefabSource { state, template: Some(template), variant: None, variant_issue: None }
    }
}

fn read_base(text: &str) -> Result<PrefabAsset, SceneFormatError> { ron::from_str(text).map_err(SceneFormatError::from).and_then(upgrade_prefab) }

fn identity_key(source: &PrefabSourceRef) -> PrefabSourceRef {
    if source.guid.is_some() { PrefabSourceRef { guid: source.guid, path: String::new() } } else { source.clone() }
}

fn unavailable(state: PrefabSourceState) -> RegisteredPrefabSource {
    RegisteredPrefabSource { state, template: None, variant: None, variant_issue: None }
}

fn invalid_state(error: impl std::fmt::Display) -> PrefabSourceState { PrefabSourceState::InvalidAsset { reason: error.to_string() } }

fn index_state(error: PrefabIndexError) -> PrefabSourceState {
    match error { PrefabIndexError::Missing => PrefabSourceState::MissingAsset, PrefabIndexError::Invalid(reason) => invalid_state(reason) }
}

fn io_state(error: std::io::Error) -> PrefabSourceState {
    if error.kind() == ErrorKind::NotFound { PrefabSourceState::MissingAsset } else { invalid_state(error) }
}

fn version_state(found_version: u32) -> PrefabSourceState {
    PrefabSourceState::UnsupportedVersion { found_version, max_supported: SCENE_SCHEMA_VERSION }
}
