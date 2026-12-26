use std::{ffi::OsStr, path::{Path, PathBuf}};

#[derive(Clone, Copy)]
pub(crate) struct SamplePreset {
    flag: &'static str,
    menu: &'static str,
    pack: &'static str,
    scene: &'static str,
}

const PRESETS: &[SamplePreset] = &[
    SamplePreset { flag: "--suntemple", menu: "LoadSunTempleBtn", pack: "orca-suntemple", scene: "Main.mscene" },
    SamplePreset { flag: "--suntemple-ext", menu: "LoadSunTempleExtBtn", pack: "orca-suntemple", scene: "Exterior.mscene" },
    SamplePreset { flag: "--bistro", menu: "LoadBistroDayBtn", pack: "orca-bistro", scene: "Main.mscene" },
    SamplePreset { flag: "--bistro-night", menu: "LoadBistroNightBtn", pack: "orca-bistro", scene: "Night.mscene" },
    SamplePreset { flag: "--pbr-showcase", menu: "LoadPbrGalleryBtn", pack: "pbr-showcase", scene: "Main.mscene" },
    SamplePreset { flag: "--pbr-calibration", menu: "LoadPbrCalibBtn", pack: "pbr-showcase", scene: "Calibration.mscene" },
    SamplePreset { flag: "--forest", menu: "LoadForestMorningBtn", pack: "pine-forest", scene: "Main.mscene" },
    SamplePreset { flag: "--forest-misty", menu: "LoadForestMistyBtn", pack: "pine-forest", scene: "Misty.mscene" },
];

impl SamplePreset {
    pub(crate) fn from_args<T: AsRef<OsStr>>(args: &[T]) -> Option<Self> {
        PRESETS.iter().copied().find(|preset| args.iter().any(|arg| arg.as_ref() == OsStr::new(preset.flag)))
    }

    pub(crate) fn from_menu(id: &str) -> Option<Self> {
        PRESETS.iter().copied().find(|preset| preset.menu == id)
    }

    pub(crate) fn menu_scene_name(self) -> &'static str { self.scene }

    fn relative_scene(self, root: &Path) -> PathBuf {
        let pack = Path::new("assets").join(self.pack);
        self.scene_in(root, &pack)
    }

    fn scene_in(self, root: &Path, pack: &Path) -> PathBuf {
        let assets = me_project::legacy_pack_assets(&root.join(pack));
        assets.strip_prefix(root).expect("legacy pack is inside the supplied root").join("scenes").join(self.scene)
    }

    pub(crate) fn resolve_in_project(self, root: &Path) -> me_project::Result<PathBuf> {
        let root = root.canonicalize().map_err(|error| me_project::ProjectError::at("ProjectUnreadable", root, error))?;
        let title = match self.pack {
            "orca-suntemple" => "ORCA Sun Temple (MEngine v2)",
            "orca-bistro" => "ORCA Amazon Lumberyard Bistro (MEngine v2)",
            "pbr-showcase" => "Khronos PBR Showcase (MEngine v2)",
            "pine-forest" => "Next-Gen Pine Forest (MEngine v2)",
            _ => unreachable!("sample pack is defined in PRESETS"),
        };
        let relative = if me_project::Project::open(&root).is_ok_and(|project| project.manifest.name == title) {
            self.scene_in(&root, Path::new(""))
        } else {
            self.relative_scene(&root)
        };
        me_project::contained_file(&root, &relative, "SampleSceneMissing")?;
        Ok(root.join(relative))
    }

    pub(crate) fn resolve(self, root: &Path, nographics: bool) -> me_project::Result<PathBuf> {
        if nographics {
            let relative = self.relative_scene(root);
            return Err(me_project::ProjectError::at("RendererRequired", &root.join(relative), format!("{} requires the windowed Editor", self.flag)));
        }
        self.resolve_in_project(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_existing_capture_priority_and_uses_imported_scene_paths() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        for preset in PRESETS {
            let selected = SamplePreset::from_args(&[preset.flag]).unwrap();
            let path = selected.resolve(&root, false).unwrap();
            assert_eq!(path.file_name().unwrap(), OsStr::new(preset.scene));
            assert_eq!(path.extension().unwrap(), "mscene");
        }
        let selected = SamplePreset::from_args(&["--suntemple-ext", "--suntemple"]).unwrap();
        assert_eq!(selected.scene, "Main.mscene");
    }

    #[test]
    fn menus_resolve_the_current_project_without_searching_its_parents() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let standalone = repository.join("assets/orca-suntemple");
        let preset = SamplePreset::from_menu("LoadSunTempleExtBtn").unwrap();
        let exterior = standalone.join("scenes/Exterior.mscene");
        assert_eq!(preset.resolve_in_project(&repository).unwrap(), exterior);
        assert_eq!(preset.resolve_in_project(&standalone).unwrap(), exterior);
        assert_eq!(preset.resolve(&standalone, false).unwrap(), exterior);
        let bistro = SamplePreset::from_menu("LoadBistroDayBtn").unwrap();
        assert_eq!(bistro.resolve_in_project(&standalone).unwrap_err().code, "SampleSceneMissing");
    }

    #[test]
    fn an_empty_directory_does_not_fall_back_to_another_project() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").canonicalize().unwrap();
        let selected = SamplePreset::from_args(&["--suntemple"]).unwrap();
        assert_eq!(selected.resolve(&root, false).unwrap_err().code, "SampleSceneMissing");
        assert_eq!(selected.resolve(&root, true).unwrap_err().code, "RendererRequired");
    }
}
