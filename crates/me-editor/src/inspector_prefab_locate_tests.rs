//! In-memory linked Prefabs exercise the Inspector with no project fixture or disk writes.
use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_ecs::LocalTransform;
use me_render::{Camera3D, CameraProjection, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use me_scene::{RectTransform, TransactionLog, UiImage};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

#[path = "inspector_prefab_locate_tests/authoring_2d.rs"]
mod authoring_2d;
#[path = "inspector_prefab_locate_tests/sprite_bindings.rs"]
mod sprite_bindings;

struct Editor {
    state: EditorState,
    app: App,
    root: Entity,
    member: Entity,
    peer: Entity,
    input: EditorInputController,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let template = app.world.spawn((LocalTransform::IDENTITY, SceneName("Template".into()))).id();
        app.world.spawn((LocalTransform::IDENTITY, ParentEntity(template), SceneName("Graphics".into()),
            MeshRenderer { mesh_id: 0, enabled: true, metallic: 0.1, ..Default::default() },
            Camera3D { projection: CameraProjection::Perspective, active: false, fov_y_degrees: 53.0, ..Default::default() },
            DirectionalLight::default(), PointLight::default(), SpotLight::default()));
        Self::with_template(app, template)
    }

    fn with_template(mut app: App, template: Entity) -> Self {
        let prefab = me_scene::capture_prefab_subtree(&mut app.world, template).unwrap().prefab;
        let source = PrefabSourceRef { guid: None, path: "assets/Graphics.prefab.ron".into() };
        let instance = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source.clone(), me_base::Vec3::ZERO).unwrap();
        let peer = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source, me_base::Vec3::ZERO).unwrap()[1];
        let mut state = EditorState::default();
        state.select_entity(Some(instance[1]), &app);
        state.focus_panel = FocusPanel::Inspector;
        Self { app, state, root: instance[0], member: instance[1], peer, input: Default::default() }
    }

    fn edit(&mut self, key: &str, value: &impl serde::Serialize) {
        assert!(crate::prefab_input::edit(&mut self.state, &mut self.app, self.member, key, value));
        assert!(linked(&self.app, self.member).unwrap().overridden_fields.contains(key), "{key}");
    }

    fn tree(&mut self, width: f32) -> UiTree {
        clear_frame(&self.state);
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, 580.0);
        tree.set_root(root);
        tree.compute_layout(width, 580.0);
        if place_focus(&mut tree, &self.app, &self.state) { tree.compute_layout(width, 580.0); }
        if self.state.open_menu != OpenMenu::None {
            crate::menus::attach_active_popover(&mut tree, root, &mut self.app, &self.state, width, 580.0);
            tree.compute_layout(width, 580.0);
        }
        tree
    }

    fn click(&mut self, id: &str) {
        assert!(prefab_ops::click(id, &mut self.state, &mut self.app), "{id}");
    }

    fn click_control(&mut self, tree: &UiTree, id: &str, button: MouseButton) {
        let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(tree, x, y), id);
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(button, edge, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn jump(&mut self, key: &str, expected: &str) -> UiTree {
        self.state.select_entity(Some(self.root), &self.app);
        self.click("PrefabOverridesBtn");
        self.tree(360.0);
        let id = inspector_prefab_popup::item_id(&self.app, self.member, key);
        assert!(self.state.prefab_ui.popup_rows.borrow().iter().any(|(item, _)| item == &id));
        focus(&mut self.state, id);
        self.press(KeyCode::Enter, false);
        assert_eq!(self.state.inspected_entity(), Some(self.member));
        let tree = self.tree(230.0);
        assert_eq!(prefab_ops::keyboard_target(&self.state).as_deref(), Some(expected), "{key}");
        let rect = find_rect(&tree, expected).unwrap();
        let body = find_rect(&tree, "InspectorBody").unwrap();
        assert!(rect.y >= body.y - 1.0 && rect.y + rect.height <= body.y + body.height + 1.0, "{key} not revealed");
        tree
    }

    fn press(&mut self, code: KeyCode, repeat: bool) {
        self.input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat, text: None }, &mut self.state, &mut self.app, None);
    }

    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

