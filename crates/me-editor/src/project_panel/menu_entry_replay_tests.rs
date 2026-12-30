//! Project menu replay through workspace hit testing and the production input controller.

use crate::{
    controls::{EditorInputController, hover_name},
    state::{AssetTypeFilter, EditorState, OpenMenu},
    workspace::{find_rect, layout_published_workspace},
};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_project::StagingDir;
use me_ui::{DockNode, DockTab, UiTree, WidgetKind};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use winit::event::{ElementState, MouseButton};

#[path = "menu_entry_replay_tests/asset_commands.rs"]
mod asset_commands;

#[path = "menu_entry_replay_tests/physics_material_2d.rs"]
mod physics_material_2d;

struct Project {
    state: EditorState,
    app: App,
    input: EditorInputController,
    // Keep the directory until the editor has released any open files.
    _stage: StagingDir,
}

impl Project {
    fn new() -> Self {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/editor-wave2/project-menu");
        fs::create_dir_all(&scratch).unwrap();
        let stage = StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
        let assets = stage.path().join("assets");
        let work = assets.join("Work");
        fs::create_dir_all(&work).unwrap();
        let mut state = EditorState::for_project(stage.path().into(), assets);
        state.dock.main = DockNode::Tabs {
            tabs: vec![DockTab::new("project", "Project", true)],
            active: 0,
        };
        state.open_folder(work);
        state.project_zoom = crate::project_panel::ZOOM_MIN;
        Self {
            state,
            app: crate::build_editor_shell_app(true),
            input: EditorInputController::default(),
            _stage: stage,
        }
    }

    fn tree(&mut self) -> UiTree {
        layout_published_workspace(&mut self.app, &self.state, 1440.0, 900.0)
    }

    fn press(&mut self, id: &str, button: MouseButton) {
        let tree = self.tree();
        // Refresh and some Inspector actions have the same ID in the toolbar and menu.
        let rect = tree.iter()
            .map(|(_, node)| node)
            .find(|node| node.name == id && node.parent.and_then(|p| tree.get(p))
                .is_some_and(|parent| parent.name == "ActivePopoverMenu"))
            .map(|node| node.computed_rect)
            .or_else(|| find_rect(&tree, id))
            .unwrap_or_else(|| panic!("missing {id} in {:?}", self.state.open_menu));
        let x = rect.x + rect.width * 0.5;
        let y = rect.y + rect.height * 0.5;
        assert_eq!(hover_name(&tree, x, y), id, "covered Project control {id}");
        self.input
            .handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(
                button,
                edge,
                &tree,
                &mut self.state,
                &mut self.app,
                None,
            );
        }
    }

    fn click(&mut self, id: &str) {
        self.press(id, MouseButton::Left);
    }

    fn assets_create(&mut self) {
        self.click("Menu_Assets");
        self.click("MenuSub_assets-create");
    }

    fn selected(&self, name: &str) -> PathBuf {
        let expected = self._stage.path().join("assets/Work").join(name);
        assert_eq!(
            self.state.selected_asset.as_ref(),
            Some(&expected),
            "{}",
            self.state.status_message
        );
        assert!(
            self.state
                .project_items()
                .iter()
                .any(|entry| entry.path == expected)
        );
        expected
    }

    fn pair(&self, name: &str, importer: ImporterKind) -> (PathBuf, AssetMeta) {
        let path = self.selected(name);
        assert!(path.is_file() && AssetMeta::sidecar_path(&path).is_file());
        let meta = AssetMeta::read(&path, &self.state.rel_path(&path), importer).unwrap();
        assert_eq!(meta.importer, importer);
        assert!(!meta.guid.is_zero());
        (path, meta)
    }

    fn create(&mut self, command: &str, name: &str, kind: ImporterKind) -> PathBuf {
        self.assets_create();
        self.click(command);
        self.pair(name, kind).0
    }

    fn context(&mut self, path: &Path) {
        let i = self
            .state
            .project_items()
            .iter()
            .position(|entry| entry.path == path)
            .unwrap();
        self.press(&format!("ProjItem_{i}"), MouseButton::Right);
        assert_eq!(self.state.open_menu, OpenMenu::ProjectContext);
        assert_eq!(self.state.selected_asset.as_deref(), Some(path));
    }
}

