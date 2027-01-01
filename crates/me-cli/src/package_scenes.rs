//! Selected scene snapshots shared by dependency collection and binary archives.

use crate::font_pack::{is_loose_font, reparse};
use crate::build_cmd::BuildError;
use crate::navmesh_pack::{NavMeshPack, is_navmesh_payload};
use me_project::{PROJECT_FILE, Project, ProjectError, Role, asset_entry_visible, asset_mount, contained_file, relative_path};
use me_scene::{PrefabSourceRef, PrefabSourceRegistry, SceneAsset, materialize_scene_prefabs, save_scene_bin};
use me_scene_importer::{load_scene_bin_with_diagnostics, load_scene_ron_with_diagnostics};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

pub(crate) struct PackageScenes {
    pub(crate) inputs: PathBuf,
    pub(crate) template: Option<me_project::ProjectTemplate>,
    scene_dir: PathBuf,
    pub(crate) startup: PathBuf,
    records: BTreeMap<PathBuf, SceneAsset>,
    pub(crate) runtime_prefabs: BTreeMap<PathBuf, Option<SceneAsset>>,
    rewritten: BTreeSet<PathBuf>,
    pub(crate) navigation: NavMeshPack,
    pub(crate) materials: crate::physics_material_pack::PhysicsMaterialPack,
    pub(crate) catalog: Option<me_project::RuntimeSceneCatalog>,
}

impl PackageScenes {
    pub(crate) fn read(project: &Path, require_startup: bool) -> Result<Self, BuildError> {
        let root = project.canonicalize().map_err(|error| BuildError::ScenePreflight(ProjectError::at("InvalidProjectRoot", project, error)))?;
        Self::read_from(&root, crate::editor_scenes::root(&root), require_startup)
    }

