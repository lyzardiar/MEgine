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

impl ScriptAssetIndex {
    pub fn scan(project_root: &Path) -> Result<Self, AssetError> {
        let root = project_root.canonicalize()?;
        let mut paths = BTreeMap::<_, Vec<_>>::new();
        for (relative, path) in Self::source_files(&root)? {
            if !regular_file(&AssetMeta::sidecar_path(&path)) { continue; }
            match AssetMeta::read(&path, &relative, ImporterKind::Script) {
                Ok(meta) if !meta.guid.is_zero() => paths.entry(meta.guid).or_default().push(relative),
                Ok(_) => {}
                Err(error) => tracing::debug!(%relative, %error, "Invalid script sidecar"),
            }
        }
        Ok(Self { root, paths })
    }

    /// Runnable sources in the project asset mount, including path-only dependencies.
    pub fn source_files(project_root: &Path) -> Result<Vec<(String, PathBuf)>, AssetError> {
        let (_, mut files) = project_asset_files(project_root)?;
        files.retain(|(_, path)| is_script_asset(path));
        Ok(files)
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
