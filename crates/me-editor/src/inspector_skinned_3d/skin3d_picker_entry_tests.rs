use super::*;
use crate::{keyboard::EditorKeyInput, menu_engine::MenuEntry, state::AssetTypeFilter};
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::Entity;
use winit::keyboard::KeyCode;

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 750.0;
const PAGE_HEIGHT: f32 = 165.0;

struct Editor {
    app: App,
    state: EditorState,
    input: EditorInputController,
    entity: Entity,
}

impl Editor {
    fn new(project: &Path, binding: &SerializedSkinnedMesh3D) -> Self {
        let assets = project.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let mut app = crate::build_editor_app(true);
        let entity = Self::spawn(&mut app, binding);
        let mut state = EditorState::for_project(project.to_owned(), assets);
        state.select_entity(Some(entity), &app);
        state.focus_panel = FocusPanel::Inspector;
        Self {
            app,
            state,
            input: EditorInputController::default(),
            entity,
        }
    }

    fn spawn(app: &mut App, binding: &SerializedSkinnedMesh3D) -> Entity {
        app.world
            .spawn((
                SkinnedMesh3D::from(binding),
                MeshRenderer::default(),
                SceneName("Arm".into()),
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
            ))
            .id()
    }

    fn binding(&self, entity: Entity) -> SerializedSkinnedMesh3D {
        self.app.world.get::<SkinnedMesh3D>(entity).unwrap().into()
    }

    fn form(&mut self, menu_height: f32) -> UiTree {
        let mut tree = inspector(&self.app, &self.state, WIDTH, HEIGHT);
        let root = tree.root().unwrap();
        crate::menus::attach_active_popover(
            &mut tree,
            root,
            &mut self.app,
            &self.state,
            WIDTH,
            menu_height,
        );
        tree.compute_layout(WIDTH, HEIGHT);
        tree
    }