#[test]
fn prefab_image_checkboxes_show_and_revert_their_own_overrides() {
    const ASPECT: &str = "UiImgPreserveAspectToggle";
    const ASPECT_KEY: &str = "ui_image.preserve_aspect";
    const ASPECT_BAR: &str = "UiImgPreserveAspectToggleRow::ovr_bar";
    const RAYCAST: &str = "UiImgRaycastToggle";
    const RAYCAST_KEY: &str = "ui_image.raycast_target";
    const RAYCAST_BAR: &str = "UiImgRaycastToggleRow::ovr_bar";
    const WIDTH: f32 = 360.0;

    let mut app = crate::build_editor_app(true);
    let template = app.world.spawn((LocalTransform::IDENTITY, SceneName("Image Template".into()))).id();
    app.world.spawn((
        LocalTransform::IDENTITY,
        ParentEntity(template),
        SceneName("Badge".into()),
        RectTransform::default(),
        UiImage {
            sprite_path: "assets/canvas-2d-mvp/Textures/fg_shield_badge.png".into(),
            ..Default::default()
        },
    ));
    let mut e = Editor::with_template(app, template);
    e.state.project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    e.state.assets_root = e.state.project_root.join("assets");

    for (control, key, bar) in [(ASPECT, ASPECT_KEY, ASPECT_BAR), (RAYCAST, RAYCAST_KEY, RAYCAST_BAR)] {
        focus(&mut e.state, control.into());
        let tree = e.tree(WIDTH);
        assert!(find_rect(&tree, bar).is_none());
        e.click_control(&tree, control, MouseButton::Left);
        assert!(linked(&e.app, e.member).unwrap().overridden_fields.contains(key));
        let tree = e.tree(WIDTH);
        assert!(find_rect(&tree, bar).is_some(), "missing override bar for {key}");
    }
    let changed = e.app.world.get::<UiImage>(e.member).unwrap().clone();
    assert!(changed.preserve_aspect);
    assert!(!changed.raycast_target);

    focus(&mut e.state, ASPECT.into());
    let tree = e.tree(WIDTH);
    e.click_control(&tree, ASPECT, MouseButton::Right);
    assert_eq!(e.state.open_menu, OpenMenu::PrefabFieldContext);
    assert_eq!(e.state.prefab_ui.target.as_deref(), Some(ASPECT_KEY));
    let tree = e.tree(WIDTH);
    assert!(find_rect(&tree, "FieldCtx_RevertField").is_some());
    let before = e.history();
    e.press(KeyCode::Enter, false);

    assert_eq!(e.history(), before + 1);
    let image = e.app.world.get::<UiImage>(e.member).unwrap();
    assert!(!image.preserve_aspect);
    assert!(!image.raycast_target);
    let keys = &linked(&e.app, e.member).unwrap().overridden_fields;
    assert!(!keys.contains(ASPECT_KEY));
    assert!(keys.contains(RAYCAST_KEY));
    let tree = e.tree(WIDTH);
    assert!(find_rect(&tree, ASPECT_BAR).is_none());
    assert!(find_rect(&tree, RAYCAST_BAR).is_some());
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.app.world.get::<UiImage>(e.member).unwrap(), &changed);
}