    pub(super) fn read_from(project: &Path, inputs: &Path, require_startup: bool) -> Result<Self, BuildError> {
        let settings_error = BuildError::ScenePreflight;
        let corrupt = |path: &Path, error: String| settings_error(ProjectError::at("SceneCorruptOrUnsupported", path, error));
        let scene_dir = asset_mount(inputs).strip_prefix(inputs).expect("asset mount inside project").join("scenes");
        if fs::symlink_metadata(inputs.join(&scene_dir)).is_ok_and(|metadata| reparse(&metadata)) {
            return Err(format!("InvalidPath: project scenes cross a reparse point at {}", scene_dir.display()).into());
        }
        let manifest_path = inputs.join(PROJECT_FILE);
        let mut startup = scene_dir.join("Main.mscene.ron");
        let mut enabled = None;
        let mut catalog = None;
        let mut template = None;
        let mut script_entry = String::new();
        if manifest_path.is_file() {
            let manifest = Project::open(inputs).map_err(|error| error.to_string())?;
            template = manifest.manifest.template;
            script_entry.clone_from(&manifest.manifest.script_entry);
            if require_startup || manifest.manifest.scenes.is_some() {
                let list = manifest.scene_list().map_err(settings_error)?;
                startup = PathBuf::from(&list.catalog.startup().map_err(settings_error)?.path);
                if require_startup {
                    for (enabled, issue) in &list.issues {
                        if *enabled { return Err(settings_error(issue.clone())); }
                    }
                }
                for warning in &list.warnings { eprintln!("{warning}"); }
                enabled = Some(list.catalog.enabled().iter().map(|entry| PathBuf::from(&entry.path)).collect::<Vec<_>>());
                catalog = Some(list.catalog);
            } else {
                let role = if manifest.manifest.startup_scene.ends_with(".mscene") { Role::Editor } else { Role::Player };
                match manifest.scene(None, role, false) {
                    Ok(scene) => startup = scene.relative,
                    Err(error) if error.code == "StartupSceneMissing" => {
                        startup = relative_path(Path::new(&manifest.manifest.startup_scene)).map_err(|error| error.to_string())?;
                    }
                    Err(error) => return Err(error.to_string().into()),
                }
            }
        } else if !inputs.join(&startup).is_file() && inputs.join(startup.with_extension("bin")).is_file() {
            startup.set_extension("bin");
        }

        let mut paths = BTreeSet::new();
        if let Some(enabled) = enabled {
            for path in enabled {
                if !is_scene(&path, ".mscene.ron") && !is_scene(&path, ".mscene.bin") {
                    return Err(corrupt(&path, "expected an .mscene.ron or .mscene.bin scene".into()));
                }
                contained_file(inputs, &path, "SceneFileMissing").map_err(settings_error)?;
                paths.insert(path);
            }
        } else {
            scene_paths(inputs, &scene_dir, &mut paths)?;
            if is_scene(&startup, ".mscene.bin") { paths.remove(&startup.with_extension("ron")); }
        }
        if (is_scene(&startup, ".mscene.ron") || is_scene(&startup, ".mscene.bin")) && inputs.join(&startup).is_file() {
            paths.insert(startup.clone());
        }

        let mut registry = None;
        let mut records = BTreeMap::new();
        let mut rewritten = BTreeSet::new();
        let mut navigation = NavMeshPack::default();
        let mut nav_index = None;
        let mut materials = crate::physics_material_pack::PhysicsMaterialPack::default();
        let mut material_index = None;
        let mut typed_data = crate::typed_data::TypedDataBindings::new(project, &script_entry).map_err(|error| error.to_string())?;
        for path in paths {
            if is_scene(&path, ".mscene.ron") && records.contains_key(&path.with_extension("bin")) {
                return Err(corrupt(&path, "enabled scenes share the same binary archive path".into()));
            }
            let (mut scene, upgraded) = read_scene(project, &path, &inputs.join(&path), &mut registry)
                .map_err(|error| corrupt(&path, error))?;
            if upgraded { rewritten.insert(path.clone()); }
            me_scene::format::validate_scene_for_restore(&scene)
                .map_err(|error| corrupt(&path, error.to_string()))?;
            if typed_data.check(&path, &mut scene).map_err(settings_error)? { rewritten.insert(path.clone()); }
            if require_startup && navigation.bind_scene(project, &path, &mut scene, &mut nav_index).map_err(settings_error)? && is_scene(&path, ".mscene.bin") { rewritten.insert(path.clone()); }
            if materials.bind_scene(project, &path, &mut scene, &mut material_index).map_err(settings_error)? { rewritten.insert(path.clone()); }
            records.insert(path, scene);
        }
        let mut runtime_prefabs = read_runtime_prefabs(project, registry)?;
        for (path, scene) in &mut runtime_prefabs {
            if let Some(scene) = scene {
                typed_data.check(path, scene).map_err(settings_error)?;
                if require_startup { materials.bind_scene(project, path, scene, &mut material_index).map_err(settings_error)?; }
            }
        }
        if !require_startup { runtime_prefabs.clear(); }
        Ok(Self { inputs: inputs.to_owned(), template, scene_dir, startup, records, runtime_prefabs, rewritten, navigation, materials, catalog })
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&Path, &SceneAsset)> {
        self.records.iter().map(|(path, scene)| (path.as_path(), scene))
    }

    pub(crate) fn runtime_records(&self) -> impl Iterator<Item = (&Path, &SceneAsset)> {
        self.iter().chain(self.runtime_prefabs.iter().filter_map(|(path, prefab)| Some((path.as_path(), prefab.as_ref()?))))
    }

    pub(crate) fn archive(&self, project: &Path, output: &Path) -> Result<(), String> {
        let source = project.join(&self.scene_dir);
        if source.is_dir() { copy_scene_extras(&source, &output.join(&self.scene_dir))?; }
        for (path, scene) in self.iter() {
            let src_scene = self.inputs.join(path);
            let dst_scene = output.join(path);
            crate::build_cmd::copy_asset_with_meta(&src_scene, &dst_scene)?;
            if is_scene(path, ".mscene.ron") && self.rewritten.contains(path) {
                me_scene::save_scene_ron(&dst_scene, scene).map_err(|error| format!("{}: {error}", path.display()))?;
            }
            if is_scene(path, ".mscene.ron") || self.rewritten.contains(path) {
                save_scene_bin(&dst_scene.with_extension("bin"), scene)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
            }
            let src_sidecar = me_scene::lightmap_bake::lightmap_sidecar_path(&src_scene);
            if src_sidecar.is_file() {
                let dst_sidecar = me_scene::lightmap_bake::lightmap_sidecar_path(&dst_scene);
                copy_sidecar(&src_sidecar, &dst_sidecar)?;
                if is_scene(path, ".mscene.ron") {
                    let dst_bin_sidecar = me_scene::lightmap_bake::lightmap_sidecar_path(&dst_scene.with_extension("bin"));
                    if dst_bin_sidecar != dst_sidecar {
                        copy_sidecar(&src_sidecar, &dst_bin_sidecar)?;
                    }
                }
            }
        }
        let cache = output.join("Library/Cache");
        self.materials.publish(&cache)?;
        self.materials.publish_runtime_prefab_aliases(&cache)?;
        self.navigation.stage(output)
    }
}

