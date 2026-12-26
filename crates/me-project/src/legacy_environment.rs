use std::path::{Path, PathBuf};

/// Locate the asset directory of a known legacy pack before finding its scene.
pub fn legacy_pack_assets(pack_root: &Path) -> PathBuf {
    let nested = pack_root.join("assets");
    if !pack_root.join("scenes").is_dir() && nested.is_dir() { nested } else { pack_root.to_owned() }
}

/// Resolve the asset directory for a canonical scene path. A project root named
/// "scenes" is itself the pack when the scene is directly inside it.
pub fn legacy_scene_assets(scene: &Path, project_root: Option<&Path>) -> crate::Result<PathBuf> {
    let parent = scene.parent().ok_or_else(|| crate::ProjectError::at("LegacyAssetMissing", scene, "missing scene directory"))?;
    let pack = if Some(parent) != project_root && parent.file_name().is_some_and(|name| name.eq_ignore_ascii_case("scenes")) {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    let candidate = legacy_pack_assets(pack);
    let assets = candidate.canonicalize().map_err(|err| crate::ProjectError::at("LegacyAssetMissing", &candidate, err))?;
    if !assets.starts_with(pack) {
        return Err(crate::ProjectError::at("PathOutsideRoot", &candidate, "legacy asset directory is outside its pack"));
    }
    Ok(assets)
}

/// Resolve a legacy manifest reference relative to a canonical asset pack root.
pub fn legacy_asset_file(root: &Path, raw: &str) -> crate::Result<PathBuf> {
    let path = raw.trim().replace('\\', "/");
    let relative = path.strip_prefix("Assets/").or_else(|| path.strip_prefix("assets/")).unwrap_or(&path);
    crate::contained_file(root, Path::new(relative), "LegacyAssetMissing")
}

/// EnvironmentLight data shared by the legacy scene importers.
#[derive(Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct LegacyEnvironment {
    pub texture: String,
    pub background_enabled: Option<bool>,
    pub background_intensity: Option<f32>,
    pub tone_mapping: Option<bool>,
    pub diffuse_intensity: Option<f32>,
    pub specular_intensity: Option<f32>,
    pub exposure: f32,
    pub ambient_intensity: Option<f32>,
    pub ibl_intensity: Option<f32>,
    pub bloom_intensity: Option<f32>,
    pub bloom_threshold: Option<f32>,
    pub ssao_radius: Option<f32>,
    pub fog_color: Option<[f32; 4]>,
    pub fog_density: Option<f32>,
    pub hdr_tint: Option<[f32; 3]>,
    pub emissive_scale: Option<f32>,
    pub hdr_mode: String,
}

impl LegacyEnvironment {
    pub fn resolve_hdr_path(&self, asset_root: &Path) -> crate::Result<Option<PathBuf>> {
        let path = self.texture.trim();
        if path.is_empty() { return Ok(None); }
        let root = asset_root.canonicalize().map_err(|err| crate::ProjectError::at("LegacyAssetMissing", asset_root, err))?;
        legacy_asset_file(&root, path).map(Some)
    }

    pub fn ambient(&self) -> f32 {
        self.ambient_intensity.unwrap_or_else(|| (self.diffuse_intensity.unwrap_or(0.2) * 0.65).clamp(0.0, 0.45))
    }

    pub fn ibl(&self) -> f32 {
        self.ibl_intensity.unwrap_or_else(|| (self.specular_intensity.unwrap_or(0.7) * 1.1).clamp(0.0, 1.4))
    }

    pub fn tint(&self) -> [f32; 3] {
        self.hdr_tint.unwrap_or_else(|| if self.hdr_mode == "forest_misty" { [0.042, 0.095, 0.165] } else { [1.0; 3] })
    }

    pub fn apply_hdr_tint(&self, rgba: &mut [f32]) {
        let [r, g, b] = self.tint();
        if [r, g, b] == [1.0; 3] { return; }
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[0] *= r;
            pixel[1] *= g;
            pixel[2] *= b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LegacyEnvironment;

    #[test]
    fn legacy_hdr_paths_use_the_asset_pack_root() {
        let temp = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = temp.path();
        std::fs::create_dir(root.join("Textures")).unwrap();
        let hdr = root.join("Textures/studio.hdr");
        std::fs::write(&hdr, b"").unwrap();

        let mut environment = LegacyEnvironment { texture: r" Assets\Textures\studio.hdr ".to_owned(), ..Default::default() };
        assert_eq!(environment.resolve_hdr_path(root).unwrap(), Some(hdr.canonicalize().unwrap()));
        environment.texture = "assets/Textures/missing.hdr".to_owned();
        assert_eq!(environment.resolve_hdr_path(root).unwrap_err().code, "LegacyAssetMissing");
        environment.texture = "Assets/../studio.hdr".to_owned();
        assert_eq!(environment.resolve_hdr_path(root).unwrap_err().code, "InvalidRelativePath");
        environment.texture = "  ".to_owned();
        assert_eq!(environment.resolve_hdr_path(root).unwrap(), None);
    }

    #[test]
    fn derives_gains_from_legacy_intensities_without_a_positive_floor() {
        let defaults: LegacyEnvironment = ron::from_str("()").unwrap();
        assert!((defaults.ambient() - 0.13).abs() < 1e-6);
        assert!((defaults.ibl() - 0.77).abs() < 1e-6);

        let dim = LegacyEnvironment { diffuse_intensity: Some(0.0), specular_intensity: Some(0.01), ..Default::default() };
        assert_eq!(dim.ambient(), 0.0);
        assert!((dim.ibl() - 0.011).abs() < 1e-6);

        let bright = LegacyEnvironment { diffuse_intensity: Some(10.0), specular_intensity: Some(10.0), ..Default::default() };
        assert_eq!((bright.ambient(), bright.ibl()), (0.45, 1.4));
        let explicit = LegacyEnvironment { ambient_intensity: Some(1.45), ibl_intensity: Some(0.0), ..bright };
        assert_eq!((explicit.ambient(), explicit.ibl()), (1.45, 0.0));
    }

    #[test]
    fn applies_explicit_tint_before_legacy_forest_tint_and_preserves_alpha() {
        let misty: LegacyEnvironment = ron::from_str(r#"(hdr_mode: "forest_misty")"#).unwrap();
        assert_eq!(misty.tint(), [0.042, 0.095, 0.165]);
        let explicit = LegacyEnvironment { hdr_tint: Some([0.5, 2.0, 0.25]), ..misty };
        let mut rgba = [4.0, 3.0, 8.0, 0.5, 2.0, 1.0, 4.0, 0.25];
        explicit.apply_hdr_tint(&mut rgba);
        assert_eq!(rgba, [2.0, 6.0, 2.0, 0.5, 1.0, 2.0, 1.0, 0.25]);
        assert_eq!(LegacyEnvironment::default().tint(), [1.0; 3]);
        let unmodified = rgba;
        LegacyEnvironment::default().apply_hdr_tint(&mut rgba);
        assert_eq!(rgba, unmodified);
    }
}
