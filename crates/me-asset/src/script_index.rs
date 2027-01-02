//! Read-only identity lookup for project script assets and their sidecars.

use crate::sprite_index::{project_asset_files, regular_file};
use crate::{AssetError, AssetMeta, ImporterKind};
use me_base::AssetGuid;
use std::{collections::BTreeMap, path::{Path, PathBuf}};

/// A runnable JS or TS asset. Declaration files belong to the editor SDK only.
pub fn is_script_asset(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| !name.to_ascii_lowercase().ends_with(".d.ts"))
        && path.extension().is_some_and(|ext| ["js", "mjs", "ts"].iter().any(|candidate| ext.eq_ignore_ascii_case(candidate)))
}

pub struct ScriptAssetIndex {
    root: PathBuf,
    paths: BTreeMap<AssetGuid, Vec<String>>,
}

/// Immutable for a Play session. Project changes take effect on the next launch.
#[derive(Default)]
pub struct ScriptExecutionOrder {
    by_guid: BTreeMap<AssetGuid, i32>,
    by_path: BTreeMap<String, i32>,
}

impl ScriptExecutionOrder {
    #[cfg(feature = "ron-format")]
    pub fn load(root: &Path) -> Result<Self, AssetError> {
        let settings = me_project::script_order::ProjectScriptOrder::load(root).map_err(|e| AssetError::InvalidMeta(e.to_string()))?;
        Self::resolve(root, &settings)
    }

    pub fn resolve(root: &Path, settings: &me_project::script_order::ProjectScriptOrder) -> Result<Self, AssetError> {
        settings.validate().map_err(|e| AssetError::InvalidMeta(e.to_string()))?;
        let mut order = Self::default();
        if settings.entries.is_empty() { return Ok(order); }
        let index = ScriptAssetIndex::scan(root)?;
        for entry in &settings.entries {
            let path = index.path_of(entry.guid).ok_or_else(|| AssetError::InvalidMeta(format!(
                "{}: Script {} is missing, invalid or duplicated.", me_project::script_order::SCRIPT_ORDER_PATH, entry.guid
            )))?;
            order.by_guid.insert(entry.guid, entry.priority);
            order.by_path.insert(path.to_owned(), entry.priority);
        }
        Ok(order)
    }

    pub fn priority(&self, guid: Option<AssetGuid>, path: &str, slot: i32) -> i32 {
        if slot != 0 || self.by_guid.is_empty() { return slot; }
        let value = match guid {
            Some(guid) => self.by_guid.get(&guid),
            None if path.contains('\\') => self.by_path.get(&path.replace('\\', "/")),
            None => self.by_path.get(path),
        };
        value.copied().unwrap_or(0)
    }
}