#[test]
fn project_assets_create_folder_preserves_an_existing_folder() {
    let mut ui = Project::new();
    let folder = ui.state.current_dir.join("NewFolder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("original.txt"), b"keep").unwrap();
    ui.assets_create();
    ui.click("AssetCreate_Folder");
    assert!(ui.selected("NewFolder_2").is_dir());
    assert_eq!(fs::read(folder.join("original.txt")).unwrap(), b"keep");
}

fn create_script(ext: &str, command: &str) {
    let mut ui = Project::new();
    let name = format!("NewBehaviour.{ext}");
    let path = ui.create(command, &name, ImporterKind::Script);
    let (original, first) = ui.pair(&name, ImporterKind::Script);
    assert_eq!(ui.state.rename_asset_path.as_ref(), Some(&path));
    let contents = fs::read_to_string(&original).unwrap();
    let root = &ui.state.project_root;
    if ext == "ts" {
        assert!(contents.contains("from \"@mengine/sdk\";"));
        assert!(contents.contains("@component\nexport default class NewBehaviour extends Behaviour"));
        assert!(contents.contains("@serializeField(\"f32\") speed = 1.0;"));
        assert_eq!(fs::read_to_string(root.join("scripts/sdk/mengine.d.ts")).unwrap(), me_scene::project_scripts::declarations());
        assert_eq!(fs::read_to_string(root.join("tsconfig.json")).unwrap(), me_scene::project_scripts::TSCONFIG);
        let schema = me_script::query_script_schema(root, Some(first.guid), "assets/Work/NewBehaviour.ts").unwrap();
        assert_eq!(schema.fields.len(), 1);
        assert_eq!(schema.fields[0].name, "speed");
        assert_eq!(schema.fields[0].default, me_script::ScriptFieldValue::F32(1.0));
    } else {
        assert!(contents.contains("../../scripts/sdk/mengine.d.ts") && contents.contains("export default {"));
        assert!(!root.join("tsconfig.json").exists());
    }
    for text in [
        "speed",
        "onAwake(",
        "onStart(",
        "onUpdate(",
    ] {
        assert!(contents.contains(text), "missing {text} in {name}");
    }

    // Leave inline rename just as the user would before creating a second script.
    ui.escape();
    ui.click("ProjCreateBtn");
    ui.click(command);
    let (second_path, second) = ui.pair(&format!("NewBehaviour_2.{ext}"), ImporterKind::Script);
    assert_ne!(first.guid, second.guid);
    assert_eq!(fs::read_to_string(original).unwrap(), contents);
    assert_eq!(fs::read_to_string(second_path).unwrap(), contents);
}

impl Project {
    fn escape(&mut self) {
        use crate::keyboard::EditorKeyInput;
        for pressed in [true, false] {
            self.input.route_key(
                EditorKeyInput {
                    code: Some(winit::keyboard::KeyCode::Escape),
                    pressed,
                    repeat: false,
                    text: None,
                },
                &mut self.state,
                &mut self.app,
                None,
            );
        }
    }
}

#[test]
fn project_create_javascript_selects_and_renames_a_new_pair() {
    create_script("js", "AssetCreate_Script");
}

#[test]
#[ignore = "requires the TypeScript compiler path in ME_TSC_JS"]
fn project_typed_script_strict_sdk_checks_use_real_menu_output() {
    let mut ui = Project::new();
    let path = ui.create("AssetCreate_TsScript", "NewBehaviour.ts", ImporterKind::Script);
    let root = &ui.state.project_root;
    let helper = path.with_file_name("helper.ts");
    let check = path.with_file_name("check.ts");
    let invoke = || std::process::Command::new("node")
        .arg(std::env::var_os("ME_TSC_JS").expect("path to typescript/lib/tsc.js"))
        .args(["--project", "tsconfig.json", "--pretty", "false"])
        .current_dir(root).output().unwrap();
    fs::write(&check, "import { speed } from './helper';\nexport const value: number = speed;\n").unwrap();
    fs::write(&helper, "export const speed = 'not a number';\n").unwrap();
    let error = invoke();
    let out = String::from_utf8_lossy(&error.stdout);
    assert!(!error.status.success() && out.contains("check.ts(2,14)") && out.contains("TS2322") && out.matches("error TS").count() == 1, "{error:?}");
    fs::write(helper, "export const speed = 10;\n").unwrap();
    let ok = invoke();
    assert!(ok.status.success(), "{ok:?}");
}

#[test]
fn project_create_typescript_selects_and_renames_a_new_pair() {
    create_script("ts", "AssetCreate_TsScript");
}

#[test]
fn project_refresh_script_sdk_from_assets_preserves_custom_files_and_respects_play() {
    let mut ui = Project::new();
    let sdk = ui.state.project_root.join("scripts/sdk/mengine.d.ts");
    let config = ui.state.project_root.join("tsconfig.json");
    ui.state.is_playing = true;
    crate::inspector_panel::script_assets::refresh_sdk(&mut ui.state);
    assert!(!sdk.exists() && !config.exists());
    ui.state.is_playing = false;
    ui.click("Menu_Assets");
    ui.click("AssetRefreshScriptSdkBtn");
    assert_eq!(fs::read_to_string(&sdk).unwrap(), me_scene::project_scripts::declarations());
    assert_eq!(fs::read_to_string(&config).unwrap(), me_scene::project_scripts::TSCONFIG);
    fs::write(&sdk, "// custom declarations\n").unwrap();
    fs::write(&config, "// custom paths\n{}").unwrap();
    ui.click("Menu_Assets");
    ui.click("AssetRefreshScriptSdkBtn");
    assert!(ui.state.console_logs.iter().any(|line| line.level == "WARN" && line.message.contains("Kept scripts/sdk/mengine.d.ts")));
    assert_eq!(fs::read_to_string(sdk).unwrap(), "// custom declarations\n");
    assert_eq!(fs::read_to_string(config).unwrap(), "// custom paths\n{}");
    assert!(!ui.state.scene_dirty);
}

#[test]
fn project_create_typescript_decorated_menu_output_starts_in_play_mode() {
    use me_script::{ScriptComponents, ScriptHost, ScriptSlot};
    let mut ui = Project::new();
    let path = ui.create("AssetCreate_TsScript", "NewBehaviour.ts", ImporterKind::Script);
    let (_, meta) = ui.pair("NewBehaviour.ts", ImporterKind::Script);
    ui.escape();
    let slot = ScriptSlot { slot_id: 1, script_path: ui.state.rel_path(&path), script_guid: Some(meta.guid), ..Default::default() };
    ui.app = crate::build_editor_app(true);
    let owner = ui.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY, me_scene::SceneName("New Behaviour".into()), ScriptComponents::from_slots(vec![slot], 2))).id();
    ui.state.enter_play_mode(&mut ui.app);
    assert!(ui.state.is_playing);
    let dt = ui.app.world.resource::<me_app::Time>().fixed_dt;
    ui.app.tick(dt);
    let status = ui.app.world.get_non_send::<ScriptHost>().unwrap().slot_status(owner, 1).unwrap();
    assert!(status.awake_called && status.currently_enabled && status.start_called && status.fault.is_none(), "{status:?}");
    ui.state.exit_play_mode(&mut ui.app);
    assert!(!ui.state.is_playing && !ui.state.scene_dirty);
}

