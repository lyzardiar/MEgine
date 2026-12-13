//! Editor authoring, validation and narrow layout acceptance.

use super::{Verification, VerifyResult, control, field, key, midpoint, open_sample, region, reveal, scroll, select};
use crate::controls_ctx::find_named_rect;
use crate::physics_2d::{SAMPLE, settings};
use crate::state::FocusedInput;
use me_app::Time;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, PhysicsEventKind, PhysicsEvents2D, PhysicsSettings2D, PhysicsWorld2D, PhysicsWorld3D, QueryFilter2D, RigidBody2D};
use me_scene::{SceneLayer, TransactionLog};
use std::path::Path;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn verify(editor: &mut Verification, output: &Path) -> VerifyResult {
    verify_creation(editor);
    let crate_entity = select(editor, "Dynamic_Crate");
    verify_body(editor, crate_entity);
    verify_collider(editor, crate_entity);
    verify_filter(editor);
    open_sample(editor);
    let crate_entity = select(editor, "Dynamic_Crate");
    verify_save(editor, crate_entity, output)?;
    verify_zero_gravity(editor);
    verify_legacy_reset(editor)?;
    Ok(())
}

fn verify_creation(editor: &mut Verification) {
    for (id, name, kind, width) in [
        ("P2SpawnDynamic", "Physics Dynamic Sprite", Some(BodyKind::Dynamic), 1.0),
        ("P2SpawnPlatform", "Physics Static Platform", Some(BodyKind::Fixed), 4.0),
        ("P2SpawnTrigger", "Physics Trigger Zone", None, 1.0),
    ] {
        let before = undo_count(editor);
        editor.click("Menu_GameObject");
        editor.click("MenuSub_go-2d");
        editor.click(id);
        let entity = editor.entity(name);
        assert_eq!(editor.state.selected, Some(entity));
        assert!(editor.state.scene_is_2d);
        assert_eq!(editor.app.world.get::<RigidBody2D>(entity).map(|rb| rb.kind), kind);
        assert_eq!(editor.app.world.get::<Collider2D>(entity).unwrap().is_sensor, kind.is_none());
        assert_eq!(editor.app.world.get::<LocalTransform>(entity).unwrap().scale[0], width);
        assert_eq!(undo_count(editor), before + 1);
        key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
        assert!(editor.app.world.get_entity(entity).is_err());
        key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
        let restored = editor.entity(name);
        assert_eq!(editor.app.world.get::<RigidBody2D>(restored).map(|rb| rb.kind), kind);
        assert!(editor.app.world.get::<Collider2D>(restored).is_some());
    }
    let entity = select(editor, "MainCamera2D");
    editor.click("Menu_Component");
    editor.click("MenuSub_comp-physics-2d");
    editor.click("P2AddBody");
    assert!(editor.app.world.get::<RigidBody2D>(entity).is_some());
    control(editor, "OpenAddCompBtn");
    editor.click("MenuSub_comp-physics-2d");
    assert!(find_named_rect(&editor.tree(), "P2AddBody").is_none());
    editor.click("P2AddCircle");
    assert!(matches!(editor.app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::Ball { .. }));
    editor.click("Menu_Component");
    editor.click("MenuSub_comp-physics-2d");
    assert!(["P2AddBox", "P2AddCircle", "P2AddCapsule"].into_iter().all(|id| find_named_rect(&editor.tree(), id).is_none()));
    super::dismiss_submenu(editor, crate::state::OpenMenu::Component, "comp-physics-2d", key);
    assert!(editor.app.world.get::<Collider2D>(entity).is_some());
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(editor.app.world.get::<Collider2D>(entity).is_none());
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert!(editor.app.world.get::<Collider2D>(entity).is_some());
    open_sample(editor);
    println!("Creation: three presets and both component menus; duplicate actions disabled; Undo/Redo passed");
}

fn undo_count(editor: &Verification) -> usize { editor.app.world.resource::<TransactionLog>().undo_len() }

