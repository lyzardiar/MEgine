//! Read-only source templates and diagnostics keyed by the original scene reference.

use super::{PrefabInstanceNode, PrefabSourceRef, PrefabSourceState, resolved_state, upgrade_prefab};
use crate::format::{PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError};
use bevy_ecs::prelude::*;
use me_asset::{PrefabAssetIndex, PrefabIndexError};
use serde::Deserialize;
use std::{collections::{HashMap, HashSet}, io::ErrorKind, path::Path};

#[derive(Clone, Debug)]
pub struct RegisteredPrefabSource {
    pub state: PrefabSourceState,
    pub template: Option<PrefabAsset>,
}

#[derive(Clone, Resource, Default)]
pub struct PrefabSourceRegistry {
    index: PrefabAssetIndex,
    entries: HashMap<PrefabSourceRef, RegisteredPrefabSource>,
    diagnosed: HashSet<(PrefabSourceRef, PrefabSourceState)>,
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
            if entry.template.is_none() && self.diagnosed.insert((source.clone(), entry.state.clone())) {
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
        self.entries.insert(source, RegisteredPrefabSource { state, template: Some(template) });
    }

    fn read(&mut self, requested: &PrefabSourceRef) -> RegisteredPrefabSource {
        let matched = match self.index.resolve(requested.guid, &requested.path) {
            Ok(matched) => matched,
            Err(PrefabIndexError::Missing) => return unavailable(PrefabSourceState::MissingAsset),
            Err(PrefabIndexError::Invalid(reason)) => return unavailable(PrefabSourceState::InvalidAsset { reason }),
        };
        let text = match std::fs::read_to_string(&matched.source.path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return unavailable(PrefabSourceState::MissingAsset),
            Err(error) => return invalid(error),
        };
        let text = text.trim_start_matches('\u{feff}');
        // Read the header independently so a valid future payload is distinguishable from a bad source.
        #[derive(Deserialize)]
        struct Header { schema_version: u32 }
        let header = match ron::from_str::<Header>(text) {
            Ok(header) => header,
            Err(error) => return invalid(error),
        };
        if header.schema_version > SCENE_SCHEMA_VERSION {
            return unavailable(PrefabSourceState::UnsupportedVersion { found_version: header.schema_version, max_supported: SCENE_SCHEMA_VERSION });
        }
        let template = match ron::from_str::<PrefabAsset>(text).map_err(SceneFormatError::from).and_then(upgrade_prefab) {
            Ok(template) => template,
            Err(error) => return invalid(error),
        };
        if matched.recovered_by_path && self.recovered.insert(requested.clone()) {
            tracing::warn!(guid = ?requested.guid, path = %matched.source.relative, "Prefab source recovered by path");
        }
        let state = resolved_state(&PrefabSourceRef::from(matched.source), header.schema_version);
        RegisteredPrefabSource { state, template: Some(template) }
    }
}

fn unavailable(state: PrefabSourceState) -> RegisteredPrefabSource { RegisteredPrefabSource { state, template: None } }

fn invalid(error: impl std::fmt::Display) -> RegisteredPrefabSource {
    unavailable(PrefabSourceState::InvalidAsset { reason: error.to_string() })
}
