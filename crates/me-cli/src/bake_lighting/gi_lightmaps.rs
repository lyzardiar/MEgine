//! Headless multi-bounce GI lightmap baker writing adjacent `.lightmaps.melm` sidecars.

use me_app::{App, CorePlugin};
use me_base::CookedVertex;
use me_ecs::World;
use me_ecs::bevy_ecs::query::With;
use me_ecs::bevy_ecs::system::RunSystemOnce;
use me_render::{BakeProgress, LightmapBakeMode, LightmapBakeSettings, MeshRenderer, RenderPlugin, SceneEnvironment, SkinnedMesh3D};
use me_scene::ScenePlugin;
use me_scene::lightmap_bake::{bake_world_lightmaps, builtin_mesh_vertices, save_lightmap_sidecar};
use me_scene::skinning_3d::{StaticMesh3D, UNRESOLVED_MESH, gltf_cook_cache};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const USAGE: &str = "me-cli bake-lightmaps <project_dir> --scene <scene_path> [--resolution <32..1024>] [--bounces <0..4>] [--samples <8..512>] [--texels-per-unit <f32>] [--max-slices <1..16>] [--mode <indirect|full>] [--no-denoise]";

#[derive(Debug, PartialEq)]
struct GiBakeArgs {
    project_dir: PathBuf,
    scene_path: PathBuf,
    settings: LightmapBakeSettings,
}

fn usage() -> String { format!("usage: {USAGE}") }

fn mode_label(mode: LightmapBakeMode) -> &'static str {
    match mode {
        LightmapBakeMode::IndirectOnly => "indirect",
        LightmapBakeMode::FullBaked => "full",
    }
}

fn parse_range_u32(flag: &str, raw: &str, min: u32, max: u32) -> Result<u32, String> {
    let v: u32 = raw.parse().map_err(|_| format!("invalid {flag} {raw:?}"))?;
    if !(min..=max).contains(&v) {
        return Err(format!("{flag} must be in {min}..={max}, got {v}"));
    }
    Ok(v)
}

fn parse_args(args: &[String]) -> Result<GiBakeArgs, String> {
    let Some(project_arg) = args.first().filter(|a| !a.starts_with("--")) else {
        return Err(usage());
    };
    let mut scene_path: Option<PathBuf> = None;
    let mut settings = LightmapBakeSettings::default();
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--no-denoise" {
            settings.denoise = false;
            i += 1;
            continue;
        }
        let value = args.get(i + 1).ok_or_else(|| format!("missing value for {flag}\n{}", usage()))?;
        match flag {
            "--scene" => {
                if scene_path.is_some() { return Err(format!("duplicate --scene flag\n{}", usage())); }
                if value.is_empty() { return Err("scene path must not be empty".into()); }
                scene_path = Some(PathBuf::from(value));
            }
            "--resolution" => settings.resolution = parse_range_u32(flag, value, 32, 1024)?,
            "--bounces" => settings.bounces = parse_range_u32(flag, value, 0, 4)?,
            "--samples" => settings.hemisphere_samples = parse_range_u32(flag, value, 8, 512)?,
            "--max-slices" => settings.max_slices = parse_range_u32(flag, value, 1, 16)?,
            "--texels-per-unit" => {
                let v: f32 = value.parse().map_err(|_| format!("invalid {flag} {value:?}"))?;
                if !v.is_finite() || v <= 0.0 {
                    return Err(format!("{flag} must be a finite positive number, got {value:?}"));
                }
                settings.texels_per_unit = v;
            }
            "--mode" => {
                settings.mode = match value.as_str() {
                    "indirect" => LightmapBakeMode::IndirectOnly,
                    "full" => LightmapBakeMode::FullBaked,
                    _ => return Err(format!("invalid --mode {value:?}; expected `indirect` or `full`")),
                };
            }
            other => return Err(format!("unknown option `{other}`\n{}", usage())),
        }
        i += 2;
    }
    let Some(scene_path) = scene_path else {
        return Err(format!("missing required --scene <scene_path>\n{}", usage()));
    };
    Ok(GiBakeArgs { project_dir: PathBuf::from(project_arg), scene_path, settings })
}

fn resolve_scene_path(project_root: &Path, raw: &Path) -> Result<PathBuf, String> {
    let root = project_root
        .canonicalize()
        .map_err(|e| format!("cannot resolve project root {}: {e}", project_root.display()))?;
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        root.join(me_project::relative_path(raw).map_err(|e| format!("invalid scene path {}: {e}", raw.display()))?)
    };
    let abs = candidate
        .canonicalize()
        .map_err(|e| format!("cannot resolve scene {}: {e}", raw.display()))?;
    if !abs.starts_with(&root) {
        return Err(format!("scene path escapes project root: {}", raw.display()));
    }
    if !abs.is_file() {
        return Err(format!("scene path is not a file: {}", abs.display()));
    }
    let name = abs.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !name.ends_with(".mscene.ron") && !name.ends_with(".mscene.bin") {
        return Err(format!("expected .mscene.ron or .mscene.bin scene: {}", abs.display()));
    }
    Ok(abs)
}

