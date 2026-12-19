//! A fresh read-only source, independent of the preview session, Creator installation
//! and selected native project. Only the documents being converted are expanded.
use super::super::{AssetIndex, COCOS, Issue, Scene, Source, design_resolution, instances};
use crate::external_projects::Adapter;
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize},
};

pub(super) struct Catalog {
    pub source: Source,
    pub assets: AssetIndex,
    pub issues: Vec<Issue>,
    pub design: Option<[f32; 2]>,
}

fn describe(issue: Issue) -> String {
    format!(
        "{} in {}: {}",
        issue.code,
        issue.path,
        issue
            .message
            .as_deref()
            .unwrap_or("check the serialized object and its references")
    )
}

impl Catalog {
    pub(super) fn open(root: &Path, builtin_assets: Option<&Path>) -> Result<Self, String> {
        let mut source = Source::new(root, Arc::new(AtomicBool::new(false)))
            .map_err(|error| describe(error.issue("project root")))?;
        source.set_markers(COCOS.declaration().markers);
        source
            .configure_creator(None)
            .map_err(|e| describe(e.issue("assets/")))?;
        if let Some(dir) = builtin_assets {
            source
                .mount_builtins(dir)
                .map_err(|e| describe(e.issue("builtin/assets/")))?;
        }
        source
            .capture_snapshot(&|path| COCOS.retain_file(path), &AtomicUsize::default())
            .map_err(|e| describe(e.issue("source index")))?;
        let probe = COCOS.probe(&source);
        if probe.status != "MATCHED" {
            return Err(format!(
                "Expected a Creator {} source project, got {}",
                super::super::VERSION,
                probe.status
            ));
        }
        let mut issues = source.issues().to_vec();
        let assets = AssetIndex::build(&source, &mut issues).map_err(describe)?;
        let design = design_resolution(&source, &mut issues);
        Ok(Self {
            source,
            assets,
            issues,
            design,
        })
    }

    pub(super) fn read(&self, path: &str) -> Result<Scene, String> {
        let asset = self
            .assets
            .entries()
            .iter()
            .find(|entry| matches!(entry.kind.as_str(), "prefab" | "scene") && entry.path == path)
            .ok_or_else(|| format!("No indexed scene or Prefab at {path}"))?;
        let raw = Scene::read(&self.source, &self.assets, asset, self.design).map_err(describe)?;
        let scene = match instances::expand(&raw, &self.source, &self.assets).map_err(describe)? {
            Some(mut expanded) => {
                // Keep original component and instance identities for the migration map.
                expanded.serialized = Some(Box::new(raw));
                expanded
            }
            None => raw,
        };
        if let Some(issue) = scene.issues.iter().find(|issue| {
            matches!(
                issue.code,
                "INVALID_HIERARCHY_EDGE"
                    | "INVALID_TRANSFORM"
                    | "SOURCE_CHANGED"
                    | "CANCELLED"
                    | "LIMIT_EXCEEDED"
            )
        }) {
            return Err(describe(issue.clone()));
        }
        self.source
            .ensure_current()
            .map_err(|e| describe(e.issue(path)))?;
        Ok(scene)
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        self.source
            .validate_snapshot(&AtomicUsize::default())
            .map_err(|e| describe(e.issue("source changed before publication")))
    }
}