    fn click(&mut self, id: &str, menu_height: f32) {
        let tree = if self.state.open_menu == OpenMenu::None
            && matches!(id, "CompMenu_SkinnedMesh3D" | "Slot_Skin3dModel")
        {
            // The material preview drawer intentionally clips the scroll body.
            reveal(&mut self.app, &mut self.state, id, WIDTH, HEIGHT)
        } else {
            self.form(menu_height)
        };
        click(
            &tree,
            &mut self.input,
            &mut self.state,
            &mut self.app,
            id,
            0.5,
        );
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(
                EditorKeyInput {
                    code: Some(code),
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

    fn model_choice(&self, path: &Path, height: f32) -> Option<String> {
        self.choice(&self.state.rel_path(path), height)
    }

    fn choice(&self, label: &str, height: f32) -> Option<String> {
        let (_, entries) = crate::skinning_3d::picker_entries(&self.state, &self.app, height)?;
        entries.into_iter().find_map(|entry| match entry {
            MenuEntry::Item {
                id,
                label: text,
                enabled: true,
                ..
            } if text == label => Some(id),
            _ => None,
        })
    }

    fn activate_edge(&mut self, key: KeyCode, expected: &str) {
        assert!(find_rect(&self.form(PAGE_HEIGHT), expected).is_some());
        self.key(key);
        assert_eq!(self.state.menu_navigation.focus.as_deref(), Some(expected));
        self.key(KeyCode::Enter);
    }
}

#[test]
fn skin3d_component_menu_locate_and_importer_follow_the_locked_entity() {
    let project = stage();
    let path = model(project.path(), "Original", 1.0);
    let original = SerializedSkinnedMesh3D {
        model_path: "assets/Original.gltf".into(),
        ..Default::default()
    };
    let mut editor = Editor::new(project.path(), &original);
    let other = editor
        .app
        .world
        .spawn((SceneName("Other".into()), LocalTransform::IDENTITY))
        .id();
    editor.state.locked_entity = Some(editor.entity);
    editor.state.inspector_locked = true;
    editor.state.select_entity(Some(other), &editor.app);
    editor.state.project_search = "other result".into();
    editor.state.project_type_filter = AssetTypeFilter::Audio;

    editor.click("CompMenu_SkinnedMesh3D", HEIGHT);
    editor.click("Btn_Skin3dLocate", HEIGHT);
    assert_eq!(editor.state.selected_asset.as_deref(), Some(path.as_path()));
    assert_eq!(editor.state.current_dir.as_path(), path.parent().unwrap());
    assert!(editor.state.project_search.is_empty());
    assert_eq!(editor.state.project_type_filter, AssetTypeFilter::All);
    assert_eq!(editor.state.focus_panel, FocusPanel::Inspector);
    assert!(editor.state.script_ui.project_reveal.get());
    assert_eq!(editor.state.inspected_entity(), Some(editor.entity));
    assert!(editor.state.inspector_locked);

    editor.click("CompMenu_SkinnedMesh3D", HEIGHT);
    editor.state.insp_scroll = 10.0;
    editor.click("Btn_Skin3dInspect", HEIGHT);
    assert_eq!(editor.state.selected_asset.as_deref(), Some(path.as_path()));
    assert_eq!(editor.state.focus_panel, FocusPanel::Project);
    assert!(!editor.state.inspector_locked);
    assert_eq!(editor.state.locked_entity, None);
    assert_eq!(editor.state.insp_scroll, 0.0);
    assert!(find_rect(&editor.form(HEIGHT), "GlbTab_0").is_some());
    assert_eq!(editor.binding(editor.entity), original);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);
}

#[test]
fn skin3d_model_reveal_failure_preserves_project_focus_and_lock() {
    let project = stage();
    let binding = SerializedSkinnedMesh3D {
        model_path: "assets/Missing.gltf".into(),
        ..Default::default()
    };
    let mut editor = Editor::new(project.path(), &binding);
    editor.state.focus_panel = FocusPanel::Project;
    editor.state.inspector_locked = true;
    editor.state.locked_entity = Some(editor.entity);
    editor.state.insp_scroll = 8.0;

    for (key, expected) in [
        (KeyCode::End, "Btn_Skin3dInspect"),
        (KeyCode::Home, "Btn_Skin3dLocate"),
    ] {
        assert!(control_actions::handle_unity_command(
            "CompMenu_SkinnedMesh3D",
            &mut editor.state,
            &mut editor.app,
            None,
        ));
        assert!(find_rect(&editor.form(HEIGHT), expected).is_some());
        editor.key(key);
        if key == KeyCode::Home {
            editor.key(KeyCode::ArrowDown);
        }
        assert_eq!(
            editor.state.menu_navigation.focus.as_deref(),
            Some(expected)
        );
        editor.key(KeyCode::Enter);
        assert!(editor.state.inspector_locked);
        assert_eq!(editor.state.inspected_entity(), Some(editor.entity));
        assert_eq!(editor.state.focus_panel, FocusPanel::Project);
        assert_eq!(editor.state.insp_scroll, 8.0);
        assert_eq!(editor.state.selected_asset, None);
        assert!(editor.state.console_logs.back().is_some_and(|entry| {
            entry.level == "WARN" && entry.message.contains("assets/Missing.gltf")
        }));
        assert_eq!(editor.binding(editor.entity), binding);
    }
}

#[test]
fn skin3d_rebind_picker_checks_model_identity_skin_and_scene_history() {
    let project = stage();
    let vanished = model(project.path(), "AVanished", 1.0);
    let skinned = model(project.path(), "Replacement", 1.0);
    let meta = AssetMeta::for_path("assets/Replacement.gltf", ImporterKind::GltfMesh);
    meta.write(&skinned).unwrap();
    let prop = model(project.path(), "Static", 1.0);
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&prop).unwrap()).unwrap();
    json.as_object_mut().unwrap().remove("skins");
    json["nodes"][0].as_object_mut().unwrap().remove("skin");
    let attributes = json["meshes"][0]["primitives"][0]["attributes"]
        .as_object_mut()
        .unwrap();
    attributes.remove("JOINTS_0");
    attributes.remove("WEIGHTS_0");
    std::fs::write(&prop, serde_json::to_vec(&json).unwrap()).unwrap();
    let original = SerializedSkinnedMesh3D {
        model_path: "assets/Missing.gltf".into(),
        clip_name: "Move".into(),
        initial_time: 0.25,
        ..Default::default()
    };
    let mut editor = Editor::new(project.path(), &original);
    editor.click("CompMenu_SkinnedMesh3D", HEIGHT);
    editor.form(HEIGHT);
    editor.key(KeyCode::Home);
    assert_eq!(
        editor.state.menu_navigation.focus.as_deref(),
        Some("SkinMenu_Rebind")
    );
    editor.key(KeyCode::Enter);
    assert_eq!(editor.state.open_menu, OpenMenu::Skin3dPicker);
    let cancelled_choice = editor.model_choice(&skinned, HEIGHT).unwrap();
    assert_eq!(editor.binding(editor.entity), original);
    let cancelled_tree = editor.form(HEIGHT);
    editor.key(KeyCode::Escape);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    click(
        &cancelled_tree,
        &mut editor.input,
        &mut editor.state,
        &mut editor.app,
        &cancelled_choice,
        0.5,
    );
    assert_eq!(editor.binding(editor.entity), original);

