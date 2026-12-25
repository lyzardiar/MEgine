use super::*;
use crate::{
    control_actions::{handle_unity_command, inspect_asset},
    controls::EditorInputController,
    controls_ctx::hover_name,
    keyboard::EditorKeyInput,
    state::{FocusPanel, OpenMenu},
    workspace::find_rect,
};
use me_asset::{AssetMeta, BoneWeight2D, ImporterKind, SpriteMode};
use me_ecs::LocalTransform;
use me_render::sprite_skin::SpritePartMember2D;
use me_scene::{SceneName, TransactionLog};
use std::path::PathBuf;
use winit::{
    event::{ElementState, MouseButton},
    keyboard::KeyCode,
};

const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 1200.0;

struct Editor {
    app: App,
    state: EditorState,
    input: EditorInputController,
    rig: me_asset::SpriteRigAssetSource,
    _project: me_project::StagingDir,
}

impl Editor {
    fn new() -> Self {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        std::fs::create_dir_all(&artifacts).unwrap();
        let project = me_project::StagingDir::new(&artifacts).unwrap();
        let assets = project.path().join("assets");
        std::fs::create_dir(&assets).unwrap();
        let rig = SpriteRig2DAsset::default()
            .create(project.path(), "assets/Arm.spriterig.ron")
            .unwrap();
        let state = EditorState::for_project(project.path().to_owned(), assets);
        Self {
            app: crate::build_editor_app(true),
            state,
            input: EditorInputController::default(),
            rig,
            _project: project,
        }
    }

    fn inspect_rig(&mut self) {
        self.state.focus_panel = FocusPanel::Project;
        inspect_asset(&mut self.state, self.rig.path.clone());
    }

    fn rig_draft(&self) -> &Draft {
        self.state.skin2d.drafts[&self.rig.meta.guid]
            .as_ref()
            .unwrap()
    }

    fn command(&mut self, id: &str) {
        assert!(
            handle_unity_command(id, &mut self.state, &mut self.app, None),
            "unrouted {id}"
        );
    }