fn load_scene_asset(project_root: &Path, scene_abs: &Path) -> Result<me_scene::SceneAsset, String> {
    let name = scene_abs.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.ends_with(".mscene.bin") {
        return me_scene::load_scene_bin(scene_abs).map_err(|e| format!("load scene {}: {e}", scene_abs.display()));
    }
    let mut snapshot = me_scene::format::load_scene_ron(scene_abs)
        .map_err(|e| format!("load scene {}: {e}", scene_abs.display()))?;
    if snapshot.entities.iter().any(|row| row.prefab_link.is_some()) {
        me_scene::scene_switch::prepare_scene_prefabs(project_root, &mut snapshot)?;
    }
    Ok(snapshot)
}

fn collect_custom_meshes(world: &mut World, project_root: &Path) -> HashMap<u32, (Vec<CookedVertex>, Vec<u32>)> {
    let mut custom_meshes: HashMap<u32, (Vec<CookedVertex>, Vec<u32>)> = HashMap::new();
    let targets: Vec<_> = world
        .query_filtered::<(me_ecs::Entity, Option<&StaticMesh3D>, Option<&SkinnedMesh3D>), With<MeshRenderer>>()
        .iter(world)
        .filter_map(|(entity, sm, sk)| {
            sm.map(|m| (entity, m.model_guid, m.model_path.clone(), 0u32))
                .or_else(|| sk.map(|m| (entity, m.model_guid, m.model_path.clone(), m.skin_index)))
        })
        .collect();
    if targets.is_empty() { return custom_meshes; }

    let Ok(model_index) = me_asset::ModelAssetIndex::scan(project_root)
        .map_err(|err| tracing::warn!(%err, "Failed to scan model assets for lightmap bake")) else { return custom_meshes; };
    let Ok(cache) = gltf_cook_cache(&project_root.join("Library/Cache"))
        .map_err(|err| tracing::warn!(%err, "Failed to open glTF cook cache for lightmap bake")) else { return custom_meshes; };

    let mut key_to_id: HashMap<(PathBuf, u32), u32> = HashMap::new();
    let mut next_mesh_id = me_render::builtin_meshes().len() as u32;
    for (entity, guid, model_path, skin_index) in targets {
        let Ok(source) = model_index.resolve(guid, &model_path)
            .map_err(|err| tracing::warn!(model = %model_path, %err, "Skipping unresolved model in lightmap bake")) else { continue; };
        let key = (source.path.clone(), skin_index);
        let mesh_id = if let Some(&id) = key_to_id.get(&key) {
            id
        } else {
            let Ok(cooked) = me_asset::gltf_skin::cached_cook_gltf_model(&cache, &source.path, skin_index)
                .map_err(|err| tracing::warn!(model = %model_path, %err, "Failed to cook model in lightmap bake")) else { continue; };
            let id = next_mesh_id;
            if id == UNRESOLVED_MESH {
                tracing::warn!(model = %model_path, "Custom mesh ID space exhausted during lightmap bake");
                continue;
            }
            next_mesh_id = next_mesh_id.saturating_add(1);
            custom_meshes.insert(id, (cooked.mesh.vertices, cooked.mesh.indices));
            key_to_id.insert(key, id);
            id
        };
        if let Some(mut mr) = world.get_mut::<MeshRenderer>(entity) {
            mr.mesh_id = mesh_id;
        }
    }
    custom_meshes
}