    editor.click("CompMenu_SkinnedMesh3D", HEIGHT);
    editor.click("SkinMenu_Rebind", HEIGHT);
    let stale_choice = editor.model_choice(&vanished, HEIGHT).unwrap();
    let stale_tree = editor.form(HEIGHT);
    std::fs::remove_file(vanished).unwrap();
    editor.state.refresh_assets();
    click(
        &stale_tree,
        &mut editor.input,
        &mut editor.state,
        &mut editor.app,
        &stale_choice,
        0.5,
    );
    assert_eq!(editor.binding(editor.entity), original);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);

    editor.click("Slot_Skin3dModel", HEIGHT);
    let no_skin = editor.model_choice(&prop, HEIGHT).unwrap();
    editor.click(&no_skin, HEIGHT);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert_eq!(editor.binding(editor.entity), original);
    assert!(
        editor
            .state
            .console_logs
            .iter()
            .any(|entry| entry.level == "ERR"
                && entry.message.contains("model has no matching skin"))
    );
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);

    editor.click("Slot_Skin3dModel", HEIGHT);
    let another = Editor::spawn(&mut editor.app, &original);
    let choice = editor.model_choice(&skinned, HEIGHT).unwrap();
    let stale_tree = editor.form(HEIGHT);
    editor.state.select_entity(Some(another), &editor.app);
    click(
        &stale_tree,
        &mut editor.input,
        &mut editor.state,
        &mut editor.app,
        &choice,
        0.5,
    );
    assert_eq!(editor.binding(another), original);
    assert_eq!(editor.binding(editor.entity), original);

    editor.state.select_entity(Some(editor.entity), &editor.app);
    editor.click("Slot_Skin3dModel", HEIGHT);
    let choice = editor.model_choice(&skinned, HEIGHT).unwrap();
    editor.click(&choice, HEIGHT);
    let rebound = editor.binding(editor.entity);
    assert_eq!(rebound.model_path, "assets/Replacement.gltf");
    assert_eq!(rebound.model_guid, Some(meta.guid));
    assert_eq!(rebound.initial_time, 0.25);
    let palette = editor.app.world.get::<SkinMatrices>(editor.entity).unwrap();
    assert!((palette.palette[0].cols[3][0] - 0.25).abs() < 1e-4);
    assert_eq!(
        editor.state.undo(&mut editor.app).as_deref(),
        Some("Rebind Skinned Mesh 3D")
    );
    assert_eq!(editor.binding(editor.entity), original);
    assert_eq!(
        editor.state.redo(&mut editor.app).as_deref(),
        Some("Rebind Skinned Mesh 3D")
    );
    assert_eq!(editor.binding(editor.entity), rebound);
}

#[test]
fn skin3d_picker_paginates_by_keyboard_and_disables_the_empty_row() {
    let project = stage();
    let original = SerializedSkinnedMesh3D {
        model_path: "assets/Missing.gltf".into(),
        ..Default::default()
    };
    let mut editor = Editor::new(project.path(), &original);
    editor.click("Slot_Skin3dModel", HEIGHT);
    let menu = editor.form(HEIGHT);
    assert!(find_rect(&menu, "SkinNone").is_none());
    assert!(menu.iter().any(
        |(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. }
        if text == "No glTF models in Project")
    ));
    editor.key(KeyCode::Home);
    assert_eq!(editor.state.menu_navigation.focus, None);
    editor.key(KeyCode::Enter);
    assert_eq!(editor.state.open_menu, OpenMenu::Skin3dPicker);
    assert_eq!(editor.binding(editor.entity), original);
    editor.key(KeyCode::Escape);

    let paths: Vec<_> = (0..5)
        .map(|i| model(project.path(), &format!("Candidate{i}"), 1.0))
        .collect();
    editor.state.refresh_assets();
    editor.click("Slot_Skin3dModel", PAGE_HEIGHT);
    let first = editor.model_choice(&paths[0], PAGE_HEIGHT).unwrap();
    assert!(editor.choice("Previous page", PAGE_HEIGHT).is_none());
    let next = editor.choice("Next page", PAGE_HEIGHT).unwrap();
    editor.activate_edge(KeyCode::End, &next);
    assert_eq!(editor.state.open_menu, OpenMenu::Skin3dPicker);
    assert!(editor.model_choice(&paths[0], PAGE_HEIGHT).is_none());
    let prev = editor.choice("Previous page", PAGE_HEIGHT).unwrap();
    editor.activate_edge(KeyCode::Home, &prev);
    assert_eq!(editor.state.open_menu, OpenMenu::Skin3dPicker);
    assert_eq!(editor.model_choice(&paths[0], PAGE_HEIGHT), Some(first));
    for _ in 0..2 {
        let next = editor.choice("Next page", PAGE_HEIGHT).unwrap();
        editor.click(&next, PAGE_HEIGHT);
    }
    assert!(editor.choice("Next page", PAGE_HEIGHT).is_none());
    let last = editor.model_choice(&paths[4], PAGE_HEIGHT).unwrap();
    editor.click(&last, PAGE_HEIGHT);
    assert_eq!(
        editor.binding(editor.entity).model_path,
        "assets/Candidate4.gltf"
    );
    assert_eq!(
        editor.state.undo(&mut editor.app).as_deref(),
        Some("Rebind Skinned Mesh 3D")
    );
    assert_eq!(editor.binding(editor.entity), original);
}
