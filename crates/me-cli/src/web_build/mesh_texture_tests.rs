use super::*;
use crate::{
    android_payload::AndroidPayload,
    build_cmd::{BuildError, build_project},
    mesh_texture_pkg::MeshTexturePack,
    package_scenes::PackageScenes,
    toolchain_check::{BINDINGS_JS, BINDINGS_WASM},
    web_cook,
};
use me_asset::{AssetMeta, ImporterKind, mesh_texture::Index};
use me_scene::{
    MeshTextureRef, MeshTextureRefs, PrefabAsset, PrefabSourceRef, SCENE_SCHEMA_VERSION, SceneAsset,
    SerializedPrefabLink,
};
use std::{collections::BTreeMap, sync::Arc};

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const OFF: &str = "assets/scenes/Off.mscene.ron";
const BASE: &str = "assets/moved.png";
const HINT: &str = "assets/old.png";
const NORMAL: &str = "assets/scenes/Normal.png";
const DEAD: &str = "assets/scenes/Unused.png";
const UNPAIRED: &str = "assets/plain.png";
const PREFAB: &str = "assets/Object.prefab.ron";

#[test]
fn decal_only_albedo_and_sidecar_are_staged_with_missing_paths_allowed() {
    let mut fixture = Fixture::new();
    let mut row = fixture.scene.entities[0].clone();
    row.mesh = None;
    row.mesh_textures = None;
    fixture.scene.entities = [BASE, "assets/missing-decal.png", ""].into_iter().enumerate().map(|(i, path)| {
        let mut row = row.clone();
        row.stable_id = i as u64 + 1;
        row.decal_projector = Some(me_render::DecalProjector { albedo_path: path.into(), ..Default::default() });
        row
    }).collect();
    let pack = MeshTexturePack::collect(&fixture.root, [(Path::new(SCENE), &fixture.scene)]).unwrap();
    let stage = fixture.work.path().join("decal-stage");
    let hashes = pack.stage(&fixture.root, &stage).unwrap();
    let sidecar = format!("{BASE}.meta");
    assert_eq!(hashes.keys().map(String::as_str).collect::<Vec<_>>(), [BASE, &sidecar]);
    assert_eq!(fs::read(stage.join(BASE)).unwrap(), fs::read(fixture.root.join(BASE)).unwrap());
    assert_eq!(fs::read(stage.join(&sidecar)).unwrap(), fs::read(fixture.root.join(&sidecar)).unwrap());
}

