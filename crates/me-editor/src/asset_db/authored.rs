//! Create paired assets without ever taking over an existing file or orphaned sidecar.
use super::*;

pub(super) fn format(path: &Path) -> Option<(&'static str, ImporterKind)> {
    if let Some(suffix) = material_inspector::suffix(path) { return Some((suffix, ImporterKind::Material)); }
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    [(".timeline.ron", ImporterKind::Raw), (".controller.ron", ImporterKind::AnimatorController)].into_iter().find(|(ext, _)| name.ends_with(ext))
}

pub(super) fn stem(name: &str, fallback: &str) -> String {
    let clean: String = name.chars().take(80).map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let stem = clean.trim_matches([' ', '.']);
    let device = stem.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    if stem.is_empty() { return fallback.into(); }
    if matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL") || ["COM", "LPT"].iter().any(|p| device.strip_prefix(p).is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"))) {
        return format!("_{stem}");
    }
    stem.into()
}

impl EditorState {
    pub(super) fn save_authored(&self, folder: &str, name: &str, fallback: &str, suffix: &str, data: &impl serde::Serialize) -> Result<PathBuf, String> {
        let (_, importer) = format(Path::new(suffix)).ok_or("Unknown asset format")?;
        let content = ron::ser::to_string_pretty(data, ron::ser::PrettyConfig::default()).map_err(|err| err.to_string())?;
        let dir = self.assets_root.join(folder);
        std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
        let root = self.assets_root.canonicalize().map_err(|err| err.to_string())?;
        let canon = dir.canonicalize().map_err(|err| err.to_string())?;
        let actual = canon.file_name().and_then(|n| n.to_str()).filter(|n| {
            canon.parent() == Some(root.as_path()) && if cfg!(windows) { n.eq_ignore_ascii_case(folder) } else { *n == folder }
        }).ok_or_else(|| format!("Invalid {folder} directory"))?;
        let dir = self.assets_root.join(actual);
        let name = if name.to_ascii_lowercase().ends_with(suffix) { &name[..name.len() - suffix.len()] } else { name };
        let stem = stem(name, fallback);
        for index in 1.. {
            let file = if index == 1 { format!("{stem}{suffix}") } else { format!("{stem} {index}{suffix}") };
            let out = dir.join(file);
            if out.exists() || AssetMeta::sidecar_path(&out).exists() { continue; }
            AssetMeta::create_asset(&out, &self.rel_path(&out), importer, content.as_bytes()).map_err(|err| err.to_string())?;
            return Ok(out);
        }
        unreachable!()
    }
}