#[test]
fn prefab_locate_expands_mesh_section_camera_and_light_and_reveals_the_real_control() {
    let mut e = Editor::new();
    e.edit("mesh.mesh_id", &2_u32);
    e.edit("mesh.enabled", &false);
    e.edit("mesh.base_color", &[0.2_f32, 0.3, 0.4, 1.0]);
    e.edit("mesh.emissive", &[0.1_f32, 0.4, 0.9]);
    e.edit("mesh.uv_tiling", &[2.0_f32, 3.0]);
    e.edit("mesh.uv_offset", &[0.1_f32, 0.2]);
    e.edit("camera.clear_color", &[0.5_f32, 0.6, 0.8, 1.0]);
    e.edit("camera.fov_y_degrees", &74.0_f32);
    for key in ["dir_light.color", "point_light.color", "spot_light.color"] {
        e.edit(key, &[0.4_f32, 0.2, 0.3]);
    }
    let history = e.history();
    for (key, fold, control) in [
        ("mesh.mesh_id", "Fold_MeshFilter", "InspMeshField"),
        ("mesh.enabled", "Fold_Mesh", "MrEnabledToggle"),
        ("mesh.base_color", "Fold_Material", "OpenColor_Base"),
        ("mesh.emissive", "Fold_Material", "OpenColor_Emissive"),
        ("mesh.uv_tiling", "Fold_Material", "Scrub_UvTile_X"),
        ("mesh.uv_offset", "Fold_Material", "Scrub_UvOff_X"),
        ("dir_light.color", "Fold_DirLight", "OpenColor_DirLight"),
        ("point_light.color", "Fold_PointLight", "OpenColor_PointLight"),
        ("spot_light.color", "Fold_SpotLight", "OpenColor_Spot"),
        ("camera.clear_color", "Fold_Camera", "OpenColor_Camera"),
        ("camera.fov_y_degrees", "Fold_Camera", "Slider_CamFov_Val"),
    ] {
        e.state.fold_mesh_filter = true;
        e.state.fold_mesh = true;
        e.state.fold_material = true;
        e.state.fold_camera = true;
        e.state.fold_light = true;
        e.state.fold_directional_light = true;
        e.state.fold_point_light = true;
        let tree = e.jump(key, control);
        assert!(find_rect(&tree, &format!("{fold}::ovr_bar")).is_some(), "{fold}");
        assert!(e.state.prefab_ui.field_hits.borrow().iter().any(|(id, field)| id == control && field == key));
        if key == "mesh.enabled" {
            assert!(!e.state.fold_mesh && e.state.fold_mesh_filter && e.state.fold_material);
            assert_eq!(tree.iter().filter(|(_, n)| n.name == "Fold_Mesh::ovr_bar").count(), 1);
            for id in ["Fold_Mesh", "CompMenu_MeshRenderer"] {
                assert!(!prefab_ops::right_click(id, &mut e.state, &mut e.app, [0.0; 2]));
            }
        }
        if key == "spot_light.color" {
            assert!(find_rect(&tree, "SpotColorRow::ovr_bar").is_some());
            assert_eq!(tree.iter().filter(|(_, node)| node.name == "RevertField_spot_light.color").count(), 1);
        }
    }
    assert_eq!(e.history(), history);
    e.edit("camera.projection", &CameraProjection::Orthographic);
    let tree = e.jump("camera.fov_y_degrees", "Fold_Camera");
    assert!(find_rect(&tree, "Slider_CamFov").is_none());
    assert!(find_rect(&tree, "Slider_CamFov_Val").is_none());
    assert_eq!(e.app.world.get::<Camera3D>(e.member).unwrap().projection, CameraProjection::Orthographic);
}

#[test]
fn prefab_locate_right_click_and_keyboard_revert_one_field_with_history_and_lock_checks() {
    let mut e = Editor::new();
    let original = e.app.world.get::<MeshRenderer>(e.member).unwrap().uv_offset;
    let changed = [0.25_f32, 0.75];
    e.edit("mesh.uv_offset", &changed);
    e.edit("mesh.metallic", &0.7_f32);
    e.jump("mesh.uv_offset", "Scrub_UvOff_X");
    let before = e.history();
    assert!(prefab_ops::right_click("Scrub_UvOff_Y", &mut e.state, &mut e.app, [15.0, 45.0]));
    assert_eq!(e.state.prefab_ui.target.as_deref(), Some("mesh.uv_offset"));
    e.state.locked_entities.insert(e.member.to_bits());
    e.click("FieldCtx_RevertField");
    assert_eq!(e.history(), before);
    prefab_ops::dismiss(&mut e.state);
    e.state.locked_entities.clear();
    assert!(prefab_ops::right_click("Scrub_UvOff_Y", &mut e.state, &mut e.app, [15.0, 45.0]));
    assert_eq!(e.state.menu_navigation.focus.as_deref(), Some("FieldCtx_RevertField"));
    e.press(KeyCode::Enter, false);
    assert_eq!(e.history(), before + 1);
    let mesh = e.app.world.get::<MeshRenderer>(e.member).unwrap();
    assert_eq!((mesh.uv_offset, mesh.metallic), (original, 0.7));
    assert_eq!(e.app.world.get::<MeshRenderer>(e.peer).unwrap().metallic, 0.1);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.app.world.get::<MeshRenderer>(e.member).unwrap().uv_offset, changed);
    e.state.redo(&mut e.app).unwrap();
    assert_eq!(e.app.world.get::<MeshRenderer>(e.member).unwrap().uv_offset, original);

    e.tree(300.0);
    focus(&mut e.state, "RevertField_mesh.metallic".into());
    e.press(KeyCode::Enter, false);
    assert_eq!(e.history(), before + 2);
    e.tree(300.0);
    assert_eq!(prefab_ops::keyboard_target(&e.state).as_deref(), Some("Slider_Metallic_Val"));
    assert_eq!(e.app.world.get::<MeshRenderer>(e.member).unwrap().metallic, 0.1);
}

