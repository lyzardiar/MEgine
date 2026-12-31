use super::*;
use crate::{
    android_payload::AndroidPayload,
    build_cmd::{BuildError, build_project},
    surface_shader_pack::SurfaceShaderPack,
    toolchain_check::{BINDINGS_JS, BINDINGS_WASM},
    web_cook,
};
use me_asset::{
    AssetMeta, ImporterKind,
    surface_shader::{
        Index, Program,
        graph::{
            CustomFunctionSpec, CustomPort, Graph, Kind, Link, MemorySubGraphResolver, Node, Port,
            SubGraphAsset, compile_graph, compile_graph_with,
        },
    },
};
use me_scene::{MeshSurfaceShaderRef, SCENE_SCHEMA_VERSION, SceneAsset};
use std::sync::Arc;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const INNER_SUB: &str = "assets/shaders/Inner.mgraph.ron";
const OUTER_SUB: &str = "assets/shaders/Outer.mgraph.ron";
const ORPHAN_SUB: &str = "assets/shaders/Orphan.mgraph.ron";
const SHADER: &str = "assets/shaders/Graph.wgsl";

struct Fixture {
    work: me_project::StagingDir,
    root: PathBuf,
    scene: SceneAsset,
}

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/surface-shader-pack");
        fs::create_dir_all(&base).unwrap();
        let work = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
        let root = work.path().join("source");
        fs::create_dir_all(root.join("assets/scenes")).unwrap();
        fs::create_dir_all(root.join("assets/shaders")).unwrap();
        let mut scene: SceneAsset = ron::from_str(
            r#"(schema_version:57,name:"Surface",entities:[(
                stable_id:1,name:"Mesh",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)
            )])"#,
        ).unwrap();
        scene.schema_version = SCENE_SCHEMA_VERSION;
        scene.entities[0].mesh = Some(me_scene::format::SerializedMeshRenderer::from(
            &me_render::MeshRenderer::default(),
        ));
        let meta = AssetMeta::for_path(SCENE, ImporterKind::Scene);
        meta.write(&root.join(SCENE)).unwrap();
        let entry = me_project::ProjectSceneEntry { guid: meta.guid, path: SCENE.into(), enabled: true };
        fs::write(
            root.join(me_project::PROJECT_FILE),
            format!(
                r#"(name:"Surface",engine_version:"2.0.0-alpha.0",startup_scene:"{SCENE}",scenes:Some({}))"#,
                ron::to_string(&vec![entry]).unwrap()
            ),
        ).unwrap();
        me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
        Self { work, root, scene }
    }

    fn write_asset(&self, path: &str, bytes: &[u8]) -> AssetMeta {
        let full = self.root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(&full, bytes).unwrap();
        AssetMeta::for_path(path, ImporterKind::Shader).write(&full).unwrap();
        AssetMeta::read(&full, path, ImporterKind::Shader).unwrap()
    }

    fn bind_shader(&mut self, meta: &AssetMeta) {
        self.scene.entities[0].mesh_surface_shader = Some(MeshSurfaceShaderRef {
            guid: Some(meta.guid),
            path: "assets/Old.wgsl".into(),
        });
        me_scene::save_scene_ron(&self.root.join(SCENE), &self.scene).unwrap();
    }

    fn windows(&self) -> Result<(), BuildError> {
        build_project(
            &self.root,
            &self.work.path().join("win"),
            AudioMixerPack::preflight(&self.root).unwrap(),
        ).map(|_| ())
    }

    fn web(&self) -> Result<(), WebBuildError> {
        let args = vec![
            self.root.to_string_lossy().into_owned(),
            "--target".into(), "web-wasm".into(),
            "--debug".into(),
            "--preset".into(), "minimal-scene".into(),
            "--out".into(), self.work.path().join("web").to_string_lossy().into_owned(),
        ];
        run_with_features(&args, |_, features| {
            assert!(features.iter().any(|f| f == "surface-shader"));
            Ok(|stage: &Path| {
                fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
                fs::write(stage.join(BINDINGS_WASM), b"\0asm\x01\0\0\0").map_err(WebBuildError::io)?;
                fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)
            })
        })
    }
}

fn node(id: u32, kind: Kind) -> Node { Node { id, at: [0.0, 0.0], kind } }
fn link(from: u32, to: u32, input: u8) -> Link { Link { from, to, input } }

