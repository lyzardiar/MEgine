use crate::controls_ctx::hover_name;
use crate::state::{ActiveModal, EditorState, FocusPanel, SettingsCategory};
use crate::workspace::find_rect;
use me_app::App;
use me_physics::{Collider3D, ColliderShape3D, RigidBody3D};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

fn fixture(app: &mut App) -> me_ecs::Entity {
    app.world.spawn((
        me_ecs::LocalTransform::IDENTITY,
        me_scene::SceneName("Physics 3D narrow fixture".into()),
        RigidBody3D::default(),
        Collider3D { is_sensor: true, shape: ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.35 }, ..Default::default() },
    )).id()
}

pub(crate) fn layout(app: &App, state: &EditorState, settings: bool) -> UiTree { layout_at(app, state, settings, 200.0) }

pub(crate) fn layout_at(app: &App, state: &EditorState, settings: bool, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("Physics3dVerificationRoot", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
    if settings {
        let pane = tree.spawn("SettingsPane", WidgetKind::Panel, UiStyle { absolute_pos: Some([660.0, 0.0]), width: Some(200.0), height: Some(640.0), clip_children: true, ..Default::default() });
        let content = tree.spawn("SettingsPhysicsContent", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, -state.physics_ui.settings_scroll]), width: Some(200.0), ..Default::default() });
        super::build_settings(&mut tree, content, app, state, 200.0);
        crate::physics_2d::build_settings(&mut tree, content, app, state, 200.0);
        tree.add_child(pane, content);
        tree.add_child(root, pane);
    } else {
        let inspector = crate::inspector_panel::build_inspector(&mut tree, app, state, width, 640.0);
        let style = tree.get(inspector).unwrap().style;
        tree.set_style(inspector, UiStyle { absolute_pos: Some([880.0 - width, 0.0]), ..style });
        tree.add_child(root, inspector);
    }
    tree.set_root(root);
    tree.compute_layout(880.0, 640.0);
    super::register_focus(&mut tree, state);
    if !settings { super::attach(&mut tree, root, state, app, [880.0, 640.0]); }
    tree.compute_layout(880.0, 640.0);
    tree
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect, String> { find_rect(tree, id).ok_or_else(|| format!("Missing {id}")) }

fn within_x(element: UiRect, bounds: UiRect) -> bool {
    element.x >= bounds.x - 0.01 && element.x + element.width <= bounds.x + bounds.width + 0.01
}

pub(crate) fn visible_hit(tree: &UiTree, bounds: UiRect, id: &str, min_width: f32) -> Result<UiRect, String> {
    let element = rect(tree, id)?;
    let point = [element.x + element.width * 0.5, element.y + element.height * 0.5];
    if element.width < min_width || !within_x(element, bounds) || element.y < bounds.y - 0.01 || element.y + element.height > bounds.y + bounds.height + 0.01 || hover_name(tree, point[0], point[1]) != id {
        return Err(format!("{id} spills or cannot be hit: {element:?} within {bounds:?}"));
    }
    Ok(element)
}

