use super::{BuildError, regular_source};
use crate::web_manifest::ScenePlan;
use me_asset::{AssetMeta, PrefabAssetIndex, PrefabAssetLocation, PrefabIndexError};
use me_scene::{PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, SceneAsset};
use std::{collections::{BTreeMap, BTreeSet, VecDeque}, fs, path::{Path, PathBuf}};

#[derive(Default)]
pub(super) struct Prefabs(BTreeMap<PathBuf, PackedPrefab>);

struct PackedPrefab {
    records: SceneAsset,
    sidecar: Vec<u8>,
}

#[derive(Default)]
struct Reachable {
    sources: Option<(PrefabAssetIndex, PrefabSourceRegistry)>,
    seen: BTreeSet<PathBuf>,
    pending: VecDeque<PrefabAssetLocation>,
}

impl Prefabs {
    pub(super) fn collect(root: &Path, scenes: &mut ScenePlan) -> Result<Self, BuildError> {
        let mut reachable = Reachable::default();
        scenes.rewrite_android_records(|path, scene| reachable.bind(root, path, scene))?;
        let mut prefabs = BTreeMap::new();
        let mut material_index = None;
        while let Some(source) = reachable.pending.pop_front() {
            let path = PathBuf::from(&source.relative);
            let (index, registry) = reachable.sources.as_mut().expect("queued Prefabs have a source index");
            let error = |detail: &dyn std::fmt::Display| preflight_error(&path, detail);
            for relative in [&path, &AssetMeta::sidecar_path(&path)] {
                regular_source(root, relative).map_err(|detail| error(&detail))?
                    .ok_or_else(|| error(&format!("missing {}", relative.display())))?;
            }
            let sidecar = source.read_revision().map_err(|detail| error(&detail))?.1;
            let entry = registry.register(&PrefabSourceRef::from(&source));
            if let Some(issue) = &entry.variant_issue { return Err(error(issue)); }
            if let Some(issue) = &entry.nested_issue { return Err(error(issue)); }
            entry.check_dependencies(index).map_err(|detail| error(&detail))?;
            let prefab = entry.template.clone().ok_or_else(|| error(&format!("{:?}", entry.state)))?;
            let mut records = SceneAsset { schema_version: prefab.schema_version, name: prefab.name, entities: prefab.entities,
                physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None };
            for record in &mut records.entities {
                record.prefab_link = None;
                record.prefab_audio_tracked = false;
            }
            reachable.bind(root, &path, &mut records)?;
            scenes.materials.bind_scene(root, &path, &mut records, &mut material_index)
                .map_err(|error| BuildError::scene(error.code.as_str(), error.message))?;
            prefabs.insert(path, PackedPrefab { records, sidecar });
        }
        Ok(Self(prefabs))
    }

    pub(super) fn records(&self) -> impl Iterator<Item = (&Path, &SceneAsset)> {
        self.0.iter().map(|(path, prefab)| (path.as_path(), &prefab.records))
    }

    pub(super) fn stage(self, payload: &Path) -> Result<(), BuildError> {
        for (relative, prefab) in self.0 {
            let target = payload.join(relative);
            fs::create_dir_all(target.parent().expect("Prefab has a parent")).map_err(BuildError::io)?;
            let SceneAsset { schema_version, name, entities, .. } = prefab.records;
            me_project::atomic_ron(&target, &PrefabAsset { schema_version, name, entities }, false).map_err(BuildError::io)?;
            fs::write(AssetMeta::sidecar_path(&target), prefab.sidecar).map_err(BuildError::io)?;
        }
        Ok(())
    }
}

impl Reachable {
    fn bind(&mut self, root: &Path, owner: &Path, scene: &mut SceneAsset) -> Result<bool, BuildError> {
        let mut changed = false;
        for record in &mut scene.entities {
            for slot in &mut record.scripts {
                for field in &mut slot.fields {
                    for (guid, path) in field.value.asset_refs_mut() {
                        let prefab_hint = path.to_ascii_lowercase().ends_with(".prefab.ron");
                        if !prefab_hint && !(path.is_empty() && guid.is_some()) { continue; }
                        let error = |detail: &dyn std::fmt::Display| preflight_error(owner,
                            format_args!("entity {} script[{}].{} ({guid:?}, {path:?}): {detail}", record.stable_id, slot.slot_id, field.name));
                        if path.chars().any(char::is_control) { return Err(error(&"invalid project Prefab path")); }
                        if self.sources.is_none() {
                            let index = PrefabAssetIndex::scan(root).map_err(|detail| error(&detail))?;
                            let mut registry = PrefabSourceRegistry::default();
                            registry.reload_from_index(index.clone(), |_, _| false);
                            self.sources = Some((index, registry));
                        }
                        let (index, _) = self.sources.as_ref().expect("Prefab source index initialized");
                        let source = match index.resolve_strict(*guid, path) {
                            Ok(source) => source,
                            Err(PrefabIndexError::Missing) if !prefab_hint => continue,
                            Err(detail) => return Err(error(&detail)),
                        };
                        if source.relative.chars().any(char::is_control) { return Err(error(&"invalid resolved Prefab path")); }
                        if index.indexed_payload_at_hint(path).is_some_and(|hint| hint != index.project_root().expect("Prefab index root").join(&source.relative)) {
                            return Err(error(&format!("GUID resolves to {} while the path identifies a different Prefab", source.relative)));
                        }
                        changed |= *guid != source.guid || *path != source.relative;
                        *guid = source.guid;
                        path.clone_from(&source.relative);
                        if self.seen.insert(PathBuf::from(&source.relative)) { self.pending.push_back(source.clone()); }
                    }
                }
            }
        }
        Ok(changed)
    }
}

fn preflight_error(path: &Path, error: impl std::fmt::Display) -> BuildError {
    BuildError::scene("RuntimePrefabPreflightFailed", format!("{}: {error}", path.display()))
}