struct Fixture {
    work: me_project::StagingDir,
    root: PathBuf,
    scene: SceneAsset,
}

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/mesh-pack");
        fs::create_dir_all(&base).unwrap();
        let work = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
        let root = work.path().join("source");
        fs::create_dir_all(root.join("assets/scenes")).unwrap();
        for (path, value) in [(BASE, 11), (NORMAL, 33), (HINT, 55), (DEAD, 77), (UNPAIRED, 99)] {
            image::RgbaImage::from_pixel(8, 8, image::Rgba([value, 42, 255, 255]))
                .save(root.join(path))
                .unwrap();
            if path != UNPAIRED {
                let kind = if path == NORMAL {
                    ImporterKind::TextureNormal
                } else {
                    ImporterKind::TextureColor
                };
                AssetMeta::for_path(path, kind).write(&root.join(path)).unwrap();
            }
        }
        let mut scene: SceneAsset = ron::from_str(r#"(schema_version:57,name:"Maps",entities:[(
            stable_id:1,name:"Paint",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)
        )])"#).unwrap();
        scene.schema_version = SCENE_SCHEMA_VERSION;
        let base_ref = MeshTextureRef {
            guid: Some(AssetMeta::for_path(BASE, ImporterKind::TextureColor).guid),
            path: HINT.into(),
        };
        let row = &mut scene.entities[0];
        row.mesh = Some(me_scene::format::SerializedMeshRenderer::from(
            &me_render::MeshRenderer::default(),
        ));
        row.mesh_textures = Some(MeshTextureRefs {
            base: Some(base_ref.clone()),
            normal: Some(MeshTextureRef {
                guid: None,
                path: UNPAIRED.into(),
            }),
            ..Default::default()
        });
        let mut inherited = row.clone();
        inherited.mesh_textures = Some(MeshTextureRefs {
            base: Some(base_ref),
            normal: Some(MeshTextureRef {
                guid: None,
                path: NORMAL.into(),
            }),
            ..Default::default()
        });
        let prefab = PrefabAsset {
            schema_version: SCENE_SCHEMA_VERSION,
            name: "P".into(),
            entities: vec![inherited.clone()],
        };
        fs::write(root.join(PREFAB), ron::to_string(&prefab).unwrap()).unwrap();
        let prefab_meta = AssetMeta::for_path(PREFAB, ImporterKind::Prefab);
        prefab_meta.write(&root.join(PREFAB)).unwrap();
        inherited.stable_id = 2;
        inherited.mesh_textures.as_mut().unwrap().normal = None;
        inherited.prefab_link = Some(SerializedPrefabLink {
            source: PrefabSourceRef {
                guid: Some(prefab_meta.guid),
                path: PREFAB.into(),
            },
            instance_root_id: 2,
            source_entity_id: 1,
            overridden_fields: Default::default(),
        });
        scene.entities.push(inherited);
        me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
        let mut disabled = scene.clone();
        disabled.entities.truncate(1);
        disabled.entities[0].mesh_textures = Some(MeshTextureRefs {
            base: Some(MeshTextureRef {
                guid: None,
                path: DEAD.into(),
            }),
            normal: Some(MeshTextureRef {
                guid: None,
                path: "assets/not-present.png".into(),
            }),
            ..Default::default()
        });
        me_scene::save_scene_ron(&root.join(OFF), &disabled).unwrap();
        let entries = [SCENE, OFF].map(|path| {
            let meta = AssetMeta::for_path(path, ImporterKind::Scene);
            meta.write(&root.join(path)).unwrap();
            me_project::ProjectSceneEntry {
                guid: meta.guid,
                path: path.into(),
                enabled: path == SCENE,
            }
        });
        fs::write(
            root.join(me_project::PROJECT_FILE),
            format!(
                r#"(name:"Maps",engine_version:"2.0.0-alpha.0",startup_scene:"{SCENE}",scenes:Some({}))"#,
                ron::to_string(&entries.to_vec()).unwrap()
            ),
        )
        .unwrap();
        Self { work, root, scene }
    }

    fn windows(&self) -> Result<(), BuildError> {
        build_project(
            &self.root,
            &self.work.path().join("win"),
            AudioMixerPack::preflight(&self.root).unwrap(),
        )
        .map(|_| ())
    }

    fn args(&self) -> Vec<String> {
        vec![
            self.root.to_string_lossy().into_owned(),
            "--target".into(),
            "web-wasm".into(),
            "--debug".into(),
            "--out".into(),
            self.work.path().join("web").to_string_lossy().into_owned(),
        ]
    }

    fn web(&self) -> Result<(), WebBuildError> {
        run_with_bindings(&self.args(), |_| {
            Ok(|stage: &Path| {
                fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
                fs::write(stage.join(BINDINGS_WASM), b"\0asm\x01\0\0\0").map_err(WebBuildError::io)?;
                fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)
            })
        })
    }
}

#[test]
fn mesh_texture_packages_resolve_moved_and_inherited_maps_without_source() {
    let f = Fixture::new();
    let out = f.work.path();
    f.windows().unwrap();
    f.web().unwrap();
    let android = out.join("apk/assets/mengine");
    fs::create_dir_all(&android).unwrap();
    let cache = web_cook::raw_cache_root(&f.root, "AndroidCache").unwrap();
    AndroidPayload::preflight(&f.root, None, None)
        .unwrap()
        .stage(&f.root, &android, cache)
        .unwrap();
    #[derive(serde::Deserialize)]
    struct Desktop {
        mesh_texture_payload: BTreeMap<String, String>,
    }
    let desktop: Desktop = ron::from_str(&fs::read_to_string(out.join("win/build-manifest.ron")).unwrap()).unwrap();
    assert_eq!(desktop.mesh_texture_payload.len(), 5);
    let web: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("web/mengine-web-manifest.json")).unwrap()).unwrap();
    let apk = fs::read_to_string(android.join("asset-index.ron")).unwrap();
    let expected = desktop
        .mesh_texture_payload
        .keys()
        .map(|path| (path, fs::read(f.root.join(path)).unwrap()))
        .collect::<Vec<_>>();
    fs::rename(&f.root, out.join("hidden-source")).unwrap();
    for output in [out.join("win"), out.join("web"), android] {
        for unused in [HINT, DEAD, UNPAIRED] {
            if unused != UNPAIRED {
                assert!(!output.join(unused).exists());
            }
            assert!(!output.join(format!("{unused}.meta")).exists());
        }
        let mount = Arc::new(me_platform::MemoryMount::new());
        for (path, bytes) in &expected {
            let hash = blake3::hash(bytes).to_hex().to_string();
            let actual = fs::read(output.join(path)).unwrap();
            assert_eq!(&actual, bytes);
            assert_eq!(desktop.mesh_texture_payload.get(*path), Some(&hash));
            let file = web["files"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["path"].as_str() == Some(path.as_str()))
                .unwrap();
            assert_eq!(file["blake3"], hash);
            assert_eq!(file["required"], true);
            assert_eq!(file["vfs"], true);
            assert!(apk.contains(path.as_str()) && apk.contains(&hash));
            mount.insert(path, actual).unwrap();
        }
        let mut vfs = me_platform::Vfs::new();
        vfs.mount(0, mount);
        let index = Index::from_vfs(&vfs, vfs.list_paths().unwrap()).unwrap();
        let scene = me_scene::load_scene_bin(&output.join(SCENE).with_extension("bin")).unwrap();
        let mut maps = Vec::new();
        for row in scene.entities {
            let refs = row.mesh_textures.unwrap();
            for map in [refs.base.unwrap(), refs.normal.unwrap()] {
                let source = index.resolve(map.guid, &map.path).unwrap();
                assert_eq!(source.decode().unwrap().dimensions(), (8, 8));
                maps.push(source.path);
            }
        }
        maps.sort();
        assert_eq!(maps, [BASE, BASE, UNPAIRED, NORMAL]);
    }
}