pub fn run(args: &[String]) -> Result<(), String> {
    let parsed = parse_args(args)?;
    let project = me_project::Project::open(&parsed.project_dir).map_err(|e| e.to_string())?;
    let scene_abs = resolve_scene_path(&project.root, &parsed.scene_path)?;
    let snapshot = load_scene_asset(&project.root, &scene_abs)?;

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin).add_plugin(ScenePlugin);
    me_scene::format::try_restore_scene_snapshot(&mut app.world, &snapshot)
        .map_err(|e| format!("restore scene {}: {e}", scene_abs.display()))?;
    app.world
        .run_system_once(me_ecs::propagate_transforms_system)
        .map_err(|e| format!("propagate transforms: {e}"))?;

    let custom_meshes = collect_custom_meshes(&mut app.world, &project.root);
    let env: SceneEnvironment = me_project::ProjectEnvironmentSettings::load(&project.root)
        .as_ref()
        .map(me_scene::project_scene_environment)
        .unwrap_or_default();

    let started = Instant::now();
    let progress = BakeProgress::new();
    let atlas = bake_world_lightmaps(&mut app.world, &env, &parsed.settings, Some(&progress), &|mesh_id| {
        custom_meshes.get(&mesh_id).cloned().or_else(|| builtin_mesh_vertices(mesh_id))
    })?;
    let sidecar = save_lightmap_sidecar(&scene_abs, &atlas)?;
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

    println!(
        "Baked GI lightmaps -> {} (resolution={}, slices={}, entities={}, mode={}, elapsed={:.1} ms)",
        sidecar.display(), atlas.resolution, atlas.slices_rgba16f.len(), atlas.entities.len(), mode_label(atlas.mode), elapsed_ms,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::lightmap_bake::{lightmap_sidecar_path, load_lightmap_sidecar};
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!("mengine-{label}-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    fn s(items: &[&str]) -> Vec<String> { items.iter().map(|i| (*i).to_string()).collect() }

    #[test]
    fn parses_valid_flags_and_rejects_invalid_inputs() {
        let parsed = parse_args(&s(&[
            "proj", "--scene", "assets/scenes/Main.mscene.ron", "--resolution", "64", "--bounces", "2",
            "--samples", "32", "--texels-per-unit", "1.5", "--max-slices", "4", "--mode", "full", "--no-denoise",
        ])).unwrap();
        assert_eq!(parsed.project_dir, PathBuf::from("proj"));
        assert_eq!(parsed.scene_path, PathBuf::from("assets/scenes/Main.mscene.ron"));
        assert_eq!((parsed.settings.resolution, parsed.settings.bounces, parsed.settings.hemisphere_samples, parsed.settings.max_slices), (64, 2, 32, 4));
        assert_eq!(parsed.settings.texels_per_unit, 1.5);
        assert!(matches!(parsed.settings.mode, LightmapBakeMode::FullBaked) && !parsed.settings.denoise);

        for bad in [
            &[][..], &["proj"], &["proj", "--scene", "a.mscene.ron", "--scene", "b.mscene.ron"],
            &["proj", "--scene", "a.mscene.ron", "--resolution", "16"], &["proj", "--scene", "a.mscene.ron", "--resolution", "2048"],
            &["proj", "--scene", "a.mscene.ron", "--bounces", "5"], &["proj", "--scene", "a.mscene.ron", "--samples", "4"],
            &["proj", "--scene", "a.mscene.ron", "--samples", "1024"], &["proj", "--scene", "a.mscene.ron", "--texels-per-unit", "0"],
            &["proj", "--scene", "a.mscene.ron", "--max-slices", "17"], &["proj", "--scene", "a.mscene.ron", "--mode", "hybrid"],
            &["proj", "--scene", "a.mscene.ron", "--bogus"],
        ] {
            assert!(parse_args(&s(bad)).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn bakes_tiny_project_scene_to_lightmap_sidecar() {
        let tmp = TempDir::new("gi-lightmaps-cli");
        let root = &tmp.0;
        let scene_rel = "assets/scenes/Main.mscene.ron";
        fs::create_dir_all(root.join("assets/scenes")).unwrap();
        fs::write(root.join(me_project::PROJECT_FILE), format!(r#"(name:"GiBakeTest",engine_version:"2.0.0-alpha.0",startup_scene:"{scene_rel}")"#)).unwrap();
        fs::write(
            root.join(scene_rel),
            format!(
                r#"(schema_version:{},name:"Main",entities:[
                    (stable_id:1,name:"Sun",tag:"",is_static:true,translation:(0.,5.,0.),rotation:(-0.3826834,0.,0.,0.9238795),scale:(1.,1.,1.),
                     dir_light:Some((color:(1.,0.95,0.9),intensity:2.5,cast_shadows:true))),
                    (stable_id:2,name:"Floor",tag:"",is_static:true,translation:(0.,0.,0.),rotation:(0.,0.,0.,1.),scale:(4.,1.,4.),
                     mesh:Some((mesh_id:2,base_color:(0.8,0.8,0.8,1.),metallic:0.,roughness:0.8,emissive:(0.,0.,0.),shading_model:0))),
                    (stable_id:3,name:"Cube",tag:"",is_static:true,translation:(0.,0.5,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.),
                     mesh:Some((mesh_id:0,base_color:(0.7,0.3,0.2,1.),metallic:0.,roughness:0.6,emissive:(0.,0.,0.),shading_model:0)))
                ])"#,
                me_scene::SCENE_SCHEMA_VERSION
            ),
        ).unwrap();

        let scene_abs = root.join(scene_rel);
        run(&s(&[root.to_str().unwrap(), "--scene", scene_rel, "--resolution", "32", "--bounces", "1", "--samples", "8", "--mode", "indirect", "--no-denoise"])).unwrap();
        let sidecar = lightmap_sidecar_path(&scene_abs);
        assert!(sidecar.is_file(), "expected sidecar at {}", sidecar.display());
        let loaded = load_lightmap_sidecar(&scene_abs).unwrap().expect("sidecar must decode");
        assert_eq!(loaded.resolution, 32);
        assert!(!loaded.slices_rgba16f.is_empty());
        assert!(resolve_scene_path(root, Path::new("../escape.mscene.ron")).is_err());
    }
}