    fn form(&mut self) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(
            &mut tree,
            &self.app,
            &self.state,
            WIDTH,
            HEIGHT,
        );
        tree.set_root(root);
        tree.compute_layout(WIDTH, HEIGHT);
        crate::menus::attach_active_popover(
            &mut tree,
            root,
            &mut self.app,
            &self.state,
            WIDTH,
            HEIGHT,
        );
        tree.compute_layout(WIDTH, HEIGHT);
        tree
    }

    fn click_in(&mut self, tree: &UiTree, id: &str) {
        let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(tree, x, y), id);
        self.input.cursor_px = [x, y];
        for event in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(
                MouseButton::Left,
                event,
                tree,
                &mut self.state,
                &mut self.app,
                None,
            );
        }
    }

    fn click(&mut self, id: &str) {
        let tree = self.form();
        self.click_in(&tree, id);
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

    fn last_menu_choice(&mut self, id: &str) {
        let tree = self.form();
        assert!(find_rect(&tree, id).is_some(), "missing {id}");
        self.key(KeyCode::End);
        assert_eq!(self.state.menu_navigation.focus.as_deref(), Some(id));
        self.key(KeyCode::Enter);
    }

    fn skin(&self, entity: Entity) -> &SpriteSkin2D {
        self.app.world.get::<SpriteSkin2D>(entity).unwrap()
    }

    fn sliced_sprite(&mut self) -> (PathBuf, AssetMeta) {
        let path = self.state.assets_root.join("Parts.png");
        image::RgbaImage::new(64, 32).save(&path).unwrap();
        let mut meta = AssetMeta::for_path("assets/Parts.png", ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        for id in 1..=17 {
            let size = if id == 17 { [8, 16] } else { [16, 12] };
            assert_eq!(
                meta.sprite
                    .add_slice(format!("Part {id}"), [id, 0, size[0], size[1]])
                    .unwrap(),
                id
            );
        }
        meta.write(&path).unwrap();
        self.state.refresh_assets();
        (path, meta)
    }

    fn source_menu(&mut self, guid: AssetGuid) {
        self.click("Slot_RigSourceSprite");
        self.click(&format!("MenuSub_rig-source-{guid}"));
        assert!(find_rect(&self.form(), "ActiveSubPopoverMenu").is_some());
    }

    fn assert_source(&self, guid: AssetGuid, slice: u32, size: [u32; 2]) {
        let mesh = &self.rig_draft().history.value.mesh;
        assert_eq!(mesh.source_sprite_guid, guid);
        assert_eq!(mesh.source_sprite_path, "assets/Parts.png");
        assert_eq!(mesh.source_sprite_slice_id, slice);
        assert_eq!(mesh.reference_size_px, size);
        assert_eq!(
            mesh.vertices[4].pos_px,
            [size[0] as f32 * 0.5, size[1] as f32]
        );
    }
}

#[test]
fn skin2d_rig_picker_rows_rebind_clear_and_restore_the_component() {
    let mut editor = Editor::new();
    let replacement = SpriteRig2DAsset::default()
        .create(
            &editor.state.project_root,
            "assets/Replacement.spriterig.ron",
        )
        .unwrap();
    editor.state.refresh_assets();
    let original = SpriteSkin2D {
        rig_guid: Some(editor.rig.meta.guid),
        rig_path: editor.rig.relative.clone(),
        ..SpriteSkin2D::default()
    };
    let entity = editor
        .app
        .world
        .spawn((
            SceneName("Arm".into()),
            LocalTransform::IDENTITY,
            original.clone(),
        ))
        .id();
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.focus_panel = FocusPanel::Inspector;

    editor.click("Slot_Skin2dRig");
    let stale = editor.form();
    let mut shared = original.clone();
    shared.shared_member = Some(SpritePartMember2D {
        group_root_id: 7,
        category_id: 1,
        part_id: 2,
    });
    editor.app.world.entity_mut(entity).insert(shared.clone());
    editor.click_in(&stale, "SkinRigPick_None");
    assert_eq!(editor.skin(entity), &shared);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);

    editor.app.world.entity_mut(entity).insert(original.clone());
    editor.click("Slot_Skin2dRig");
    let stale = editor.form();
    editor.state.refresh_assets();
    editor.click_in(&stale, "SkinRigPick_None");
    assert_eq!(editor.skin(entity), &original);
    editor.state.close_menus();

    let other = editor.app.world.spawn((SceneName("Other".into()), LocalTransform::IDENTITY, original.clone())).id();
    editor.click("Slot_Skin2dRig");
    let stale = editor.form();
    editor.state.select_entity(Some(other), &editor.app);
    editor.click_in(&stale, "SkinRigPick_None");
    assert_eq!(editor.skin(other), &original);
    assert_eq!(editor.skin(entity), &original);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);
    editor.state.close_menus();
    editor.state.select_entity(Some(entity), &editor.app);
    editor.click("Slot_Skin2dRig");
    editor.form();
    editor.key(KeyCode::Enter);
    assert_eq!(editor.skin(entity), &original);
    editor.state.menu_navigation.focus = Some("SkinRigPick_missing".into());
    editor.key(KeyCode::Enter);
    assert_eq!(editor.skin(entity), &original);
    editor.key(KeyCode::Home);
    assert_eq!(editor.state.menu_navigation.focus.as_deref(), Some("SkinRigPick_None"));
    editor.key(KeyCode::Enter);
    assert_eq!(editor.skin(entity), &SpriteSkin2D::default());
    assert!(editor.rig.path.is_file());
    assert_eq!(
        editor.state.undo(&mut editor.app).as_deref(),
        Some("Clear Sprite Skin 2D Rig")
    );
    assert_eq!(editor.skin(entity), &original);

    editor.click("Slot_Skin2dRig");
    let choice = format!("SkinRigPick_{}", replacement.meta.guid);
    editor.click(&choice);
    assert_eq!(editor.skin(entity).rig_guid, Some(replacement.meta.guid));
    assert_eq!(editor.skin(entity).rig_path, replacement.relative);
    assert_eq!(
        editor.state.undo(&mut editor.app).as_deref(),
        Some("Bind Sprite Skin 2D Rig")
    );
    assert_eq!(editor.skin(entity), &original);

    editor.click("Slot_Skin2dRig");
    let stale = editor.form();
    std::fs::remove_file(AssetMeta::sidecar_path(&replacement.path)).unwrap();
    editor.click_in(&stale, &choice);
    assert_eq!(editor.skin(entity), &original);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);
}

