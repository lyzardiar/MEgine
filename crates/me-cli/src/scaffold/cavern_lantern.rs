use super::{SAMPLE_NOTICE, ScaffoldResult};
use me_asset::{AssetMeta, ImporterKind};
use me_project::{PROJECT_FILE, Project, ProjectManifest, ProjectSceneEntry, atomic_ron};
use me_scene_importer::load_scene_ron;
use std::{fs, path::Path};

const STARTUP: &str = "assets/canvas-platformer-sample/scenes/Main.mscene.ron";
const BENCHMARK: &str = "assets/canvas-platformer-sample/scenes/BenchmarkRun.mscene.ron";
const NOTICE: &str = "Cavern Lantern

Source: MEgine repository, assets/canvas-platformer-sample/.
The source sample includes generate_scenes.py and Textures/generate_sheets.py.
The MEgine workspace Cargo.toml declares license = \"MIT\".

Move with A/D or the left and right arrow keys. Jump with W or Space.
Collect two Lumite crystals, open the bag with I or B, select Infuse Lantern,
then jump to the altar on the right.
";

macro_rules! asset {
    ($path:literal) => {
        (concat!("assets/canvas-platformer-sample/", $path),
         include_bytes!(concat!("../../../../assets/canvas-platformer-sample/", $path)),
         include_bytes!(concat!("../../../../assets/canvas-platformer-sample/", $path, ".meta")))
    };
}

const ASSETS: [(&str, &[u8], &[u8]); 16] = [
    asset!("Animations/Hero.controller.ron"),
    asset!("Animations/Hero_Idle.anim2d.ron"),
    asset!("Animations/Hero_Jump.anim2d.ron"),
    asset!("Animations/Hero_Run.anim2d.ron"),
    asset!("Animations/Portal_Spin.anim2d.ron"),
    asset!("Atlases/Platformer.spriteatlas.ron"),
    asset!("Scripts/PlayerController.js"),
    asset!("Scripts/StageManager.js"),
    asset!("Scripts/UiPanels.js"),
    asset!("Textures/CavernTiles.png"),
    asset!("Textures/HeroSheet.png"),
    asset!("Textures/PropsAndUi.png"),
    asset!("Tiles/BackBrick.tile.ron"),
    asset!("Tiles/CavernStone.ruletile.ron"),
    asset!("scenes/BenchmarkRun.mscene.ron"),
    asset!("scenes/Main.mscene.ron"),
];

pub(super) fn generate(dir: &Path, mut manifest: ProjectManifest) -> ScaffoldResult<()> {
    for (relative, asset, meta) in ASSETS {
        let path = dir.join(relative);
        let sidecar = AssetMeta::sidecar_path(&path);
        fs::create_dir_all(path.parent().unwrap())?;
        for (path, bytes) in [(&path, asset), (&sidecar, meta)] {
            fs::write(path, bytes)?;
            if fs::read(path)?.as_slice() != bytes { return Err(format!("sample asset readback failed: {}", path.display()).into()); }
        }
    }

    let scenes = [(STARTUP, true), (BENCHMARK, false)].into_iter().map(|(path, enabled)| {
        let meta = AssetMeta::read(&dir.join(path), path, ImporterKind::Scene)?;
        Ok(ProjectSceneEntry { guid: meta.guid, path: path.into(), enabled })
    }).collect::<ScaffoldResult<Vec<_>>>()?;
    manifest.startup_scene = STARTUP.into();
    manifest.scenes = Some(scenes);
    atomic_ron(&dir.join(PROJECT_FILE), &manifest, false)?;
    fs::write(dir.join(SAMPLE_NOTICE), NOTICE)?;

    let project = Project::open(dir)?;
    let list = project.scene_list()?;
    let actual = project.manifest;
    if actual.schema_version != manifest.schema_version || actual.name != manifest.name || actual.engine_version != manifest.engine_version
        || actual.engine_build != manifest.engine_build || actual.template != manifest.template || actual.startup_scene != STARTUP
        || actual.scenes != manifest.scenes || !actual.script_entry.is_empty() || !list.issues.is_empty() || !list.warnings.is_empty()
        || list.catalog.enabled().len() != 1 || list.catalog.startup()?.path != STARTUP
    {
        return Err("sample manifest readback failed".into());
    }
    load_scene_ron(&dir.join(STARTUP))?;
    load_scene_ron(&dir.join(BENCHMARK))?;
    Ok(())
}