/// P3D-12 UI hook; safe to call before the fixed-step fixture because it owns a separate ECS world.
pub(crate) fn verify_narrow_ui() -> Result<(), String> {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = fixture(&mut app);
    state.select_entity(Some(entity), &app);
    state.focus_panel = FocusPanel::Inspector;
    let tree = layout(&app, &state, false);
    let bounds = rect(&tree, "InspectorBody")?;
    let mut prior_y = f32::NEG_INFINITY;
    for id in ["Input_Rb3dLinVelX", "Input_Rb3dLinVelY", "Input_Rb3dLinVelZ", "Input_Rb3dAngVelX", "Input_Rb3dAngVelY", "Input_Rb3dAngVelZ",
        "Input_Col3dOffsetX", "Input_Col3dOffsetY", "Input_Col3dOffsetZ"] {
        let r = rect(&tree, id)?;
        if r.width < 160.0 || !within_x(r, bounds) || r.y <= prior_y { return Err(format!("{id} failed stacked 200 px layout: {r:?}")); }
        prior_y = r.y;
    }
    let mask = rect(&tree, "Col3dMaskBtn")?;
    state.insp_scroll = (mask.y - bounds.y - bounds.height * 0.5).max(0.0);
    let tree = layout(&app, &state, false);
    visible_hit(&tree, bounds, "Col3dMaskBtn", 160.0)?;
    let undo_before = app.world.resource::<me_scene::TransactionLog>().undo_len();
    if !super::popup_press("Col3dMaskBtn", &mut state, &mut app) { return Err("Could not open Collision Mask".into()); }
    super::popup_press("Btn_Mask3dNone", &mut state, &mut app);
    for _ in 0..32 { super::popup_key(KeyCode::ArrowDown, false, &mut state, &mut app); }
    let tree = layout(&app, &state, false);
    let window = UiRect { x: 0.0, y: 0.0, width: 880.0, height: 640.0 };
    let popover = rect(&tree, "Popover_Col3dCollisionMask")?;
    let list = rect(&tree, "Phys3dLayerList")?;
    if !within_x(popover, window) || popover.y < 0.0 || popover.y + popover.height > window.height { return Err("Collision Mask popover exceeds window".into()); }
    visible_hit(&tree, list, "Mask3dRow_31", 160.0)?;
    visible_hit(&tree, popover, "Btn_Mask3dCancel", 40.0)?;
    visible_hit(&tree, popover, "Btn_Mask3dApply", 40.0)?;
    super::popup_key(KeyCode::Space, false, &mut state, &mut app);
    super::popup_key(KeyCode::Tab, false, &mut state, &mut app);
    let tree = layout(&app, &state, false);
    let (_, cancel) = tree.iter().find(|(_, node)| node.name == "Btn_Mask3dCancel").ok_or("Missing keyboard Cancel")?;
    if cancel.style.border_color != crate::theme_ext::pk::PINK { return Err("Layer 31 did not advance to Cancel".into()); }
    super::popup_key(KeyCode::Tab, true, &mut state, &mut app);
    super::popup_key(KeyCode::Escape, false, &mut state, &mut app);
    let mask_value = |app: &App| app.world.get::<Collider3D>(entity).unwrap().collision_mask;
    let undo_len = |app: &App| app.world.resource::<me_scene::TransactionLog>().undo_len();
    if mask_value(&app) != u32::MAX || undo_len(&app) != undo_before || state.scene_dirty { return Err("Esc changed committed mask or history".into()); }
    for cancel in ["Btn_Mask3dCancel", "Phys3dLayerBackdrop"] {
        super::popup_press("Col3dMaskBtn", &mut state, &mut app);
        super::popup_press("Btn_Mask3dInvert", &mut state, &mut app);
        super::popup_press(cancel, &mut state, &mut app);
        if mask_value(&app) != u32::MAX || undo_len(&app) != undo_before || state.scene_dirty {
            return Err(format!("{cancel} changed the committed mask or history"));
        }
    }
    super::popup_press("Col3dMaskBtn", &mut state, &mut app);
    super::popup_press("Btn_Mask3dNone", &mut state, &mut app);
    super::popup_press("Mask3dRow_31", &mut state, &mut app);
    super::popup_key(KeyCode::Enter, false, &mut state, &mut app);
    if mask_value(&app) != 0x80000000 || undo_len(&app) != undo_before + 1 { return Err("Apply did not commit Layer 31 as one transaction".into()); }

    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::Physics;
    state.physics_3d_ui.keyboard_target = None;
    let tree = layout(&app, &state, true);
    let pane = rect(&tree, "SettingsPane")?;
    let mut last_y = f32::NEG_INFINITY;
    for id in ["Input_Phys3dGravX", "Input_Phys3dGravY", "Input_Phys3dGravZ", "ResetGravityBtn", "MoonGravityBtn", "ZeroGravityBtn"] {
        let field = visible_hit(&tree, pane, id, 160.0)?;
        if field.y <= last_y { return Err(format!("{id} did not get an independent row")); }
        last_y = field.y;
    }
    super::navigate(KeyCode::Tab, false, &mut state, &mut app);
    if state.numeric_field.as_deref() != Some("Input_Phys3dGravX") { return Err("Tab did not enter Gravity X".into()); }
    super::navigate(KeyCode::Tab, false, &mut state, &mut app);
    if state.numeric_field.as_deref() != Some("Input_Phys3dGravY") { return Err("Tab did not advance to Gravity Y".into()); }
    super::navigate(KeyCode::Tab, true, &mut state, &mut app);
    if state.numeric_field.as_deref() != Some("Input_Phys3dGravX") { return Err("Shift+Tab did not return to Gravity X".into()); }
    Ok(())
}

#[cfg(test)]
#[test]
fn physics_3d_narrow_widgets_and_mask_history() { verify_narrow_ui().unwrap(); }