#[test]
fn skin2d_source_submenu_rows_scale_draft_vertices_and_undo() {
    let mut editor = Editor::new();
    let (_, sprite) = editor.sliced_sprite();
    editor.inspect_rig();
    let original = editor.rig_draft().history.value.clone();
    let guid = sprite.guid;

    editor.source_menu(guid);
    editor.click(&format!("RigSourcePick_{guid}_0"));
    editor.assert_source(guid, 0, [64, 32]);
    editor.source_menu(guid);
    editor.click(&format!("RigSourcePick_{guid}_1"));
    editor.assert_source(guid, 1, [16, 12]);
    assert_eq!(SpriteRig2DAsset::load(&editor.rig.path).unwrap(), original);
    assert!(shortcut(KeyCode::KeyZ, &mut editor.state));
    editor.assert_source(guid, 0, [64, 32]);
    assert!(shortcut(KeyCode::KeyZ, &mut editor.state));
    assert_eq!(editor.rig_draft().history.value, original);
}

#[test]
fn skin2d_more_slice_rows_page_by_keyboard_and_bind_only_live_slices() {
    let mut editor = Editor::new();
    let (path, mut sprite) = editor.sliced_sprite();
    editor.inspect_rig();
    let guid = sprite.guid;
    let more = format!("RigSourceMore_{guid}");
    let whole = format!("RigSourcePick_{guid}_0");
    let last = format!("RigSourcePick_{guid}_17");

    editor.source_menu(guid);
    editor.last_menu_choice(&more);
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(editor.state.canvas_picker.as_deref(), Some(more.as_str()));
    let first_page = editor.form();
    assert!(find_rect(&first_page, &whole).is_some());
    assert!(find_rect(&first_page, &last).is_none());
    editor.last_menu_choice("CanvasPickerNext");
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    let last_page = editor.form();
    assert!(find_rect(&last_page, &whole).is_none());
    assert!(find_rect(&last_page, &last).is_some());
    assert!(find_rect(&last_page, "CanvasPickerNext").is_none());
    editor.last_menu_choice("CanvasPickerPrevious");
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    editor.click(&whole);
    editor.assert_source(guid, 0, [64, 32]);

    editor.source_menu(guid);
    editor.click(&more);
    editor.click("CanvasPickerNext");
    editor.click(&last);
    editor.assert_source(guid, 17, [8, 16]);
    assert!(shortcut(KeyCode::KeyZ, &mut editor.state));
    editor.assert_source(guid, 0, [64, 32]);

    editor.source_menu(guid);
    editor.click(&more);
    editor.click("CanvasPickerNext");
    let stale = editor.form();
    sprite.sprite.slices.retain(|slice| slice.id != 17);
    sprite.write(&path).unwrap();
    editor.click_in(&stale, &last);
    editor.assert_source(guid, 0, [64, 32]);
    assert!(
        editor
            .rig_draft()
            .result
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .contains("missing slice ID 17")
    );
}