fn verify_body(editor: &mut Verification, entity: Entity) {
    for (text, expected) in [("-2", -2.0), ("0", 0.0)] {
        let before = undo_count(editor);
        field(editor, "GravityScale_0", text);
        assert_eq!(editor.app.world.get::<RigidBody2D>(entity).unwrap().gravity_scale, expected);
        assert_eq!(undo_count(editor), before + 1);
    }
    let before = undo_count(editor);
    for (field_id, text, hint) in [("LinearDamping_0", "-1", "Must be at least 0"), ("AngularDamping_0", "NaN", "Enter a finite number")] {
        field(editor, field_id, text);
        assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
        assert!(editor.tree().iter().any(|(_, n)| matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text == hint)));
        key(editor, KeyCode::Escape, ModifiersState::empty());
        assert_eq!(undo_count(editor), before);
    }
    for (id, kind) in [("P2KindFixed", BodyKind::Fixed), ("P2KindKinematic", BodyKind::KinematicPosition), ("P2KindDynamic", BodyKind::Dynamic)] {
        control(editor, "P2BodyKind");
        editor.click(id);
        assert_eq!(editor.app.world.get::<RigidBody2D>(entity).unwrap().kind, kind);
        assert_eq!(editor.app.world.get::<RigidBody2D>(entity).unwrap().gravity_scale, 0.0);
        if kind == BodyKind::KinematicPosition {
            let tree = editor.tree();
            assert!(find_named_rect(&tree, "CanvasEdit_P2_AngularVelocity_0").is_none());
            assert!(tree.iter().any(|(_, n)| matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text == "Target Velocity")));
        }
    }
}

fn verify_collider(editor: &mut Verification, entity: Entity) {
    control(editor, "P2Shape");
    editor.click("P2ShapeCircle");
    let before = undo_count(editor);
    field(editor, "Radius_0", "0");
    assert_eq!(undo_count(editor), before);
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    editor.controls.handle_ime_commit(".0001", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::Ball { radius: 0.0001 });
    control(editor, "P2Shape");
    editor.click("P2ShapeCapsule");
    field(editor, "HalfLength_0", "0");
    control(editor, "P2Direction");
    editor.click("P2DirectionX");
    assert_eq!(editor.app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::CapsuleX { half_height: 0.0, radius: 0.5 });
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::CapsuleY { half_height: 0.0, radius: 0.5 });

    let before = undo_count(editor);
    control(editor, "CanvasEdit_P2_Offset_0");
    editor.controls.handle_ime_commit("0.25", &mut editor.state);
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(undo_count(editor), before);
    assert_eq!(editor.state.numeric_field.as_deref(), Some("P2_Offset_1"));
    editor.controls.handle_ime_commit("Inf", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.app.world.get::<Collider2D>(entity).unwrap().offset, [0.0; 2]);
    assert_eq!(undo_count(editor), before);

    assert!(editor.tree().iter().any(|(_, node)| node.name == "P2ColliderMatPick"));
    for (field_id, value) in [("Friction_0", "-1"), ("Restitution_0", "1.1"), ("Density_0", "0")] {
        field(editor, field_id, value);
        assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
        key(editor, KeyCode::Escape, ModifiersState::empty());
    }
    assert_eq!(undo_count(editor), before);
    control(editor, "P2BodyMenu");
    editor.click("P2RemoveBody");
    assert!(editor.app.world.get::<RigidBody2D>(entity).is_none());
    assert!(editor.app.world.get::<Collider2D>(entity).is_some());
    assert!(editor.tree().iter().any(|(_, n)| n.name.starts_with("P2Standalone::")));
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(editor.app.world.get::<RigidBody2D>(entity).is_some());
    println!("Inspector: body modes, radius floor, capsule axis, grouped draft rollback, surface validation and component removal passed");
}

fn verify_filter(editor: &mut Verification) {
    open_sample(editor);
    let gate = select(editor, "Sensor_DropGate");
    control(editor, "InspLayerPick");
    editor.click("P2PopupLayer_6");
    assert_eq!(editor.app.world.get::<SceneLayer>(gate), Some(&SceneLayer(6)));
    let falling = select(editor, "Dynamic_Crate");
    control(editor, "InspLayerPick");
    editor.click("P2PopupLayer_7");
    assert_eq!(editor.app.world.get::<SceneLayer>(falling), Some(&SceneLayer(7)));
    assert_eq!(sensor_events(editor), [1, 1]);

    select(editor, "Sensor_DropGate");
    set_mask(editor, None, false);
    assert_eq!(sensor_events(editor), [0, 0]);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    select(editor, "Dynamic_Crate");
    set_mask(editor, None, false);
    assert_eq!(sensor_events(editor), [0, 0]);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);

    let gate = select(editor, "Sensor_DropGate");
    control(editor, "InspLayerPick");
    bottom_layer(editor);
    editor.click("P2PopupLayer_31");
    assert_eq!(editor.app.world.get::<SceneLayer>(gate), Some(&SceneLayer(31)));
    let falling = select(editor, "Dynamic_Crate");
    set_mask(editor, Some(31), true);
    assert_eq!(editor.app.world.get::<Collider2D>(falling).unwrap().collision_mask, u32::MAX);
    set_mask(editor, Some(31), false);
    assert_eq!(editor.app.world.get::<Collider2D>(falling).unwrap().collision_mask, 1 << 31);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.app.world.get::<Collider2D>(falling).unwrap().collision_mask, u32::MAX);
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    open_sample(editor);
    let falling = select(editor, "Dynamic_Crate");
    assert_eq!(editor.app.world.get::<Collider2D>(falling).unwrap().collision_mask, 1 << 31);
    assert_eq!(sensor_events(editor), [1, 1]);
    println!("Collision filter: allow, reject on either side, Layer 31, Cancel/Apply and save/reopen passed");
}