#[test]
fn prefab_locate_stale_controls_and_repeated_delete_cannot_revert_another_record() {
    let mut e = Editor::new();
    e.edit("camera.fov_y_degrees", &75.0_f32);
    e.edit("camera.near", &0.12_f32);
    assert!(crate::prefab_input::edit(&mut e.state, &mut e.app, e.peer, "camera.near", &0.4_f32));
    let old = e.jump("camera.near", "Slider_CamNear_Val");
    e.state.select_entity(Some(e.peer), &e.app);
    let before = e.history();
    e.click_control(&old, "Slider_CamNear_Val", MouseButton::Right);
    assert_ne!(e.state.open_menu, OpenMenu::PrefabFieldContext);
    e.click("RevertField_camera.near");
    assert_eq!(e.history(), before);

    e.state.select_entity(Some(e.root), &e.app);
    e.click("PrefabOverridesBtn");
    e.tree(340.0);
    let id = inspector_prefab_popup::item_id(&e.app, e.member, "camera.near");
    focus(&mut e.state, id.clone());
    e.state.locked_entities.insert(e.member.to_bits());
    e.press(KeyCode::Delete, false);
    e.click("PrefabPopupRevertAllBtn");
    assert_eq!(e.history(), before);
    e.state.locked_entities.clear();
    e.press(KeyCode::Delete, false);
    assert_eq!(e.history(), before + 1);
    e.tree(340.0);
    e.press(KeyCode::Delete, true);
    assert_eq!(e.history(), before + 1);
    assert_eq!(e.app.world.get::<Camera3D>(e.member).unwrap().fov_y_degrees, 75.0);
    assert_eq!(e.app.world.get::<Camera3D>(e.peer).unwrap().near, 0.4);
    focus(&mut e.state, id);
    e.press(KeyCode::Enter, false);
    assert_eq!(e.state.inspected_entity(), Some(e.root));
    assert_eq!(e.state.open_menu, OpenMenu::PrefabOverrides);
}

#[test]
fn prefab_locate_pixel_subfold_and_uv_keyboard_use_live_controls() {
    let mut e = Editor::new();
    e.edit("camera.projection", &CameraProjection::Orthographic);
    e.edit("camera.pixel_perfect_2d", &Some(me_render::PixelPerfectCamera2D::default()));
    e.state.fold_camera = true;
    e.state.canvas_fields_folded.insert("Fold_PixelPerfect2D".into());
    let tree = e.jump("camera.pixel_perfect_2d", "CamPixelPerfectToggle");
    assert!(find_rect(&tree, "CanvasEdit_CamPixelPpu").is_some());
    e.edit("mesh.uv_tiling", &[3.0_f32, 4.0]);
    e.jump("mesh.uv_tiling", "Scrub_UvTile_X");
    let before = e.history();
    e.press(KeyCode::Enter, false);
    assert_eq!(e.state.numeric_field.as_deref(), Some("UvTile_X"));
    assert!(e.state.skin_ui.uv_number.is_some_and(|(owner, _)| owner == e.member));
    assert_eq!(e.history(), before);
}