pub(crate) fn read_runtime_prefabs(project: &Path, registry: Option<PrefabSourceRegistry>) -> Result<BTreeMap<PathBuf, Option<SceneAsset>>, String> {
    let mount = asset_mount(project);
    if fs::symlink_metadata(&mount).is_ok_and(|metadata| reparse(&metadata)) {
        return Err(format!("InvalidPath: project assets cross a reparse point at {}", mount.display()));
    }
    let sources = prefab_files(&mount)?;
    if sources.is_empty() { return Ok(BTreeMap::new()); }
    let mut registry = match registry { Some(registry) => registry, None => PrefabSourceRegistry::scan(project).map_err(|error| error.to_string())? };
    Ok(sources.into_iter().map(|source| {
        let path = source.strip_prefix(project).expect("Prefab is inside the project").to_owned();
        let reference = PrefabSourceRef { guid: None, path: path.to_string_lossy().replace('\\', "/") };
        let scene = registry.register(&reference).template.as_ref().map(|prefab| SceneAsset {
            schema_version: prefab.schema_version, name: prefab.name.clone(), entities: prefab.entities.clone(),
            physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        });
        (path, scene)
    }).collect())
}

// SpritePayload stages only the motions and sprites reached by packaged scenes.
fn staged_by_sprite_payload(path: &Path) -> bool {
    use me_asset::{AssetMeta, ImporterKind};
    let asset = if is_scene(path, ".meta") { path.with_extension("") } else { path.to_path_buf() };
    if is_scene(&asset, ".anim2d.ron") || is_scene(&asset, ".controller.ron") { return true; }
    let meta = AssetMeta::sidecar_path(&asset);
    fs::symlink_metadata(meta).is_ok_and(|m| m.is_file() && !reparse(&m))
        && AssetMeta::read(&asset, &asset.to_string_lossy(), ImporterKind::Raw).is_ok_and(|m| m.importer == ImporterKind::Sprite)
}

fn copy_scene_extras(source: &Path, output: &Path) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|error| format!("{}: {error}", output.display()))?;
    for entry in fs::read_dir(source).map_err(|error| format!("{}: {error}", source.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        if !asset_entry_visible(&entry) { continue; }
        let path = entry.path();
        let target = output.join(entry.file_name());
        let kind = entry.file_type().map_err(|error| format!("{}: {error}", path.display()))?;
        if kind.is_dir() {
            copy_scene_extras(&path, &target)?;
        } else if kind.is_file() && !crate::physics_material_pack::loose_source(&path) && !crate::mesh_texture_pkg::is_map(&path) && !crate::surface_shader_pack::is_file(&path) && !staged_by_sprite_payload(&path) && !is_loose_font(&path) && !is_navmesh_payload(&path) && !crate::render_texture_pkg::loose_render_texture(&path) && !is_reflection_probe_payload(&path) && !is_scene(&path, ".lightmaps.melm") && ![".mscene", ".mscene.meta", ".mscene.ron", ".mscene.ron.meta", ".mscene.bin", ".mscene.bin.meta", ".prefab.ron", ".prefab.ron.meta",
            ".ruletile.ron", ".ruletile.ron.meta", ".ruletilevariant.ron", ".ruletilevariant.ron.meta",
            ".spriteskeleton.ron", ".spriteskeleton.ron.meta", ".spriteparts.ron", ".spriteparts.ron.meta"]
            .iter().any(|suffix| is_scene(&path, suffix))
        {
            fs::copy(&path, &target).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    Ok(())
}

pub(crate) fn read_scene(project: &Path, path: &Path, source: &Path, registry: &mut Option<PrefabSourceRegistry>) -> Result<(SceneAsset, bool), String> {
    let binary = is_scene(path, ".mscene.bin");
    let (mut scene, diagnostics) = if binary { load_scene_bin_with_diagnostics(source) } else { load_scene_ron_with_diagnostics(source) }
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if !binary && scene.entities.iter().any(|record| record.prefab_link.is_some()) {
        if registry.is_none() {
            *registry = Some(PrefabSourceRegistry::scan(project).map_err(|error| format!("{}: {error}", path.display()))?);
        }
        materialize_scene_prefabs(&mut scene, registry.as_mut().expect("loaded Prefab registry"))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok((scene, diagnostics.upgraded_from_legacy()))
}

fn scene_paths(project: &Path, dir: &Path, paths: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    if !project.join(dir).is_dir() { return Ok(()); }
    for entry in fs::read_dir(project.join(dir)).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        if !asset_entry_visible(&entry) { continue; }
        let path = dir.join(entry.file_name());
        if entry.file_type().map_err(|error| error.to_string())?.is_dir() {
            scene_paths(project, &path, paths)?;
        } else if is_scene(&path, ".mscene.ron") || (is_scene(&path, ".mscene.bin") && !project.join(path.with_extension("ron")).is_file()) {
            paths.insert(path);
        }
    }
    Ok(())
}

pub(crate) fn is_scene(path: &Path, suffix: &str) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(suffix))
}

