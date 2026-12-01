//! Local replay through the same commands, pointer hit testing and preview world as the editor.
use crate::{control_actions::handle_unity_command, controls::EditorInputController, inspector_skin2d, scene_skin2d_overlay, state::{EditorState, FocusPanel}, timeline_2d_actions as tl, workspace::find_rect};
use me_anim::{AnimationClip2D, ClipRef, TrackProperty2D, TrackValue2D};
use me_app::App;
use me_asset::{AssetMeta, SpriteRig2DAsset};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform};
use me_render::{SpriteRenderer, SpriteSkin2D, SpriteSkinPose2D};
use me_scene::{SceneName, TransactionLog, animation_2d::{AnimationDriver2D, AnimationPlayer2D, RuntimeAnimationTarget2D}};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use std::{path::PathBuf, sync::atomic::{AtomicUsize, Ordering}};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Editor {
    app: App,
    state: EditorState,
    root: PathBuf,
    rig: PathBuf,
    target: Entity,
}

impl Drop for Editor {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.root); }
}

impl Editor {
    fn new() -> Self {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().join("tmp/docs-artifacts/testing-batches")
            .join(format!("skin2d-editor-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let assets = root.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        state.project_root = root.clone();
        state.assets_root = assets.clone();
        state.current_dir = assets;
        state.scene_is_2d = true;
        state.show_gizmos = true;
        state.cam_target = Vec3::ZERO;
        state.cam_distance = 4.0;
        let target = app.world.spawn((SceneName("Arm".into()), LocalTransform::IDENTITY)).id();
        state.select_entity(Some(target), &app);
        state.focus_panel = FocusPanel::Project;
        assert!(handle_unity_command("ProjCreate_SpriteRig2D", &mut state, &mut app, None));
        let rig = state.selected_asset.clone().unwrap();
        assert_eq!(state.asset_rename_draft, "NewSpriteRig2D");
        state.asset_rename_draft = "Arm".into();
        state.commit_asset_rename();
        assert!(!rig.exists());
        let rig = state.selected_asset.clone().unwrap();
        assert_eq!(rig.file_name().unwrap(), "Arm.spriterig.ron");
        assert!(AssetMeta::sidecar_path(&rig).is_file());
        Self { app, state, root, rig, target }
    }

    fn command(&mut self, name: &str) {
        assert!(handle_unity_command(name, &mut self.state, &mut self.app, None), "unrouted {name}");
    }

    fn field(&mut self, name: &str, value: &str) {
        self.command(name);
        assert_eq!(self.state.numeric_field.as_deref(), Some(name));
        self.state.numeric_draft = value.into();
        crate::inspector_2d_actions::commit_field(&mut self.state, &mut self.app);
    }

    fn clip(&mut self) -> Entity {
        let relative = "assets/Bend.anim2d.ron";
        let path = self.root.join(relative);
        let meta = AssetMeta::for_path(relative, me_asset::ImporterKind::Animation2DClip);
        std::fs::write(&path, AnimationClip2D::default().to_ron().unwrap()).unwrap();
        meta.write(&path).unwrap();
        let mut player = AnimationPlayer2D::default();
        player.driver = AnimationDriver2D::Timeline(ClipRef { guid: meta.guid, path: relative.into() });
        player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(self.target)));
        let owner = self.app.world.spawn((SceneName("Bend".into()), LocalTransform::IDENTITY, player)).id();
        self.state.focus_panel = FocusPanel::Hierarchy;
        self.state.select_entity(Some(owner), &self.app);
        self.state.refresh_assets();
        tl::sync(&mut self.state, &self.app);
        owner
    }

    fn bind(&mut self) {
        self.state.focus_panel = FocusPanel::Inspector;
        self.state.skin2d.inspect_asset = false;
        assert!(inspector_skin2d::drop_rig(&mut self.state, &mut self.app, self.target, &self.rig));
        self.command("Btn_Skin2dAddSpriteRenderer");
    }