#[test]
fn prefab_locate_field_context_expires_when_undo_replaces_the_value() {
    let mut e = Editor::new();
    e.edit("camera.near", &0.28_f32);
    e.edit("camera.near", &0.41_f32);
    let tree = e.jump("camera.near", "Slider_CamNear_Val");
    e.click_control(&tree, "Slider_CamNear_Val", MouseButton::Right);
    assert_eq!(e.state.open_menu, OpenMenu::PrefabFieldContext);
    assert_eq!(e.state.prefab_ui.target.as_deref(), Some("camera.near"));
    e.state.undo(&mut e.app).unwrap();
    let before = e.history();
    e.click("FieldCtx_RevertField");
    assert_eq!(e.history(), before);
    assert_eq!(e.app.world.get::<Camera3D>(e.member).unwrap().near, 0.28);
    e.state.redo(&mut e.app).unwrap();
    assert_eq!(e.app.world.get::<Camera3D>(e.member).unwrap().near, 0.41);
}

#[test]
fn mesh_group_prefab_locate_expands_only_the_subsection_that_contains_the_field() {
    let mut e = Editor::new();
    let mesh = *e.app.world.get::<MeshRenderer>(e.member).unwrap();
    e.edit("mesh.receive_shadows", &!mesh.receive_shadows);
    e.edit("mesh.dynamic_occlusion", &!mesh.dynamic_occlusion);
    let history = e.history();
    for (field, control, group) in [
        ("mesh.receive_shadows", "MrRecvShadowsToggle", "MrLightHdr"),
        ("mesh.dynamic_occlusion", "MrDynOccToggle", "MrAdditionalHdr"),
    ] {
        e.state.fold_mesh = true;
        e.state.fold_material = true;
        e.state.canvas_fields_folded.extend(crate::mesh_inspector::RENDERER_GROUPS);
        let tree = e.jump(field, control);
        assert!(find_rect(&tree, control).is_some());
        assert!(!e.state.fold_mesh && e.state.fold_material);
        for other in crate::mesh_inspector::RENDERER_GROUPS {
            assert_eq!(e.state.canvas_fields_folded.contains(other), group != other, "{field} / {other}");
        }
    }
    assert_eq!(e.history(), history);
}

#[test]
fn prefab_locates_physics_and_agent_fields_and_reverts_only_the_material_path() {
    use me_physics::{Collider3D, ColliderMaterial3D, HingeJoint3D, JointMotor3D, RigidBody3D};
    use me_scene::NavAgent3D;

    const PATH: &str = "collider_material_3d.path";
    const PICK: &str = "Btn_Col3dMaterialPick";
    const INITIAL: &str = "assets/Initial.physmat.ron";
    let mut app = crate::build_editor_app(true);
    let template = app.world.spawn((LocalTransform::IDENTITY, SceneName("Physics Template".into()))).id();
    app.world.spawn((LocalTransform::IDENTITY, ParentEntity(template), SceneName("Physics Member".into()),
        RigidBody3D::default(), Collider3D::default(), ColliderMaterial3D { path: INITIAL.into(), resolved: None },
        HingeJoint3D { use_motor: false, ..Default::default() }, NavAgent3D::default()));
    let mut e = Editor::with_template(app, template);
    e.edit("rigid_body_3d.gravity_scale", &0.25_f32);
    e.edit("collider_3d.friction", &0.81_f32);
    e.edit(PATH, &"assets/Changed.physmat.ron");
    e.edit("nav_agent_3d.speed", &13.0_f32);
    e.edit("hinge_joint_3d.motor", &JointMotor3D { target_speed_deg: 30.0, max_torque: 4.0 });

    e.state.fold_rigidbody = true;
    e.jump("rigid_body_3d.gravity_scale", "Input_Rb3dGravityScale");
    assert!(!e.state.fold_rigidbody);
    e.state.fold_collider = true;
    e.state.canvas_fields_folded.remove("Fold_Phys3dSurface");
    let tree = e.jump("collider_3d.friction", "Input_Col3dFriction");
    assert!(!e.state.fold_collider && find_rect(&tree, PICK).is_some());
    let tree = e.jump("hinge_joint_3d.motor", "Chk_Hj3dUseMotor");
    assert!(find_rect(&tree, "Input_Hj3dMotorSpeed").is_none());
    e.state.canvas_fields_folded.insert("Fold_NavAgent3D".into());
    let control = format!("NavAgent_Speed@{}", e.member.to_bits());
    let tree = e.jump("nav_agent_3d.speed", &control);
    assert!(find_rect(&tree, &format!("NavAgent_Speed@{}", e.peer.to_bits())).is_none());

    let tree = e.jump(PATH, PICK);
    e.click_control(&tree, PICK, MouseButton::Right);
    assert_eq!(e.state.open_menu, OpenMenu::PrefabFieldContext);
    assert_eq!(e.state.prefab_ui.target.as_deref(), Some(PATH));
    let before = e.history();
    e.click("FieldCtx_RevertField");
    assert_eq!(e.history(), before + 1);
    assert_eq!(e.app.world.get::<ColliderMaterial3D>(e.member).unwrap().path, INITIAL);
    assert_eq!(e.app.world.get::<Collider3D>(e.member).unwrap().friction, 0.81);
    assert_eq!(e.app.world.get::<ColliderMaterial3D>(e.peer).unwrap().path, INITIAL);
}