#[test]
fn material_graph_stages_only_the_referenced_shader_in_the_native_package() {
    use me_asset::surface_shader::graph::{Graph, compile_graph, read_graph};
    let mut fixture = Fixture::new();
    let source = compile_graph(&Graph::default()).unwrap().source;
    let shader = "assets/scenes/MaterialGraph.wgsl";
    let unused = "assets/scenes/Spare.wgsl";
    for path in [shader, unused] {
        fs::write(fixture.root.join(path), &source).unwrap();
        AssetMeta::for_path(path, ImporterKind::Shader).write(&fixture.root.join(path)).unwrap();
    }
    let meta = AssetMeta::read(&fixture.root.join(shader), shader, ImporterKind::Shader).unwrap();
    fixture.scene.entities[0].mesh_surface_shader = Some(me_scene::MeshSurfaceShaderRef {
        guid: Some(meta.guid), path: "assets/Old.wgsl".into(),
    });
    me_scene::save_scene_ron(&fixture.root.join(SCENE), &fixture.scene).unwrap();
    fixture.windows().unwrap();
    let output = fixture.work.path().join("win");
    let packaged = fs::read_to_string(output.join(shader)).unwrap();
    assert_eq!(packaged, source);
    assert_eq!(read_graph(&packaged).unwrap(), Some(Graph::default()));
    assert_eq!(fs::read(output.join(format!("{shader}.meta"))).unwrap(), meta.encode_bin().unwrap());
    assert!(!output.join(unused).exists());
    assert!(!output.join(format!("{unused}.meta")).exists());
}

