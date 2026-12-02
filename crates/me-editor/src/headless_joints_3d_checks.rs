//! Focused joint probes for the real Editor command, Inspector and capture paths.

use super::*;
use me_physics::{BodyKind, Collider3D};
use me_ui::UiRect;
use winit::keyboard::KeyCode;

pub(super) fn authoring_ui(project: &Path) -> Result<Value> {
    let mut scene = Scene::open(project, MAIN)?;
    let verify_preset = |scene: &Scene| -> Result<(Entity, Entity)> {
        let arm = scene.state.selected.ok_or("preset did not select its arm")?;
        let joint = scene.app.world.get::<HingeJoint3D>(arm).ok_or("preset arm lacks a hinge")?;
        let RuntimeBodyBinding::Entity { entity: pivot, stable_id } = joint.connected_body else { return Err("preset hinge is unbound".into()) };
        require(scene_record_id(&scene.app.world, pivot) == Some(stable_id), "preset hinge has an invalid stable ID")?;
        require(scene.app.world.get::<RigidBody3D>(arm).is_some_and(|body| body.kind == BodyKind::Dynamic)
            && scene.app.world.get::<RigidBody3D>(pivot).is_some_and(|body| body.kind == BodyKind::Fixed) && !scene.state.scene_is_2d,
            "preset did not create a dynamic arm and fixed pivot in Scene 3D")?;
        Ok((arm, pivot))
    };
    require(ui::command("CreatePhys3dHingePendulumBtn", &mut scene.state, &mut scene.app), "preset command not dispatched")?;
    let (arm, pivot) = verify_preset(&scene)?;
    let arm_id = scene_record_id(&scene.app.world, arm);
    let pivot_id = scene_record_id(&scene.app.world, pivot);
    require(scene.history() == (1, 0), "preset must create both actors in one transaction")?;
    scene.state.undo(&mut scene.app).ok_or("preset Undo not dispatched")?;
    require(scene.app.world.get_entity(arm).is_err() && scene.app.world.get_entity(pivot).is_err(), "preset Undo did not remove both actors")?;
    scene.state.redo(&mut scene.app).ok_or("preset Redo not dispatched")?;
    let arm = scene.app.world.query::<(Entity, &me_scene::SceneName)>().iter(&scene.app.world).find(|(_, name)| name.0 == "Pendulum_Arm_3D").ok_or("preset Redo lost arm")?.0;
    scene.state.select_entity(Some(arm), &scene.app);
    let (arm, pivot) = verify_preset(&scene)?;
    require(scene_record_id(&scene.app.world, arm) == arm_id && scene_record_id(&scene.app.world, pivot) == pivot_id, "preset Redo changed stable IDs")?;

    let owner = scene.entities[&22];
    let target = scene.entities[&21];
    scene.state.select_entity(Some(owner), &scene.app);
    scene.state.focus_panel = crate::state::FocusPanel::Inspector;
    let layout = ui::verification::layout;
    let tree = layout(&scene.app, &scene.state, false);
    let rect = |tree: &me_ui::UiTree, id| crate::workspace::find_rect(tree, id).ok_or_else(|| format!("missing {id}"));
    let bounds = rect(&tree, "InspectorBody")?;
    let mut y = f32::NEG_INFINITY;
    for id in ["Input_Hj3dAnchorA_X", "Input_Hj3dAnchorA_Y", "Input_Hj3dAnchorA_Z"] {
        let field = rect(&tree, id)?;
        require(field.x >= bounds.x && field.x + field.width <= bounds.x + bounds.width && field.width >= 160.0 && field.y > y, format!("{id} overlaps or exceeds 200px Inspector"))?;
        y = field.y;
    }
    let button = "Btn_Hj3dBodyPick";
    scene.state.insp_scroll = (rect(&tree, button)?.y - bounds.y - bounds.height * 0.5).max(0.0);
    let tree = layout(&scene.app, &scene.state, false);
    ui::verification::visible_hit(&tree, bounds, button, 160.0)?;
    require(ui::command(button, &mut scene.state, &mut scene.app), "picker button was not dispatched")?;
    require(ui::joint_picker_key(None, Some("#21"), false, &mut scene.state, &mut scene.app), "picker did not consume search text")?;
    let tree = layout(&scene.app, &scene.state, false);
    let popup = rect(&tree, "Popover_ConnectedBody3D")?;
    let window = UiRect { x: 0.0, y: 0.0, width: 880.0, height: 640.0 };
    ui::verification::visible_hit(&tree, window, "Joint3dBodySearch", 140.0)?;
    let row = format!("Joint3dBody_{}", target.to_bits());
    ui::verification::visible_hit(&tree, popup, &row, 140.0)?;
    let history = scene.history();
    ui::joint_picker_key(Some(KeyCode::Escape), None, false, &mut scene.state, &mut scene.app);
    require(scene.history() == history && scene.state.physics_3d_ui.keyboard_target.as_deref() == Some(button), "picker Esc changed history or lost focus")?;
    Ok(json!({"width_px": 200, "search": "#21", "picker_center_hit": true, "preset_undo_redo": true}))
}