#[test]
fn prefab_joint_component_menus_isolate_kinds_and_reject_an_old_tree_owner() {
    use me_physics::{FixedJoint2D, FixedJoint3D, HingeJoint2D, HingeJoint3D, RigidBody2D, RigidBody3D};

    let mut app = crate::build_editor_app(true);
    let template = app.world.spawn((LocalTransform::IDENTITY, SceneName("Joint Template".into()))).id();
    app.world.spawn((LocalTransform::IDENTITY, ParentEntity(template), SceneName("Joint Member".into()),
        RigidBody2D::default(), RigidBody3D::default(), FixedJoint2D::default(), HingeJoint2D::default(),
        FixedJoint3D::default(), HingeJoint3D::default()));
    let mut e = Editor::with_template(app, template);
    let fields = ["fixed_joint_2d.enabled", "hinge_joint_2d.enabled", "fixed_joint_3d.enabled", "hinge_joint_3d.enabled"];
    let menus = ["P2FixedMenu", "P2HingeMenu", "Menu_Fj3d", "Menu_Hj3d"];
    let remove = ["P2FixedRemove", "P2HingeRemove", "Btn_Fj3dRemove", "Btn_Hj3dRemove"];
    for key in fields { e.edit(key, &false); }

    for (index, ((key, menu), remove)) in fields.into_iter().zip(menus).zip(remove).enumerate() {
        focus(&mut e.state, menu.into());
        let tree = e.tree(360.0);
        e.click_control(&tree, menu, MouseButton::Left);
        assert_eq!(component_context_key(&e.state).as_deref(), key.split_once('.').map(|(component, _)| component));
        let tree = e.tree(360.0);
        assert!(find_rect(&tree, remove).is_some());
        let entries = inspector_prefab_popup::component_entries(&e.app, &e.state, e.member, key.split_once('.').unwrap().0);
        assert!(entries.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { id, enabled: false, shortcut, .. }
            if id == apply::COMPONENT && shortcut == "Prefab source unresolved")));
        assert!(find_rect(&tree, apply::COMPONENT).is_none());
        let before = e.history();
        e.click_control(&tree, "CompCtx_RevertComp", MouseButton::Left);
        assert_eq!(e.history(), before + 1);
        assert_eq!(linked(&e.app, e.member).unwrap().overridden_fields.len(), fields.len() - index - 1);
        assert!(!linked(&e.app, e.member).unwrap().overridden_fields.contains(key));
    }

    let key = fields[2];
    let anchor = menus[2];
    e.edit(key, &false);
    focus(&mut e.state, anchor.into());
    let tree = e.tree(360.0);
    e.click_control(&tree, anchor, MouseButton::Left);
    let stale = e.tree(360.0);
    e.state.select_entity(Some(e.peer), &e.app);
    assert!(crate::prefab_input::edit(&mut e.state, &mut e.app, e.peer, key, &false));
    focus(&mut e.state, anchor.into());
    let tree = e.tree(360.0);
    e.click_control(&tree, anchor, MouseButton::Left);
    assert_eq!(component_context_key(&e.state).as_deref(), Some("fixed_joint_3d"));
    let before = e.history();
    e.click_control(&stale, "CompCtx_RevertComp", MouseButton::Left);
    assert_eq!(e.history(), before);
    assert!(linked(&e.app, e.peer).unwrap().overridden_fields.contains(key));
    assert!(linked(&e.app, e.member).unwrap().overridden_fields.contains(key));
}