#[test]
fn custom_function_material_graph_stages_in_native_and_web_packages() {
    let mut f = Fixture::new();
    let graph = Graph {
        nodes: vec![
            node(1, Kind::Color([0.3, 0.5, 0.8])),
            node(2, Kind::Float(4.0)),
            node(3, Kind::Custom(CustomFunctionSpec::posterize_preset())),
            node(4, Kind::Pbr),
        ],
        links: vec![link(1, 3, 0), link(2, 3, 1), link(3, 4, 0)],
        ..Default::default()
    };
    let compiled = compile_graph(&graph).unwrap();
    let meta = f.write_asset(SHADER, compiled.source.as_bytes());
    f.bind_shader(&meta);

    let pack = SurfaceShaderPack::collect(&f.root, [(Path::new(SCENE), &f.scene)]).unwrap();
    let stage = f.work.path().join("stage");
    let hashes = pack.stage(&f.root, &stage).unwrap();
    assert_eq!(hashes.len(), 2);
    assert_eq!(fs::read_to_string(stage.join(SHADER)).unwrap(), compiled.source);
    assert_eq!(fs::read(stage.join(format!("{SHADER}.meta"))).unwrap(), meta.encode_bin().unwrap());

    f.windows().unwrap();
    f.web().unwrap();
    let program = Program::compile(&fs::read_to_string(f.work.path().join("win").join(SHADER)).unwrap()).unwrap();
    assert_eq!(program.key(), compiled.program.key());
}

#[test]
fn nested_subgraphs_stage_transitively_exclude_orphans_and_load_from_vfs() {
    let mut f = Fixture::new();
    let inner = SubGraphAsset {
        schema_version: 1,
        name: "InnerColor".into(),
        inputs: vec![CustomPort { name: "Factor".into(), port: Port::Float }],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraphInput(0)),
            node(2, Kind::Color([0.2, 0.6, 0.9])),
            node(3, Kind::Scale),
            node(4, Kind::SubGraphOutput),
        ],
        links: vec![link(2, 3, 0), link(1, 3, 1), link(3, 4, 0)],
    };
    let inner_meta = f.write_asset(INNER_SUB, inner.to_ron().unwrap().as_bytes());
    let orphan_meta = f.write_asset(ORPHAN_SUB, inner.to_ron().unwrap().as_bytes());
    assert!(crate::surface_shader_pack::is_file(Path::new(ORPHAN_SUB)));
    assert!(crate::surface_shader_pack::is_file(Path::new(&format!("{ORPHAN_SUB}.meta"))));

    let outer = SubGraphAsset {
        schema_version: 1,
        name: "OuterWrap".into(),
        inputs: vec![CustomPort { name: "Factor".into(), port: Port::Float }],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraphInput(0)),
            node(2, Kind::SubGraph(inner.reference(Some(inner_meta.guid), INNER_SUB, String::new()))),
            node(3, Kind::SubGraphOutput),
        ],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
    };
    let outer_meta = f.write_asset(OUTER_SUB, outer.to_ron().unwrap().as_bytes());

    let mut resolver = MemorySubGraphResolver::new();
    resolver.insert(INNER_SUB, Some(inner_meta.guid), &inner).unwrap();
    resolver.insert(OUTER_SUB, Some(outer_meta.guid), &outer).unwrap();
    let graph = Graph {
        nodes: vec![
            node(1, Kind::Float(0.7)),
            node(2, Kind::SubGraph(outer.reference(Some(outer_meta.guid), OUTER_SUB, String::new()))),
            node(3, Kind::Pbr),
        ],
        links: vec![link(1, 2, 0), link(2, 3, 0)],
        ..Default::default()
    };
    let compiled = compile_graph_with(&graph, Some(&resolver)).unwrap();
    let shader_meta = f.write_asset(SHADER, compiled.source.as_bytes());
    f.bind_shader(&shader_meta);

    let pack = SurfaceShaderPack::collect(&f.root, [(Path::new(SCENE), &f.scene)]).unwrap();
    f.windows().unwrap();
    f.web().unwrap();
    let android = f.work.path().join("android");
    fs::create_dir_all(&android).unwrap();
    let cache = web_cook::raw_cache_root(&f.root, "AndroidCache").unwrap();
    AndroidPayload::preflight(&f.root, None, None).unwrap().stage(&f.root, &android, cache).unwrap();

    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(f.work.path().join("web/mengine-web-manifest.json")).unwrap()).unwrap();
    let apk_index = fs::read_to_string(android.join("asset-index.ron")).unwrap();
    let expected_files = [
        (SHADER, compiled.source.as_bytes().to_vec()),
        (OUTER_SUB, fs::read(f.root.join(OUTER_SUB)).unwrap()),
        (INNER_SUB, fs::read(f.root.join(INNER_SUB)).unwrap()),
    ];
    let expected_metas = [
        (format!("{SHADER}.meta"), shader_meta.encode_bin().unwrap()),
        (format!("{OUTER_SUB}.meta"), outer_meta.encode_bin().unwrap()),
        (format!("{INNER_SUB}.meta"), inner_meta.encode_bin().unwrap()),
    ];

    for output in [f.work.path().join("win"), f.work.path().join("web"), android] {
        assert!(!output.join(ORPHAN_SUB).exists());
        assert!(!output.join(format!("{ORPHAN_SUB}.meta")).exists());
        assert_ne!(orphan_meta.guid, inner_meta.guid);
        let mount = Arc::new(me_platform::MemoryMount::new());
        for (path, bytes) in expected_files.iter().map(|(p, b)| (p.to_string(), b)).chain(expected_metas.iter().map(|(p, b)| (p.clone(), b))) {
            let actual = fs::read(output.join(&path)).unwrap();
            assert_eq!(&actual, bytes);
            let hash = blake3::hash(bytes).to_hex().to_string();
            let entry = manifest["files"].as_array().unwrap().iter().find(|row| row["path"] == path).unwrap();
            assert_eq!(entry["blake3"], hash);
            assert_eq!(entry["vfs"], true);
            assert!(apk_index.contains(&path) && apk_index.contains(&hash));
            mount.insert(&path, actual).unwrap();
        }
        let mut vfs = me_platform::Vfs::new();
        vfs.mount(0, mount);
        let paths = vfs.list_paths().unwrap();
        let index = Index::from_vfs(&vfs, paths).unwrap();
        let loaded = index.resolve(Some(shader_meta.guid), "assets/Old.wgsl").unwrap();
        assert_eq!(loaded.program.key(), compiled.program.key());
        assert_eq!(loaded.dependencies.len(), 2);
    }

    let mut tampered = inner;
    tampered.name = "ChangedInner".into();
    fs::write(f.root.join(INNER_SUB), tampered.to_ron().unwrap()).unwrap();
    let err = pack.stage(&f.root, &f.work.path().join("tampered-stage")).unwrap_err();
    assert!(err.contains("Surface subgraph changed after preflight"), "{err}");
}