#[test]
fn skin2d_parent_and_weight_picker_rows_change_only_the_target_and_undo() {
    let mut editor = Editor::new();
    editor.inspect_rig();
    editor.command("Btn_RigAddJoint");
    editor.click("Pick_RigJointParent_3");
    let tree = editor.form();
    assert!(find_rect(&tree, "RigParentPick_3_3").is_none());
    editor.click_in(&tree, "RigParentPick_3_2");
    assert_eq!(
        editor.rig_draft().history.value.skeleton.joints[2].parent_id,
        Some(2)
    );
    editor.click("Pick_RigJointParent_3");
    editor.click("RigParentPick_3_0");
    assert_eq!(
        editor.rig_draft().history.value.skeleton.joints[2].parent_id,
        None
    );
    assert!(shortcut(KeyCode::KeyZ, &mut editor.state));
    assert_eq!(
        editor.rig_draft().history.value.skeleton.joints[2].parent_id,
        Some(2)
    );
    assert!(shortcut(KeyCode::KeyZ, &mut editor.state));
    assert_eq!(
        editor.rig_draft().history.value.skeleton.joints[2].parent_id,
        None
    );

    let influences = |editor: &Editor| editor.rig_draft().history.value.mesh.vertices[1].influences;
    let original = influences(&editor);
    editor.click("Pick_VtxJoint_1_0");
    editor.click("RigWeightPick_1_0_3");
    assert_eq!(
        influences(&editor)[0],
        BoneWeight2D {
            joint_id: 3,
            weight: 0.5
        }
    );
    assert_eq!(influences(&editor)[1..], original[1..]);
    editor.click("Pick_VtxJoint_1_0");
    editor.click("RigWeightPick_1_0_0");
    assert_eq!(influences(&editor)[0], BoneWeight2D::default());
    assert_eq!(influences(&editor)[1..], original[1..]);
    assert!(editor.rig_draft().validate().is_err());
    assert!(shortcut(KeyCode::KeyZ, &mut editor.state));
    assert_eq!(influences(&editor)[0].joint_id, 3);
    assert!(shortcut(KeyCode::KeyZ, &mut editor.state));
    assert_eq!(influences(&editor), original);
}

#[test]
fn skin2d_joint_picker_rejects_rows_from_the_wrong_draft_or_old_mesh() {
    let mut editor = Editor::new();
    let another = SpriteRig2DAsset::default()
        .create(&editor.state.project_root, "assets/OtherRig.spriterig.ron")
        .unwrap();
    editor.inspect_rig();
    let original = editor.rig_draft().history.value.clone();
    editor.click("Pick_RigJointParent_2");
    let stale = editor.form();
    let choice = "RigParentPick_2_0";

    editor.state.focus_panel = FocusPanel::Project;
    inspect_asset(&mut editor.state, another.path.clone());
    editor.click_in(&stale, choice);
    let other_rig = |editor: &Editor| {
        editor.state.skin2d.drafts[&another.meta.guid]
            .as_ref()
            .unwrap()
            .history
            .value
            .clone()
    };
    assert_eq!(other_rig(&editor), original);
    editor.click("Pick_RigJointParent_2");
    let live = editor.form();
    editor.click_in(&stale, choice);
    assert_eq!(other_rig(&editor), original);
    editor.click_in(&live, choice);
    assert_eq!(other_rig(&editor).skeleton.joints[1].parent_id, None);
    assert_eq!(editor.rig_draft().history.value, original);

    editor.inspect_rig();
    editor.click("Pick_VtxJoint_1_0");
    let stale = editor.form();
    editor.command("Btn_RigResetQuadMesh");
    let rebuilt = editor.rig_draft().history.value.clone();
    assert_ne!(rebuilt.mesh, original.mesh);
    editor.click_in(&stale, "RigWeightPick_1_0_2");
    assert_eq!(editor.rig_draft().history.value, rebuilt);
    editor.key(KeyCode::Home);
    editor.key(KeyCode::Enter);
    assert_eq!(editor.rig_draft().history.value, rebuilt);

    editor.click("Pick_VtxJoint_1_0");
    editor.click("RigWeightPick_1_0_2");
    assert_eq!(
        editor.rig_draft().history.value.mesh.vertices[1].influences[0].joint_id,
        2
    );
    assert!(shortcut(KeyCode::KeyZ, &mut editor.state));
    assert_eq!(editor.rig_draft().history.value, rebuilt);
}