#[test]
fn typed_data_menu_creates_selects_and_preserves_existing_registrations() {
    let mut ui = Project::new();
    let root = ui.state.project_root.clone();
    fs::write(root.join(me_project::PROJECT_FILE), r#"(name: "Stats", engine_version: "1.0.0", startup_scene: "Scene.mscene.ron")"#).unwrap();
    ui.assets_create();
    ui.click("AssetCreate_DataAsset");
    let first = root.join("assets/Data/NewData.data.json");
    assert_eq!(ui.state.selected_asset.as_deref(), Some(first.as_path()), "{}", ui.state.status_message);
    let original = fs::read(&first).unwrap();
    ui.click("ProjCreateBtn");
    ui.click("AssetCreate_DataAsset");
    let second = root.join("assets/Data/NewData_2.data.json");
    assert_eq!(ui.state.selected_asset.as_deref(), Some(second.as_path()));
    assert_eq!(fs::read(&first).unwrap(), original);
    let rows = me_asset::project_data::typed::catalog(&root).unwrap();
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].guid, rows[1].guid);
    assert_ne!(rows[0].asset.schema, rows[1].asset.schema);
}

#[test]
fn project_create_render_texture_reloads_the_authored_descriptor() {
    let mut ui = Project::new();
    let blocked = ui
        .state
        .current_dir
        .join("New Render Texture.rendertexture.ron");
    let orphan = AssetMeta::sidecar_path(&blocked);
    fs::write(&orphan, b"reserved").unwrap();
    ui.assets_create();
    ui.click("MenuNestedSub_assets-create-rendering");
    ui.click("AssetCreate_RenderTexture");
    let (path, _) = ui.pair(
        "New Render Texture 1.rendertexture.ron",
        ImporterKind::RenderTexture,
    );
    let asset: me_asset::RenderTextureAsset =
        ron::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    asset.validate().unwrap();
    assert_eq!((asset.width, asset.height), (256, 256));
    assert!(asset.has_depth);
    assert_eq!(asset.filter_mode, me_asset::SpriteFilterMode::Linear);
    assert_eq!(fs::read(orphan).unwrap(), b"reserved");
    assert!(!blocked.exists());
}