#[test]
fn missing_and_cyclic_subgraphs_fail_in_collect_preflight() {
    let mut f = Fixture::new();
    let missing_sub = SubGraphAsset::default();
    let missing_ref = missing_sub.reference(None, "assets/shaders/Missing.mgraph.ron", String::new());
    let mut resolver = MemorySubGraphResolver::new();
    resolver.insert("assets/shaders/Missing.mgraph.ron", None, &missing_sub).unwrap();
    let graph = Graph {
        nodes: vec![
            node(1, Kind::Color([1.0, 1.0, 1.0])),
            node(2, Kind::Float(1.0)),
            node(3, Kind::SubGraph(missing_ref)),
            node(4, Kind::Pbr),
        ],
        links: vec![link(1, 3, 0), link(2, 3, 1), link(3, 4, 0)],
        ..Default::default()
    };
    let compiled = compile_graph_with(&graph, Some(&resolver)).unwrap();
    let meta = f.write_asset(SHADER, compiled.source.as_bytes());
    f.bind_shader(&meta);

    let err = SurfaceShaderPack::collect(&f.root, [(Path::new(SCENE), &f.scene)]).unwrap_err();
    assert_eq!(err.code, "SurfaceShaderPreflightFailed");
    assert!(err.to_string().contains("Missing"), "{err}");

    let a_path = "assets/shaders/A.mgraph.ron";
    let b_path = "assets/shaders/B.mgraph.ron";
    let stub = SubGraphAsset {
        schema_version: 1,
        name: "Stub".into(),
        inputs: vec![],
        output: Port::Rgb,
        nodes: vec![node(1, Kind::Color([1.0, 0.0, 0.0])), node(2, Kind::SubGraphOutput)],
        links: vec![link(1, 2, 0)],
    };
    let a = SubGraphAsset {
        schema_version: 1,
        name: "A".into(),
        inputs: vec![],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraph(stub.reference(None, b_path, String::new()))),
            node(2, Kind::SubGraphOutput),
        ],
        links: vec![link(1, 2, 0)],
    };
    let b = SubGraphAsset {
        schema_version: 1,
        name: "B".into(),
        inputs: vec![],
        output: Port::Rgb,
        nodes: vec![
            node(1, Kind::SubGraph(stub.reference(None, a_path, String::new()))),
            node(2, Kind::SubGraphOutput),
        ],
        links: vec![link(1, 2, 0)],
    };
    f.write_asset(a_path, a.to_ron().unwrap().as_bytes());
    f.write_asset(b_path, b.to_ron().unwrap().as_bytes());
    let mut cycle_resolver = MemorySubGraphResolver::new();
    cycle_resolver.insert(a_path, None, &stub).unwrap();
    let cycle_graph = Graph {
        nodes: vec![node(1, Kind::SubGraph(stub.reference(None, a_path, String::new()))), node(2, Kind::Pbr)],
        links: vec![link(1, 2, 0)],
        ..Default::default()
    };
    let compiled_cycle = compile_graph_with(&cycle_graph, Some(&cycle_resolver)).unwrap();
    let cycle_meta = f.write_asset("assets/shaders/Cycle.wgsl", compiled_cycle.source.as_bytes());
    f.bind_shader(&cycle_meta);

    let err = SurfaceShaderPack::collect(&f.root, [(Path::new(SCENE), &f.scene)]).unwrap_err();
    assert_eq!(err.code, "SurfaceShaderPreflightFailed");
    assert!(err.to_string().to_ascii_lowercase().contains("cycle"), "{err}");
}