pub(crate) fn is_reflection_probe_payload(path: &Path) -> bool {
    [".mscene.lighting.ron", ".mscene.lighting.ron.meta", ".mscene.lighting.hdr", ".mscene.lighting.hdr.meta"]
        .into_iter().any(|suffix| is_scene(path, suffix))
}

fn copy_sidecar(src: &Path, dst: &Path) -> Result<(), String> {
    if src == dst { return Ok(()); }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::copy(src, dst).map_err(|error| format!("{}: {error}", dst.display()))?;
    Ok(())
}

pub(crate) fn prefab_files(dir: &Path) -> Result<BTreeSet<PathBuf>, String> {
    let mut files = BTreeSet::new();
    collect_prefab_files(dir, &mut files)?;
    Ok(files)
}

fn collect_prefab_files(dir: &Path, out: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{}: {error}", dir.display())),
    };
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
        if !asset_entry_visible(&entry) { continue; }
        let path = entry.path();
        let kind = entry.file_type().map_err(|error| format!("{}: {error}", path.display()))?;
        if kind.is_dir() { collect_prefab_files(&path, out)?; }
        else if kind.is_file() && is_scene(&path, ".prefab.ron") { out.insert(path); }
    }
    Ok(())
}

#[test]
fn camera_follow_polygon_cook_keeps_author_order_and_dormant_rectangle() {
    use me_render::CameraFollowBoundsShape;

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_c3a0222b");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let project = stage.path().join("project");
    let output = stage.path().join("package");
    let relative = Path::new("assets/scenes/Main.mscene.ron");
    fs::create_dir_all(project.join(relative.parent().unwrap())).unwrap();
    fs::write(project.join(relative), format!(r#"(schema_version:{},name:"Polygon",entities:[(
        stable_id:1,name:"Camera",tag:"",parent_id:None,translation:(0.,0.,10.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.),
        camera:Some((projection:Orthographic,fov_y_degrees:60.,near:0.1,far:100.,clear_color:(0.,0.,0.,1.),active:true)),
        camera_follow_2d:Some((bounds_enabled:true,bounds_shape:ConvexPolygon,
        bounds_vertices:[(0.,6.),(6.,0.),(0.,-6.),(-6.,0.)],bounds_min:(-8.,-1.),bounds_max:(12.,3.)))
    )])"#, me_scene::SCENE_SCHEMA_VERSION)).unwrap();

    PackageScenes::read(&project, false).unwrap().archive(&project, &output).unwrap();
    let archive = me_scene::load_scene_bin(&output.join(relative).with_extension("bin")).unwrap();
    let follow = archive.entities[0].camera_follow_2d.as_ref().unwrap();
    assert!(follow.bounds_enabled);
    assert_eq!(follow.bounds_shape, CameraFollowBoundsShape::ConvexPolygon);
    assert_eq!(follow.bounds_vertices, [[0.0, 6.0], [6.0, 0.0], [0.0, -6.0], [-6.0, 0.0]]);
    assert_eq!((follow.bounds_min, follow.bounds_max), ([-8.0, -1.0], [12.0, 3.0]));
}