/// P3D-01/02/03/06/07/09 authoring checks. The parent verifier supplies the running scene separately.
pub(crate) fn verify_authoring_ui() -> Result<(), String> {
    use me_physics::{BodyKind, PhysicsSettings2D, PhysicsSettings3D};
    use me_scene::{SceneLayer, TransactionLog};
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let undo = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let base = undo(&app);

    for (id, kind, sensor) in [
        ("CreatePhys3dDynBoxBtn", Some(BodyKind::Dynamic), false),
        ("CreatePhys3dStaticFloorBtn", Some(BodyKind::Fixed), false),
        ("CreatePhys3dTriggerZoneBtn", None, true),
    ] {
        super::command(id, &mut state, &mut app);
        let e = state.selected.ok_or_else(|| format!("{id} did not select the preset"))?;
        let body = app.world.get::<RigidBody3D>(e).map(|rb| rb.kind);
        let collider = app.world.get::<Collider3D>(e).ok_or("Missing preset Collider 3D")?;
        if body != kind || collider.is_sensor != sensor || state.scene_is_2d || undo(&app) != base + 1 {
            return Err(format!("{id} did not create one Scene 3D preset transaction"));
        }
        if kind == Some(BodyKind::Fixed) && app.world.get::<me_ecs::LocalTransform>(e).is_none_or(|t| t.scale != [10.0, 1.0, 10.0]) {
            return Err("Fixed floor dimensions were not applied".into());
        }
        if state.undo(&mut app).is_none() || app.world.get_entity(e).is_ok() { return Err(format!("{id} did not undo the entire preset")); }
    }

    let entity = fixture(&mut app);
    state.select_entity(Some(entity), &app);
    for id in ["AddComp_RigidBody", "AddComp_BoxCollider3D", "AddComp_SphereCollider3D", "AddComp_CapsuleCollider3D"] {
        super::command(id, &mut state, &mut app);
    }
    if undo(&app) != base { return Err("Duplicate attachment added a transaction".into()); }
    super::command("Input_Rb3dLinDamp", &mut state, &mut app);
    state.numeric_draft = "-1".into();
    super::commit_field(&mut state, &mut app, true);
    if state.numeric_field.as_deref() != Some("Input_Rb3dLinDamp") || undo(&app) != base {
        return Err("Invalid damping changed scene data or dropped edit focus".into());
    }
    super::cancel_field(&mut state);
    super::command("Seg_Col3dCapsuleAxis_Z", &mut state, &mut app);
    let shape = |app: &App| app.world.get::<Collider3D>(entity).unwrap().shape;
    if shape(&app) != (ColliderShape3D::CapsuleZ { half_height: 0.5, radius: 0.35 }) || undo(&app) != base + 1 {
        return Err("Capsule axis change did not preserve authored dimensions".into());
    }
    state.undo(&mut app);
    if shape(&app) != (ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.35 }) { return Err("Undo did not restore capsule axis".into()); }

    app.world.entity_mut(entity).insert(SceneLayer(40));
    let tree = layout(&app, &state, false);
    rect(&tree, "Card_Phys3dInvalidLayer")?;
    super::command("Btn_Phys3dClampLayer31", &mut state, &mut app);
    if app.world.get::<SceneLayer>(entity).map(|layer| layer.0) != Some(31) || undo(&app) != base + 1 {
        return Err("Invalid layer repair did not record a single Clamp to 31".into());
    }
    state.undo(&mut app);
    app.world.entity_mut(entity).insert(SceneLayer(1));
    let other = app.world.spawn((me_ecs::LocalTransform::IDENTITY, SceneLayer(2), Collider3D { collision_mask: 0, ..Default::default() })).id();
    let tree = layout(&app, &state, false);
    rect(&tree, "Lbl_Col3dLayerConflict")?;
    super::command("Btn_Phys3dReciprocateMask", &mut state, &mut app);
    let other_mask = |app: &App| app.world.get::<Collider3D>(other).unwrap().collision_mask;
    if other_mask(&app) != 1 << 1 || undo(&app) != base + 1 { return Err("Reciprocity repair failed".into()); }
    state.undo(&mut app);
    if other_mask(&app) != 0 { return Err("Undo did not restore the rejecting mask".into()); }

    let gravity_2d = app.world.get_resource::<PhysicsSettings2D>().copied();
    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::Physics;
    super::command("Input_Phys3dGravX", &mut state, &mut app);
    state.numeric_draft = "2".into();
    super::command("Input_Phys3dGravY", &mut state, &mut app);
    state.numeric_draft = "0".into();
    super::command("Input_Phys3dGravZ", &mut state, &mut app);
    state.numeric_draft = "-3".into();
    super::commit_field(&mut state, &mut app, true);
    let gravity = |app: &App| app.world.get_resource::<PhysicsSettings3D>().copied().unwrap_or_default().gravity;
    if gravity(&app) != [2.0, 0.0, -3.0] || undo(&app) != base + 1 {
        return Err("Gravity axes did not commit as one edit".into());
    }
    super::command("MoonGravityBtn", &mut state, &mut app);
    state.is_playing = true;
    state.is_paused = true;
    super::command("ZeroGravityBtn", &mut state, &mut app);
    super::command("ColTriggerToggle", &mut state, &mut app);
    if gravity(&app) != [0.0, -1.62, 0.0] || undo(&app) != base + 2 || app.world.get_resource::<PhysicsSettings2D>().copied() != gravity_2d
        || app.world.get::<Collider3D>(entity).is_none_or(|col| !col.is_sensor) {
        return Err("Read-only Pause or independent Physics 2D gravity failed".into());
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn physics_3d_authoring_controls_use_scene_transactions() { verify_authoring_ui().unwrap(); }

#[test]
fn physics_3d_play_pause_step_stop_restores_scene_and_history() {
    use crate::control_actions::handle_unity_command;
    use me_ecs::LocalTransform;
    use me_physics::{PhysicsEvents3D, PhysicsSettings3D, PhysicsWorld3D};
    use me_scene::{SceneLayer, SceneName, TransactionLog};

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    assert!(handle_unity_command("CreatePhys3dDynBoxBtn", &mut state, &mut app, None));
    let actor = state.selected.unwrap();
    let authored = *app.world.get::<LocalTransform>(actor).unwrap();
    super::set_layer(&mut state, &mut app, actor, 31);
    let sensor = app.world.spawn((authored, SceneName("Play sensor".into()), SceneLayer(31),
        Collider3D { is_sensor: true, ..Default::default() })).id();
    assert!(handle_unity_command("MoonGravityBtn", &mut state, &mut app, None));
    let gravity = *app.world.resource::<PhysicsSettings3D>();
    let history = app.world.resource::<TransactionLog>().undo_len();
    assert!(state.scene_dirty);

    assert!(handle_unity_command("PlayButton", &mut state, &mut app, None));
    assert!(state.is_playing && !state.is_paused);
    let physics = app.world.resource::<PhysicsWorld3D>();
    assert!(physics.collider_handle(actor).is_some());
    assert!(physics.collider_handle(sensor).is_some());
    assert!(handle_unity_command("PauseButton", &mut state, &mut app, None));
    assert!(state.is_paused);
    for _ in 0..10 { app.tick_edit_only(); }
    assert_eq!(app.world.get::<LocalTransform>(actor), Some(&authored));
    assert!(app.world.resource::<PhysicsEvents3D>().ordered.is_empty());
    assert!(handle_unity_command("StepButton", &mut state, &mut app, None));
    assert_eq!(state.play_step_count, 1);
    assert!(app.world.get::<LocalTransform>(actor).unwrap().translation[1] < authored.translation[1]);
    assert!(app.world.resource::<PhysicsEvents3D>().triggers.iter().any(|event| event.sensor == sensor && event.other == actor));

    app.world.get_mut::<Collider3D>(actor).unwrap().collision_mask = 0;
    app.world.despawn(sensor);
    me_physics::set_physics_settings_3d(&mut app.world, PhysicsSettings3D::default());
    assert!(handle_unity_command("StopButton", &mut state, &mut app, None));
    let restored = state.selected.expect("Stop restores the authored selection");
    assert!(!state.is_playing && !state.is_paused);
    assert_eq!(app.world.get::<LocalTransform>(restored), Some(&authored));
    assert_eq!(app.world.get::<SceneLayer>(restored), Some(&SceneLayer(31)));
    assert_eq!(app.world.get::<Collider3D>(restored).unwrap().collision_mask, u32::MAX);
    assert!(app.world.query::<&SceneName>().iter(&app.world).any(|name| name.0 == "Play sensor"));
    assert_eq!(*app.world.resource::<PhysicsSettings3D>(), gravity);
    assert!(app.world.resource::<PhysicsWorld3D>().collider_set.is_empty());
    assert!(app.world.resource::<PhysicsEvents3D>().ordered.is_empty());
    assert!(state.scene_dirty);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Set Physics 3D Gravity"));
    assert_eq!(*app.world.resource::<PhysicsSettings3D>(), PhysicsSettings3D::default());
    assert_eq!(state.redo(&mut app).as_deref(), Some("Set Physics 3D Gravity"));
    assert_eq!(*app.world.resource::<PhysicsSettings3D>(), gravity);
}

#[test]
fn physics_3d_scene_overlays_follow_effective_geometry_and_viewport() {
    use me_base::{Quat, Vec3};
    use me_ecs::{LocalTransform, ParentEntity};
    use me_render::ColliderOutlineShape3D;

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.show_grid = false;
    state.show_gizmos = false;
    let rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let parent = app.world.spawn(LocalTransform { translation: [5.0, 0.0, 0.0], rotation: rotation.to_array(), scale: [-2.0, 3.0, 4.0], ..LocalTransform::IDENTITY }).id();
    let sensor = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), Collider3D {
        shape: ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.25 },
        offset: [1.0, 1.0, 1.0], is_sensor: true, ..Default::default()
    })).id();
    let solid = app.world.spawn((LocalTransform::IDENTITY, Collider3D::default())).id();
    state.select_entity(Some(sensor), &app);
    let extract = |app: &App, state: &EditorState| crate::viewport_scene::overlay_cfg(app, state);
    let desc = extract(&app, &state);
    assert_eq!(desc.physics_outlines.len(), 1);
    let outline = desc.physics_outlines[0];
    assert!(outline.selected && outline.sensor);
    assert!((outline.center - Vec3::new(2.0, -2.0, 4.0)).length() < 1e-5);
    let ColliderOutlineShape3D::Capsule { axis, half_height, radius } = outline.shape else { panic!("Expected a capsule outline") };
    assert_eq!(axis, 1);
    assert!((half_height - 1.5).abs() < 1e-5 && (radius - 1.0).abs() < 1e-5);
    state.show_gizmos = true;
    assert!(extract(&app, &state).physics_outlines.iter().any(|outline| !outline.sensor));
    state.scene_is_2d = true;
    assert!(extract(&app, &state).physics_outlines.is_empty());
    state.scene_is_2d = false;
    app.world.get_mut::<LocalTransform>(parent).unwrap().scale[1] = 0.0;
    assert!(extract(&app, &state).physics_outlines.iter().all(|outline| !outline.sensor));
    app.world.despawn(solid);
    assert!(extract(&app, &state).physics_outlines.is_empty());
}