#[test]
fn native_package_keeps_the_v2_material_graph_and_rejects_edited_wgsl() {
    use me_asset::surface_shader::{Program, graph::{Graph, GraphOutput, Kind, Link, Node, Slot, compile_graph, read_graph}};

    fn package_files(path: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                package_files(&path, files);
            } else {
                files.insert(path.clone(), fs::read(path).unwrap());
            }
        }
    }

    let mut fixture = Fixture::new();
    let nodes = [Kind::Time, Kind::Float(0.5), Kind::Vec2, Kind::Sample(Slot::Albedo), Kind::Pbr]
        .into_iter().enumerate().map(|(index, kind)| Node { id: index as u32 + 1, at: [0.0; 2], kind }).collect();
    let links = [(1, 3, 0), (2, 3, 1), (3, 4, 0), (4, 5, 0)]
        .into_iter().map(|(from, to, input)| Link { from, to, input }).collect();
    let graph = Graph { nodes, links, ..Default::default() };
    let compiled = compile_graph(&graph).unwrap();
    let shader = "assets/scenes/AnimatedMaterial.wgsl";
    let unused = "assets/scenes/UnusedMaterial.wgsl";
    for path in [shader, unused] {
        fs::write(fixture.root.join(path), &compiled.source).unwrap();
        AssetMeta::for_path(path, ImporterKind::Shader).write(&fixture.root.join(path)).unwrap();
    }
    let meta = AssetMeta::read(&fixture.root.join(shader), shader, ImporterKind::Shader).unwrap();
    fixture.scene.entities[0].mesh_surface_shader = Some(me_scene::MeshSurfaceShaderRef {
        guid: Some(meta.guid), path: "assets/Old.wgsl".into(),
    });
    me_scene::save_scene_ron(&fixture.root.join(SCENE), &fixture.scene).unwrap();
    fixture.windows().unwrap();

    let output = fixture.work.path().join("win");
    let packaged = fs::read_to_string(output.join(shader)).unwrap();
    assert!(packaged.starts_with("// me-surface-graph v2 "));
    assert_eq!(packaged, compiled.source);
    assert_eq!(read_graph(&packaged).unwrap(), Some(graph));
    let program = Program::compile(&packaged).unwrap();
    assert_eq!(program.key(), compiled.program.key());
    let plan = program.graph().unwrap();
    assert!(matches!(plan.output(), GraphOutput::Pbr { .. }));
    assert!(plan.timed_uv_preview().is_some());
    assert_eq!(fs::read(output.join(BASE)).unwrap(), fs::read(fixture.root.join(BASE)).unwrap());
    assert_eq!(fs::read(output.join(format!("{shader}.meta"))).unwrap(), meta.encode_bin().unwrap());
    assert!(!output.join(unused).exists());
    assert!(!output.join(format!("{unused}.meta")).exists());

    let mut before = BTreeMap::new();
    package_files(&output, &mut before);
    fs::write(fixture.root.join(shader), format!("{packaged}// edited generated body\n")).unwrap();
    let error = fixture.windows().unwrap_err();
    assert!(matches!(&error, BuildError::ScenePreflight(error) if error.code == "SurfaceShaderPreflightFailed" && error.to_string().contains("WGSL differs")), "{error:?}");
    let mut after = BTreeMap::new();
    package_files(&output, &mut after);
    assert_eq!(after, before);
}

#[test]
fn custom_surface_payload_is_selective_and_enables_the_web_feature() {
    const SHADER: &str = "assets/scenes/Used.wgsl";
    const UNUSED: &str = "assets/scenes/Unused.wgsl";
    const SOURCE: &str = "@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }";
    let mut fixture = Fixture::new();
    let output = fixture.work.path();
    for path in [SHADER, UNUSED] { fs::write(fixture.root.join(path), SOURCE).unwrap(); }
    let meta = AssetMeta::for_path(SHADER, ImporterKind::Shader);
    meta.write(&fixture.root.join(SHADER)).unwrap();
    let bindings = |stage: &Path| {
        fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_WASM), b"\0asm\x01\0\0\0").map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)
    };
    let mut args = fixture.args();
    args.extend(["--preset".into(), "minimal-scene".into()]);
    run_with_features(&args, |_, features| {
        assert!(!features.iter().any(|feature| feature == "surface-shader"));
        Ok(bindings)
    }).unwrap();
    assert!(!output.join("web").join(SHADER).exists());

    fixture.scene.entities[0].mesh_surface_shader = Some(me_scene::MeshSurfaceShaderRef {
        guid: Some(meta.guid), path: "assets/Old.wgsl".into(),
    });
    me_scene::save_scene_ron(&fixture.root.join(SCENE), &fixture.scene).unwrap();
    fixture.windows().unwrap();
    run_with_features(&args, |_, features| {
        assert!(features.iter().any(|feature| feature == "surface-shader"));
        Ok(bindings)
    }).unwrap();
    let android = output.join("android");
    fs::create_dir_all(&android).unwrap();
    let cache = web_cook::raw_cache_root(&fixture.root, "AndroidCache").unwrap();
    AndroidPayload::preflight(&fixture.root, None, None).unwrap().stage(&fixture.root, &android, cache).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(output.join("web/mengine-web-manifest.json")).unwrap()).unwrap();
    let index = fs::read_to_string(android.join("asset-index.ron")).unwrap();
    let sidecar = format!("{SHADER}.meta");
    let metadata = meta.encode_bin().unwrap();
    for (path, bytes) in [(SHADER, SOURCE.as_bytes()), (&sidecar, metadata.as_slice())] {
        let hash = blake3::hash(bytes).to_hex().to_string();
        for package in [output.join("win"), output.join("web"), android.clone()] {
            assert_eq!(fs::read(package.join(path)).unwrap(), bytes);
            assert!(!package.join(UNUSED).exists());
        }
        let entry = manifest["files"].as_array().unwrap().iter().find(|file| file["path"] == path).unwrap();
        assert_eq!(entry["blake3"], hash);
        assert_eq!(entry["required"], true);
        assert_eq!(entry["vfs"], true);
        assert!(index.contains(path) && index.contains(&hash));
    }

    args.extend(["--without".into(), "surface-shader".into()]);
    let error = run_with_features(&args, |_, _| -> Result<fn(&Path) -> Result<(), WebBuildError>, _> {
        panic!("compiled with an excluded required feature")
    }).unwrap_err();
    assert_eq!(error.code, "RequiredEngineFeatureExcluded");
}