impl ScriptAssetIndex {
    pub fn scan(project_root: &Path) -> Result<Self, AssetError> {
        let root = project_root.canonicalize()?;
        Ok(Self::from_files(root.clone(), &Self::source_files(&root)?))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_snapshot(snapshot: &crate::ProjectFileSnapshot) -> Result<Self, AssetError> {
        Ok(Self::from_files(snapshot.root().canonicalize()?, snapshot.files()))
    }

    fn from_files(root: PathBuf, files: &[(String, PathBuf)]) -> Self {
        let mut paths = BTreeMap::<_, Vec<_>>::new();
        for (relative, path) in files {
            if !is_script_asset(path) || !regular_file(&AssetMeta::sidecar_path(path)) { continue; }
            match AssetMeta::read(path, relative, ImporterKind::Script) {
                Ok(meta) if !meta.guid.is_zero() => paths.entry(meta.guid).or_default().push(relative.clone()),
                Ok(_) => {}
                Err(error) => tracing::debug!(%relative, %error, "Invalid script sidecar"),
            }
        }
        Self { root, paths }
    }

    /// Runnable sources in the project asset mount, including path-only dependencies.
    pub fn source_files(project_root: &Path) -> Result<Vec<(String, PathBuf)>, AssetError> {
        let (_, mut files) = project_asset_files(project_root)?;
        files.retain(|(_, path)| is_script_asset(path));
        Ok(files)
    }

    /// Include orphans since a package update can supply their missing source.
    pub fn sidecar_sources(root: &Path, flat: bool) -> Result<Vec<String>, AssetError> {
        let files = crate::sprite_index::files_for_layout(root, flat)?;
        Ok(files.into_iter().filter_map(|(mut relative, path)| {
            if !path.extension()?.eq_ignore_ascii_case("meta") { return None; }
            relative.truncate(relative.len() - ".meta".len());
            is_script_asset(Path::new(&relative)).then_some(relative)
        }).collect())
    }

    /// Only unambiguous runnable assets can be selected for project defaults.
    pub fn unique_scripts(&self) -> impl Iterator<Item = (AssetGuid, &str)> {
        self.paths.keys().filter_map(|&guid| self.path_of(guid).map(|path| (guid, path)))
    }

    /// A unique script GUID resolves to a project-relative path with forward slashes.
    pub fn path_of(&self, guid: AssetGuid) -> Option<&str> {
        let [relative] = self.paths.get(&guid)?.as_slice() else { return None };
        let path = Path::new(relative);
        let source = me_project::contained_file(&self.root, path, "ScriptMissing").ok()?;
        let sidecar = AssetMeta::sidecar_path(path);
        let sidecar = me_project::contained_file(&self.root, &sidecar, "ScriptSidecarMissing").ok()?;
        if !regular_file(&self.root.join(path)) || sidecar != AssetMeta::sidecar_path(&source)
            || !regular_file(&AssetMeta::sidecar_path(&self.root.join(path)))
        {
            return None;
        }
        let meta = AssetMeta::read(&source, relative, ImporterKind::Script).ok()?;
        (meta.guid == guid && meta.importer == ImporterKind::Script).then_some(relative)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_script_order_resolves_moved_scripts_and_rejects_reused_guids() {
        use me_project::script_order::{ProjectScriptOrder, ScriptOrderEntry};
        let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = temp.path();
        let mut settings = ProjectScriptOrder::default();
        // An empty order must not require or index a source directory.
        assert!(ScriptExecutionOrder::resolve(&root.join("missing"), &settings).is_ok());
        std::fs::create_dir(root.join("assets")).unwrap();
        let first = root.join("assets/A.js");
        let second = root.join("assets/B.js");
        std::fs::write(&first, "export default {};").unwrap();
        let guid = AssetMeta::load_or_create(&first, "assets/A.js", ImporterKind::Script).unwrap().guid;
        settings.entries.push(ScriptOrderEntry { guid, priority: -50, stage_priorities: Default::default() });
        std::fs::rename(&first, &second).unwrap();
        std::fs::rename(AssetMeta::sidecar_path(&first), AssetMeta::sidecar_path(&second)).unwrap();
        let order = ScriptExecutionOrder::resolve(root, &settings).unwrap();
        assert_eq!(order.priority(Some(guid), "assets/A.js", 0), -50);
        assert_eq!(order.priority(None, "assets/A.js", 0), 0);
        assert_eq!(order.priority(None, "assets\\B.js", 0), -50);
        assert_eq!(order.priority(Some(AssetGuid::from_hash(b"other")), "assets/B.js", 0), 0);
        assert_eq!(order.priority(Some(guid), "assets/B.js", 31), 31);
        std::fs::copy(&second, &first).unwrap();
        std::fs::copy(AssetMeta::sidecar_path(&second), AssetMeta::sidecar_path(&first)).unwrap();
        assert!(ScriptExecutionOrder::resolve(root, &settings).is_err());
    }

    #[test]
    fn script_asset_index_follows_moved_sidecar_and_ignores_foreign_importers() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_8e75d9f6").join(crate::file::unique_name());
        let assets = root.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let old = assets.join("Old.js");
        let moved = assets.join("Moved.mjs");
        let reserved = assets.join("Reserved.ts");
        let foreign = assets.join("Foreign.js");
        let declaration = assets.join("Types.D.TS");
        std::fs::write(&old, "export default {};").unwrap();
        let original = AssetMeta::load_or_create(&old, "assets/Old.js", ImporterKind::Script).unwrap();
        assert_eq!(ScriptAssetIndex::scan(&root).unwrap().path_of(original.guid), Some("assets/Old.js"));
        std::fs::rename(&old, &moved).unwrap();
        std::fs::rename(AssetMeta::sidecar_path(&old), AssetMeta::sidecar_path(&moved)).unwrap();
        std::fs::write(&reserved, "export default {};").unwrap();
        let reserved_meta = AssetMeta::load_or_create(&reserved, "assets/Reserved.ts", ImporterKind::Script).unwrap();
        std::fs::write(&foreign, "").unwrap();
        let foreign_meta = AssetMeta::load_or_create(&foreign, "assets/Foreign.js", ImporterKind::Raw).unwrap();
        std::fs::write(&declaration, "export type Options = number;").unwrap();
        let declaration_meta = AssetMeta::load_or_create(&declaration, "assets/Types.D.TS", ImporterKind::Script).unwrap();
        let index = ScriptAssetIndex::scan(&root).unwrap();
        assert_eq!(index.path_of(original.guid), Some("assets/Moved.mjs"));
        assert_eq!(index.path_of(reserved_meta.guid), Some("assets/Reserved.ts"));
        assert_eq!(index.path_of(foreign_meta.guid), None);
        assert_eq!(index.path_of(declaration_meta.guid), None);
        assert!(!ScriptAssetIndex::source_files(&root).unwrap().iter().any(|(_, path)| path == &declaration));
        for file in [moved, reserved, foreign, declaration] {
            std::fs::remove_file(AssetMeta::sidecar_path(&file)).unwrap();
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(assets).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