#[test]
fn physics_3d_outline_passes_through_picking_and_gizmo_drag() {
    use crate::gizmo_drag::{apply_gizmo_drag, gizmo_scale_at, scene_ray, try_begin_gizmo_drag};
    use me_base::Vec3;
    use me_ecs::LocalTransform;
    use me_render::{GizmoMode, MeshRenderer, pick_entity_ray};

    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let rect = UiRect { x: 0.0, y: 0.0, width: 800.0, height: 600.0 };
    let camera = state.build_scene_camera(rect.width / rect.height);
    let project = |point: Vec3| {
        let clip = camera.proj * camera.view * point.extend(1.0);
        [(0.5 + 0.5 * clip.x / clip.w) * rect.width, (0.5 - 0.5 * clip.y / clip.w) * rect.height]
    };
    let mesh = app.world.spawn((LocalTransform::IDENTITY, me_ecs::WorldTransform::default(), MeshRenderer::default())).id();
    let sensor = app.world.spawn((LocalTransform { translation: (camera.position * 0.5).to_array(), ..LocalTransform::IDENTITY },
        Collider3D { is_sensor: true, ..Default::default() })).id();
    app.tick_edit_only();
    state.select_entity(Some(mesh), &app);
    state.gizmo_mode = GizmoMode::Translate;
    state.show_gizmos = true;
    let ray = scene_ray(&state, project(Vec3::ZERO), rect);
    let scale = gizmo_scale_at(&state, Vec3::ZERO);
    let start = project(Vec3::X * (0.75 * scale));
    let end = project(Vec3::X * (0.95 * scale));
    let mut positions = Vec::new();
    for enabled in [false, true] {
        app.world.get_mut::<Collider3D>(sensor).unwrap().enabled = enabled;
        assert_eq!(super::scene_outlines(&app, &state).len(), usize::from(enabled));
        assert_eq!(pick_entity_ray(&mut app.world, ray).expect("The Scene ray hits the mesh").entity, mesh);
        let drag = try_begin_gizmo_drag(start, rect, &mut state, &app).expect("Translate Gizmo is hit");
        apply_gizmo_drag(&drag, end, false, &state, &mut app);
        positions.push(app.world.get::<LocalTransform>(mesh).unwrap().translation);
        *app.world.get_mut::<LocalTransform>(mesh).unwrap() = LocalTransform::IDENTITY;
    }
    assert!(positions[0][0] > 0.0);
    assert_eq!(positions[0], positions[1]);
}