#[test]
fn material_graph_create_selects_a_shader_pair_and_respects_play_mode() {
    use me_asset::surface_shader::graph::{Graph, read_graph};
    let mut ui = Project::new();
    ui.state.is_playing = true;
    ui.state.create_asset_file("material_graph");
    assert!(!ui.state.current_dir.join("MaterialGraph.wgsl").exists());
    ui.state.is_playing = false;
    ui.assets_create();
    ui.click("MenuNestedSub_assets-create-rendering");
    ui.click("AssetCreate_MaterialGraph");
    let (path, _) = ui.pair("MaterialGraph.wgsl", ImporterKind::Shader);
    assert_eq!(read_graph(&fs::read_to_string(path).unwrap()).unwrap(), Some(Graph::default()));
}

#[test]
fn project_create_material_publishes_the_default_surface_values() {
    #[derive(serde::Deserialize)]
    struct Surface {
        base_color: [f32; 4],
        metallic: f32,
        roughness: f32,
    }
    let mut ui = Project::new();
    let path = ui.create(
        "AssetCreate_Material",
        "NewMaterial.mat.ron",
        ImporterKind::Material,
    );
    let surface: Surface = ron::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(surface.base_color, [0.85, 0.85, 0.88, 1.0]);
    assert_eq!((surface.metallic, surface.roughness), (0.1, 0.45));
}

#[test]
fn project_context_create_string_table_publishes_an_empty_selected_table() {
    let mut ui = Project::new();
    let anchor = ui.state.current_dir.join("anchor.txt");
    fs::write(&anchor, b"keep").unwrap();
    ui.state.refresh_assets();
    ui.context(&anchor);
    ui.click("MenuSub_create");
    ui.click("MenuNestedSub_assets-create-localization");
    ui.click("Menu_CreateStringTable");
    let (path, meta) = ui.pair("NewStringTable.loctable.ron", ImporterKind::StringTable);
    let source =
        me_asset::string_table::StringTableIndex::read(&ui.state.rel_path(&path), &path).unwrap();
    assert_eq!(source.guid, meta.guid);
    assert_eq!(source.table.table_name, "NewStringTable");
    assert!(source.table.entries.is_empty());
    assert_eq!(source.table.next_entry_id, 1);
    assert_eq!(ui.state.rename_asset_path.as_ref(), Some(&path));
    assert_eq!(fs::read(anchor).unwrap(), b"keep");
}

#[test]
fn project_create_shader_writes_the_surface_preview_fragment() {
    let mut ui = Project::new();
    ui.assets_create();
    assert!(ui.tree().iter().any(|(_, node)| matches!(&node.kind,
        WidgetKind::Label { text, .. } if text == "Surface Preview Shader (.wgsl)")));
    ui.click("AssetCreate_Shader");
    let (path, _) = ui.pair("CustomSurface.wgsl", ImporterKind::Shader);
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("@fragment") && text.contains("fn fs_custom("));
}