    fn undo_len(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

fn rect(tree: &UiTree, name: &str) -> UiRect {
    find_rect(tree, name).unwrap_or_else(|| panic!("visible node {name}"))
}

#[test]
fn skin2d_editor_asset_gate_and_binding_transactions() {
    let mut e = Editor::new();
    let original = std::fs::read(&e.rig).unwrap();
    let sidecar = std::fs::read(AssetMeta::sidecar_path(&e.rig)).unwrap();
    e.command("Btn_RigDelJoint_1");
    e.command("Btn_RigSave");
    assert_eq!(SpriteRig2DAsset::load(&e.rig).unwrap().skeleton.joints.len(), 2);
    e.field("Input_VtxWeight_4_0", "1.1");
    e.command("Btn_RigSave");
    assert_eq!(std::fs::read(&e.rig).unwrap(), original);
    e.command("Btn_RigNormalizeWeights");
    e.command("Btn_RigSave");
    assert_ne!(std::fs::read(&e.rig).unwrap(), original);
    assert_eq!(std::fs::read(AssetMeta::sidecar_path(&e.rig)).unwrap(), sidecar);
    assert!(inspector_skin2d::shortcut(KeyCode::KeyZ, &mut e.state));
    let normalized = std::fs::read(&e.rig).unwrap();
    assert!(inspector_skin2d::shortcut(KeyCode::KeyS, &mut e.state));
    assert_eq!(std::fs::read(&e.rig).unwrap(), normalized);
    assert!(inspector_skin2d::shortcut(KeyCode::KeyY, &mut e.state));
    e.field("Input_RigJointName_2", "Hand");
    e.command("Btn_RigAddJoint");
    assert!(inspector_skin2d::shortcut(KeyCode::KeyZ, &mut e.state));
    e.command("Btn_RigAddJoint");
    e.command("Btn_RigSave");
    let saved = SpriteRig2DAsset::load(&e.rig).unwrap();
    assert_eq!(saved.skeleton.joints[1].name, "Hand");
    assert_eq!(saved.skeleton.joints[2].id, 4);

    let count = e.undo_len();
    e.bind();
    assert_eq!(e.undo_len(), count + 2);
    assert!(e.app.world.get::<SpriteSkin2D>(e.target).unwrap().enabled);
    assert!(e.app.world.get::<SpriteRenderer>(e.target).is_some());
    e.command("Chk_Skin2dShowWire");
    assert_eq!(e.undo_len(), count + 2);
    e.command("Chk_Skin2dEnabled");
    assert!(!e.app.world.get::<SpriteSkin2D>(e.target).unwrap().enabled);
    e.state.undo(&mut e.app).unwrap();
    assert!(e.app.world.get::<SpriteSkin2D>(e.target).unwrap().enabled);

    let mut invalid = SpriteRig2DAsset::read_draft(&e.rig).unwrap();
    invalid.mesh.vertices[4].influences[0].weight = 1.7;
    std::fs::write(&e.rig, ron::to_string(&invalid).unwrap()).unwrap();
    e.state.skin2d.invalidate();
    tl::refresh_diagnostics(&mut e.state, &mut e.app);
    tl::refresh_diagnostics(&mut e.state, &mut e.app);
    let extracted = e.app.world.resource::<me_render::ExtractedScene>();
    assert!(extracted.sprites.iter().find(|s| s.entity == e.target).unwrap().skin.is_none());
    assert_eq!(e.state.console_logs.iter().filter(|entry| entry.message.contains("InvalidWeights")).count(), 1);
    e.command("Btn_Skin2dRepairRig");
    e.command("Btn_RigNormalizeWeights");
    e.command("Btn_RigSave");
    tl::refresh_diagnostics(&mut e.state, &mut e.app);
    let extracted = e.app.world.resource::<me_render::ExtractedScene>();
    assert!(extracted.sprites.iter().find(|s| s.entity == e.target).unwrap().skin.is_some());
}

fn rotation(e: &Editor, tick: u32) -> f32 {
    let row = tl::clip(&e.state).unwrap().tracks.iter().find(|t| t.kind.property() == TrackProperty2D::BonePose2D(2)).unwrap();
    let Some(TrackValue2D::BonePose2D(pose)) = row.kind.sample_at_tick(f64::from(tick)) else { panic!("missing sample") };
    pose.rotation_deg
}

#[test]
fn skin2d_editor_preview_rotation_and_play_stop() {
    let mut e = Editor::new();
    e.bind();
    e.clip();
    e.command("Tl2dAddBone_All_1");
    assert_eq!(tl::clip(&e.state).unwrap().tracks.len(), 2);
    let state_before = e.undo_len();
    e.state.scene_dirty = true;
    let state = &mut e.state;
    state.anim2d.seek(15);
    for (tick, angle) in [(14, 42.0), (15, 45.0), (30, 90.0)] {
        let pose = me_base::JointPose2D { translation: [1.0, 0.0], rotation_deg: angle, ..Default::default() };
        assert!(crate::timeline_2d_bones::record(state, &e.app.world, 1, 2, tick, pose));
    }
    state.anim2d.seek(15);
    e.command("Btn_Tl2dSave");
    assert!(!e.state.anim2d.dirty());
    assert!(e.app.world.get::<SpriteSkinPose2D>(e.target).is_none());
    let mut preview = None;
    assert!(tl::render_app(&e.state, &mut e.app, &mut preview));
    let world = &mut preview.as_mut().unwrap().world;
    let mut query = world.query::<&SpriteSkinPose2D>();
    assert_eq!(query.single(world).unwrap().overrides[&2].rotation_deg, 45.0);
    assert_eq!(e.undo_len(), state_before);

    e.command("Btn_Tl2dAutoKey");
    let view = UiRect { x: 0.0, y: 0.0, width: 800.0, height: 500.0 };
    let mut tree = UiTree::new();
    let scene = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        UiStyle { width: Some(view.width), height: Some(view.height), ..Default::default() });
    tree.set_root(scene);
    scene_skin2d_overlay::draw(&mut tree, scene, &e.app, &e.state, [view.width, view.height]);
    tree.compute_layout(view.width, view.height);
    assert!(tree.iter().any(|(_, node)| node.name == "scene_view::skin_bone" && node.style.corner_radius == 0.0 && node.style.height == Some(1.8) && node.style.fill_color == crate::theme_ext::hex(0xFF8E26)));
    assert!(tree.iter().any(|(_, node)| node.name == "scene_view::skin_direction" && node.style.corner_radius == 0.0));
    let joint = rect(&tree, "scene_view::bone_joint_2");
    assert_eq!((joint.width, joint.height), (8.0, 8.0));
    assert_eq!(crate::controls_ctx::hover_name(&tree, joint.x + 4.0, joint.y + 4.0), "scene_view::bone_joint_2");
    let grip = rect(&tree, "scene_view::bone_rotate_2");
    let point = [grip.x + grip.width / 2.0, grip.y + grip.height / 2.0];
    let mut drag = scene_skin2d_overlay::press(&mut e.state, &e.app, 2, true, view, point).unwrap();
    drag.motion(&mut e.state, &e.app, [joint.x + 14.0, joint.y - 16.0], true);
    drag.motion(&mut e.state, &e.app, [joint.x + 4.0, joint.y - 19.0], true);
    drag.finish(&mut e.state, true);
    assert!((rotation(&e, 15) - 90.0).abs() < 0.01);
    e.state.focus_panel = FocusPanel::Timeline;
    assert!(tl::key(KeyCode::KeyZ, true, &mut e.state, &mut e.app));
    assert_eq!(rotation(&e, 15), 45.0);
    assert!(tl::key(KeyCode::KeyY, true, &mut e.state, &mut e.app));
    assert_eq!(rotation(&e, 15), 90.0);
    assert_eq!(rotation(&e, 14), 42.0);
    assert_eq!(e.state.anim2d.cursor, 15);

    e.state.enter_play_mode_with(&mut e.app, |_, _, _| Ok(()));
    e.state.toggle_pause();
    assert_eq!(e.app.world.get::<SpriteSkinPose2D>(e.target).unwrap().overrides[&2].rotation_deg, 0.0);
    e.state.step_play_frame(&mut e.app);
    assert!(e.app.world.get::<SpriteSkinPose2D>(e.target).unwrap().overrides[&2].rotation_deg > 0.0);
    e.state.exit_play_mode(&mut e.app);
    assert!(e.state.scene_dirty);
    assert_eq!(e.undo_len(), state_before);
    assert_eq!(e.state.anim2d.preview.unwrap().tick, 15);
    assert!(e.state.anim2d.dirty());
    assert_eq!(rotation(&e, 15), 90.0);
    assert_eq!(e.app.world.get::<SceneName>(e.state.selected.unwrap()).unwrap().0, "Bend");
    let mut runtime_skins = e.app.world.query::<&SpriteSkinPose2D>();
    assert_eq!(runtime_skins.iter(&e.app.world).count(), 0);
}

#[test]
fn skin2d_editor_compact_geometry_and_fault_actions() {
    let mut e = Editor::new();
    let mut tree = UiTree::new();
    let panel = inspector_skin2d::asset(&mut tree, &e.state, &e.rig, 200.0, 2000.0);
    tree.set_root(panel);
    tree.compute_layout(200.0, 2000.0);
    let source = rect(&tree, "Slot_RigSourceSprite");
    let source_label = rect(&tree, "RigSource::label");
    assert!(source.y > source_label.y && source.x == source_label.x);
    let x = rect(&tree, "Input_RigBindPosX_1");
    let y = rect(&tree, "Input_RigBindPosY_1");
    assert!(y.y >= x.y + x.height && y.width == x.width);
    let joint = rect(&tree, "Pick_VtxJoint_0_0");
    let weight = rect(&tree, "Input_VtxWeight_0_0");
    assert!(weight.y >= joint.y + joint.height && weight.width == joint.width);

    e.bind();
    e.clip();
    e.command("Tl2dAddBone_1_2");
    e.state.anim2d.seek(15);
    assert!(tl::key(KeyCode::KeyK, false, &mut e.state, &mut e.app) || crate::timeline_2d_bones::key_selected_joint(&mut e.state, &e.app.world));
    e.state.anim2d.edit(|clip| {
        let mut row = clip.tracks[0].clone();
        row.kind = TrackProperty2D::BonePose2D(999).empty_kind();
        row.kind.upsert_key(0, TrackValue2D::BonePose2D(me_base::JointPose2D::default()));
        row.slot = 1;
        clip.tracks.push(row);
    });
    tl::refresh_diagnostics(&mut e.state, &mut e.app);
    tl::refresh_diagnostics(&mut e.state, &mut e.app);
    assert_eq!(e.state.console_logs.iter().filter(|entry| entry.message.contains("UnknownJointTrack")).count(), 1);
    e.command("Btn_Tl2dBoneExpand_1_2");
    e.state.focus_panel = FocusPanel::Timeline;
    for (w, expected) in [(800.0, 260.0), (720.0, 196.0), (490.0, 144.0), (420.0, 144.0)] {
        let mut tree = UiTree::new();
        let root = crate::timeline_2d_panel::build(&mut tree, &e.app, &e.state, w, 330.0);
        tree.set_root(root);
        tree.compute_layout(w, 330.0);
        assert_eq!(rect(&tree, "Timeline2dRuler").x, expected);
        let interp = rect(&tree, "Btn_Tl2dBoneInterp_1_2");
        assert!(interp.x + interp.width <= expected);
        assert!(rect(&tree, "Btn_Tl2dRebindJoint_1_999").width >= 20.0);
        assert!(rect(&tree, "Btn_Tl2dRemoveBone_1_999").width >= 20.0);
        let tick = rect(&tree, "Input_Tl2dBoneTick");
        let rot = rect(&tree, "Input_Tl2dBone_2");
        let pos = rect(&tree, "Input_Tl2dBone_0");
        assert_eq!(tick.y, rot.y);
        if w < 640.0 {
            assert!(pos.y >= tick.y + tick.height);
            assert!(rect(&tree, "Tl2dMetadata").y >= rect(&tree, "Tl2dTransport").y + 26.0);
        } else { assert_eq!(pos.y, tick.y); }
        for (_, node) in tree.iter().filter(|(_, n)| !n.name.contains("::") && matches!(n.kind, WidgetKind::Button { .. })) {
            let r = node.computed_rect;
            assert!(r.width >= 20.0 && r.x + r.width <= w + 1.0, "{} {r:?}", node.name);
        }
        let key = rect(&tree, "Tl2dBoneKey_1_2_15");
        assert_eq!(crate::controls_ctx::hover_name(&tree, key.x + 4.5, key.y + 5.0), "Tl2dBoneKey_1_2_15");
        let mut input = EditorInputController::default();
        input.handle_cursor_moved(key.x + 4.5, key.y + 5.0, Some(&tree), &mut e.state, &mut e.app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut e.state, &mut e.app, None);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut e.state, &mut e.app, None);
        assert_eq!(e.state.anim2d.selection.unwrap().tick, Some(15));
    }
    e.command("Tl2dRebindJoint_1_999_1");
    assert!(tl::clip(&e.state).unwrap().tracks.iter().all(|t| t.kind.property() != TrackProperty2D::BonePose2D(999)));
    assert!(tl::key(KeyCode::KeyZ, true, &mut e.state, &mut e.app));
    e.command("Btn_Tl2dRemoveBone_1_999");
    assert_eq!(tl::clip(&e.state).unwrap().tracks.len(), 1);
    let mut game = UiTree::new();
    let root = game.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() }, UiStyle::default());
    scene_skin2d_overlay::draw(&mut game, root, &e.app, &e.state, [800.0, 500.0]);
    assert_eq!(game.iter().count(), 1);
}
