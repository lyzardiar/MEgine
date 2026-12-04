//! Validate, cook, and publish the native localization catalog.

use crate::{font_pack::regular_source, package_output::hash_payload_file};
use me_asset::{AssetMeta, CookCache, string_table::StringTableIndex};
use me_project::localization_settings::{PROJECT_LOCALIZATION_REL_PATH, ProjectLocalizationSettings};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default)]
pub(crate) struct LocalizationPack {
    tables: Vec<(String, PathBuf, Vec<u8>)>,
    settings: Option<Vec<u8>>,
}

impl LocalizationPack {
    pub(crate) fn cook(project: &Path, cache: &CookCache) -> Result<Self, String> {
        let settings = regular_source(project, Path::new(PROJECT_LOCALIZATION_REL_PATH))?.map(|path| {
            let bytes = fs::read(path).map_err(|error| error.to_string())?;
            let text = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
            ProjectLocalizationSettings::from_ron(text).map_err(|error| format!("{PROJECT_LOCALIZATION_REL_PATH}: {error}"))?;
            Ok::<_, String>(bytes)
        }).transpose()?;
        let mut tables = Vec::new();
        let mut guids = BTreeSet::new();
        for (relative, path) in StringTableIndex::paths(project).map_err(|error| error.to_string())? {
            let fail = |error: me_asset::AssetError| format!("{relative}: {error}");
            let meta_relative = format!("{relative}.meta");
            let sidecar = regular_source(project, Path::new(&meta_relative))?.ok_or_else(|| format!("Missing {meta_relative}"))?;
            let table = StringTableIndex::read(&relative, &path).map_err(fail)?;
            if !guids.insert(table.guid) { return Err(format!("{relative}: duplicate string table GUID {}", table.guid)); }
            let cooked = table.table.cook_into(cache).map_err(fail)?;
            tables.push((relative, cooked, fs::read(sidecar).map_err(|error| format!("{meta_relative}: {error}"))?));
        }
        Ok(Self { tables, settings })
    }

    pub(crate) fn stage(&self, output: &Path) -> Result<BTreeMap<String, String>, String> {
        let mut files = BTreeMap::new();
        for (relative, cooked, sidecar) in &self.tables {
            let path = output.join(relative);
            fs::create_dir_all(path.parent().expect("inside output directory")).map_err(|error| error.to_string())?;
            fs::copy(cooked, &path).map_err(|error| format!("{relative}: {error}"))?;
            files.insert(relative.clone(), hash_payload_file(&path)?);
            let meta = AssetMeta::sidecar_path(&path);
            fs::write(&meta, sidecar).map_err(|error| format!("{}: {error}", meta.display()))?;
            files.insert(format!("{relative}.meta"), hash_payload_file(&meta)?);
        }
        if let Some(settings) = &self.settings {
            let path = output.join(PROJECT_LOCALIZATION_REL_PATH);
            fs::create_dir_all(path.parent().expect("inside output directory")).map_err(|error| error.to_string())?;
            fs::write(&path, settings).map_err(|error| format!("{PROJECT_LOCALIZATION_REL_PATH}: {error}"))?;
            files.insert(PROJECT_LOCALIZATION_REL_PATH.into(), hash_payload_file(&path)?);
        }
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::{ImporterKind, string_table::StringTableAsset};

    #[test]
    fn cooked_table_keeps_asset_identity_and_excludes_preferences() {
        let temporary = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = temporary.path();
        let output = root.join("published");
        let cache = CookCache::new(root.join("Library/Cache"), 1024 * 1024).unwrap();
        let relative = "assets/tables/Fixture.loctable.ron";
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let table = StringTableAsset::new("Fixture".into());
        table.save(&path).unwrap();
        let meta = AssetMeta::for_path(relative, ImporterKind::StringTable);
        let guid = meta.guid;
        let sidecar = AssetMeta::sidecar_path(&path);
        fs::write(sidecar, ron::to_string(&meta).unwrap()).unwrap();
        let mut settings = ProjectLocalizationSettings::default();
        settings.tables.push(me_project::localization_settings::StringTableRef { guid: Some(guid), path: relative.into() });
        settings.save(root).unwrap();
        me_project::localization_settings::save_user_locale(root, "fr-FR").unwrap();

        let payload = LocalizationPack::cook(root, &cache).unwrap().stage(&output).unwrap();
        assert_eq!(payload.len(), 3);
        assert_eq!(ProjectLocalizationSettings::load(&output).unwrap(), settings);
        assert!(!output.join(me_project::localization_settings::USER_LOCALE_REL_PATH).exists());
        let bytes = fs::read(output.join(relative)).unwrap();
        assert!(bytes.starts_with(b"MECOOK02"));
        let index = StringTableIndex::scan(&output).unwrap();
        assert_eq!(index.resolve(&settings.tables[0]).unwrap().table, table);
        fs::write(&path, "bad table").unwrap();
        assert!(LocalizationPack::cook(root, &cache).unwrap_err().contains(relative));
    }
}