fn sensor_events(editor: &mut Verification) -> [u32; 2] {
    let gate = editor.entity("Sensor_DropGate");
    let falling = editor.entity("Dynamic_Crate");
    editor.click("PlayButton");
    let floor = editor.entity("Static_Floor");
    let layer = editor.app.world.get::<SceneLayer>(falling).unwrap().0;
    let origin = Vec2::new(-3.0, 4.5);
    let filter = QueryFilter2D { layer_mask: !(1 << layer), ..Default::default() };
    if layer != 0 {
        assert_eq!(editor.app.world.resource::<PhysicsWorld2D>().raycast(origin, Vec2::NEG_Y, 10.0, true, filter).unwrap().entity, floor);
    }
    let mut counts = [0; 2];
    for _ in 0..90 {
        editor.state.step_play_frame(&mut editor.app);
        for event in &editor.app.world.resource::<PhysicsEvents2D>().triggers {
            if (event.sensor, event.other) == (gate, falling) { counts[usize::from(event.kind == PhysicsEventKind::Exit)] += 1; }
        }
    }
    editor.click("PlayButton");
    counts
}

fn set_mask(editor: &mut Verification, layer: Option<u8>, cancel: bool) {
    control(editor, "P2Mask");
    editor.click("P2PopupNothing");
    if layer.is_some() {
        bottom_layer(editor);
        editor.click("P2PopupLayer_31");
    }
    editor.click(if cancel { "P2PopupCancel" } else { "P2PopupApply" });
}

fn bottom_layer(editor: &mut Verification) {
    let center = midpoint(region(&editor.tree(), "P2LayerList"));
    scroll(editor, center, -40.0);
    assert!(find_named_rect(&editor.tree(), "P2PopupLayer_31").is_some());
}

fn physics_settings(editor: &mut Verification) {
    editor.click("Menu_Edit");
    editor.click("OpenProjectSettingsBtn");
    editor.click("SettingsCat_Physics");
}

fn verify_save(editor: &mut Verification, entity: Entity, output: &Path) -> VerifyResult {
    let path = editor.state.active_scene_path.clone().unwrap();
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    let meta = std::fs::read(&sidecar)?;
    let gravity3d = editor.app.world.resource::<PhysicsWorld3D>().gravity;
    field(editor, "GravityScale_0", "2");
    physics_settings(editor);
    let previous = undo_count(editor);
    field(editor, "Gravity_1", "-5");
    assert_eq!(settings(&editor.app.world).gravity, [0.0, -5.0]);
    assert_eq!(undo_count(editor), previous + 1);
    control(editor, "P2ZeroGravity");
    assert_eq!(settings(&editor.app.world).gravity, [0.0; 2]);
    control(editor, "P2ResetEarth");
    assert_eq!(settings(&editor.app.world), PhysicsSettings2D::default());
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(settings(&editor.app.world).gravity, [0.0; 2]);
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(settings(&editor.app.world), PhysicsSettings2D::default());
    field(editor, "Gravity_1", "NaN");
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    field(editor, "Gravity_1", "-5");
    assert_eq!(editor.app.world.resource::<PhysicsWorld3D>().gravity, gravity3d);
    editor.capture(&output.join("07-physics-settings.png"))?;
    editor.click("CloseModalBtn");
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(settings(&editor.app.world), PhysicsSettings2D::default());
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(settings(&editor.app.world).gravity, [0.0, -5.0]);
    assert_eq!(editor.app.world.get::<RigidBody2D>(entity).unwrap().gravity_scale, 2.0);
    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    assert_eq!(std::fs::read(&sidecar)?, meta);
    let ron = me_scene::load_scene_ron(&path)?;
    let bin = output.join("edited.mscene.bin");
    me_scene::save_scene_bin(&bin, &ron)?;
    assert_eq!(me_scene::load_scene_bin(&bin)?, ron);
    open_sample(editor);
    assert_eq!(settings(&editor.app.world).gravity, [0.0, -5.0]);
    let entity = editor.entity("Dynamic_Crate");
    assert_eq!(editor.app.world.get::<RigidBody2D>(entity).unwrap().gravity_scale, 2.0);
    let fixtures = std::env::current_dir()?.join("crates/me-scene/tests/fixtures");
    for version in 2..=3 {
        let scene = me_scene::load_scene_bin(&fixtures.join(format!("legacy-v{version}.bin")))?;
        assert_eq!(scene.physics_2d, PhysicsSettings2D::default());
    }
    // Keep the packaged project available for Player with the canonical scene values.
    let root = std::env::current_dir()?;
    std::fs::copy(root.join(SAMPLE), &path)?;
    assert_eq!(std::fs::read(&sidecar)?, meta);
    println!("Gravity: group validation, shortcuts, Undo/Redo, v6 RON/binary and byte-identical sidecar passed");
    Ok(())
}