pub(super) fn contact_exit() -> Result<Value> {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let support = app.world.spawn((LocalTransform::IDENTITY, RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }, Collider3D::default())).id();
    let actor = app.world.spawn((LocalTransform::from_translation(me_base::Vec3::X * 0.65), RigidBody3D { gravity_scale: 0.0, ..Default::default() },
        Collider3D::default(), FixedJoint3D { connected_body: RuntimeBodyBinding::Entity { entity: support, stable_id: 42 }, collide_connected: true, ..Default::default() })).id();
    state.enter_play_mode(&mut app);
    state.toggle_pause();
    state.step_play_frame(&mut app);
    let kinds = |app: &App| app.world.resource::<PhysicsEvents3D>().collisions.iter().map(|event| event.kind).collect::<Vec<_>>();
    require(kinds(&app) == [PhysicsEventKind::Enter], "initial overlapping joint pair did not enter")?;
    let handle = app.world.resource::<PhysicsWorld3D>().fixed_joint_handle(actor).ok_or("missing live joint")?;
    app.world.get_mut::<FixedJoint3D>(actor).unwrap().collide_connected = false;
    state.step_play_frame(&mut app);
    require(kinds(&app) == [PhysicsEventKind::Exit], "live contact flag must emit one Exit immediately")?;
    require(app.world.resource::<PhysicsWorld3D>().fixed_joint_handle(actor) == Some(handle), "contact edit replaced the joint handle")?;
    state.step_play_frame(&mut app);
    require(app.world.resource::<PhysicsEvents3D>().ordered.is_empty(), "contact edit emitted repeated exits")?;
    Ok(json!({"exit_step": 2, "exit_count": 1, "joint_handle_retained": true}))
}

pub(super) fn pixels(output: &Path, plan: &Value) -> Result<Value> {
    let states = plan["states"].as_array().ok_or("missing capture states")?;
    let sizes = plan["sizes"].as_array().ok_or("missing capture sizes")?;
    let probes = plan["probes"].as_array().ok_or("missing pixel probes")?;
    let mut rows = Vec::new();
    let mut failed = 0;
    for (i, state) in states.iter().enumerate() {
        let tag = state["tag"].as_str().ok_or("missing capture tag")?;
        for (j, size) in sizes.iter().enumerate() {
            let width = size[0].as_u64().ok_or("invalid capture width")? as u32;
            let height = size[1].as_u64().ok_or("invalid capture height")? as u32;
            let image = image::open(output.join(format!("editor-{tag}-{height}p.png"))).map_err(io)?.to_rgba8();
            require(image.dimensions() == (width, height), "invalid frame dimensions")?;
            for probe in probes {
                let expected = probe["expect"][i].as_str().ok_or("missing probe expectation")?;
                if expected == "skip" { continue; }
                let x = probe["pixels"][j][0].as_u64().ok_or("missing probe X")? as u32;
                let y = probe["pixels"][j][1].as_u64().ok_or("missing probe Y")? as u32;
                let predicate = probe["predicate"].as_str().ok_or("missing probe predicate")?;
                require(x >= 2 && y >= 2 && x + 2 < width && y + 2 < height, "probe leaves the frame")?;
                let hits = (y-2..=y+2).flat_map(|y| (x-2..=x+2).map(move |x| (x, y))).filter(|&(x,y)| {
                    let [r,g,b,_] = image.get_pixel(x,y).0.map(i16::from);
                    match predicate {
                        "IsOrange" => r>=155 && r>=g+35 && g>=b+35,
                        "IsGreen" => g>=145 && g>=r+55 && g>=b+45,
                        "IsGold" => r>=155 && g>=125 && b<=95,
                        "IsMagenta" => r>=145 && b>=125 && g<=95,
                        "IsRed" => r>=155 && g<=95 && b<=95,
                        _ => false,
                    }
                }).count();
                let pass = match expected {
                    "hit" => hits as u64 >= plan["minimum_hit_pixels"].as_u64().ok_or("missing hit threshold")?,
                    "background" => hits as u64 <= plan["maximum_background_hits"].as_u64().ok_or("missing background threshold")?,
                    _ => return Err(format!("unknown probe expectation {expected}")),
                };
                failed += usize::from(!pass);
                rows.push(json!({"frame":tag, "size":[width,height], "probe":probe["id"], "xy":[x,y], "center_rgba":image.get_pixel(x,y).0, "expected":expected, "pixels":hits, "pass":pass}));
            }
        }
    }
    fs::write(output.join("editor-pixel-probes.json"), serde_json::to_vec_pretty(&json!({"rows":rows,"failed":failed})).map_err(io)?).map_err(io)?;
    require(failed == 0, format!("{failed}/{} pixel probes failed; see editor-pixel-probes.json", rows.len()))?;
    Ok(json!({"probes":rows.len()}))
}