#[test]
fn mesh_texture_broken_references_fail_before_compilation_or_publication() {
    let f = Fixture::new();
    let fail = || {
        assert!(
            matches!(f.windows(), Err(BuildError::ScenePreflight(error)) if error.code == "MeshTexturePreflightFailed")
        );
        let error = run_with_bindings(&f.args(), |_| -> Result<fn(&Path) -> Result<(), WebBuildError>, _> {
            panic!("compiled before preflight")
        })
        .unwrap_err();
        assert_eq!(error.code, "MeshTexturePreflightFailed");
        let Err(error) = AndroidPayload::preflight(&f.root, None, None) else {
            panic!("invalid image accepted")
        };
        assert_eq!(error.code, "MeshTexturePreflightFailed");
    };
    let sidecar = |path: &str| f.root.join(format!("{path}.meta"));
    fs::copy(sidecar(BASE), sidecar(HINT)).unwrap();
    fail();
    fs::remove_file(sidecar(HINT)).unwrap();
    fs::write(f.root.join(BASE), b"invalid").unwrap();
    fail();
    fs::remove_file(f.root.join(BASE)).unwrap();
    fail();
    assert!(!f.work.path().join("win").exists());
}

#[test]
fn mesh_texture_staging_rechecks_files_and_refuses_conflicting_bytes() {
    let f = Fixture::new();
    let stage = f.work.path().join("stage");
    let scenes = PackageScenes::read(&f.root, true).unwrap();
    let pack = MeshTexturePack::collect(&f.root, scenes.iter()).unwrap();
    let target = stage.join(BASE);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"another producer").unwrap();
    assert!(pack.stage(&f.root, &stage).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"another producer");
    let sidecar = f.root.join(format!("{BASE}.meta"));
    let mut changed = fs::read(&sidecar).unwrap();
    changed.extend_from_slice(b" // external edit\n");
    fs::write(&sidecar, changed).unwrap();
    assert!(pack.stage(&f.root, &f.work.path().join("meta")).is_err());
    let meta = AssetMeta::for_path(BASE, ImporterKind::TextureColor);
    meta.write(&f.root.join(BASE)).unwrap();
    fs::copy(f.root.join(HINT), f.root.join(BASE)).unwrap();
    assert!(pack.stage(&f.root, &f.work.path().join("image")).is_err());
}

#[test]
fn mesh_texture_rebuild_respects_unowned_and_modified_output_files() {
    let mut f = Fixture::new();
    let out = f.work.path().join("win");
    let target = out.join(BASE);
    let sidecar = out.join(format!("{BASE}.meta"));
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    for path in [&target, &sidecar] {
        fs::write(path, b"user").unwrap();
        assert!(f.windows().is_err());
        assert_eq!(fs::read(path).unwrap(), b"user");
        fs::remove_file(path).unwrap();
    }
    f.windows().unwrap();
    f.web().unwrap();
    fs::write(&target, b"local edit").unwrap();
    assert!(f.windows().is_err());
    assert_eq!(fs::read(&target).unwrap(), b"local edit");
    fs::copy(f.root.join(BASE), &target).unwrap();
    let web_image = f.work.path().join("web").join(BASE);
    fs::write(&web_image, b"local web edit").unwrap();
    f.scene.entities.clear();
    me_scene::save_scene_ron(&f.root.join(SCENE), &f.scene).unwrap();
    fs::remove_file(f.root.join(PREFAB)).unwrap();
    fs::remove_file(f.root.join(format!("{PREFAB}.meta"))).unwrap();
    fs::write(&sidecar, b"keep sidecar").unwrap();
    assert!(f.windows().is_err());
    assert_eq!(fs::read(&sidecar).unwrap(), b"keep sidecar");
    assert!(f.web().is_err());
    assert_eq!(fs::read(&web_image).unwrap(), b"local web edit");
    fs::copy(f.root.join(format!("{BASE}.meta")), &sidecar).unwrap();
    fs::write(out.join(DEAD), b"keep me").unwrap();
    f.windows().unwrap();
    assert!(!target.exists() && !sidecar.exists() && !out.join(NORMAL).exists());
    assert_eq!(fs::read(out.join(DEAD)).unwrap(), b"keep me");
}