fn verify_zero_gravity(editor: &mut Verification) {
    open_sample(editor);
    for (command, falls) in [("P2ZeroGravity", false), ("P2ResetEarth", true)] {
        let entity = select(editor, "Dynamic_Crate");
        physics_settings(editor);
        control(editor, command);
        editor.click("CloseModalBtn");
        editor.click("PlayButton");
        for _ in 0..10 { editor.state.step_play_frame(&mut editor.app); }
        let y = editor.app.world.get::<LocalTransform>(entity).unwrap().translation[1];
        if falls { assert!(y < 2.9); } else { assert_eq!(y, 3.0); }
        editor.click("PlayButton");
    }
    println!("Editor Play: Zero-G preserved height and Reset Earth restored falling motion");
}

fn copy_legacy_refs(source: &Path, project: &Path, value: &serde_json::Value) -> VerifyResult {
    match value {
        serde_json::Value::Object(object) => {
            for value in object.values() { copy_legacy_refs(source, project, value)?; }
        }
        serde_json::Value::Array(array) => {
            for value in array { copy_legacy_refs(source, project, value)?; }
        }
        serde_json::Value::String(text) => {
            if let Some(relative) = text.strip_prefix("Assets/")
                && Path::new(relative).components().all(|component| matches!(component, std::path::Component::Normal(_))) {
                let from = source.join(relative);
                let to = project.join(relative);
                if from.is_file() && !to.is_file() {
                    std::fs::create_dir_all(to.parent().unwrap())?;
                    std::fs::copy(&from, &to)?;
                    if from.extension().is_some_and(|ext| ext == "mmat") {
                        let data = serde_json::from_str(&std::fs::read_to_string(&from)?)?;
                        copy_legacy_refs(source, project, &data)?;
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn verify_legacy_reset(editor: &mut Verification) -> VerifyResult {
    let pack = Path::new("assets/pbr-showcase");
    let source = std::env::current_dir()?.join(pack);
    let project = editor.state.project_root.join(pack);
    let relative = Path::new("scenes/Calibration.mscene");
    let manifest = std::fs::read(source.join(relative))?;
    std::fs::create_dir_all(project.join("scenes"))?;
    std::fs::write(project.join(relative), &manifest)?;
    copy_legacy_refs(&source, &project, &serde_json::from_slice(&manifest)?)?;

    physics_settings(editor);
    control(editor, "P2ZeroGravity");
    editor.click("CloseModalBtn");
    assert_eq!(settings(&editor.app.world).gravity, [0.0; 2]);
    editor.click("Menu_File");
    editor.click("MenuSub_file-samples");
    editor.click("LoadPbrCalibBtn");
    editor.click("SceneLeaveDiscard");
    assert!(editor.state.active_scene_path.is_none());
    assert!(!editor.state.scene_is_2d);
    assert_eq!(settings(&editor.app.world), PhysicsSettings2D::default());
    assert_eq!(editor.app.world.resource::<me_render::ExtractedScene>().camera.projection, me_render::CameraProjection::Perspective);
    assert_eq!(editor.app.world.resource::<PhysicsWorld2D>().collider_count(), 0);
    println!("Legacy JSON calibration inherited default 2D gravity and retained the perspective camera");
    Ok(())
}

pub(super) fn verify_narrow(editor: &mut Verification, output: &Path) -> VerifyResult {
    let [w, h] = editor.dimensions;
    if w == 880 {
        let tree = editor.tree();
        let rect = region(&tree, "DockSplit_r");
        let splitter = midpoint(rect);
        let parent = editor.state.dock_split_rects.borrow().iter().find(|(path, ..)| path == "r").unwrap().2;
        let width = parent.width - rect.width;
        let target = [parent.x + parent.width * (1.0 - 200.0 / width), splitter[1]];
        editor.pointer(splitter, ElementState::Pressed);
        editor.move_cursor(target);
        editor.pointer(target, ElementState::Released);
    }
    select(editor, "Dynamic_Crate");
    let width = region(&editor.tree(), "InspectorBody").width;
    if w == 880 { assert!((198.0..=202.0).contains(&width), "narrow inspector width {width}"); }
    let scale_width = reveal(editor, "CanvasEdit_P2_GravityScale_0").width;
    assert!(scale_width >= 64.0);
    field(editor, "GravityScale_0", "-2");
    let tree = editor.tree();
    let x = region(&tree, "CanvasEdit_P2_Offset_0");
    let y = region(&tree, "CanvasEdit_P2_Offset_1");
    if width < 220.0 { assert!(y.y > x.y && y.width >= 64.0 && x.width >= 64.0, "axis bounds: X={x:?}, Y={y:?}"); }
    reveal(editor, "CanvasEdit_P2_Offset_0");
    reveal(editor, "CanvasEdit_P2_Offset_1");
    control(editor, "P2Mask");
    bottom_layer(editor);
    let tree = editor.tree();
    for id in ["P2PopupLayer_31", "P2PopupApply", "P2PopupCancel"] {
        let rect = region(&tree, id);
        assert!(rect.x >= 0.0 && rect.y >= 0.0 && rect.x + rect.width <= w as f32 && rect.y + rect.height <= h as f32);
    }
    editor.capture(&output.join(format!("08-narrow-{w}x{h}-mask.png")))?;
    key(editor, KeyCode::Escape, ModifiersState::empty());
    physics_settings(editor);
    let gx = reveal(editor, "CanvasEdit_P2_Gravity_0");
    let gy = reveal(editor, "CanvasEdit_P2_Gravity_1");
    assert!(gx.width >= 64.0 && gy.width >= 64.0);
    control(editor, "P2ZeroGravity");
    assert_eq!(settings(&editor.app.world).gravity, [0.0; 2]);
    control(editor, "CanvasEdit_P2_Gravity_0");
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.numeric_field.as_deref(), Some("P2_Gravity_1"));
    let _ = editor.tree();
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.physics_3d_ui.keyboard_target.as_deref(), Some("P2ResetEarth"));
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    let tree = editor.tree();
    let (_, reset) = tree.iter().find(|(_, node)| node.name == "P2ResetEarth").expect("Reset Earth button");
    assert_eq!((reset.style.border_color, reset.style.border_width), (crate::theme_ext::pk::PINK, 1.0), "Reset Earth focus ring");
    let [x, y] = midpoint(reset.computed_rect);
    assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), "P2ResetEarth", "focused button must be inside the visible settings pane");
    editor.capture(&output.join(format!("09-narrow-{w}x{h}-settings.png")))?;
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.numeric_field.as_deref(), Some("P2_Gravity_1"), "Shift+Tab returns to Gravity Y");
    let _ = editor.tree();
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.physics_3d_ui.keyboard_target.as_deref(), Some("P2ResetEarth"));
    let previous = undo_count(editor);
    let activate = if w == 1024 { KeyCode::Enter } else { KeyCode::Space };
    key(editor, activate, ModifiersState::empty());
    assert_eq!(settings(&editor.app.world).gravity, PhysicsSettings2D::default().gravity, "{activate:?} resets 2D gravity");
    assert_eq!(undo_count(editor), previous + 1, "keyboard reset commits one transaction");
    assert_eq!(editor.app.world.resource::<Time>().frame_count, 0);
    println!("Narrow {w}x{h}: Inspector {width:.1}px, Gravity Scale {scale_width:.1}px, Layer 31 and mask footer reachable. Gravity X/Y ↔ Reset Earth, focus ring, {activate:?} and single transaction passed");
    Ok(())
}