#[test]
fn project_create_scene_writes_an_empty_document_and_preserves_live_objects() {
    let mut ui = Project::new();
    let marker = ui
        .app
        .world
        .spawn(me_scene::SceneName("Unsaved object".into()))
        .id();
    ui.state.scene_dirty = true;
    let path = ui.create(
        "AssetCreate_Scene",
        "NewScene.mscene.ron",
        ImporterKind::Scene,
    );
    let asset = me_scene::load_scene_ron(&path).unwrap();
    assert_eq!(asset.name, "NewScene");
    assert!(asset.entities.is_empty());
    assert!(ui.state.scene_dirty && ui.app.world.get::<me_scene::SceneName>(marker).is_some());
}

#[test]
fn project_create_2d_scene_writes_an_orthographic_camera_and_listener() {
    let mut ui = Project::new();
    let marker = ui
        .app
        .world
        .spawn(me_scene::SceneName("Unsaved object".into()))
        .id();
    ui.state.scene_dirty = true;
    let path = ui.create(
        "AssetCreate_Scene2D",
        "NewScene2D.mscene.ron",
        ImporterKind::Scene,
    );
    let scene = me_scene::load_scene_ron(&path).unwrap();
    assert_eq!(scene.name, "NewScene2D");
    assert_eq!(scene.entities.len(), 1);
    let camera = &scene.entities[0];
    assert_eq!(camera.name, "Main Camera 2D");
    assert_eq!(camera.translation, [0.0, 0.0, 10.0]);
    assert_eq!(
        camera.camera.as_ref().unwrap().projection,
        me_render::CameraProjection::Orthographic
    );
    assert!(camera.audio_listener.is_some());
    assert!(ui.state.scene_dirty && ui.app.world.get::<me_scene::SceneName>(marker).is_some());
}

#[test]
fn project_create_prefab_publishes_a_resolvable_default_root() {
    let mut ui = Project::new();
    let path = ui.create(
        "AssetCreate_Prefab",
        "NewPrefab.prefab.ron",
        ImporterKind::Prefab,
    );
    let (_, meta) = ui.pair("NewPrefab.prefab.ron", ImporterKind::Prefab);
    let index = me_asset::PrefabAssetIndex::scan(&ui.state.project_root).unwrap();
    assert_eq!(
        index
            .resolve_strict(Some(meta.guid), &ui.state.rel_path(&path))
            .unwrap()
            .path,
        path
    );
    let prefab = me_scene::load_scene_ron(&path).unwrap();
    assert_eq!(prefab.entities.len(), 1);
    let root = &prefab.entities[0];
    assert_eq!(root.name, "NewPrefab");
    assert_eq!(root.translation, [0.0; 3]);
    assert_eq!(root.scale, [1.0; 3]);
}

#[test]
fn project_create_physics_material_loads_valid_contact_coefficients() {
    let mut ui = Project::new();
    let path = ui.create(
        "AssetCreate_PhysMat",
        "NewPhysicsMaterial.physmat.ron",
        ImporterKind::Raw,
    );
    let material: me_physics::PhysicsMaterial3D =
        ron::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert!(material.is_valid());
    assert_eq!(
        (
            material.dynamic_friction,
            material.static_friction,
            material.bounciness
        ),
        (0.6, 0.6, 0.1)
    );
}

#[test]
fn project_create_timeline_loads_a_four_second_empty_loop() {
    let mut ui = Project::new();
    let path = ui.create(
        "AssetCreate_Timeline",
        "NewTimeline.timeline.ron",
        ImporterKind::Raw,
    );
    let clip: me_anim::TimelinePlayer = ron::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(clip.duration, 4.0);
    assert!(
        clip.looping
            && clip.translation_keys.is_empty()
            && clip.rotation_keys.is_empty()
            && clip.scale_keys.is_empty()
    );
    assert_eq!(clip.curve_mode, me_anim::CurveInterpMode::Smooth);
}

#[test]
fn project_create_animation_clip_publishes_a_default_clip_and_enters_rename() {
    let mut ui = Project::new();
    ui.click("ProjCreateBtn");
    ui.click("MenuSub_assets-create-animation");
    ui.click("ProjCreate_Anim2dClip");
    let (path, _) = ui.pair("NewAnimation2D.anim2d.ron", ImporterKind::Animation2DClip);
    let (clip, diagnostics) =
        me_anim::anim2d::AnimationClip2D::from_ron(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(clip, me_anim::anim2d::AnimationClip2D::default());
    assert!(diagnostics.is_empty());
    assert_eq!(ui.state.rename_asset_path.as_ref(), Some(&path));
}

#[test]
fn project_create_animation_clip_explains_the_play_mode_guard() {
    let mut ui = Project::new();
    ui.state.is_playing = true;
    ui.click("ProjCreateBtn");
    ui.click("MenuSub_assets-create-animation");
    let tree = ui.tree();
    assert!(find_rect(&tree, "ProjCreate_Anim2dClip").is_none());
    let disabled = tree
        .iter()
        .find_map(|(_, node)| {
            if !node.name.contains("_Disabled_") {
                return None;
            }
            let labels: Vec<&str> = node
                .children
                .iter()
                .filter_map(|child| match &tree.get(*child)?.kind {
                    WidgetKind::Label { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            (labels.contains(&"Animation 2D Clip") && labels.contains(&"Read-only while playing"))
                .then(|| node.name.clone())
        })
        .expect("a disabled animation clip row with its reason");
    ui.click(&disabled);
    assert_eq!(fs::read_dir(&ui.state.current_dir).unwrap().count(), 0);
}

#[test]
fn project_context_duplicate_uses_the_right_clicked_asset_and_renews_its_guid() {
    let mut ui = Project::new();
    let source = ui.create(
        "AssetCreate_Material",
        "NewMaterial.mat.ron",
        ImporterKind::Material,
    );
    let original = fs::read(&source).unwrap();
    let original_meta = fs::read(AssetMeta::sidecar_path(&source)).unwrap();
    let (_, identity) = ui.pair("NewMaterial.mat.ron", ImporterKind::Material);
    // Start with a different selection to catch a context click acting on a stale asset.
    ui.create(
        "AssetCreate_PhysMat",
        "NewPhysicsMaterial.physmat.ron",
        ImporterKind::Raw,
    );
    ui.context(&source);
    ui.click("AssetDupBtn");
    let (copy, meta) = ui.pair("NewMaterial_Copy1.mat.ron", ImporterKind::Material);
    assert_eq!(fs::read(&copy).unwrap(), original);
    assert_ne!(identity.guid, meta.guid);
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(
        fs::read(AssetMeta::sidecar_path(&source)).unwrap(),
        original_meta
    );
}

const FILTER_FILES: &[&str] = &[
    "mesh.obj",
    "sky.dds",
    "hero.png",
    "normal.png",
    "first-import.png",
    "level.mscene.ron",
    "metal.mat.ron",
    "Rubber.pmat2d.ron",
    "script.ts",
    "face.ttf",
    "ui.loctable.ron",
    "cue.wav",
    "readme.txt",
];

fn filter_project() -> Project {
    let mut ui = Project::new();
    let folder = &ui.state.current_dir;
    // Rows are classified from the Project catalog and import metadata. No decoder is invoked.
    for name in FILTER_FILES {
        let path = folder.join(name);
        if path.extension().is_some_and(|ext| ext == "png") {
            image::RgbaImage::from_pixel(1, 1, image::Rgba([32, 64, 96, 255]))
                .save(path)
                .unwrap();
        } else {
            fs::write(path, b"catalog fixture").unwrap();
        }
    }
    for (name, importer) in [
        ("hero.png", ImporterKind::Sprite),
        ("normal.png", ImporterKind::TextureNormal),
    ] {
        let path = folder.join(name);
        AssetMeta::for_path(&ui.state.rel_path(&path), importer)
            .write(&path)
            .unwrap();
    }
    // An otherwise matching file in a sibling directory must stay outside the search scope.
    fs::write(ui.state.assets_root.join("other.obj"), b"v 0 0 0").unwrap();
    ui.state.refresh_assets();
    ui
}

fn filter_results(ui: &mut Project, filter: AssetTypeFilter, expected: &[&str]) {
    ui.click("ProjTypeFilterBtn");
    assert_eq!(ui.state.open_menu, OpenMenu::ProjectTypeFilter);
    ui.click(&format!("ProjType_{}", filter.label()));
    assert_eq!(ui.state.project_type_filter, filter);
    assert_eq!(ui.state.open_menu, OpenMenu::None);
    let items = ui.state.project_items();
    let actual: BTreeSet<&str> = items.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(actual, expected.iter().copied().collect());
    let tree = ui.tree();
    for i in 0..expected.len() {
        assert!(find_rect(&tree, &format!("ProjItem_{i}")).is_some());
    }
    assert!(find_rect(&tree, &format!("ProjItem_{}", expected.len())).is_none());
}

#[test]
fn project_type_all_restores_the_current_folder_after_filtering() {
    let mut ui = filter_project();
    filter_results(&mut ui, AssetTypeFilter::Models, &["mesh.obj"]);
    filter_results(&mut ui, AssetTypeFilter::All, FILTER_FILES);
}

#[test]
fn project_type_models_excludes_sibling_folders() {
    filter_results(
        &mut filter_project(),
        AssetTypeFilter::Models,
        &["mesh.obj"],
    );
}

#[test]
fn project_type_textures_includes_sprites_normal_maps_and_dds() {
    filter_results(
        &mut filter_project(),
        AssetTypeFilter::Textures,
        &["hero.png", "normal.png", "first-import.png", "sky.dds"],
    );
}

#[test]
fn project_type_sprites_excludes_explicit_non_sprite_importers() {
    filter_results(
        &mut filter_project(),
        AssetTypeFilter::Sprites,
        &["hero.png", "first-import.png"],
    );
}

#[test]
fn project_type_scenes_finds_compound_scene_files() {
    filter_results(
        &mut filter_project(),
        AssetTypeFilter::Scenes,
        &["level.mscene.ron"],
    );
}

#[test]
fn project_type_materials_finds_compound_material_files() {
    filter_results(
        &mut filter_project(),
        AssetTypeFilter::Materials,
        &["metal.mat.ron", "Rubber.pmat2d.ron"],
    );
}

#[test]
fn project_type_scripts_finds_typescript() {
    filter_results(
        &mut filter_project(),
        AssetTypeFilter::Scripts,
        &["script.ts"],
    );
}

#[test]
fn project_type_fonts_finds_font_files() {
    filter_results(&mut filter_project(), AssetTypeFilter::Fonts, &["face.ttf"]);
}

#[test]
fn project_type_localization_finds_string_tables() {
    filter_results(
        &mut filter_project(),
        AssetTypeFilter::Localization,
        &["ui.loctable.ron"],
    );
}

#[test]
fn project_type_audio_finds_audio_files() {
    filter_results(&mut filter_project(), AssetTypeFilter::Audio, &["cue.wav"]);
}

#[test]
fn project_texture_filters_include_all_color_texture_file_types_in_their_scope() {
    let mut ui = Project::new();
    ui.state.project_two_column = true;
    let local = ["image.bmp", "surface.TGA", "lighting.exr"];
    for name in local {
        let path = ui.state.current_dir.join(name);
        fs::write(&path, b"catalog fixture").unwrap();
        AssetMeta::for_path(&ui.state.rel_path(&path), ImporterKind::TextureColor)
            .write(&path)
            .unwrap();
    }
    let sibling = ui.state.assets_root.join("environment.tga");
    fs::write(&sibling, b"catalog fixture").unwrap();
    AssetMeta::for_path(&ui.state.rel_path(&sibling), ImporterKind::TextureColor)
        .write(&sibling)
        .unwrap();
    fs::write(ui.state.current_dir.join("readme.txt"), b"exclude me").unwrap();
    ui.state.refresh_assets();
    filter_results(&mut ui, AssetTypeFilter::Textures, &local);

    ui.click("ProjTypeFilterBtn");
    ui.click("ProjType_All");
    ui.click("Fav_Textures");
    assert_eq!(
        ui.state.project_favorite,
        Some(crate::state::AssetFavorite::AllTextures)
    );
    let items = ui.state.project_items();
    let result: BTreeSet<&str> = items.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(
        result,
        [
            "image.bmp",
            "surface.TGA",
            "lighting.exr",
            "environment.tga"
        ]
        .into_iter()
        .collect()
    );
}
